//! Periodic scheduler (v0.0.9 Wave B) — the driver the job
//! engines always lacked.
//!
//! Before this wave the worker binary was a 60-second tick shell
//! and settlement / subscription-billing / notification engines
//! were library code driven only by manual admin endpoints, so
//! `auto_settle`, `payout_schedule` and the notify toggles were
//! dead settings. The scheduler runs **in the API process** (like
//! the webhook executor, because that is where the state lives)
//! and every tick runs four jobs over the shared worker engines:
//!
//! 1. **Subscription billing** — due subscriptions are invoiced
//!    (a `Sent` invoice + queued customer email; MiraclePay stores
//!    no card, so billing is invoice issuance, WHMCS-style) and
//!    their period advances via
//!    `miraclepay_worker::subscription_job::run_billing_cycle`.
//!    Scheduled cancellations expire without an invoice.
//! 2. **Settlement auto-run** — merchants whose `auto_settle`
//!    threshold is reached, or whose `payout_schedule`
//!    (daily/weekly/monthly + `payout_day`) is due today, get a
//!    settlement run over their unsettled completed transactions.
//! 3. **Payment expiry sweep** — `Pending` transactions older
//!    than the platform checkout-session window move to `Expired`
//!    and emit `payment.expired`.
//! 4. **Notification dispatch** — the email/in-app queue drains
//!    (see [`crate::notify`]).
//!
//! Configuration: `SCHEDULER_INTERVAL_SECS` (default 60, minimum
//! 5) and `SCHEDULER_DISABLED=1` to turn the loop off (tests and
//! operators who drive `POST /api/v1/admin/scheduler/run` from
//! cron instead). Manual trigger endpoints are unchanged.

use std::collections::HashSet;

use chrono::{DateTime, Datelike, Duration, Utc};
use miraclepay_domain::ids;
use miraclepay_domain::invoice::{new_pay_token, Invoice, InvoiceItem, InvoiceStatus};
use miraclepay_domain::notification::invoice_sent_body;
use miraclepay_domain::settlement::SettlementStatus;
use miraclepay_domain::subscription::{Plan, Subscription};
use miraclepay_domain::transaction::TxStatus;
use miraclepay_worker::subscription_job::{run_billing_cycle, Charger, DEFAULT_GRACE};
use serde::Serialize;

use crate::notify::{self, DispatchReport};
use crate::state::AppState;

/// Tallies for one scheduler tick, returned by the manual
/// `POST /admin/scheduler/run` trigger and logged by the loop.
#[derive(Debug, Clone, Default, Serialize)]
pub struct SchedulerReport {
    pub subscriptions_renewed: usize,
    pub subscriptions_past_due: usize,
    pub subscriptions_expired: usize,
    pub invoices_created: usize,
    pub settlements_created: usize,
    pub payments_expired: usize,
    pub notifications: DispatchReport,
}

/// Charger that records which subscriptions to invoice. The
/// invoice itself is created after the cycle (the worker engine
/// is synchronous and storage-free by design); issuing the
/// invoice is the charge in MiraclePay's no-stored-card model.
struct InvoiceCharger {
    billed: Vec<(Subscription, Plan)>,
}

impl Charger for InvoiceCharger {
    fn charge(&mut self, subscription: &Subscription, plan: &Plan) -> Result<String, String> {
        self.billed.push((subscription.clone(), plan.clone()));
        Ok(format!("invoice:{}", subscription.id))
    }
}

/// Job 1: subscription billing cycle.
async fn run_subscription_billing(
    state: &AppState,
    now: DateTime<Utc>,
    report: &mut SchedulerReport,
) {
    let plans = state.plans.read().await.clone();
    let mut subs: Vec<Subscription> = state.subscriptions.read().await.values().cloned().collect();
    if subs.is_empty() {
        return;
    }
    let mut charger = InvoiceCharger { billed: Vec::new() };
    let cycle = run_billing_cycle(&mut subs, &plans, now, DEFAULT_GRACE, &mut charger);
    report.subscriptions_renewed = cycle.renewed.len();
    report.subscriptions_past_due = cycle.past_due.len();
    report.subscriptions_expired = cycle.expired.len();
    if cycle.renewed.is_empty() && cycle.past_due.is_empty() && cycle.expired.is_empty() {
        return;
    }
    {
        let mut stored = state.subscriptions.write().await;
        for sub in &subs {
            stored.insert(sub.id.clone(), sub.clone());
        }
    }
    // Invoice every renewed subscription (idempotent on the
    // deterministic invoice number, so a re-run cannot double-bill
    // the same period).
    for (sub, plan) in &charger.billed {
        let number = format!(
            "SUB-{}-{}",
            sub.id.trim_start_matches("sub_"),
            sub.current_period_end.timestamp()
        );
        let exists = state
            .invoices
            .read()
            .await
            .values()
            .any(|inv| inv.number == number && inv.merchant_id == sub.merchant_id);
        if exists {
            continue;
        }
        let invoice = Invoice {
            id: ids::invoice_id(),
            merchant_id: sub.merchant_id.clone(),
            number: number.clone(),
            customer_name: sub.customer_email.clone(),
            customer_email: sub.customer_email.clone(),
            items: vec![InvoiceItem::new(
                format!("{} subscription renewal", plan.name),
                1,
                plan.amount.amount_minor,
            )],
            currency: plan.amount.currency,
            tax_bps: 0,
            discount_minor: 0,
            status: InvoiceStatus::Sent,
            due_at: Some(now + Duration::days(7)),
            paid_transaction_id: None,
            pay_token: new_pay_token(),
            created_at: now,
        };
        let total = invoice.total().format_display();
        state
            .invoices
            .write()
            .await
            .insert(invoice.id.clone(), invoice);
        report.invoices_created += 1;
        notify::queue_email(
            state,
            Some(sub.merchant_id.clone()),
            None,
            "invoice.sent",
            &sub.customer_email,
            &format!("Invoice {number}"),
            invoice_sent_body(&number, &total),
            &number,
        )
        .await;
        state.audit(
            None,
            Some(sub.merchant_id.clone()),
            "subscription.billed",
            "subscription",
            Some(sub.id.clone()),
        );
    }
    for id in &cycle.expired {
        if let Some(sub) = subs.iter().find(|s| &s.id == id) {
            state.audit(
                None,
                Some(sub.merchant_id.clone()),
                "subscription.expired",
                "subscription",
                Some(id.clone()),
            );
        }
    }
}

