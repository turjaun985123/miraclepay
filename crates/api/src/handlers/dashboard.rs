//! Merchant dashboard aggregates (Challenge Wave 2).
//!
//! * `GET /api/v1/customers` — the merchant's customers, aggregated
//!   from their transactions by customer identity.
//! * `GET /api/v1/reports/summary` — totals, status / gateway
//!   breakdowns and a daily series for a trailing window.
//!
//! Both endpoints are JWT-authenticated and merchant-scoped: the
//! caller only ever sees merchants they own (or, for admins, any
//! merchant). Scoping follows the merchants map (`owner_user_id`),
//! the same source of truth as `GET /api/v1/merchants`, because
//! dashboard login tokens carry no `merchant_id` claim. An explicit
//! `?merchant_id=` narrows the scope to one owned merchant; without
//! it, every merchant the caller owns is included.

use std::collections::BTreeMap;

use axum::extract::State;
use axum::Json;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use miraclepay_domain::analytics::{daily_series, gateway_breakdown, DayBucket, GatewayBreakdown};
use miraclepay_domain::money::Currency;
use miraclepay_domain::stats::{compute_stats, DashboardStats};
use miraclepay_domain::transaction::{Transaction, TxStatus};

use crate::auth_middleware::AuthUser;
use crate::dto::{ApiError, ApiQuery};
use crate::state::AppState;

/// Shared query for the dashboard aggregate endpoints.
#[derive(Debug, Deserialize)]
pub struct ScopeQuery {
    /// Narrow to one merchant (must belong to the caller).
    pub merchant_id: Option<String>,
    /// Reports only: trailing window size in days (default 30,
    /// clamped to 1..=90).
    pub days: Option<u32>,
    /// Customers only: optional server-side identity substring
    /// filter (the page also filters client-side).
    pub q: Option<String>,
}

/// Resolve the merchant ids a call may see.
///
/// * With an explicit `merchant_id`: that merchant, when the caller
///   owns it (or is an admin, or holds a token scoped to it);
///   otherwise `403 Forbidden`.
/// * Without one: every merchant whose `owner_user_id` is the
///   caller, plus the token's scoped merchant when it adds one.
async fn scoped_merchant_ids(
    state: &AppState,
    auth: &AuthUser,
    requested: Option<&str>,
) -> Result<Vec<String>, ApiError> {
    let merchants = state.merchants.read().await;
    if let Some(merchant_id) = requested {
        let owned = auth.is_admin()
            || auth.merchant_id.as_deref() == Some(merchant_id)
            || merchants
                .get(merchant_id)
                .map(|merchant| merchant.owner_user_id == auth.user_id)
                .unwrap_or(false);
        if !owned {
            return Err(ApiError::Forbidden(
                "merchant belongs to another user".to_string(),
            ));
        }
        return Ok(vec![merchant_id.to_string()]);
    }
    let mut ids: Vec<String> = merchants
        .values()
        .filter(|merchant| merchant.owner_user_id == auth.user_id)
        .map(|merchant| merchant.id.clone())
        .collect();
    if let Some(scoped) = auth.merchant_id.as_deref() {
        if !ids.iter().any(|id| id == scoped) {
            ids.push(scoped.to_string());
        }
    }
    ids.sort();
    Ok(ids)
}

/// The caller's transactions within `merchant_ids`, newest first.
async fn scoped_transactions(state: &AppState, merchant_ids: &[String]) -> Vec<Transaction> {
    let transactions = state.transactions.read().await;
    let mut txs: Vec<Transaction> = transactions
        .values()
        .filter(|tx| merchant_ids.iter().any(|id| id == &tx.merchant_id))
        .cloned()
        .collect();
    txs.sort_by_key(|tx| std::cmp::Reverse(tx.created_at));
    txs
}

// ---------------------------------------------------------------------------
// Customers
// ---------------------------------------------------------------------------

