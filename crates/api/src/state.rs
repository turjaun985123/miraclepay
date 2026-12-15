//! Shared application state for the MiraclePay API (v0.0.1).
//!
//! Original clean-room implementation.
//!
//! [`AppState`] is the single, canonical store every HTTP handler
//! works against. In v0.0.1 the platform keeps its records in
//! memory: each collection lives behind its own asynchronous lock
//! inside an [`Arc`], so the state is cheap to clone into every
//! handler (cloning an [`AppState`] clones the `Arc`s, never the
//! data) while still letting concurrent requests read and write
//! different collections independently.
//!
//! Two kinds of collections are used:
//!
//! - keyed maps (`HashMap<String, _>`), for records that are looked
//!   up by their own identifier — users, merchants, transactions,
//!   payment links, invoices, refunds, settlements, subscription
//!   plans and subscriptions, API keys (keyed by the *hash* of the
//!   key, never by the raw key), and each merchant's gateway
//!   configurations (keyed by merchant id);
//! - append-only logs (`Vec<_>`), for records that are written in
//!   order and read back as a history — webhook events, webhook
//!   deliveries, notifications, and the audit log.
//!
//! The helpers on [`AppState`] cover the cross-cutting operations
//! handlers would otherwise each re-implement: recording an audit
//! entry ([`AppState::audit`]), building the gateway registry for
//! one merchant ([`AppState::registry_for`]), and seeding the first
//! administrator account ([`AppState::seed_admin`]).

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use chrono::Utc;
use tokio::sync::RwLock;

use miraclepay_domain::audit::AuditEntry;
use miraclepay_domain::user::{User, UserRole};
use miraclepay_domain::{api_key, audit, ids, invoice, merchant, notification};
use miraclepay_domain::{payment_link, refund, settings, settlement, subscription};
use miraclepay_domain::{transaction, webhook};
use miraclepay_gateways::registry::GatewayRegistry;
use miraclepay_gateways::types::GatewayConfig;

/// Maximum number of entries kept in the SMS ingest log
/// (Challenge Wave 3). The log is an operator debugging aid, not an
/// archive: once it holds this many entries the oldest are dropped
/// (FIFO) so memory stays bounded.
pub const SMS_LOG_CAP: usize = 5000;

/// One recorded SMS ingest (Challenge Wave 3): every authenticated
/// `POST /api/v1/sms` call lands here with the structured parse and
/// the verification outcome, so administrators can inspect what a
/// merchant's device forwarded — including the parsed balance —
/// from the admin SMS viewer. The body is truncated to 500
/// characters at record time.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct SmsLogEntry {
    /// Unique identifier of this log entry (`sms_…`).
    pub id: String,
    /// Merchant whose device key authenticated the ingest.
    pub merchant_id: String,
    /// The message's sender, exactly as forwarded.
    pub sender: String,
    /// The message body, truncated to at most 500 characters.
    pub body: String,
    /// Gateway identified by the parser, when one was recognised.
    pub gateway: Option<String>,
    /// Parsed payment amount in minor units, when stated.
    pub amount_minor: Option<i64>,
    /// Parsed provider transaction id, when carried.
    pub trx_id: Option<String>,
    /// Parsed post-transaction balance in minor units, when stated.
    pub balance_minor: Option<i64>,
    /// Verification outcome: `verified`, `probable`, `duplicate`,
    /// `unmatched`, or `not_payment`.
    pub outcome: String,
    /// When the message was received on the device (as forwarded).
    pub received_at: chrono::DateTime<Utc>,
}

/// Build the pending deliveries for one event (Challenge Wave 6):
/// one per destination URL from
/// [`webhook::delivery_urls`], each a fresh
/// [`webhook::DeliveryStatus::Pending`] delivery with zero attempts
/// and `next_retry_at` set to now — the same shape the redeliver
/// handler has always queued for the worker.
pub fn fan_out_deliveries(
    event: &webhook::WebhookEvent,
    endpoints: &[webhook::WebhookEndpoint],
    legacy_url: Option<&str>,
) -> Vec<webhook::WebhookDelivery> {
    fan_out_deliveries_with_extra(event, endpoints, legacy_url, None)
}

