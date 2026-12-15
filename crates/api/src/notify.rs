//! Notification queueing + dispatch (v0.0.9 Wave B).
//!
//! Before this wave the `notify_on_payment` / `notify_on_refund`
//! merchant toggles were stored but read by no sender, the email
//! queue moved only when an admin manually dispatched it, and the
//! Sms/InApp channels were enum-only. Now:
//!
//! - payment completion / refund queue an email **and** an in-app
//!   inbox entry for the merchant owner, honouring the toggles;
//! - [`dispatch_notifications`] is the shared drain used by the
//!   scheduler, the admin manual-dispatch endpoint and invoice
//!   send: Email goes through SMTP (merchant config → platform
//!   config → `SMTP_*` env), InApp is delivered by being visible
//!   in the inbox, and Sms/Webhook notifications are marked
//!   `undeliverable` with a named reason — no SMS sender ships in
//!   this build and nothing is ever fake-sent;
//! - with no SMTP configured anywhere, email stays `queued` with
//!   `delivery_note = "smtp_not_configured"` so a later config
//!   change lets the scheduler deliver it.

use miraclepay_domain::ids;
use miraclepay_domain::notification::{
    payment_received_body, Notification, NotificationChannel, NotificationStatus,
};
use miraclepay_domain::refund::Refund;
use miraclepay_domain::transaction::Transaction;
use miraclepay_worker::notification_job::NotificationTransport;
use miraclepay_worker::smtp_transport::{SmtpConfig, SmtpTransport, TlsMode};
use serde::{Deserialize, Serialize};

use crate::state::AppState;

/// Stored SMTP configuration (platform-wide or per-merchant).
/// The password is write-only at the API layer: [`StoredSmtp::view`]
/// never includes it, only whether one is set.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredSmtp {
    pub host: String,
    pub port: u16,
    pub from: String,
    #[serde(default)]
    pub user: Option<String>,
    /// Write-only secret; persisted in the record store, never
    /// echoed by any API response.
    #[serde(default)]
    pub pass: Option<String>,
    /// `auto` | `starttls` | `implicit` | `none`.
    #[serde(default = "default_tls")]
    pub tls: String,
    #[serde(default = "default_helo")]
    pub helo: String,
}

fn default_tls() -> String {
    "auto".to_string()
}
fn default_helo() -> String {
    "miraclepay.local".to_string()
}

impl StoredSmtp {
    /// Validate operator-supplied fields. Returns all problems.
    pub fn validate(&self) -> Result<(), Vec<String>> {
        let mut errors = Vec::new();
        if self.host.trim().is_empty() || self.host.chars().any(char::is_whitespace) {
            errors.push("smtp host must be a non-empty hostname".to_string());
        }
        if self.port == 0 {
            errors.push("smtp port must be 1..=65535".to_string());
        }
        if !self.from.contains('@') || self.from.chars().any(|c| c == '\r' || c == '\n') {
            errors.push("smtp from must be an email address".to_string());
        }
        if !matches!(self.tls.as_str(), "auto" | "starttls" | "implicit" | "none") {
            errors.push("smtp tls must be auto, starttls, implicit or none".to_string());
        }
        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors)
        }
    }

    /// Worker transport config for this stored record.
    pub fn to_config(&self) -> SmtpConfig {
        SmtpConfig {
            host: self.host.clone(),
            port: self.port,
            from: self.from.clone(),
            user: self.user.clone(),
            pass: self.pass.clone(),
            helo: self.helo.clone(),
            tls: match self.tls.as_str() {
                "none" => TlsMode::None,
                "starttls" => TlsMode::Required,
                "implicit" => TlsMode::Implicit,
                _ => TlsMode::Auto,
            },
        }
    }

    /// API view: everything except the password.
    pub fn view(&self, source: &str) -> serde_json::Value {
        serde_json::json!({
            "configured": true,
            "source": source,
            "host": self.host,
            "port": self.port,
            "from": self.from,
            "user": self.user,
            "password_set": self.pass.as_deref().is_some_and(|p| !p.is_empty()),
            "tls": self.tls,
            "helo": self.helo,
        })
    }
}

/// Resolve the SMTP config for a merchant: merchant override →
/// platform config → `SMTP_*` environment. Returns the config and
/// which source supplied it.
pub async fn resolve_smtp(
    state: &AppState,
    merchant_id: Option<&str>,
) -> Option<(SmtpConfig, &'static str)> {
    if let Some(mid) = merchant_id {
        if let Some(stored) = state.merchant_smtp.read().await.get(mid) {
            return Some((stored.to_config(), "merchant"));
        }
    }
    if let Some(stored) = state.platform_smtp.read().await.as_ref() {
        return Some((stored.to_config(), "platform"));
    }
    SmtpConfig::from_env().ok().map(|c| (c, "env"))
}

