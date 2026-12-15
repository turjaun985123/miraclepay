//! Admin handlers for MiraclePay v0.0.1.
//!
//! Original clean-room implementation.
//!
//! Every handler in this module is platform-operator territory: the
//! first thing each one does is require the authenticated caller to
//! carry the `"admin"` role (see [`require_admin`]), and anything else
//! is rejected with [`ApiError::Forbidden`] before any state is read
//! or mutated. Merchants, staff, and customers never reach the data
//! below, even though they authenticate through the same middleware.
//!
//! The handlers are thin by design: aggregation is delegated to the
//! domain layer ([`miraclepay_domain::stats::compute_stats`]), records
//! are returned exactly as stored (a [`User`]'s `password_hash` is
//! skipped by its own `Serialize` implementation, so listing users
//! cannot leak it), and the only writes are a merchant's lifecycle
//! status and the platform settings — both recorded in the audit log.

use axum::extract::{Path, State};
use axum::Json;
use chrono::Utc;
use serde::{Deserialize, Serialize};

use miraclepay_domain::audit::AuditEntry;
use miraclepay_domain::kyc::KycStatus;
use miraclepay_domain::merchant::{Merchant, MerchantStatus};
use miraclepay_domain::money::Currency;
use miraclepay_domain::refund::RefundStatus;
use miraclepay_domain::settings::{PlatformSettings, MAX_FEE_BPS};
use miraclepay_domain::stats::{compute_stats, DashboardStats};
use miraclepay_domain::transaction::Transaction;
use miraclepay_domain::user::User;

use crate::auth_middleware::AuthUser;
use crate::dto::{ApiError, ApiJson, ApiQuery};
use crate::state::AppState;

/// Default page size for the list endpoints when the caller does not
/// supply an explicit `limit` query parameter.
const DEFAULT_LIMIT: usize = 100;

/// Require the platform administrator role.
///
/// This is the single gate every handler in this module passes
/// through first: `auth.role` must be exactly `"admin"`, anything
/// else (merchant, staff, customer, or an unrecognised role string)
/// is [`ApiError::Forbidden`].
fn require_admin(auth: &AuthUser) -> Result<(), ApiError> {
    if auth.role == "admin" {
        Ok(())
    } else {
        Err(ApiError::Forbidden("forbidden".to_string()))
    }
}

/// Query parameters shared by the list endpoints: an optional maximum
/// number of records to return.
#[derive(Debug, Clone, Copy, Deserialize)]
pub struct LimitQuery {
    /// Maximum number of records to return; defaults to
    /// [`DEFAULT_LIMIT`] when omitted.
    pub limit: Option<usize>,
}

impl LimitQuery {
    /// The effective limit, applying the default when unset.
    fn effective_limit(&self) -> usize {
        self.limit.unwrap_or(DEFAULT_LIMIT)
    }
}

/// Response body for [`platform_stats`]: the platform-wide dashboard
/// statistics plus the headline record counts that are not part of
/// [`DashboardStats`] itself.
#[derive(Debug, Clone, Serialize)]
pub struct PlatformStats {
    /// Transaction / refund aggregates in BDT, from
    /// [`compute_stats`].
    #[serde(flatten)]
    pub stats: DashboardStats,
    /// Total number of registered user accounts.
    pub total_users: u64,
    /// Total number of registered merchants.
    pub total_merchants: u64,
    /// Challenge Wave 3 attention counter: KYC profiles still
    /// waiting for an admin decision.
    pub pending_kyc_count: u64,
    /// Challenge Wave 3 attention counter: disputes that are not
    /// yet decided (opened or under review).
    pub open_disputes_count: u64,
    /// Challenge Wave 3 attention counter: transactions whose risk
    /// score is ≥ 30 (the same threshold as
    /// [`fraud_flagged`]).
    pub fraud_flagged_count: u64,
    /// Challenge Wave 3 attention counter: refunds still in the
    /// `pending` state.
    pub pending_refunds_count: u64,
}