/// As [`fan_out_deliveries`], plus a per-payment webhook URL
/// (v0.0.9 Wave A) that receives this payment's events in
/// addition to subscribed endpoints (deduped by URL).
pub fn fan_out_deliveries_with_extra(
    event: &webhook::WebhookEvent,
    endpoints: &[webhook::WebhookEndpoint],
    legacy_url: Option<&str>,
    per_payment_url: Option<&str>,
) -> Vec<webhook::WebhookDelivery> {
    let mut urls =
        webhook::delivery_urls(endpoints, &event.merchant_id, legacy_url, &event.event_type);
    if let Some(url) = per_payment_url.map(str::trim).filter(|u| !u.is_empty()) {
        if !urls.iter().any(|existing| existing == url) {
            urls.push(url.to_string());
        }
    }
    urls.into_iter()
        .map(|url| webhook::WebhookDelivery {
            id: ids::webhook_event_id(),
            event_id: event.id.clone(),
            url,
            status: webhook::DeliveryStatus::Pending,
            attempts: 0,
            last_status_code: None,
            next_retry_at: Some(Utc::now()),
        })
        .collect()
}

/// Append `entry` to the SMS log, dropping the oldest entries so
/// the log never exceeds [`SMS_LOG_CAP`] (FIFO trim).
pub fn push_sms_log(log: &mut Vec<SmsLogEntry>, entry: SmsLogEntry) {
    log.push(entry);
    if log.len() > SMS_LOG_CAP {
        let excess = log.len() - SMS_LOG_CAP;
        log.drain(0..excess);
    }
}

/// Default update-check URL (Challenge Wave 8): the GitHub API's
/// "latest release" endpoint for this repository. Overridable via
/// the `MIRACLEPAY_UPDATE_URL` environment variable or
/// [`AppState::with_update_url`].
pub const DEFAULT_UPDATE_URL: &str =
    "https://api.github.com/repos/turjaun985123/miraclepay/releases/latest";

/// One cached update-check outcome (Challenge Wave 8). Cached for
/// six hours so the admin panel does not hammer the GitHub API;
/// failures are cached in the same shape (`latest: None`,
/// `error: Some("check_failed")`).
#[derive(Debug, Clone)]
pub struct UpdateCheckCache {
    /// When this outcome was fetched.
    pub fetched_at: std::time::Instant,
    /// Latest release tag as reported upstream, when known.
    pub latest: Option<String>,
    /// Whether `latest` is newer than the running version.
    pub update_available: bool,
    /// `"check_failed"` on any fetch/parse failure, else `None`.
    pub error: Option<String>,
}