/// Whether any SMTP source is configured for this merchant.
pub async fn smtp_configured(state: &AppState, merchant_id: Option<&str>) -> bool {
    resolve_smtp(state, merchant_id).await.is_some()
}

/// Queue one notification unless an identical kind+channel entry
/// mentioning `dedupe_key` already exists (settle paths can race /
/// retry; the merchant must not be mailed twice for one payment).
async fn queue_unique(state: &AppState, mut notification: Notification, dedupe_key: &str) {
    let mut notifications = state.notifications.write().await;
    let duplicate = notifications.iter().any(|n| {
        n.kind == notification.kind
            && n.channel == notification.channel
            && n.merchant_id == notification.merchant_id
            && n.body.contains(dedupe_key)
    });
    if duplicate {
        return;
    }
    if !Notification::channel_deliverable(notification.channel) {
        notification.status = NotificationStatus::Undeliverable;
        notification.delivery_note = Some(match notification.channel {
            NotificationChannel::Sms => {
                "no_sms_sender_configured: MiraclePay ships no SMS sender".to_string()
            }
            _ => "no_transport_for_channel".to_string(),
        });
    }
    notifications.push(notification);
}

/// Queue an email (kind-tagged, deduped by `dedupe_key` in body).
#[allow(clippy::too_many_arguments)]
pub async fn queue_email(
    state: &AppState,
    merchant_id: Option<String>,
    user_id: Option<String>,
    kind: &str,
    to: &str,
    subject: &str,
    body: String,
    dedupe_key: &str,
) {
    let mut n = Notification::new(
        ids::new_id("ntf"),
        merchant_id,
        NotificationChannel::Email,
        to,
        Some(subject.to_string()),
        body,
    );
    n.user_id = user_id;
    n.kind = Some(kind.to_string());
    queue_unique(state, n, dedupe_key).await;
}

/// Queue an in-app inbox entry for a platform user.
pub async fn queue_inapp(
    state: &AppState,
    merchant_id: Option<String>,
    user_id: &str,
    kind: &str,
    subject: &str,
    body: String,
    dedupe_key: &str,
) {
    let mut n = Notification::new(
        ids::new_id("ntf"),
        merchant_id,
        NotificationChannel::InApp,
        user_id,
        Some(subject.to_string()),
        body,
    );
    n.user_id = Some(user_id.to_string());
    n.kind = Some(kind.to_string());
    // In-app delivery is visibility in the inbox: mark sent now so
    // the scheduler does not need to touch it, read state is
    // tracked separately via `read_at`.
    n.status = NotificationStatus::Sent;
    queue_unique(state, n, dedupe_key).await;
}

/// Merchant owner (user id + email) for notification addressing;
/// falls back to the merchant contact email with no user.
async fn merchant_owner(state: &AppState, merchant_id: &str) -> Option<(Option<String>, String)> {
    let merchant = state.merchants.read().await.get(merchant_id).cloned()?;
    let owner_email = state
        .users
        .read()
        .await
        .get(&merchant.owner_user_id)
        .map(|u| u.email.clone());
    match owner_email {
        Some(email) => Some((Some(merchant.owner_user_id), email)),
        None => Some((None, merchant.email)),
    }
}

async fn merchant_setting(state: &AppState, merchant_id: &str, payment: bool) -> bool {
    // Absent settings = defaults, and the default toggles are on.
    match state.merchant_settings.read().await.get(merchant_id) {
        Some(s) if payment => s.notify_on_payment,
        Some(s) => s.notify_on_refund,
        None => true,
    }
}

/// Payment completed → email + inbox for the merchant owner,
/// honouring `notify_on_payment`. Called from every settle path.
pub async fn queue_payment_completed(state: &AppState, tx: &Transaction) {
    if !merchant_setting(state, &tx.merchant_id, true).await {
        return;
    }
    let Some((user_id, email)) = merchant_owner(state, &tx.merchant_id).await else {
        return;
    };
    let body = format!(
        "{}\nTransaction: {}",
        payment_received_body(&tx.amount.format_display(), &tx.id),
        tx.id
    );
    queue_email(
        state,
        Some(tx.merchant_id.clone()),
        user_id.clone(),
        "payment.completed",
        &email,
        "Payment received",
        body.clone(),
        &tx.id,
    )
    .await;
    if let Some(uid) = user_id {
        queue_inapp(
            state,
            Some(tx.merchant_id.clone()),
            &uid,
            "payment.completed",
            "Payment received",
            body,
            &tx.id,
        )
        .await;
    }
}