/// Whether a payout schedule is due on `now`'s date (UTC).
pub fn schedule_due(schedule: Option<&str>, payout_day: Option<u8>, now: DateTime<Utc>) -> bool {
    match schedule {
        Some("daily") => true,
        // payout_day 1 = Monday .. 7 = Sunday.
        Some("weekly") => {
            payout_day.is_some_and(|d| u32::from(d) == now.weekday().num_days_from_monday() + 1)
        }
        Some("monthly") => payout_day.is_some_and(|d| u32::from(d) == now.day()),
        _ => false,
    }
}

/// Job 2: settlement auto-run honouring auto_settle/payout_schedule.
async fn run_settlements(state: &AppState, now: DateTime<Utc>, report: &mut SchedulerReport) {
    let settings: Vec<_> = state
        .merchant_settings
        .read()
        .await
        .values()
        .cloned()
        .collect();
    for ms in settings {
        let scheduled = schedule_due(ms.payout_schedule.as_deref(), ms.payout_day, now);
        if !ms.auto_settle && !scheduled {
            continue;
        }
        // Period: everything unsettled up to now. Transactions in
        // an earlier settlement's period are excluded, exactly as
        // the manual run endpoint does.
        let period_start = DateTime::<Utc>::from_timestamp(0, 0).unwrap_or(now);
        let (transactions, already_settled, settled_today) = {
            let settlements = state.settlements.read().await;
            let periods: Vec<(DateTime<Utc>, DateTime<Utc>)> = settlements
                .values()
                .filter(|s| s.merchant_id == ms.merchant_id && s.status != SettlementStatus::Failed)
                .map(|s| (s.period_start, s.period_end))
                .collect();
            let settled_today = settlements.values().any(|s| {
                s.merchant_id == ms.merchant_id && s.created_at.date_naive() == now.date_naive()
            });
            let transactions = state.transactions.read().await;
            let already: HashSet<String> = transactions
                .values()
                .filter(|tx| {
                    periods
                        .iter()
                        .any(|(start, end)| tx.created_at >= *start && tx.created_at < *end)
                })
                .map(|tx| tx.id.clone())
                .collect();
            let txs: Vec<_> = transactions
                .values()
                .filter(|tx| tx.merchant_id == ms.merchant_id)
                .cloned()
                .collect();
            (txs, already, settled_today)
        };
        // A schedule fires once per day; auto-settle may fire
        // whenever the threshold is newly reached.
        if scheduled && !ms.auto_settle && settled_today {
            continue;
        }
        let candidates = miraclepay_worker::settlement_job::collect_candidates(
            &transactions,
            &already_settled,
            period_start,
            now,
        );
        if candidates.is_empty() {
            continue;
        }
        if ms.auto_settle && !scheduled {
            let gross: i64 = candidates.iter().map(|c| c.gross_minor).sum();
            if gross < ms.settle_threshold_minor {
                continue;
            }
        }
        let fee_bps = {
            let platform = state.settings.read().await;
            ms.effective_fee_bps(&platform)
        };
        let built = miraclepay_worker::settlement_job::build_settlements(
            &candidates,
            fee_bps,
            period_start,
            now,
            &ids::settlement_id(),
        );
        let created = built.len();
        {
            let mut settlements = state.settlements.write().await;
            for settlement in built {
                settlements.insert(settlement.id.clone(), settlement);
            }
        }
        report.settlements_created += created;
        state.audit(
            None,
            Some(ms.merchant_id.clone()),
            "settlement.auto_run",
            "settlement",
            None,
        );
    }
}