/// The canonical shared state of the MiraclePay API.
///
/// See the module documentation for the storage model. Every field
/// is public: handlers are expected to lock the one collection they
/// need, do their work, and drop the guard promptly — never hold
/// two write guards at once, and never hold a guard across a call
/// into another handler.
#[derive(Clone)]
pub struct AppState {
    /// All registered user accounts, keyed by user id.
    pub users: Arc<tokio::sync::RwLock<HashMap<String, miraclepay_domain::user::User>>>,
    /// All merchant businesses, keyed by merchant id.
    pub merchants: Arc<RwLock<HashMap<String, merchant::Merchant>>>,
    /// All payment transactions, keyed by transaction id.
    pub transactions: Arc<RwLock<HashMap<String, transaction::Transaction>>>,
    /// All payment links, keyed by payment-link id.
    pub payment_links: Arc<RwLock<HashMap<String, payment_link::PaymentLink>>>,
    /// All invoices, keyed by invoice id.
    pub invoices: Arc<RwLock<HashMap<String, invoice::Invoice>>>,
    /// All refunds, keyed by refund id.
    pub refunds: Arc<RwLock<HashMap<String, refund::Refund>>>,
    /// All settlements, keyed by settlement id.
    pub settlements: Arc<RwLock<HashMap<String, settlement::Settlement>>>,
    /// All subscription plans, keyed by plan id.
    pub plans: Arc<RwLock<HashMap<String, subscription::Plan>>>,
    /// All subscriptions, keyed by subscription id.
    pub subscriptions: Arc<RwLock<HashMap<String, subscription::Subscription>>>,
    /// All API keys, keyed by the hash of the key (`key_hash`).
    ///
    /// The raw key is never used as a map key and never stored in
    /// this map, so a dump of the state cannot leak usable keys.
    pub api_keys: Arc<RwLock<HashMap<String, api_key::ApiKey>>>,
    /// Gateway configurations per merchant, keyed by merchant id.
    ///
    /// A merchant may configure several gateways, hence the `Vec`;
    /// at most one entry per gateway is kept inside it.
    pub gateway_configs: Arc<RwLock<HashMap<String, Vec<GatewayConfig>>>>,
    /// Append-only log of webhook events, oldest first.
    pub webhook_events: Arc<RwLock<Vec<webhook::WebhookEvent>>>,
    /// Merchant webhook endpoints with per-event subscription
    /// filters (Challenge Wave 6), keyed by endpoint id.
    pub webhook_endpoints: Arc<RwLock<HashMap<String, webhook::WebhookEndpoint>>>,
    /// Append-only log of webhook delivery attempts, oldest first.
    pub deliveries: Arc<RwLock<Vec<webhook::WebhookDelivery>>>,
    /// Append-only log of notifications, oldest first.
    pub notifications: Arc<RwLock<Vec<notification::Notification>>>,
    /// Append-only audit log, oldest first.
    pub audit_log: Arc<RwLock<Vec<audit::AuditEntry>>>,
    /// SMS ingest log (Challenge Wave 3), oldest first, capped at
    /// [`SMS_LOG_CAP`] entries with FIFO trim (see [`push_sms_log`]).
    pub sms_log: Arc<RwLock<Vec<SmsLogEntry>>>,
    /// Refresh tokens (Wave 25), keyed by the SHA-256 hash of the
    /// raw token; the raw token is never stored.
    pub refresh_tokens: Arc<RwLock<HashMap<String, crate::refresh::RefreshRecord>>>,
    /// One-time auth tokens (Waves 88-89: password reset + email
    /// verification), keyed by the SHA-256 hash of the raw token.
    pub auth_tokens: Arc<RwLock<HashMap<String, crate::auth_tokens::AuthTokenRecord>>>,
    /// Merchant team members (Wave 102), keyed by member id.
    pub merchant_members: Arc<RwLock<HashMap<String, crate::handlers::product::TeamMember>>>,
    /// Public payment-link view counts (Wave 111), keyed by link id.
    pub link_views: Arc<RwLock<HashMap<String, u64>>>,
    /// Loaded plugins (Waves 118-120), keyed by plugin id.
    pub plugins: Arc<RwLock<HashMap<String, crate::plugins::LoadedPlugin>>>,
    /// Per-plugin configuration set by admins (persisted),
    /// keyed by plugin id.
    pub plugin_configs: Arc<RwLock<HashMap<String, serde_json::Value>>>,
    /// Per-plugin KV backing map (persisted); keys are scoped
    /// `plugin_id \u{1} key` by the store in `crate::plugins`.
    pub plugin_kv: Arc<std::sync::Mutex<HashMap<String, String>>>,
    /// Per-plugin enabled flags set by admins (persisted).
    pub plugin_enabled: Arc<RwLock<HashMap<String, bool>>>,
    /// Per-plugin dispatch counters for the Stream D plugin kinds
    /// (notification + webhook transformer). In-memory only
    /// (spec §5).
    pub plugin_dispatch_stats: Arc<RwLock<HashMap<String, crate::plugins::DispatchStats>>>,
    /// Merchant KYC profiles (Wave 33), keyed by merchant id.
    pub kyc_profiles: Arc<RwLock<HashMap<String, miraclepay_domain::kyc::KycProfile>>>,
    /// Per-merchant settings incl. checkout branding (Wave 37).
    pub merchant_settings:
        Arc<RwLock<HashMap<String, miraclepay_domain::settings::MerchantSettings>>>,
    /// Disputes / chargebacks by id (Wave 38).
    pub disputes: Arc<RwLock<HashMap<String, miraclepay_domain::dispute::Dispute>>>,
    /// Fraud risk assessments by transaction id (Wave 39).
    pub risk_assessments: Arc<RwLock<HashMap<String, miraclepay_domain::fraud::RiskAssessment>>>,
    /// Provider transaction references already consumed by the SMS
    /// verification flow.
    ///
    /// A reference is inserted the moment it settles a transaction,
    /// so the same provider reference can never settle two
    /// transactions (replay protection).
    pub used_trx: Arc<RwLock<HashSet<String>>>,
    /// Platform-wide settings, replaced wholesale by administrators.
    pub settings: Arc<RwLock<settings::PlatformSettings>>,
    /// Platform SMTP config set by an admin (v0.0.9 Wave B);
    /// `None` falls back to the `SMTP_*` environment.
    pub platform_smtp: Arc<RwLock<Option<crate::notify::StoredSmtp>>>,
    /// Per-merchant SMTP overrides (v0.0.9 Wave B), keyed by
    /// merchant id; takes precedence over platform/env config.
    pub merchant_smtp: Arc<RwLock<HashMap<String, crate::notify::StoredSmtp>>>,
    /// Secret used to sign and verify session tokens (JWTs).
    pub jwt_secret: String,
    /// Sandbox mode (Challenge Wave 6): when true, test API keys
    /// (`mp_test_…`) authenticate; when false they are rejected.
    /// Set from the environment by [`AppState::from_env`] (the same
    /// flag `/health` reports) and directly by tests via
    /// [`AppState::with_sandbox_mode`], so parallel tests never
    /// mutate process environment.
    pub sandbox_mode: bool,
    /// Public base URL for absolute checkout links (v0.0.9 Wave A),
    /// from `PUBLIC_BASE_URL` (e.g. `https://pay.example.com`).
    /// `None` = checkout URLs stay relative paths.
    pub public_base_url: Option<String>,
    /// Update-check URL (Challenge Wave 8), threaded through state
    /// like `sandbox_mode` so tests point it at an unroutable local
    /// address instead of mutating the process environment.
    pub update_url: String,
    /// Cached update-check outcome (Challenge Wave 8), refreshed
    /// at most once every six hours.
    pub update_cache: Arc<RwLock<Option<UpdateCheckCache>>>,
    /// Postgres pool when `DATABASE_URL` was set and migrations
    /// succeeded (Wave 2); `None` means the in-memory store is the
    /// active backend. See [`crate::db`].
    pub db_pool: Option<sqlx::PgPool>,
    /// Fixed-window rate limiter (Wave 12), enforced by middleware
    /// in `routes::build_router`.
    pub rate_limiter: Arc<crate::rate_limit::RateLimiter>,
    /// Process start instant, for the metrics uptime gauge (Wave 44).
    pub started_at: std::time::Instant,
}