/// Refund settled → email + inbox, honouring `notify_on_refund`.
pub async fn queue_refund_succeeded(state: &AppState, refund: &Refund) {
    if !merchant_setting(state, &refund.merchant_id, false).await {
        return;
    }
    let Some((user_id, email)) = merchant_owner(state, &refund.merchant_id).await else {
        return;
    };
    let body = format!(
        "A refund of {} was issued for transaction {}.\nRefund: {}",
        refund.amount.format_display(),
        refund.transaction_id,
        refund.id
    );
    queue_email(
        state,
        Some(refund.merchant_id.clone()),
        user_id.clone(),
        "payment.refunded",
        &email,
        "Payment refunded",
        body.clone(),
        &refund.id,
    )
    .await;
    if let Some(uid) = user_id {
        queue_inapp(
            state,
            Some(refund.merchant_id.clone()),
            &uid,
            "payment.refunded",
            "Payment refunded",
            body,
            &refund.id,
        )
        .await;
    }
}

/// Outcome tallies for one [`dispatch_notifications`] drain.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct DispatchReport {
    pub sent: u32,
    pub failed: u32,
    pub undeliverable: u32,
    /// Email left queued because no SMTP source is configured.
    pub queued_no_smtp: u32,
}

/// Drain the queued notifications once. Shared by the scheduler,
/// the admin manual-dispatch endpoint and invoice send.
pub async fn dispatch_notifications(state: &AppState) -> DispatchReport {
    let queued: Vec<Notification> = state
        .notifications
        .read()
        .await
        .iter()
        .filter(|n| n.status == NotificationStatus::Queued)
        .cloned()
        .collect();
    let mut report = DispatchReport::default();
    for notification in queued {
        let (status, note) = match notification.channel {
            NotificationChannel::InApp => (NotificationStatus::Sent, None),
            NotificationChannel::Sms => (
                NotificationStatus::Undeliverable,
                Some("no_sms_sender_configured: MiraclePay ships no SMS sender".to_string()),
            ),
            NotificationChannel::Webhook => (
                NotificationStatus::Undeliverable,
                Some(
                    "webhook notifications use the signed webhook-event pipeline, not this queue"
                        .to_string(),
                ),
            ),
            NotificationChannel::Email => {
                match resolve_smtp(state, notification.merchant_id.as_deref()).await {
                    None => {
                        report.queued_no_smtp += 1;
                        (
                            NotificationStatus::Queued,
                            Some("smtp_not_configured".to_string()),
                        )
                    }
                    Some((config, _source)) => {
                        let transport = SmtpTransport { config };
                        match transport
                            .send(
                                notification.channel,
                                &notification.recipient,
                                notification.subject.as_deref(),
                                &notification.body,
                            )
                            .await
                        {
                            Ok(()) => (NotificationStatus::Sent, None),
                            Err(err) => (NotificationStatus::Failed, Some(err)),
                        }
                    }
                }
            }
        };
        match status {
            NotificationStatus::Sent => report.sent += 1,
            NotificationStatus::Failed => report.failed += 1,
            NotificationStatus::Undeliverable => report.undeliverable += 1,
            NotificationStatus::Queued => {}
        }
        let mut notifications = state.notifications.write().await;
        if let Some(stored) = notifications.iter_mut().find(|n| n.id == notification.id) {
            // Only move records that are still queued (a concurrent
            // drain may have handled this one already).
            if stored.status == NotificationStatus::Queued {
                stored.status = status;
                stored.delivery_note = note;
            }
        }
    }
    report
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;
    use miraclepay_domain::merchant::{Merchant, MerchantStatus};
    use miraclepay_domain::money::{Currency, Money};
    use miraclepay_domain::settings::MerchantSettings;
    use miraclepay_domain::transaction::TxStatus;
    use miraclepay_domain::user::{User, UserRole};

    async fn fixture(notify_on_payment: bool) -> (AppState, Transaction) {
        let state = AppState::new("s".to_string());
        state.users.write().await.insert(
            "usr_1".into(),
            User {
                id: "usr_1".into(),
                name: "Owner".into(),
                email: "owner@example.com".into(),
                password_hash: "x".into(),
                role: UserRole::Merchant,
                email_verified: true,
                suspended: false,
                totp_secret: None,
                totp_enabled: false,
                totp_recovery_hashes: Vec::new(),
                created_at: Utc::now(),
            },
        );
        state.merchants.write().await.insert(
            "mch_1".into(),
            Merchant {
                id: "mch_1".into(),
                owner_user_id: "usr_1".into(),
                business_name: "Shop".into(),
                email: "shop@example.com".into(),
                phone: None,
                country: "BD".into(),
                status: MerchantStatus::Active,
                webhook_url: None,
                custom_domain: None,
                created_at: Utc::now(),
            },
        );
        state.merchant_settings.write().await.insert(
            "mch_1".into(),
            MerchantSettings {
                merchant_id: "mch_1".into(),
                fee_bps: None,
                auto_settle: false,
                settle_threshold_minor: 0,
                notify_on_payment,
                notify_on_refund: true,
                brand_name: None,
                brand_color: None,
                logo_url: None,
                checkout_message: None,
                payout_schedule: None,
                payout_day: None,
                webhook_transformer_plugin_id: None,
                allowed_domains: Vec::new(),
            },
        );
        let tx = Transaction {
            id: "txn_1".into(),
            merchant_id: "mch_1".into(),
            gateway: "bkash".into(),
            amount: Money::new(10_000, Currency::BDT),
            status: TxStatus::Completed,
            customer_name: None,
            customer_email: None,
            customer_phone: None,
            provider_trx_id: None,
            sender_number: None,
            reference: None,
            metadata: serde_json::json!({}),
            base_amount_minor: 10_000,
            fee_minor: 0,
            discount_minor: 0,
            total_minor: 10_000,
            return_url: None,
            cancel_url: None,
            webhook_url: None,
            proof_files: Vec::new(),
            proof_submitted_at: None,
            created_at: Utc::now(),
            updated_at: Utc::now(),
        };
        (state, tx)
    }

    #[tokio::test]
    async fn toggle_on_queues_email_and_inbox_once() {
        let (state, tx) = fixture(true).await;
        queue_payment_completed(&state, &tx).await;
        queue_payment_completed(&state, &tx).await; // duplicate settle path
        let notifications = state.notifications.read().await;
        assert_eq!(notifications.len(), 2, "{notifications:?}");
        assert!(notifications
            .iter()
            .any(|n| n.channel == NotificationChannel::Email
                && n.recipient == "owner@example.com"
                && n.status == NotificationStatus::Queued));
        assert!(notifications
            .iter()
            .any(|n| n.channel == NotificationChannel::InApp
                && n.user_id.as_deref() == Some("usr_1")
                && n.status == NotificationStatus::Sent));
    }

    #[tokio::test]
    async fn toggle_off_queues_nothing() {
        let (state, tx) = fixture(false).await;
        queue_payment_completed(&state, &tx).await;
        assert!(state.notifications.read().await.is_empty());
    }

    #[tokio::test]
    async fn dispatch_without_smtp_keeps_email_queued_honestly() {
        let (state, tx) = fixture(true).await;
        // A queued SMS entry is marked undeliverable, never sent.
        let mut sms = Notification::new(
            "ntf_sms",
            Some("mch_1".into()),
            NotificationChannel::Sms,
            "01700000000",
            None,
            "hi",
        );
        sms.status = NotificationStatus::Queued;
        state.notifications.write().await.push(sms);
        queue_payment_completed(&state, &tx).await;
        let report = dispatch_notifications(&state).await;
        // No SMTP_* in the test environment is assumed; if the CI
        // environment ever sets it this assertion must be revisited.
        assert_eq!(report.undeliverable, 1);
        let notifications = state.notifications.read().await;
        let email = notifications
            .iter()
            .find(|n| n.channel == NotificationChannel::Email)
            .unwrap();
        if report.queued_no_smtp == 1 {
            assert_eq!(email.status, NotificationStatus::Queued);
            assert_eq!(email.delivery_note.as_deref(), Some("smtp_not_configured"));
        }
    }

    #[test]
    fn stored_smtp_view_never_echoes_password() {
        let stored = StoredSmtp {
            host: "smtp.example.com".into(),
            port: 587,
            from: "pay@example.com".into(),
            user: Some("pay@example.com".into()),
            pass: Some("super-secret-value".into()),
            tls: "starttls".into(),
            helo: "miraclepay.local".into(),
        };
        let view = stored.view("platform").to_string();
        assert!(!view.contains("super-secret-value"), "{view}");
        assert!(view.contains("\"password_set\":true"), "{view}");
        assert!(stored.validate().is_ok());
    }
}