/// Job 3: pending-payment expiry sweep.
async fn run_payment_expiry(state: &AppState, now: DateTime<Utc>, report: &mut SchedulerReport) {
    let window_minutes = state.settings.read().await.checkout_session_minutes;
    if window_minutes <= 0 {
        return;
    }
    let cutoff = now - Duration::minutes(window_minutes);
    let expired: Vec<_> = {
        let mut transactions = state.transactions.write().await;
        let mut expired = Vec::new();
        for tx in transactions.values_mut() {
            if tx.status == TxStatus::Pending && tx.created_at <= cutoff {
                tx.status = TxStatus::Expired;
                tx.updated_at = now;
                expired.push(tx.clone());
            }
        }
        expired
    };
    report.payments_expired = expired.len();
    for tx in expired {
        state
            .record_webhook_event(miraclepay_domain::webhook::WebhookEvent {
                id: ids::webhook_event_id(),
                merchant_id: tx.merchant_id.clone(),
                event_type: "payment.expired".to_string(),
                payload: serde_json::json!({
                    "transaction_id": tx.id,
                    "merchant_id": tx.merchant_id,
                    "amount_minor": tx.amount.amount_minor,
                    "currency": tx.amount.currency.code(),
                    "status": "expired",
                }),
                created_at: now,
            })
            .await;
        state.audit(
            None,
            Some(tx.merchant_id.clone()),
            "payment.expired",
            "transaction",
            Some(tx.id.clone()),
        );
    }
}

/// Run every scheduler job once at `now`. The loop, the admin
/// manual trigger and tests all call this.
pub async fn run_scheduler_once(state: &AppState, now: DateTime<Utc>) -> SchedulerReport {
    let mut report = SchedulerReport::default();
    run_subscription_billing(state, now, &mut report).await;
    run_settlements(state, now, &mut report).await;
    run_payment_expiry(state, now, &mut report).await;
    report.notifications = notify::dispatch_notifications(state).await;
    report
}

/// Scheduler loop configuration from the environment.
pub fn scheduler_config(get: impl Fn(&str) -> Option<String>) -> Option<u64> {
    if matches!(
        get("SCHEDULER_DISABLED").as_deref().map(str::trim),
        Some("1") | Some("true") | Some("yes")
    ) {
        return None;
    }
    let secs = get("SCHEDULER_INTERVAL_SECS")
        .and_then(|v| v.trim().parse::<u64>().ok())
        .unwrap_or(60);
    if secs == 0 {
        return None;
    }
    Some(secs.max(5))
}

/// Spawn the periodic scheduler loop for the API process.
pub fn spawn_scheduler(state: AppState) {
    let Some(secs) = scheduler_config(|name| std::env::var(name).ok()) else {
        eprintln!("[miraclepay] scheduler disabled (SCHEDULER_DISABLED / interval 0)");
        return;
    };
    eprintln!("[miraclepay] scheduler running every {secs}s (subscriptions, settlements, payment expiry, notifications)");
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(std::time::Duration::from_secs(secs));
        tick.tick().await; // consume the immediate first tick
        loop {
            tick.tick().await;
            let report = run_scheduler_once(&state, Utc::now()).await;
            if report.subscriptions_renewed
                + report.subscriptions_expired
                + report.settlements_created
                + report.payments_expired
                + report.notifications.sent as usize
                + report.notifications.failed as usize
                > 0
            {
                eprintln!("[miraclepay] scheduler tick: {report:?}");
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    #[test]
    fn config_defaults_disables_and_clamps() {
        assert_eq!(scheduler_config(|_| None), Some(60));
        assert_eq!(
            scheduler_config(|n| (n == "SCHEDULER_DISABLED").then(|| "1".to_string())),
            None
        );
        assert_eq!(
            scheduler_config(|n| (n == "SCHEDULER_INTERVAL_SECS").then(|| "0".to_string())),
            None
        );
        assert_eq!(
            scheduler_config(|n| (n == "SCHEDULER_INTERVAL_SECS").then(|| "2".to_string())),
            Some(5)
        );
        assert_eq!(
            scheduler_config(|n| (n == "SCHEDULER_INTERVAL_SECS").then(|| "120".to_string())),
            Some(120)
        );
    }

    #[test]
    fn schedule_due_daily_weekly_monthly_manual() {
        // 2026-12-15 is a Tuesday (weekday Mon=1..Sun=7 → 2).
        let now = Utc.with_ymd_and_hms(2026, 12, 15, 10, 0, 0).unwrap();
        assert!(schedule_due(Some("daily"), None, now));
        assert!(schedule_due(Some("weekly"), Some(2), now));
        assert!(!schedule_due(Some("weekly"), Some(1), now));
        assert!(schedule_due(Some("monthly"), Some(15), now));
        assert!(!schedule_due(Some("monthly"), Some(1), now));
        assert!(!schedule_due(Some("manual"), None, now));
        assert!(!schedule_due(None, None, now));
    }
}