impl AppState {
    /// Create a fresh, empty state.
    ///
    /// Every collection starts empty and the platform settings
    /// start at [`settings::PlatformSettings::default`]; the only
    /// caller-supplied value is the token-signing secret.
    pub fn new(jwt_secret: String) -> Self {
        Self {
            users: Arc::new(RwLock::new(HashMap::new())),
            merchants: Arc::new(RwLock::new(HashMap::new())),
            transactions: Arc::new(RwLock::new(HashMap::new())),
            payment_links: Arc::new(RwLock::new(HashMap::new())),
            invoices: Arc::new(RwLock::new(HashMap::new())),
            refunds: Arc::new(RwLock::new(HashMap::new())),
            settlements: Arc::new(RwLock::new(HashMap::new())),
            plans: Arc::new(RwLock::new(HashMap::new())),
            subscriptions: Arc::new(RwLock::new(HashMap::new())),
            api_keys: Arc::new(RwLock::new(HashMap::new())),
            gateway_configs: Arc::new(RwLock::new(HashMap::new())),
            webhook_events: Arc::new(RwLock::new(Vec::new())),
            webhook_endpoints: Arc::new(RwLock::new(HashMap::new())),
            deliveries: Arc::new(RwLock::new(Vec::new())),
            notifications: Arc::new(RwLock::new(Vec::new())),
            audit_log: Arc::new(RwLock::new(Vec::new())),
            sms_log: Arc::new(RwLock::new(Vec::new())),
            refresh_tokens: Arc::new(RwLock::new(HashMap::new())),
            auth_tokens: Arc::new(RwLock::new(HashMap::new())),
            merchant_members: Arc::new(RwLock::new(HashMap::new())),
            link_views: Arc::new(RwLock::new(HashMap::new())),
            plugins: Arc::new(RwLock::new(HashMap::new())),
            plugin_configs: Arc::new(RwLock::new(HashMap::new())),
            plugin_kv: Arc::new(std::sync::Mutex::new(HashMap::new())),
            plugin_enabled: Arc::new(RwLock::new(HashMap::new())),
            plugin_dispatch_stats: Arc::new(RwLock::new(HashMap::new())),
            kyc_profiles: Arc::new(RwLock::new(HashMap::new())),
            merchant_settings: Arc::new(RwLock::new(HashMap::new())),
            disputes: Arc::new(RwLock::new(HashMap::new())),
            risk_assessments: Arc::new(RwLock::new(HashMap::new())),
            used_trx: Arc::new(RwLock::new(HashSet::new())),
            settings: Arc::new(RwLock::new(settings::PlatformSettings::default())),
            platform_smtp: Arc::new(RwLock::new(None)),
            merchant_smtp: Arc::new(RwLock::new(HashMap::new())),
            jwt_secret,
            sandbox_mode: false,
            public_base_url: None,
            update_url: DEFAULT_UPDATE_URL.to_string(),
            update_cache: Arc::new(RwLock::new(None)),
            db_pool: None,
            rate_limiter: Arc::new(crate::rate_limit::RateLimiter::new()),
            started_at: std::time::Instant::now(),
        }
    }