/// One aggregated customer row.
#[derive(Debug, Clone, Serialize)]
pub struct CustomerSummary {
    /// The identity the row is keyed by: the customer's email when
    /// known, else their phone, else their sender number.
    pub identity: String,
    /// Identity source: `"email"`, `"phone"` or `"sender_number"`.
    pub identity_kind: String,
    pub email: Option<String>,
    pub phone: Option<String>,
    /// All transactions attributed to this customer.
    pub transaction_count: u64,
    /// Transactions that completed.
    pub completed_count: u64,
    /// Completed volume per currency, in minor units (amounts are
    /// never summed across currencies).
    pub completed_minor_by_currency: BTreeMap<String, i64>,
    /// Most recent transaction time for this customer.
    pub last_seen: DateTime<Utc>,
}

/// The identity a transaction is attributed to, in priority order:
/// email, then phone, then sender number. `None` when the
/// transaction carries no customer identity at all — such
/// transactions are not attributed to any customer.
fn customer_identity(tx: &Transaction) -> Option<(String, &'static str)> {
    if let Some(email) = tx.customer_email.as_deref().map(str::trim) {
        if !email.is_empty() {
            return Some((email.to_ascii_lowercase(), "email"));
        }
    }
    if let Some(phone) = tx.customer_phone.as_deref().map(str::trim) {
        if !phone.is_empty() {
            return Some((phone.to_string(), "phone"));
        }
    }
    if let Some(sender) = tx.sender_number.as_deref().map(str::trim) {
        if !sender.is_empty() {
            return Some((sender.to_string(), "sender_number"));
        }
    }
    None
}

/// Aggregate transactions into customer rows, most valuable first
/// (completed BDT volume, then transaction count, then identity —
/// deterministic for tests and stable rendering).
pub fn aggregate_customers(transactions: &[Transaction]) -> Vec<CustomerSummary> {
    let mut by_identity: BTreeMap<String, CustomerSummary> = BTreeMap::new();
    for tx in transactions {
        let Some((identity, kind)) = customer_identity(tx) else {
            continue;
        };
        let entry = by_identity
            .entry(identity.clone())
            .or_insert_with(|| CustomerSummary {
                identity: identity.clone(),
                identity_kind: kind.to_string(),
                email: None,
                phone: None,
                transaction_count: 0,
                completed_count: 0,
                completed_minor_by_currency: BTreeMap::new(),
                last_seen: tx.created_at,
            });
        if entry.email.is_none() {
            entry.email = tx.customer_email.clone().filter(|v| !v.trim().is_empty());
        }
        if entry.phone.is_none() {
            entry.phone = tx
                .customer_phone
                .clone()
                .filter(|v| !v.trim().is_empty())
                .or_else(|| tx.sender_number.clone().filter(|v| !v.trim().is_empty()));
        }
        entry.transaction_count += 1;
        if tx.status == TxStatus::Completed {
            entry.completed_count += 1;
            *entry
                .completed_minor_by_currency
                .entry(tx.amount.currency.code().to_string())
                .or_insert(0) += tx.amount.amount_minor;
        }
        if tx.created_at > entry.last_seen {
            entry.last_seen = tx.created_at;
        }
    }
    let mut customers: Vec<CustomerSummary> = by_identity.into_values().collect();
    customers.sort_by(|a, b| {
        let volume = |c: &CustomerSummary| {
            c.completed_minor_by_currency
                .get("BDT")
                .copied()
                .unwrap_or(0)
        };
        volume(b)
            .cmp(&volume(a))
            .then_with(|| b.transaction_count.cmp(&a.transaction_count))
            .then_with(|| a.identity.cmp(&b.identity))
    });
    customers
}