/// `GET /admin/stats` — platform-wide statistics for administrators.
///
/// Aggregates every transaction and refund on the platform in BDT
/// (the platform's reporting currency; amounts in other currencies
/// are excluded from the money totals by [`compute_stats`], while
/// status counts cover all transactions) and adds the total numbers
/// of user accounts and merchants.
pub async fn platform_stats(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<PlatformStats>, ApiError> {
    require_admin(&auth)?;

    let transactions = state.transactions.read().await;
    let refunds = state.refunds.read().await;
    let txs: Vec<_> = transactions.values().cloned().collect();
    let rfs: Vec<_> = refunds.values().cloned().collect();
    let stats = compute_stats(&txs, &rfs, Currency::BDT);
    let total_users = state.users.read().await.len() as u64;
    let total_merchants = state.merchants.read().await.len() as u64;
    // Challenge Wave 3: attention counters — the queues an operator
    // must act on, counted with the same rules as their list
    // endpoints so a card and its page can never disagree.
    let pending_kyc_count = state
        .kyc_profiles
        .read()
        .await
        .values()
        .filter(|profile| profile.status == KycStatus::Pending)
        .count() as u64;
    let open_disputes_count = state
        .disputes
        .read()
        .await
        .values()
        .filter(|dispute| !dispute.status.is_terminal())
        .count() as u64;
    let fraud_flagged_count = state
        .risk_assessments
        .read()
        .await
        .values()
        .filter(|assessment| assessment.score >= 30)
        .count() as u64;
    let pending_refunds_count = rfs
        .iter()
        .filter(|refund| refund.status == RefundStatus::Pending)
        .count() as u64;

    Ok(Json(PlatformStats {
        stats,
        total_users,
        total_merchants,
        pending_kyc_count,
        open_disputes_count,
        fraud_flagged_count,
        pending_refunds_count,
    }))
}

/// `POST /admin/notifications/dispatch` (Wave 35; shared drain
/// since v0.0.9 Wave B) — hand every queued notification to its
/// transport and record outcomes. When nothing could move
/// because no SMTP source is configured this stays a 409 naming
/// the problem: queued mail is never fake-sent.
pub async fn dispatch_notifications(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<serde_json::Value>, ApiError> {
    require_admin(&auth)?;
    let report = crate::notify::dispatch_notifications(&state).await;
    if report.sent == 0
        && report.failed == 0
        && report.undeliverable == 0
        && report.queued_no_smtp > 0
    {
        return Err(ApiError::Conflict(
            "SMTP not configured: set admin/merchant SMTP settings or SMTP_HOST/SMTP_FROM"
                .to_string(),
        ));
    }
    Ok(Json(serde_json::json!({
        "sent": report.sent,
        "failed": report.failed,
        "undeliverable": report.undeliverable,
        "queued_no_smtp": report.queued_no_smtp,
    })))
}

/// `POST /admin/scheduler/run` (v0.0.9 Wave B) — run one
/// scheduler tick now (subscription billing, settlement
/// auto-run, payment expiry, notification dispatch). The same
/// tick the in-process loop runs periodically; operators who
/// disable the loop can drive this from cron instead.
pub async fn run_scheduler(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<serde_json::Value>, ApiError> {
    require_admin(&auth)?;
    let report = crate::scheduler::run_scheduler_once(&state, Utc::now()).await;
    Ok(Json(
        serde_json::to_value(&report).unwrap_or_else(|_| serde_json::json!({})),
    ))
}

/// `GET /admin/fraud/flagged` (Wave 39) — transactions whose risk
/// assessment is medium or high (score ≥ 30), highest first,
/// paginated. Assessments are advisory: nothing is auto-blocked.
pub async fn fraud_flagged(
    State(state): State<AppState>,
    auth: AuthUser,
    ApiQuery(page): ApiQuery<crate::pagination::PageQuery>,
) -> Result<Json<serde_json::Value>, ApiError> {
    require_admin(&auth)?;
    let assessments = state.risk_assessments.read().await;
    let transactions = state.transactions.read().await;
    let mut flagged: Vec<serde_json::Value> = assessments
        .iter()
        .filter(|(_, assessment)| assessment.score >= 30)
        .map(|(tx_id, assessment)| {
            let tx = transactions.get(tx_id);
            serde_json::json!({
                "transaction_id": tx_id,
                "merchant_id": tx.map(|t| t.merchant_id.clone()),
                "amount_minor": tx.map(|t| t.amount.amount_minor),
                "currency": tx.map(|t| t.amount.currency.code()),
                "status": tx.map(|t| format!("{:?}", t.status)),
                "score": assessment.score,
                "level": assessment.level,
                "signals": assessment.signals,
            })
        })
        .collect();
    flagged.sort_by_key(|entry| std::cmp::Reverse(entry["score"].as_u64().unwrap_or(0)));
    let total = flagged.len();
    let items = crate::pagination::apply_page(flagged, page.page, page.per_page);
    Ok(Json(serde_json::json!({ "items": items, "total": total })))
}

/// Query for [`platform_analytics`].
#[derive(Debug, Clone, Default, serde::Deserialize)]
pub struct AnalyticsQuery {
    /// Days of daily series to return (clamped to 1..=90, default 30).
    pub days: Option<u32>,
}

/// `GET /admin/analytics` — platform analytics for administrators
/// (Wave 19): a zero-filled daily series (counts + completed BDT
/// volume) and a per-gateway breakdown, computed by
/// `miraclepay_domain::analytics`.
pub async fn platform_analytics(
    State(state): State<AppState>,
    auth: AuthUser,
    ApiQuery(query): ApiQuery<AnalyticsQuery>,
) -> Result<Json<serde_json::Value>, ApiError> {
    require_admin(&auth)?;
    let days = query.days.unwrap_or(30).clamp(1, 90);
    let transactions = state.transactions.read().await;
    let txs: Vec<_> = transactions.values().cloned().collect();
    drop(transactions);
    let daily = miraclepay_domain::analytics::daily_series(&txs, days, Utc::now());
    let gateways = miraclepay_domain::analytics::gateway_breakdown(&txs);
    Ok(Json(serde_json::json!({
        "days": days,
        "daily": daily,
        "gateways": gateways,
    })))
}

/// `GET /admin/users` — list user accounts, most of the platform's
/// users up to `limit`.
///
/// The records are returned as stored; password hashes cannot leak
/// through this endpoint because [`User`]'s `Serialize` implementation
/// skips the `password_hash` field entirely.
pub async fn list_users(
    State(state): State<AppState>,
    auth: AuthUser,
    ApiQuery(query): ApiQuery<LimitQuery>,
) -> Result<Json<Vec<User>>, ApiError> {
    require_admin(&auth)?;

    let users = state.users.read().await;
    let page: Vec<User> = users
        .values()
        .take(query.effective_limit())
        .cloned()
        .collect();
    Ok(Json(page))
}

/// `GET /admin/merchants` — list every merchant on the platform,
/// regardless of lifecycle status.
pub async fn list_all_merchants(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<Merchant>>, ApiError> {
    require_admin(&auth)?;

    let merchants = state.merchants.read().await;
    Ok(Json(merchants.values().cloned().collect()))
}

/// Request body for [`set_merchant_status`]: the desired lifecycle
/// status as its snake-case name (`"pending"`, `"active"`,
/// `"suspended"`, or `"closed"`).
#[derive(Debug, Clone, Deserialize)]
pub struct StatusReq {
    /// New status for the merchant, by name.
    pub status: String,
}

/// Parse a merchant status name, rejecting anything that is not one
/// of the four lifecycle states with [`ApiError::BadRequest`].
fn parse_merchant_status(raw: &str) -> Result<MerchantStatus, ApiError> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "pending" => Ok(MerchantStatus::Pending),
        "active" => Ok(MerchantStatus::Active),
        "suspended" => Ok(MerchantStatus::Suspended),
        "closed" => Ok(MerchantStatus::Closed),
        other => Err(ApiError::BadRequest(format!(
            "unknown merchant status {other:?}: expected \"pending\", \"active\", \
             \"suspended\", or \"closed\""
        ))),
    }
}

/// `POST /admin/merchants/{id}/status` — set a merchant's lifecycle
/// status (approve, suspend, close, or return to pending).
///
/// The change is written to the audit log with the acting admin, the
/// previous status, and the new status. An unknown merchant id is
/// [`ApiError::NotFound`]; an unrecognised status name is
/// [`ApiError::BadRequest`] and changes nothing.
pub async fn set_merchant_status(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<String>,
    ApiJson(req): ApiJson<StatusReq>,
) -> Result<Json<Merchant>, ApiError> {
    require_admin(&auth)?;
    let new_status = parse_merchant_status(&req.status)?;

    // Wave 33: a merchant whose KYC was rejected cannot be activated.
    if new_status == miraclepay_domain::merchant::MerchantStatus::Active {
        let profiles = state.kyc_profiles.read().await;
        if let Some(profile) = profiles.get(&id) {
            if profile.status == miraclepay_domain::kyc::KycStatus::Rejected {
                return Err(ApiError::Conflict(
                    "merchant KYC is rejected; the merchant must resubmit before activation"
                        .to_string(),
                ));
            }
        }
    }

    let (previous_status, updated) = {
        let mut merchants = state.merchants.write().await;
        let merchant = merchants
            .values_mut()
            .find(|merchant| merchant.id == id)
            .ok_or_else(|| ApiError::NotFound(format!("merchant {id} not found")))?;
        let previous_status = merchant.status;
        merchant.status = new_status;
        (previous_status, merchant.clone())
    };

    state.audit_log.write().await.push(AuditEntry {
        id: miraclepay_domain::ids::audit_id(),
        actor_user_id: Some(auth.user_id.clone()),
        merchant_id: Some(id.clone()),
        action: "merchant.status_changed".to_string(),
        entity_type: "merchant".to_string(),
        entity_id: Some(id),
        ip_address: None,
        user_agent: None,
        details: serde_json::json!({
            "from": serde_json::to_value(previous_status).unwrap_or(serde_json::Value::Null),
            "to": serde_json::to_value(new_status).unwrap_or(serde_json::Value::Null),
        }),
        created_at: Utc::now(),
    });

    Ok(Json(updated))
}

/// Query parameters for [`list_audit`] (Wave 13): the legacy
/// `limit` cap plus exact-match filters and Wave 11 paging.
#[derive(Debug, Clone, Default, serde::Deserialize)]
pub struct AuditQuery {
    /// Maximum number of records to return (legacy behaviour, used
    /// when no paging parameters are supplied).
    pub limit: Option<usize>,
    /// Only entries whose action starts with this prefix
    /// (e.g. `merchant.` matches `merchant.created`).
    pub action: Option<String>,
    /// Only entries for this entity type (e.g. `merchant`).
    pub entity_type: Option<String>,
    /// Only entries attributed to this actor (user id).
    pub actor_user_id: Option<String>,
    /// Wave 11 paging: 1-based page number.
    pub page: Option<u32>,
    /// Wave 11 paging: page size (clamped to 1..=100).
    pub per_page: Option<u32>,
}

/// `GET /admin/audit` — read the platform audit log, newest first.
///
/// Entries are stored oldest first, so this returns them in reverse
/// (most recent action first). Wave 13 adds `action` (prefix),
/// `entity_type` and `actor_user_id` filters plus `page`/`per_page`
/// paging; without paging parameters the result is capped at
/// `limit` as before.
pub async fn list_audit(
    State(state): State<AppState>,
    auth: AuthUser,
    ApiQuery(query): ApiQuery<AuditQuery>,
) -> Result<Json<Vec<AuditEntry>>, ApiError> {
    require_admin(&auth)?;

    let audit = state.audit_log.read().await;
    let mut entries: Vec<AuditEntry> = audit
        .iter()
        .rev()
        .filter(|e| match query.action.as_deref() {
            Some(prefix) => e.action.starts_with(prefix),
            None => true,
        })
        .filter(|e| match query.entity_type.as_deref() {
            Some(t) => e.entity_type == t,
            None => true,
        })
        .filter(|e| match query.actor_user_id.as_deref() {
            Some(actor) => e.actor_user_id.as_deref() == Some(actor),
            None => true,
        })
        .cloned()
        .collect();
    if query.page.is_some() || query.per_page.is_some() {
        entries = crate::pagination::apply_page(entries, query.page, query.per_page);
    } else {
        entries.truncate(query.limit.unwrap_or(DEFAULT_LIMIT));
    }
    Ok(Json(entries))
}

/// Serialised (snake_case) status label of a transaction, for the
/// `status` filter — same approach as the disputes list.
fn tx_status_label(tx: &Transaction) -> String {
    serde_json::to_value(tx.status)
        .ok()
        .and_then(|value| value.as_str().map(str::to_owned))
        .unwrap_or_default()
}

/// Query parameters for [`list_admin_transactions`].
#[derive(Debug, Clone, Default, Deserialize)]
pub struct AdminTransactionsQuery {
    /// Only transactions in this status (serialised snake_case,
    /// e.g. `"completed"`).
    pub status: Option<String>,
    /// Only transactions on this gateway id (e.g. `"bkash"`).
    pub gateway: Option<String>,
    /// Only transactions of this merchant.
    pub merchant_id: Option<String>,
    /// Case-insensitive substring matched against the transaction
    /// id, customer email / phone, and provider transaction id.
    pub q: Option<String>,
    /// Maximum number of records to return (default 50, clamped
    /// to 1..=200).
    pub limit: Option<usize>,
    /// Number of records to skip from the start of the list.
    pub offset: Option<usize>,
}

/// `GET /admin/transactions` (Challenge Wave 3) — the platform-wide
/// transaction list for administrators: every merchant's
/// transactions, newest first, with `status` / `gateway` /
/// `merchant_id` / `q` filters and `limit`/`offset` pagination.
/// Each item is the stored transaction plus `merchant_name` and
/// `fraud_score` (the Wave 39 risk score, when one was assessed).
/// Response: `{ items, total, limit, offset }` where `total` is
/// the filtered count before pagination.
pub async fn list_admin_transactions(
    State(state): State<AppState>,
    auth: AuthUser,
    ApiQuery(query): ApiQuery<AdminTransactionsQuery>,
) -> Result<Json<serde_json::Value>, ApiError> {
    require_admin(&auth)?;

    let mut txs: Vec<Transaction> = state.transactions.read().await.values().cloned().collect();
    if let Some(status) = query.status.as_deref() {
        let wanted = status.trim().to_ascii_lowercase();
        txs.retain(|tx| tx_status_label(tx) == wanted);
    }
    if let Some(gateway) = query.gateway.as_deref() {
        let wanted = gateway.trim().to_ascii_lowercase();
        txs.retain(|tx| tx.gateway.to_ascii_lowercase() == wanted);
    }
    if let Some(merchant_id) = query.merchant_id.as_deref() {
        txs.retain(|tx| tx.merchant_id == merchant_id);
    }
    if let Some(q) = query.q.as_deref().map(str::trim).filter(|q| !q.is_empty()) {
        let needle = q.to_ascii_lowercase();
        txs.retain(|tx| {
            tx.id.to_ascii_lowercase().contains(&needle)
                || tx
                    .customer_email
                    .as_deref()
                    .map(|v| v.to_ascii_lowercase().contains(&needle))
                    .unwrap_or(false)
                || tx
                    .customer_phone
                    .as_deref()
                    .map(|v| v.to_ascii_lowercase().contains(&needle))
                    .unwrap_or(false)
                || tx
                    .provider_trx_id
                    .as_deref()
                    .map(|v| v.to_ascii_lowercase().contains(&needle))
                    .unwrap_or(false)
        });
    }
    txs.sort_by_key(|tx| std::cmp::Reverse(tx.created_at));
    let total = txs.len();
    let limit = query.limit.unwrap_or(50).clamp(1, 200);
    let offset = query.offset.unwrap_or(0);

    let merchants = state.merchants.read().await;
    let assessments = state.risk_assessments.read().await;
    let items: Vec<serde_json::Value> = txs
        .into_iter()
        .skip(offset)
        .take(limit)
        .map(|tx| {
            let mut item = serde_json::to_value(&tx).unwrap_or(serde_json::Value::Null);
            if let Some(object) = item.as_object_mut() {
                object.insert(
                    "merchant_name".to_string(),
                    merchants
                        .get(&tx.merchant_id)
                        .map(|merchant| serde_json::json!(merchant.business_name))
                        .unwrap_or(serde_json::Value::Null),
                );
                object.insert(
                    "fraud_score".to_string(),
                    assessments
                        .get(&tx.id)
                        .map(|assessment| serde_json::json!(assessment.score))
                        .unwrap_or(serde_json::Value::Null),
                );
            }
            item
        })
        .collect();
    Ok(Json(serde_json::json!({
        "items": items,
        "total": total,
        "limit": limit,
        "offset": offset,
    })))
}

/// Query parameters for [`list_admin_sms`].
#[derive(Debug, Clone, Default, Deserialize)]
pub struct AdminSmsQuery {
    /// Only entries ingested for this merchant.
    pub merchant_id: Option<String>,
    /// Only entries with this verification outcome (e.g.
    /// `"verified"`, `"unmatched"`, `"not_payment"`).
    pub outcome: Option<String>,
    /// Maximum number of records to return (default 50, clamped
    /// to 1..=200).
    pub limit: Option<usize>,
    /// Number of records to skip from the start of the list.
    pub offset: Option<usize>,
}

/// `GET /admin/sms` (Challenge Wave 3) — the SMS ingest log for
/// administrators, newest first, with `merchant_id` / `outcome`
/// filters and `limit`/`offset` pagination. Response:
/// `{ items, total, limit, offset }`.
pub async fn list_admin_sms(
    State(state): State<AppState>,
    auth: AuthUser,
    ApiQuery(query): ApiQuery<AdminSmsQuery>,
) -> Result<Json<serde_json::Value>, ApiError> {
    require_admin(&auth)?;

    let log = state.sms_log.read().await;
    let mut entries: Vec<crate::state::SmsLogEntry> = log
        .iter()
        .rev()
        .filter(|entry| match query.merchant_id.as_deref() {
            Some(mid) => entry.merchant_id == mid,
            None => true,
        })
        .filter(|entry| match query.outcome.as_deref() {
            Some(outcome) => entry.outcome == outcome,
            None => true,
        })
        .cloned()
        .collect();
    let total = entries.len();
    let limit = query.limit.unwrap_or(50).clamp(1, 200);
    let offset = query.offset.unwrap_or(0);
    entries = entries.into_iter().skip(offset).take(limit).collect();
    Ok(Json(serde_json::json!({
        "items": entries,
        "total": total,
        "limit": limit,
        "offset": offset,
    })))
}

/// Query parameters for [`list_admin_disputes`].
#[derive(Debug, Clone, Default, Deserialize)]
pub struct AdminDisputesQuery {
    /// Only disputes in this status (serialised snake_case, e.g.
    /// `"opened"`, `"under_review"`, `"won"`, `"lost"`).
    pub status: Option<String>,
    /// Maximum number of records to return (default 50, clamped
    /// to 1..=200).
    pub limit: Option<usize>,
    /// Number of records to skip from the start of the list.
    pub offset: Option<usize>,
}

/// `GET /admin/disputes` (Challenge Wave 3) — every dispute on the
/// platform for administrators, newest first, with an optional
/// `status` filter and `limit`/`offset` pagination. Items are the
/// same `DisputeView` shape the merchant dispute list returns, so
/// the admin UI can feed a row straight into the existing
/// `POST /admin/disputes/:id/decide` endpoint. Response:
/// `{ items, total, limit, offset }`.
pub async fn list_admin_disputes(
    State(state): State<AppState>,
    auth: AuthUser,
    ApiQuery(query): ApiQuery<AdminDisputesQuery>,
) -> Result<Json<serde_json::Value>, ApiError> {
    require_admin(&auth)?;

    let mut disputes: Vec<miraclepay_domain::dispute::Dispute> =
        state.disputes.read().await.values().cloned().collect();
    if let Some(status) = query.status.as_deref() {
        let wanted = status.trim().to_ascii_lowercase();
        disputes
            .retain(|dispute| crate::handlers::disputes::status_label(dispute.status) == wanted);
    }
    disputes.sort_by_key(|dispute| std::cmp::Reverse(dispute.opened_at));
    let total = disputes.len();
    let limit = query.limit.unwrap_or(50).clamp(1, 200);
    let offset = query.offset.unwrap_or(0);
    let mut items = Vec::new();
    for dispute in disputes.into_iter().skip(offset).take(limit) {
        items.push(crate::handlers::disputes::dispute_view(&state, dispute).await);
    }
    Ok(Json(serde_json::json!({
        "items": items,
        "total": total,
        "limit": limit,
        "offset": offset,
    })))
}

/// `GET /admin/gateways/summary` (Challenge Wave 3) — the platform
/// gateway view: for every gateway id that at least one merchant
/// has configured, how many merchants configured it and on how
/// many of those configurations it is enabled. Aggregated over
/// the stored `gateway_configs`; gateways nobody configured are
/// absent (they have no platform footprint yet). Response:
/// `{ gateways: [{ gateway, merchants_configured, enabled_count }] }`,
/// sorted by gateway id.
pub async fn gateway_summary(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<serde_json::Value>, ApiError> {
    require_admin(&auth)?;

    let configs = state.gateway_configs.read().await;
    let mut by_gateway: std::collections::BTreeMap<
        String,
        (std::collections::HashSet<String>, u64),
    > = std::collections::BTreeMap::new();
    for (merchant_id, merchant_configs) in configs.iter() {
        for config in merchant_configs {
            let entry = by_gateway
                .entry(config.gateway.as_str().to_string())
                .or_default();
            entry.0.insert(merchant_id.clone());
            if config.enabled {
                entry.1 += 1;
            }
        }
    }
    let gateways: Vec<serde_json::Value> = by_gateway
        .into_iter()
        .map(|(gateway, (merchants, enabled_count))| {
            serde_json::json!({
                "gateway": gateway,
                "merchants_configured": merchants.len(),
                "enabled_count": enabled_count,
            })
        })
        .collect();
    Ok(Json(serde_json::json!({ "gateways": gateways })))
}

/// `GET /admin/settings` — read the current platform settings.
pub async fn get_settings(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<PlatformSettings>, ApiError> {
    require_admin(&auth)?;

    let settings = state.settings.read().await;
    Ok(Json(settings.clone()))
}

/// `PUT /admin/settings` — replace the platform settings wholesale.
///
/// The replacement is validated before it is stored: a
/// `default_fee_bps` above 10_000 (100%) is
/// [`ApiError::BadRequest`] and leaves the current settings
/// untouched. A successful replacement is written to the audit log.
pub async fn update_settings(
    State(state): State<AppState>,
    auth: AuthUser,
    body: axum::body::Bytes,
) -> Result<Json<PlatformSettings>, ApiError> {
    // v0.0.7 (audit F4): the admin check runs BEFORE the body is
    // parsed — a non-admin gets 403 even with a malformed body.
    // The body therefore arrives as raw bytes and is decoded only
    // after `require_admin` passes; decode failures still answer
    // in the error envelope.
    require_admin(&auth)?;
    let new_settings: PlatformSettings = serde_json::from_slice(&body).map_err(|error| {
        ApiError::Unprocessable(format!("failed to deserialize settings body: {error}"))
    })?;

    if new_settings.default_fee_bps > MAX_FEE_BPS {
        return Err(ApiError::BadRequest(format!(
            "default_fee_bps must be at most {MAX_FEE_BPS} (100%), got {}",
            new_settings.default_fee_bps
        )));
    }

    {
        let mut settings = state.settings.write().await;
        *settings = new_settings.clone();
    }

    state.audit_log.write().await.push(AuditEntry {
        id: miraclepay_domain::ids::audit_id(),
        actor_user_id: Some(auth.user_id.clone()),
        merchant_id: None,
        action: miraclepay_domain::audit::AuditAction::SettingsUpdated
            .as_str()
            .to_string(),
        entity_type: "settings".to_string(),
        entity_id: None,
        ip_address: None,
        user_agent: None,
        details: serde_json::json!({
            "default_fee_bps": new_settings.default_fee_bps,
            "maintenance_mode": new_settings.maintenance_mode,
        }),
        created_at: Utc::now(),
    });

    Ok(Json(new_settings))
}

// ---------------------------------------------------------------------------
// Challenge Wave 8: in-app update check
// ---------------------------------------------------------------------------

/// How long an update-check outcome is cached in [`AppState`].
pub const UPDATE_CACHE_TTL: std::time::Duration = std::time::Duration::from_secs(6 * 60 * 60);

/// Response body for [`update_check`].
#[derive(Debug, Clone, Serialize)]
pub struct UpdateCheckResponse {
    /// The running version (the api crate's package version).
    pub current: String,
    /// Latest release tag reported upstream, `null` when the check failed.
    pub latest: Option<String>,
    /// True only when `latest` is strictly newer than `current`.
    pub update_available: bool,
    /// `"check_failed"` on any fetch/parse failure, else `null`.
    /// A failed check is a 200, never a 5xx: an offline operator
    /// box must not look broken because GitHub is unreachable.
    pub error: Option<String>,
}

/// Parse one dotted version component: the leading run of ASCII
/// digits, or 0 when there is none (so `"5-beta"` compares as 5 and
/// `"rc1"` as 0 — prerelease-ish suffixes are handled sanely, never
/// panicking and never outranking the numeric part).
fn version_component(part: &str) -> u64 {
    let digits: String = part.chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse().unwrap_or(0)
}

/// Split a version/tag into numeric components: a leading `v`/`V`
/// is stripped and each dotted part contributes its leading digits.
fn version_parts(version: &str) -> Vec<u64> {
    let trimmed = version.trim();
    let stripped = trimmed
        .strip_prefix('v')
        .or_else(|| trimmed.strip_prefix('V'))
        .unwrap_or(trimmed);
    if stripped.is_empty() {
        return vec![0];
    }
    stripped.split('.').map(version_component).collect()
}

/// Pure version comparison (Challenge Wave 8): is `latest_tag`
/// strictly newer than `current`? Numeric dotted compare with a
/// stripped leading `v`; missing trailing components count as 0,
/// so `1.2` equals `1.2.0`.
pub fn compare_versions(current: &str, latest_tag: &str) -> bool {
    let current_parts = version_parts(current);
    let latest_parts = version_parts(latest_tag);
    let len = current_parts.len().max(latest_parts.len());
    for i in 0..len {
        let c = current_parts.get(i).copied().unwrap_or(0);
        let l = latest_parts.get(i).copied().unwrap_or(0);
        if l != c {
            return l > c;
        }
    }
    false
}

/// Fetch the latest release tag from `url` (GitHub releases API
/// shape: a JSON object with a `tag_name`). Any failure — network,
/// non-2xx, malformed body, missing tag — is `Err(())`; the caller
/// turns it into the graceful `check_failed` shape.
async fn fetch_latest_tag(url: &str, current: &str) -> Result<String, ()> {
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(5))
        .build()
        .map_err(|_| ())?;
    let response = client
        .get(url)
        .header(reqwest::header::USER_AGENT, format!("MiraclePay/{current}"))
        .header(reqwest::header::ACCEPT, "application/vnd.github+json")
        .send()
        .await
        .map_err(|_| ())?;
    if !response.status().is_success() {
        return Err(());
    }
    let body: serde_json::Value = response.json().await.map_err(|_| ())?;
    body.get("tag_name")
        .and_then(|v| v.as_str())
        .filter(|tag| !tag.trim().is_empty())
        .map(|tag| tag.to_string())
        .ok_or(())
}

/// `GET /admin/update-check` — is a newer MiraclePay release out?
///
/// Admin-only. The upstream result is cached in state for six
/// hours ([`UPDATE_CACHE_TTL`]); on any fetch/parse failure the
/// handler still returns 200 with `latest: null`,
/// `update_available: false` and `error: "check_failed"`.
pub async fn update_check(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<UpdateCheckResponse>, ApiError> {
    require_admin(&auth)?;
    let current = env!("CARGO_PKG_VERSION").to_string();

    if let Some(cached) = state.update_cache.read().await.clone() {
        if cached.fetched_at.elapsed() < UPDATE_CACHE_TTL {
            return Ok(Json(UpdateCheckResponse {
                current,
                latest: cached.latest,
                update_available: cached.update_available,
                error: cached.error,
            }));
        }
    }

    let outcome = match fetch_latest_tag(&state.update_url, &current).await {
        Ok(tag) => crate::state::UpdateCheckCache {
            fetched_at: std::time::Instant::now(),
            update_available: compare_versions(&current, &tag),
            latest: Some(tag),
            error: None,
        },
        Err(()) => crate::state::UpdateCheckCache {
            fetched_at: std::time::Instant::now(),
            latest: None,
            update_available: false,
            error: Some("check_failed".to_string()),
        },
    };
    let response = UpdateCheckResponse {
        current,
        latest: outcome.latest.clone(),
        update_available: outcome.update_available,
        error: outcome.error.clone(),
    };
    *state.update_cache.write().await = Some(outcome);
    Ok(Json(response))
}

#[cfg(test)]
mod update_check_tests {
    use super::compare_versions;

    #[test]
    fn newer_latest_is_an_update() {
        assert!(compare_versions("0.0.4", "v0.0.5"));
        assert!(compare_versions("0.0.4", "0.1.0"));
        assert!(compare_versions("0.9.9", "v1.0.0"));
        assert!(compare_versions("1.2", "1.2.1"));
    }

    #[test]
    fn equal_versions_are_not_an_update() {
        assert!(!compare_versions("0.0.4", "v0.0.4"));
        assert!(!compare_versions("0.0.4", "0.0.4"));
        assert!(!compare_versions("1.2", "v1.2.0"));
        assert!(!compare_versions("v0.0.4", "0.0.4"));
    }

    #[test]
    fn older_latest_is_not_an_update() {
        assert!(!compare_versions("0.0.5", "v0.0.4"));
        assert!(!compare_versions("1.0.0", "0.9.9"));
        assert!(!compare_versions("0.0.4", "v0.0.3"));
    }

    #[test]
    fn prerelease_ish_and_odd_inputs_are_sane() {
        // Suffixes never panic and never outrank the numeric part.
        assert!(!compare_versions("0.0.4", "v0.0.4-beta"));
        assert!(compare_versions("0.0.4", "v0.0.5-rc1"));
        assert!(!compare_versions("0.0.4", ""));
        assert!(!compare_versions("0.0.4", "v"));
        assert!(!compare_versions("", "v0.0.0"));
        assert!(compare_versions("0.0.4", "  v0.1.0  "));
    }
}