    /// Attach a Postgres pool (Wave 2). Builder-style: returns the
    /// state with `db_pool` set so `main` can do
    /// `AppState::from_env().with_db_pool(init.pool)`.
    pub fn with_db_pool(mut self, pool: Option<sqlx::PgPool>) -> Self {
        self.db_pool = pool;
        self
    }

    /// Set sandbox mode (Challenge Wave 6). Builder-style, so tests
    /// construct states with the flag on or off instead of mutating
    /// the process environment.
    pub fn with_sandbox_mode(mut self, sandbox_mode: bool) -> Self {
        self.sandbox_mode = sandbox_mode;
        self
    }

    /// Set the public base URL (v0.0.9 Wave A). Builder-style;
    /// trailing slashes are trimmed, blank means unset.
    pub fn with_public_base_url(mut self, base: Option<String>) -> Self {
        self.public_base_url = base
            .map(|v| v.trim().trim_end_matches('/').to_string())
            .filter(|v| !v.is_empty());
        self
    }

    /// Absolute checkout URL when a public base is configured,
    /// else the relative `/checkout/{id}` path.
    pub fn checkout_url(&self, transaction_id: &str) -> String {
        match &self.public_base_url {
            Some(base) => format!("{base}/checkout/{transaction_id}"),
            None => format!("/checkout/{transaction_id}"),
        }
    }

    /// Set the update-check URL (Challenge Wave 8). Builder-style,
    /// for the same reason as [`AppState::with_sandbox_mode`].
    pub fn with_update_url(mut self, update_url: String) -> Self {
        self.update_url = update_url;
        self
    }

    /// Storage mode in effect, for `/health` and logs.
    pub fn db_mode(&self) -> crate::db::DbMode {
        if self.db_pool.is_some() {
            crate::db::DbMode::Postgres
        } else {
            crate::db::DbMode::InMemory
        }
    }

    /// Create a fresh, empty state, taking the token-signing secret
    /// from the `JWT_SECRET` environment variable.
    ///
    /// When `JWT_SECRET` is not set, a fixed development fallback is
    /// used so a local instance starts without ceremony. That
    /// fallback is public knowledge: it must be overridden with a
    /// real secret in every deployed environment.
    pub fn from_env() -> Self {
        // Development-only fallback ("dev-secret-change-me"): fine
        // for a local checkout, never acceptable in production,
        // where JWT_SECRET must be set to a private random value.
        let jwt_secret =
            std::env::var("JWT_SECRET").unwrap_or_else(|_| "dev-secret-change-me".to_string());
        // Challenge Wave 6: thread the sandbox flag (the same one
        // `/health` reports via `seed::sandbox_enabled`) into state,
        // so API-key authentication can gate test keys on it without
        // re-reading the environment per request.
        let update_url = std::env::var("MIRACLEPAY_UPDATE_URL")
            .ok()
            .filter(|v| !v.trim().is_empty())
            .unwrap_or_else(|| DEFAULT_UPDATE_URL.to_string());
        Self::new(jwt_secret)
            .with_sandbox_mode(crate::seed::sandbox_enabled())
            .with_public_base_url(std::env::var("PUBLIC_BASE_URL").ok())
            .with_update_url(update_url)
    }

    /// Record one entry in the audit log.
    ///
    /// This is deliberately synchronous and fire-and-forget: it is
    /// called from inside request handlers that must not fail (or
    /// block) just because they are being audited. The entry is
    /// appended only if the audit log's write lock is immediately
    /// available; if the lock is contended, the entry is skipped
    /// silently rather than stalling the request on an `await`.
    /// Callers that need a guaranteed record write the entry to
    /// [`AppState::audit_log`] themselves under an awaited lock.
    ///
    /// The recorded entry carries no request metadata: `details` is
    /// [`serde_json::Value::Null`] and both `ip_address` and
    /// `user_agent` are `None`.
    pub fn audit(
        &self,
        actor: Option<String>,
        merchant_id: Option<String>,
        action: &str,
        entity_type: &str,
        entity_id: Option<String>,
    ) {
        let entry = AuditEntry {
            id: ids::audit_id(),
            actor_user_id: actor,
            merchant_id,
            action: action.to_string(),
            entity_type: entity_type.to_string(),
            entity_id,
            ip_address: None,
            user_agent: None,
            details: serde_json::Value::Null,
            created_at: Utc::now(),
        };

        if let Ok(mut log) = self.audit_log.try_write() {
            log.push(entry);
        }
        // Contended lock: skip silently (documented above) — an
        // audit write must never fail or stall the audited action.
    }