/// `GET /api/v1/customers` — aggregated customers for the caller's
/// merchants (Challenge Wave 2).
pub async fn list_customers(
    auth: AuthUser,
    State(state): State<AppState>,
    ApiQuery(query): ApiQuery<ScopeQuery>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let merchant_ids = scoped_merchant_ids(&state, &auth, query.merchant_id.as_deref()).await?;
    let txs = scoped_transactions(&state, &merchant_ids).await;
    let mut customers = aggregate_customers(&txs);
    if let Some(q) = query.q.as_deref().map(|q| q.trim().to_ascii_lowercase()) {
        if !q.is_empty() {
            customers.retain(|c| {
                c.identity.contains(&q)
                    || c.email
                        .as_deref()
                        .map(|e| e.to_ascii_lowercase().contains(&q))
                        .unwrap_or(false)
                    || c.phone.as_deref().map(|p| p.contains(&q)).unwrap_or(false)
            });
        }
    }
    Ok(Json(serde_json::json!({
        "customers": customers,
        "total_customers": customers.len(),
        "merchant_ids": merchant_ids,
    })))
}

// ---------------------------------------------------------------------------
// Reports
// ---------------------------------------------------------------------------

/// One status row of the reports breakdown.
#[derive(Debug, Clone, Serialize)]
pub struct StatusBreakdown {
    pub status: String,
    pub count: u64,
}

/// Response of `GET /api/v1/reports/summary`.
#[derive(Debug, Clone, Serialize)]
pub struct ReportSummary {
    pub days: u32,
    pub merchant_ids: Vec<String>,
    /// Domain dashboard stats over the window (BDT money totals).
    pub totals: DashboardStats,
    pub by_status: Vec<StatusBreakdown>,
    pub by_gateway: Vec<GatewayBreakdown>,
    pub daily: Vec<DayBucket>,
}

/// Serialised (snake_case) form of a transaction status.
fn status_label(status: TxStatus) -> String {
    serde_json::to_value(status)
        .ok()
        .and_then(|value| value.as_str().map(str::to_owned))
        .unwrap_or_default()
}

/// Build a report summary from a transaction slice (pure, so it is
/// unit-testable): the window is the last `days` calendar days
/// ending today (UTC), matching [`daily_series`].
pub fn build_report(
    merchant_ids: Vec<String>,
    transactions: &[Transaction],
    refunds: &[miraclepay_domain::refund::Refund],
    days: u32,
    now: DateTime<Utc>,
) -> ReportSummary {
    let days = days.clamp(1, 90);
    let window_start = (now.date_naive() - chrono::Duration::days(i64::from(days) - 1))
        .and_hms_opt(0, 0, 0)
        .map(|naive| DateTime::<Utc>::from_naive_utc_and_offset(naive, Utc))
        .unwrap_or(now);
    let window: Vec<Transaction> = transactions
        .iter()
        .filter(|tx| tx.created_at >= window_start)
        .cloned()
        .collect();
    let totals = compute_stats(&window, refunds, Currency::BDT);
    let mut status_counts: BTreeMap<String, u64> = BTreeMap::new();
    for tx in &window {
        *status_counts.entry(status_label(tx.status)).or_insert(0) += 1;
    }
    let by_status = status_counts
        .into_iter()
        .map(|(status, count)| StatusBreakdown { status, count })
        .collect();
    ReportSummary {
        days,
        merchant_ids,
        totals,
        by_status,
        by_gateway: gateway_breakdown(&window),
        daily: daily_series(&window, days, now),
    }
}