    /// Record a webhook event for later delivery (Wave 32 helper —
    /// Assess a freshly created transaction's fraud risk
    /// (Wave 39) and store the assessment for the admin flagged
    /// list. Aggregates are computed from the current transaction
    /// store; the pure rule engine lives in `domain::fraud`.
    pub async fn assess_risk(&self, tx: &miraclepay_domain::transaction::Transaction) {
        use miraclepay_domain::transaction::TxStatus;
        let now = chrono::Utc::now();
        let (velocity, cross_merchant, median) = {
            let transactions = self.transactions.read().await;
            let velocity = transactions
                .values()
                .filter(|other| {
                    other.merchant_id == tx.merchant_id
                        && other.id != tx.id
                        && (now - other.created_at).num_minutes() < 10
                })
                .count() as u32;
            let cross_merchant = match &tx.sender_number {
                Some(sender) => transactions
                    .values()
                    .filter(|other| {
                        other.merchant_id != tx.merchant_id
                            && other.sender_number.as_deref() == Some(sender.as_str())
                            && other.status == TxStatus::Completed
                            && (now - other.created_at).num_hours() < 24
                    })
                    .count() as u32,
                None => 0,
            };
            let mut amounts: Vec<i64> = transactions
                .values()
                .filter(|other| {
                    other.merchant_id == tx.merchant_id && other.status == TxStatus::Completed
                })
                .map(|other| other.amount.amount_minor)
                .collect();
            amounts.sort_unstable();
            let median = if amounts.len() >= 5 {
                Some(amounts[amounts.len() / 2])
            } else {
                None
            };
            (velocity, cross_merchant, median)
        };
        let assessment = miraclepay_domain::fraud::assess(&miraclepay_domain::fraud::RiskInput {
            amount_minor: tx.amount.amount_minor,
            merchant_payments_last_10m: velocity,
            sender_cross_merchant_24h: cross_merchant,
            merchant_median_minor: median,
        });
        self.risk_assessments
            .write()
            .await
            .insert(tx.id.clone(), assessment);
    }

    /// one call per emission site, mirroring [`AppState::audit`]).
    /// Synchronous and non-blocking like `audit`: on a contended
    /// lock the event is skipped rather than stalling the action
    /// that produced it.
    pub fn emit_webhook(&self, merchant_id: &str, event_type: &str, payload: serde_json::Value) {
        let event = miraclepay_domain::webhook::WebhookEvent {
            id: miraclepay_domain::ids::webhook_event_id(),
            merchant_id: merchant_id.to_string(),
            event_type: event_type.to_string(),
            payload,
            created_at: Utc::now(),
        };
        if let Ok(mut events) = self.webhook_events.try_write() {
            events.push(event.clone());
        }
        // Challenge Wave 6: fan the event out to deliveries on the
        // same best-effort basis as the event push above.
        if let (Ok(endpoints), Ok(merchants), Ok(mut deliveries)) = (
            self.webhook_endpoints.try_read(),
            self.merchants.try_read(),
            self.deliveries.try_write(),
        ) {
            let legacy = merchants
                .get(merchant_id)
                .and_then(|merchant| merchant.webhook_url.as_deref());
            let endpoints: Vec<webhook::WebhookEndpoint> = endpoints.values().cloned().collect();
            let per_payment = self.per_payment_webhook_url_try(&event);
            deliveries.extend(fan_out_deliveries_with_extra(
                &event,
                &endpoints,
                legacy,
                per_payment.as_deref(),
            ));
        }
    }

    /// Record a webhook event and fan it out to deliveries
    /// (Challenge Wave 6). The async counterpart of
    /// [`AppState::emit_webhook`] for handlers that already hold no
    /// locks: pushes the event, then creates one
    /// [`webhook::DeliveryStatus::Pending`] delivery per destination
    /// URL given by [`webhook::delivery_urls`] — the merchant's
    /// active, filter-matching endpoints, or the legacy
    /// `Merchant::webhook_url` when the merchant has no endpoints.
    pub async fn record_webhook_event(&self, event: webhook::WebhookEvent) {
        self.webhook_events.write().await.push(event.clone());
        let endpoints: Vec<webhook::WebhookEndpoint> = self
            .webhook_endpoints
            .read()
            .await
            .values()
            .cloned()
            .collect();
        let legacy = self
            .merchants
            .read()
            .await
            .get(&event.merchant_id)
            .and_then(|merchant| merchant.webhook_url.clone());
        let per_payment = {
            let tx_id = event
                .payload
                .get("transaction_id")
                .and_then(|v| v.as_str())
                .map(str::to_string);
            match tx_id {
                Some(id) => self
                    .transactions
                    .read()
                    .await
                    .get(&id)
                    .and_then(|tx| tx.webhook_url.clone()),
                None => None,
            }
        };
        let new_deliveries = fan_out_deliveries_with_extra(
            &event,
            &endpoints,
            legacy.as_deref(),
            per_payment.as_deref(),
        );
        if !new_deliveries.is_empty() {
            self.deliveries.write().await.extend(new_deliveries);
        }
    }

    /// Build the gateway registry for one merchant.
    ///
    /// When the merchant has stored gateway configurations, the
    /// registry is built from them with
    /// [`GatewayRegistry::from_configs`], so the merchant's own
    /// credentials and sandbox choices apply. In every other case —
    /// the merchant has no configurations, or the configurations
    /// lock is contended and cannot be read without blocking —
    /// the registry contains every supported gateway in its
    /// unconfigured form ([`GatewayRegistry::all_unconfigured`]):
    /// gateways can be listed and inspected, but none of them
    /// reports itself as configured or can take a payment.
    ///
    /// Like [`AppState::audit`], this is synchronous and
    /// non-blocking, for the same reason: handlers call it in the
    /// middle of serving a request.
    pub fn registry_for(&self, merchant_id: &str) -> GatewayRegistry {
        // W8-F1 (v0.0.9 Wave A): always start from every gateway
        // unconfigured, then overlay the merchant's configs. A
        // merchant with SOME configs previously got a registry
        // containing only those gateways, so asking for another
        // known gateway answered "unknown gateway" instead of the
        // structured gateway_not_configured a config-less merchant
        // got. Now every known gateway resolves; unconfigured ones
        // fail initiation with NotConfigured uniformly.
        let mut registry = GatewayRegistry::all_unconfigured();
        if let Ok(configs) = self.gateway_configs.try_read() {
            if let Some(configs) = configs.get(merchant_id) {
                for gateway in GatewayRegistry::from_configs(configs).into_gateways() {
                    registry.register(gateway);
                }
            }
        }
        registry
    }

    /// Per-payment webhook URL for an event, best-effort (sync
    /// path): look the transaction up by the payload's
    /// `transaction_id` without blocking.
    fn per_payment_webhook_url_try(&self, event: &webhook::WebhookEvent) -> Option<String> {
        let id = event.payload.get("transaction_id")?.as_str()?;
        self.transactions
            .try_read()
            .ok()?
            .get(id)
            .and_then(|tx| tx.webhook_url.clone())
    }

    /// Canonical webhook payload for a transaction (v0.0.9 Wave A):
    /// base/fee/discount/total, customer name/contact, metadata and
    /// reference ride on every payment event. `extra` keys merge
    /// over the base shape (e.g. `via`).
    pub fn tx_webhook_payload(
        tx: &transaction::Transaction,
        extra: serde_json::Value,
    ) -> serde_json::Value {
        let mut payload = serde_json::json!({
            "transaction_id": tx.id,
            "merchant_id": tx.merchant_id,
            "gateway": tx.gateway,
            "amount_minor": tx.effective_base_minor(),
            "base_amount_minor": tx.effective_base_minor(),
            "fee_minor": tx.fee_minor,
            "discount_minor": tx.discount_minor,
            "total_minor": tx.effective_total_minor(),
            "currency": tx.amount.currency.code(),
            "status": tx.status,
            "customer_name": tx.customer_name,
            "customer_email": tx.customer_email,
            "customer_phone": tx.customer_phone,
            "provider_trx_id": tx.provider_trx_id,
            "sender_number": tx.sender_number,
            "reference": tx.reference,
            "metadata": tx.metadata,
        });
        if let (Some(obj), Some(extra)) = (payload.as_object_mut(), extra.as_object()) {
            for (key, value) in extra {
                obj.insert(key.clone(), value.clone());
            }
        }
        payload
    }

    /// Transition a transaction to a terminal failure-class status
    /// (`Failed`/`Expired`/`Cancelled`) and emit the matching
    /// `payment.*` webhook. Returns the updated transaction, or
    /// `None` when the transaction is missing or not in
    /// Pending/Processing (already terminal/completed: no-op, so
    /// duplicate provider signals never double-emit).
    pub async fn transition_payment_terminal(
        &self,
        transaction_id: &str,
        to: transaction::TxStatus,
        reason: &str,
    ) -> Option<transaction::Transaction> {
        use transaction::TxStatus;
        let event_type = match to {
            TxStatus::Failed => "payment.failed",
            TxStatus::Expired => "payment.expired",
            TxStatus::Cancelled => "payment.cancelled",
            _ => return None,
        };
        let updated = {
            let mut transactions = self.transactions.write().await;
            let tx = transactions.get_mut(transaction_id)?;
            if !matches!(tx.status, TxStatus::Pending | TxStatus::Processing) {
                return None;
            }
            tx.status = to;
            tx.updated_at = Utc::now();
            tx.clone()
        };
        self.record_webhook_event(webhook::WebhookEvent {
            id: ids::webhook_event_id(),
            merchant_id: updated.merchant_id.clone(),
            event_type: event_type.to_string(),
            payload: Self::tx_webhook_payload(&updated, serde_json::json!({ "reason": reason })),
            created_at: Utc::now(),
        })
        .await;
        Some(updated)
    }