/// `GET /api/v1/reports/summary?days=30` — merchant report summary
/// (Challenge Wave 2).
pub async fn report_summary(
    auth: AuthUser,
    State(state): State<AppState>,
    ApiQuery(query): ApiQuery<ScopeQuery>,
) -> Result<Json<ReportSummary>, ApiError> {
    let merchant_ids = scoped_merchant_ids(&state, &auth, query.merchant_id.as_deref()).await?;
    let txs = scoped_transactions(&state, &merchant_ids).await;
    let refunds: Vec<_> = {
        let refunds = state.refunds.read().await;
        refunds
            .values()
            .filter(|refund| merchant_ids.iter().any(|id| id == &refund.merchant_id))
            .cloned()
            .collect()
    };
    let report = build_report(
        merchant_ids,
        &txs,
        &refunds,
        query.days.unwrap_or(30),
        Utc::now(),
    );
    Ok(Json(report))
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;
    use miraclepay_domain::money::Money;

    fn at(day: u32, hour: u32) -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 11, day, hour, 0, 0).unwrap()
    }

    fn tx(
        id: &str,
        email: Option<&str>,
        phone: Option<&str>,
        minor: i64,
        status: TxStatus,
        day: u32,
    ) -> Transaction {
        Transaction {
            id: id.to_string(),
            merchant_id: "mch_1".to_string(),
            gateway: "bkash".to_string(),
            amount: Money::new(minor, Currency::BDT),
            status,
            customer_name: None,
            customer_email: email.map(str::to_string),
            customer_phone: phone.map(str::to_string),
            provider_trx_id: None,
            sender_number: None,
            reference: None,
            metadata: serde_json::Value::Null,
            base_amount_minor: 0,
            fee_minor: 0,
            discount_minor: 0,
            total_minor: 0,
            return_url: None,
            cancel_url: None,
            webhook_url: None,
            proof_files: Vec::new(),
            proof_submitted_at: None,
            created_at: at(day, 10),
            updated_at: at(day, 10),
        }
    }

    #[test]
    fn customers_aggregate_by_email_then_phone() {
        let txs = vec![
            tx(
                "1",
                Some("A@Example.com"),
                None,
                10_000,
                TxStatus::Completed,
                20,
            ),
            tx(
                "2",
                Some("a@example.com"),
                Some("0171"),
                5_000,
                TxStatus::Completed,
                21,
            ),
            tx(
                "3",
                Some("a@example.com"),
                None,
                7_000,
                TxStatus::Pending,
                22,
            ),
            tx("4", None, Some("0181"), 3_000, TxStatus::Completed, 20),
            // No identity at all: not attributed to any customer.
            tx("5", None, None, 9_000, TxStatus::Completed, 20),
        ];
        let customers = aggregate_customers(&txs);
        assert_eq!(customers.len(), 2);
        let first = &customers[0];
        assert_eq!(first.identity, "a@example.com");
        assert_eq!(first.identity_kind, "email");
        assert_eq!(first.transaction_count, 3);
        assert_eq!(first.completed_count, 2);
        assert_eq!(first.completed_minor_by_currency.get("BDT"), Some(&15_000));
        assert_eq!(first.last_seen, at(22, 10));
        assert_eq!(first.phone.as_deref(), Some("0171"));
        let second = &customers[1];
        assert_eq!(second.identity, "0181");
        assert_eq!(second.identity_kind, "phone");
        assert_eq!(second.transaction_count, 1);
    }

    #[test]
    fn report_windows_totals_and_breakdowns() {
        let now = at(29, 12);
        let txs = vec![
            tx("1", None, None, 10_000, TxStatus::Completed, 29),
            tx("2", None, None, 4_000, TxStatus::Failed, 28),
            // 40 days before `now`: outside a 30-day window.
            tx("3", None, None, 99_000, TxStatus::Completed, 20),
        ];
        // Move tx 3 clearly outside: recreate with an October date.
        let mut txs = txs;
        txs[2].created_at = Utc.with_ymd_and_hms(2026, 10, 1, 10, 0, 0).unwrap();
        txs[2].updated_at = txs[2].created_at;
        let report = build_report(vec!["mch_1".to_string()], &txs, &[], 30, now);
        assert_eq!(report.totals.total_transactions, 2);
        assert_eq!(report.totals.completed_transactions, 1);
        assert_eq!(report.totals.failed_transactions, 1);
        assert_eq!(report.totals.gross_volume_minor, 10_000);
        assert_eq!(report.daily.len(), 30);
        assert_eq!(report.by_gateway.len(), 1);
        assert_eq!(report.by_gateway[0].gateway, "bkash");
        let completed = report
            .by_status
            .iter()
            .find(|row| row.status == "completed")
            .unwrap();
        assert_eq!(completed.count, 1);
    }
}