    /// Expiry sweep hook (v0.0.9 Wave A): expire Pending/Processing
    /// transactions created before `now - ttl_minutes`, emitting
    /// `payment.expired` for each. Emission point only — the
    /// scheduler that calls this periodically is another wave.
    /// Returns the expired transaction ids.
    pub async fn expire_stale_transactions(
        &self,
        now: chrono::DateTime<Utc>,
        ttl_minutes: i64,
    ) -> Vec<String> {
        use transaction::TxStatus;
        let cutoff = now - chrono::Duration::minutes(ttl_minutes.max(0));
        let stale: Vec<String> = self
            .transactions
            .read()
            .await
            .values()
            .filter(|tx| {
                matches!(tx.status, TxStatus::Pending | TxStatus::Processing)
                    && tx.created_at <= cutoff
            })
            .map(|tx| tx.id.clone())
            .collect();
        let mut expired = Vec::new();
        for id in stale {
            if self
                .transition_payment_terminal(&id, TxStatus::Expired, "checkout_expired")
                .await
                .is_some()
            {
                expired.push(id);
            }
        }
        expired
    }

    /// Seed the administrator account, unless an admin (or a user
    /// with the admin email) already exists.
    ///
    /// The seeded account has the display name `"Admin"`, the
    /// [`UserRole::Admin`] role, and a pre-verified email address;
    /// `password_hash` must already be a password hash (hashing is
    /// the caller's job — this state layer never sees plaintext
    /// credentials). When any user already exists this does
    /// nothing, so it is safe to call on every startup: only the
    /// very first boot of an empty platform creates the account.
    pub async fn seed_admin(&self, email: &str, password_hash: String) {
        let mut users = self.users.write().await;
        // v0.0.7 (audit F1/F2): seed the admin unless a user with
        // the admin email or an existing admin already exists —
        // independent of other users. Previously ANY existing user
        // (e.g. the sandbox demo user, seeded first) suppressed the
        // admin entirely, leaving every admin route unreachable.
        if users
            .values()
            .any(|user| user.email == email || user.role == UserRole::Admin)
        {
            return;
        }

        let id = ids::user_id();
        let admin = User {
            id: id.clone(),
            name: "Admin".to_string(),
            email: email.to_string(),
            password_hash,
            role: UserRole::Admin,
            email_verified: true,
            suspended: false,
            totp_secret: None,
            totp_enabled: false,
            totp_recovery_hashes: Vec::new(),
            created_at: Utc::now(),
        };
        users.insert(id, admin);
    }
}

#[cfg(test)]
mod sms_log_tests {
    use super::*;

    fn entry(n: usize) -> SmsLogEntry {
        SmsLogEntry {
            id: format!("sms_{n}"),
            merchant_id: "mch_1".to_string(),
            sender: "bKash".to_string(),
            body: "body".to_string(),
            gateway: Some("bkash".to_string()),
            amount_minor: Some(100_00),
            trx_id: None,
            balance_minor: None,
            outcome: "unmatched".to_string(),
            received_at: Utc::now(),
        }
    }

    #[test]
    fn push_sms_log_caps_with_fifo_trim() {
        let mut log = Vec::new();
        for n in 0..(SMS_LOG_CAP + 5) {
            push_sms_log(&mut log, entry(n));
        }
        assert_eq!(log.len(), SMS_LOG_CAP);
        // The five oldest entries were dropped, in order.
        assert_eq!(log.first().map(|e| e.id.as_str()), Some("sms_5"));
        assert_eq!(
            log.last().map(|e| e.id.as_str()),
            Some(format!("sms_{}", SMS_LOG_CAP + 4)).as_deref()
        );
    }

    #[test]
    fn push_sms_log_under_cap_keeps_everything() {
        let mut log = Vec::new();
        push_sms_log(&mut log, entry(1));
        push_sms_log(&mut log, entry(2));
        assert_eq!(log.len(), 2);
        assert_eq!(log[0].id, "sms_1");
    }
}
