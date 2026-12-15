//! Payment handlers for MiraclePay v0.0.1.
//!
//! Original clean-room implementation.
//!
//! Endpoints:
//!
//! * `create_payment`  — authenticated. Starts a payment through one
//!   of the merchant's configured gateways and records the resulting
//!   transaction in `Processing`.
//! * `get_payment`     — authenticated. Fetches one transaction the
//!   caller owns (or any transaction, for an admin).
//! * `list_payments`   — authenticated. Lists the caller's
//!   transactions, newest first, optionally filtered by merchant
//!   and / or status.
//! * `checkout_details` — **public** (no auth). The minimal,
//!   non-sensitive view of a transaction that the hosted checkout
//!   page needs in order to render itself.
//! * `submit_checkout` — **public** (no auth). The hosted checkout
//!   page reports the sender number and the provider transaction id
//!   for a still-`Pending` transaction, moving it to `Processing`.
//!
//! Every handler is a thin, individually callable unit: it validates
//! ownership and input, delegates the actual payment initiation to
//! the merchant's gateway registry, and stores results in
//! [`AppState`].

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::Json;
use chrono::Utc;
use serde::Deserialize;
use serde_json::{json, Value};

use miraclepay_domain::ids;
use miraclepay_domain::money::{Currency, Money};
use miraclepay_domain::transaction::{Transaction, TxStatus};
use miraclepay_domain::webhook::WebhookEvent;
use miraclepay_gateways::types::{GatewayConfig, GatewayError, GatewayId, PaymentRequest};

use crate::auth_middleware::AuthUser;
use crate::key_auth::authenticate_api_key;
use axum::http::HeaderMap;
use miraclepay_domain::api_key::ApiScope;

/// Wave 103: a caller is either a JWT user or an API key with the
/// required scope. JWT wins when both are presented.
async fn resolve_caller(
    state: &AppState,
    auth: Option<AuthUser>,
    headers: &HeaderMap,
    scope: ApiScope,
) -> Result<AuthUser, ApiError> {
    match auth {
        Some(user) => Ok(user),
        None => authenticate_api_key(state, headers, scope).await,
    }
}
use crate::dto::{ApiError, ApiJson, ApiQuery};
use crate::state::AppState;

// ---------------------------------------------------------------------------
// Request / query types
// ---------------------------------------------------------------------------

/// Body of `create_payment`.
#[derive(Debug, Clone, Deserialize)]
pub struct CreatePaymentReq {
    /// Merchant the payment is collected for. Must exist and must
    /// belong to the caller (admins may create for any merchant).
    pub merchant_id: String,
    /// Gateway identifier, e.g. `"bkash"` or `"stripe"`. Resolved
    /// through the merchant's gateway registry.
    pub gateway: String,
    /// Amount to collect, in the currency's minor unit.
    pub amount_minor: i64,
    /// ISO 4217 currency code, e.g. `"BDT"`.
    pub currency: String,
    /// Customer's name, when known (v0.0.9 Wave A).
    #[serde(default)]
    pub customer_name: Option<String>,
    /// Customer's email address, when known.
    pub customer_email: Option<String>,
    /// Customer's phone number, when known.
    pub customer_phone: Option<String>,
    /// Caller's own reference for this payment (order / invoice id).
    pub reference: Option<String>,
    /// Caller metadata: a JSON object, size-capped (v0.0.9 Wave A).
    #[serde(default)]
    pub metadata: Option<Value>,
    /// Redirect target after checkout completion (v0.0.9 Wave A).
    #[serde(default)]
    pub return_url: Option<String>,
    /// Redirect target for the checkout cancel path (v0.0.9).
    #[serde(default)]
    pub cancel_url: Option<String>,
    /// Per-payment webhook URL (v0.0.9 Wave A).
    #[serde(default)]
    pub webhook_url: Option<String>,
}

/// Maximum serialised size of caller metadata (bytes).
pub const METADATA_MAX_BYTES: usize = 4096;

/// Validate caller metadata: absent/null -> empty object; must be
/// a JSON object whose serialised form fits the cap.
pub fn validate_metadata(metadata: Option<Value>) -> Result<Value, ApiError> {
    match metadata {
        None | Some(Value::Null) => Ok(json!({})),
        Some(value @ Value::Object(_)) => {
            if value.to_string().len() > METADATA_MAX_BYTES {
                return Err(ApiError::CodedBadRequest(
                    "metadata_too_large",
                    format!("metadata must serialise to at most {METADATA_MAX_BYTES} bytes"),
                ));
            }
            Ok(value)
        }
        Some(_) => Err(ApiError::CodedBadRequest(
            "metadata_must_be_object",
            "metadata must be a JSON object".to_string(),
        )),
    }
}

/// Host of an http/https URL, lower-cased, port/userinfo stripped.
/// `None` for anything that is not a well-formed http(s) URL with
/// a host. No external URL crate: the shape we accept is narrow.
pub fn http_url_host(raw: &str) -> Option<String> {
    let rest = raw
        .strip_prefix("https://")
        .or_else(|| raw.strip_prefix("http://"))?;
    if rest.is_empty() || raw.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return None;
    }
    let authority = rest.split(['/', '?', '#']).next()?;
    let host_port = authority.rsplit('@').next()?;
    let host = if let Some(stripped) = host_port.strip_prefix('[') {
        // IPv6 literal: host is inside the brackets.
        stripped.split(']').next()?.to_string()
    } else {
        host_port.split(':').next()?.to_string()
    };
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    if host.is_empty() {
        None
    } else {
        Some(host)
    }
}

/// Validate one optional merchant-supplied URL field: http/https
/// with a host, length-capped, and — when the merchant whitelist
/// is non-empty — on an allowed domain or subdomain.
pub fn validate_merchant_url(
    field: &str,
    raw: Option<&str>,
    allowed_domains: &[String],
) -> Result<Option<String>, ApiError> {
    let Some(raw) = raw.map(str::trim).filter(|v| !v.is_empty()) else {
        return Ok(None);
    };
    if raw.len() > 2000 {
        return Err(ApiError::CodedBadRequest(
            "invalid_url",
            format!("{field} must be at most 2000 characters"),
        ));
    }
    let host = http_url_host(raw).ok_or_else(|| {
        ApiError::CodedBadRequest(
            "invalid_url",
            format!("{field} must be an http:// or https:// URL with a host"),
        )
    })?;
    if !allowed_domains.is_empty()
        && !miraclepay_domain::settings::domain_allowed(allowed_domains, &host)
    {
        return Err(ApiError::CodedBadRequest(
            "domain_not_allowed",
            format!("{field} host {host} is not in the merchant's allowed_domains"),
        ));
    }
    Ok(Some(raw.to_string()))
}

/// Enforce a gateway config's min/max on a base amount with
/// structured 400 codes (v0.0.9 Wave A).
pub fn check_gateway_limits(
    config: Option<&GatewayConfig>,
    gateway: &str,
    base_minor: i64,
) -> Result<(), ApiError> {
    let Some(config) = config else { return Ok(()) };
    if let Some(min) = config.min_amount_minor {
        if base_minor < min {
            return Err(ApiError::CodedBadRequest(
                "amount_below_gateway_minimum",
                format!("amount_minor {base_minor} is below the {gateway} minimum of {min}"),
            ));
        }
    }
    if let Some(max) = config.max_amount_minor {
        if base_minor > max {
            return Err(ApiError::CodedBadRequest(
                "amount_above_gateway_maximum",
                format!("amount_minor {base_minor} exceeds the {gateway} maximum of {max}"),
            ));
        }
    }
    Ok(())
}

/// The merchant's stored config for one gateway (last wins), if any.
pub async fn gateway_config_for(
    state: &AppState,
    merchant_id: &str,
    gateway: GatewayId,
) -> Option<GatewayConfig> {
    state
        .gateway_configs
        .read()
        .await
        .get(merchant_id)
        .and_then(|configs| configs.iter().rev().find(|c| c.gateway == gateway).cloned())
}

/// Signing secret for return/cancel result params: the merchant's
/// first active endpoint secret when one exists (the merchant can
/// verify with it), else the platform-derived fallback the webhook
/// executor uses for legacy deliveries.
pub async fn return_signing_secret(state: &AppState, merchant_id: &str) -> String {
    let endpoints = state.webhook_endpoints.read().await;
    for endpoint in endpoints.values() {
        if endpoint.merchant_id == merchant_id && endpoint.active && !endpoint.secret.is_empty() {
            return endpoint.secret.clone();
        }
    }
    format!(
        "whsec_{}",
        miraclepay_domain::webhook::sign_payload(&state.jwt_secret, merchant_id.as_bytes())
    )
}

/// Append signed result params to a return/cancel URL:
/// `payment_id`, `status`, `signature` (hex HMAC-SHA256 of
/// `"{payment_id}.{status}"` under the merchant signing secret).
pub fn signed_result_url(base: &str, secret: &str, payment_id: &str, status: &str) -> String {
    let signature = miraclepay_domain::webhook::sign_payload(
        secret,
        format!("{payment_id}.{status}").as_bytes(),
    );
    let separator = if base.contains('?') { '&' } else { '?' };
    format!("{base}{separator}payment_id={payment_id}&status={status}&signature={signature}")
}

/// Payer-safe view of a transaction for public checkout responses:
/// never customer contact/name, metadata, or merchant URLs.
pub fn public_transaction_view(tx: &Transaction) -> Value {
    json!({
        "id": tx.id,
        "merchant_id": tx.merchant_id,
        "gateway": tx.gateway,
        "amount": tx.amount,
        "amount_minor": tx.effective_base_minor(),
        "base_amount_minor": tx.effective_base_minor(),
        "fee_minor": tx.fee_minor,
        "discount_minor": tx.discount_minor,
        "total_minor": tx.effective_total_minor(),
        "currency": tx.amount.currency.code(),
        "status": tx.status,
        "provider_trx_id": tx.provider_trx_id,
        "reference": tx.reference,
        // The payer-chosen crypto asset (internal metadata key,
        // surfaced top-level; merchant metadata stays private).
        "crypto_asset": tx.metadata.get("crypto_asset").cloned().unwrap_or(Value::Null),
        // Proof presence + names only (URLs stay owner-side).
        "has_proof": !tx.proof_files.is_empty(),
        "proof_file_names": tx.proof_files.iter().map(|f| f.name.clone()).collect::<Vec<_>>(),
        "proof_submitted_at": tx.proof_submitted_at,
        "created_at": tx.created_at,
        "updated_at": tx.updated_at,
    })
}

/// Query parameters of `list_payments`.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct ListQ {
    /// Restrict to this merchant.
    pub merchant_id: Option<String>,
    /// Restrict to this status, e.g. `"pending"` or `"completed"`.
    pub status: Option<String>,
}

/// Body of `submit_proof` (Challenge Wave 4) — the SAME file
/// payload shape as the dispute evidence-file endpoint
/// (`disputes::add_evidence_file`, Wave 100): the platform stores
/// a reference to a hosted file, never the file bytes.
#[derive(Debug, Clone, Deserialize)]
pub struct ProofFileReq {
    pub name: String,
    pub url: String,
}

/// Body of `submit_checkout`.
#[derive(Debug, Clone, Deserialize)]
pub struct SubmitReq {
    /// Number the customer sent the payment from.
    pub sender_number: String,
    /// Transaction identifier assigned by the provider, as shown on
    /// the customer's confirmation.
    pub provider_trx_id: String,
    /// Optional gateway the customer chose to pay through, e.g.
    /// `"bkash"`. When present and non-blank it is validated
    /// against the gateways the merchant actually offers (see
    /// [`submit_checkout`]) and, when valid, replaces the
    /// transaction's gateway before the transaction moves to
    /// `Processing`. When absent, `null`, or blank, the gateway
    /// recorded at creation is kept unchanged.
    pub gateway: Option<String>,
    /// Crypto asset the customer paid with, e.g. `"btc"` or
    /// `"usdt"` (v0.0.8 W2). Only meaningful when the transaction's
    /// gateway is `crypto`: it is validated against the assets the
    /// merchant actually configured and recorded on the transaction
    /// (`metadata["crypto_asset"]`) so the merchant knows which
    /// wallet to check before confirming. Ignored for other
    /// gateways. When present, `sender_number` is the customer's
    /// sending wallet address and `provider_trx_id` is the
    /// on-chain transaction hash.
    pub asset: Option<String>,
}

/// Query parameters of `checkout_details`.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct CheckoutQ {
    /// Crypto asset the payer has chosen on the checkout page,
    /// e.g. `?asset=btc` (v0.0.8 W2). Selects which ONE receiving
    /// address the response may expose (see
    /// [`exposed_crypto_address`]); without a selection no crypto
    /// address is exposed at all.
    pub asset: Option<String>,
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/// Whether `auth` is a platform administrator.
fn is_admin(auth: &AuthUser) -> bool {
    auth.role.eq_ignore_ascii_case("admin")
}

/// Whether `auth` owns `merchant_id`: directly, through the
/// merchant's `owner_user_id`, or by being an admin.
async fn owns_merchant(state: &AppState, auth: &AuthUser, merchant_id: &str) -> bool {
    crate::access::has_access(state, auth, merchant_id, crate::access::VIEWER).await
}

/// Gateway ids a merchant offers payers, computed with the SAME
/// rule as the public payment-link view (`public_link` in
/// `payment_links.rs`): the merchant's configured gateways when
/// they have configured any, otherwise every supported gateway in
/// their registry (unconfigured = unrestricted).
fn offered_gateway_ids(state: &AppState, merchant_id: &str) -> Vec<GatewayId> {
    let registry = state.registry_for(merchant_id);
    let configured = registry.configured_ids();
    if configured.is_empty() {
        registry.list()
    } else {
        configured
    }
}

/// Whether a gateway's `merchant_number` is a pay-to address that
/// may be shown to a payer (Stream A spec §2.1 EXPOSED set: the
/// number-based manual / SMS-verified adapters). Credential
/// gateways (stripe / paypal / razorpay) are excluded — their
/// `merchant_number` is meaningless and must never be exposed, even
/// if a stored config carries a value.
fn receiving_number_exposed(gateway: GatewayId) -> bool {
    // v0.0.7 (audit F-2): every gateway whose configuration carries
    // a payer-destination receiving number exposes it — including
    // Cellfin, Tap, OK Wallet and the eight bank adapters (IBBL,
    // DBBL, BRAC, Agrani, Bank Asia, EBL, Standard Chartered,
    // City Bank), whose numbers were previously hidden on
    // the public surfaces, leaving those payments unpayable. Only
    // the credential gateways (Stripe / PayPal / Razorpay /
    // Binance Pay) and the hosted aggregators (SSLCommerz /
    // aamarPay) stay excluded:
    // their `merchant_number` is not a pay-to address.
    matches!(
        gateway,
        GatewayId::Bkash
            | GatewayId::Nagad
            | GatewayId::Rocket
            | GatewayId::Upay
            | GatewayId::Surecash
            | GatewayId::Cellfin
            | GatewayId::Tap
            | GatewayId::OkWallet
            | GatewayId::Ibbl
            | GatewayId::DbblBank
            | GatewayId::BracBank
            | GatewayId::Agrani
            | GatewayId::BankAsia
            | GatewayId::Ebl
            | GatewayId::StandardChartered
            | GatewayId::CityBank
            | GatewayId::Upi
            | GatewayId::Paytm
            | GatewayId::Phonepe
            | GatewayId::Easypaisa
            | GatewayId::Jazzcash
            | GatewayId::Manual
    )
}

/// Identifier shape check from the gateway's own adapter
/// (Stream A spec §2.2 rule 5): a number the adapter itself would
/// reject as invalid configuration must not be shown to a payer.
fn receiving_identifier_valid(gateway: GatewayId, value: &str) -> bool {
    match gateway {
        GatewayId::Upi => miraclepay_gateways::in_manual::valid_vpa(value),
        GatewayId::Paytm | GatewayId::Phonepe => {
            miraclepay_gateways::in_manual::valid_in_mobile(value)
                || miraclepay_gateways::in_manual::valid_vpa(value)
        }
        GatewayId::Easypaisa | GatewayId::Jazzcash => {
            miraclepay_gateways::pk_manual::valid_pk_mobile(value)
        }
        _ => true,
    }
}

/// The payer-safe receiving number for one gateway from a config
/// list — the single implementation of Stream A spec §2.2, shared
/// by every public surface (checkout scalar, checkout list, public
/// payment-link view). Returns the trimmed number iff the gateway
/// is in the EXPOSED set, a config exists (last one wins, mirroring
/// upsert semantics), the config is enabled, the number is
/// non-blank, and it passes the adapter's own identifier
/// validation. Only the number string ever leaves through here —
/// credentials and `extra` config cannot cross.
pub(crate) fn exposed_receiving_number(
    configs: &[GatewayConfig],
    gateway: GatewayId,
) -> Option<String> {
    if !receiving_number_exposed(gateway) {
        return None;
    }
    let config = configs.iter().rev().find(|c| c.gateway == gateway)?;
    if !config.enabled {
        return None;
    }
    let trimmed = config.merchant_number.as_ref()?.trim();
    if trimmed.is_empty() || !receiving_identifier_valid(gateway, trimmed) {
        return None;
    }
    Some(trimmed.to_string())
}

/// The enabled crypto gateway config from a config list (last one
/// wins, mirroring upsert semantics), when one exists.
fn crypto_config(configs: &[GatewayConfig]) -> Option<&GatewayConfig> {
    configs
        .iter()
        .rev()
        .find(|c| c.gateway == GatewayId::Crypto && c.enabled)
}

/// The crypto assets a merchant offers payers, as asset tickers
/// (`["btc", "usdt"]`) — NAMES ONLY. An asset name is not sensitive
/// (it is the menu the payer picks from); the receiving ADDRESS of
/// an asset crosses only through [`exposed_crypto_address`], for
/// the one asset the payer selected. Empty when no enabled crypto
/// config with usable addresses exists.
pub(crate) fn exposed_crypto_assets(configs: &[GatewayConfig]) -> Vec<String> {
    crypto_config(configs)
        .map(|config| {
            miraclepay_gateways::crypto::configured_addresses(config)
                .into_iter()
                .map(|(asset, _)| asset)
                .collect()
        })
        .unwrap_or_default()
}

/// The payer-safe receiving address for ONE selected crypto asset
/// — the crypto counterpart of [`exposed_receiving_number`]
/// (Stream A spec §2.2 applied per asset). Returns the trimmed
/// address iff the merchant has an enabled crypto config carrying
/// a usable address for `asset`. The unselected assets' addresses,
/// credentials, and every other `extra` value never leave through
/// here: the checkout response contains at most the one address
/// the payer asked for.
pub(crate) fn exposed_crypto_address(configs: &[GatewayConfig], asset: &str) -> Option<String> {
    let config = crypto_config(configs)?;
    miraclepay_gateways::crypto::address_for(config, asset)
}

/// Receiving numbers for the offered gateways, in the same shape
/// as the public payment-link view (`[{gateway, number}]`): one
/// entry per offered gateway passing the §2.2 predicate
/// ([`exposed_receiving_number`]), emitted in offered (`gateways`)
/// order; offered gateways without an exposable number are
/// omitted. Only the gateway id and the number are returned —
/// credentials and `extra` config never leave the server (see
/// `checkout_details` for the payer-safety rationale).
async fn receiving_numbers_for(
    state: &AppState,
    merchant_id: &str,
    offered: &[GatewayId],
) -> Vec<Value> {
    let all_configs = state.gateway_configs.read().await;
    match all_configs.get(merchant_id) {
        Some(configs) => offered
            .iter()
            .filter_map(|gateway| {
                exposed_receiving_number(configs, *gateway).map(|number| {
                    json!({
                        "gateway": gateway.as_str(),
                        "number": number,
                    })
                })
            })
            .collect(),
        None => Vec::new(),
    }
}

/// Parse a status filter string into a [`TxStatus`].
fn parse_status(raw: &str) -> Option<TxStatus> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "pending" => Some(TxStatus::Pending),
        "processing" => Some(TxStatus::Processing),
        "completed" => Some(TxStatus::Completed),
        "failed" => Some(TxStatus::Failed),
        "refunded" => Some(TxStatus::Refunded),
        "partially_refunded" => Some(TxStatus::PartiallyRefunded),
        "expired" => Some(TxStatus::Expired),
        "cancelled" => Some(TxStatus::Cancelled),
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// Authenticated handlers
// ---------------------------------------------------------------------------

/// Create (initiate) a payment.
///
/// Validates that the merchant exists and belongs to the caller,
/// parses the currency, resolves the gateway from the merchant's
/// registry, builds a `Pending` transaction, asks the gateway to
/// initiate the payment, then stores the transaction as
/// `Processing` with the provider reference attached and records a
/// `payment.created` webhook event.
///
/// Returns `201` with `{ transaction, initiated: { redirect_url,
/// instructions } }`.
pub async fn create_payment(
    auth: Option<AuthUser>,
    headers: HeaderMap,
    State(state): State<AppState>,
    ApiJson(req): ApiJson<CreatePaymentReq>,
) -> Result<(StatusCode, Json<Value>), ApiError> {
    let auth = resolve_caller(&state, auth, &headers, ApiScope::PaymentsWrite).await?;
    // The merchant must exist …
    {
        let merchants = state.merchants.read().await;
        if !merchants.contains_key(&req.merchant_id) {
            return Err(ApiError::NotFound(format!(
                "merchant not found: {}",
                req.merchant_id
            )));
        }
    }
    // … and the caller must operate it (owner/staff/admin;
    // viewers are read-only).
    if !crate::access::has_access(&state, &auth, &req.merchant_id, crate::access::STAFF).await {
        return Err(ApiError::Forbidden(
            "merchant does not belong to the caller".to_string(),
        ));
    }

    if req.amount_minor <= 0 {
        return Err(ApiError::BadRequest(
            "amount_minor must be greater than zero".to_string(),
        ));
    }

    let currency = Currency::from_code(&req.currency)
        .ok_or_else(|| ApiError::BadRequest(format!("unsupported currency: {}", req.currency)))?;
    // v0.0.9 Wave A: caller metadata + merchant URLs validated
    // against the domain whitelist before anything is created.
    let metadata = validate_metadata(req.metadata.clone())?;
    let allowed_domains: Vec<String> = state
        .merchant_settings
        .read()
        .await
        .get(&req.merchant_id)
        .map(|settings| settings.allowed_domains.clone())
        .unwrap_or_default();
    let return_url =
        validate_merchant_url("return_url", req.return_url.as_deref(), &allowed_domains)?;
    let cancel_url =
        validate_merchant_url("cancel_url", req.cancel_url.as_deref(), &allowed_domains)?;
    let webhook_url =
        validate_merchant_url("webhook_url", req.webhook_url.as_deref(), &allowed_domains)?;
    let customer_name = req
        .customer_name
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(str::to_string);
    if customer_name
        .as_deref()
        .is_some_and(|v| v.chars().count() > 200)
    {
        return Err(ApiError::CodedBadRequest(
            "invalid_customer_name",
            "customer_name must be at most 200 characters".to_string(),
        ));
    }

    // Resolve the gateway through this merchant's registry so a
    // merchant can only pay through gateways configured for them.
    // Waves 118-120: ids the native registry does not know fall
    // through to the plugin lane (an enabled plugin that provides
    // the id); anything else is an unknown gateway.
    let registry = state.registry_for(&req.merchant_id);
    let gateway = registry.get_by_str(&req.gateway);
    let plugin_lane = match &gateway {
        Some(_) => false,
        None => crate::plugins::plugin_provides_gateway(&state, &req.gateway).await,
    };
    if gateway.is_none() && !plugin_lane {
        return Err(ApiError::BadRequest(format!(
            "unknown gateway: {}",
            req.gateway
        )));
    }

    // v0.0.9 Wave A: per-gateway fee + limits. Base = amount_minor;
    // payable total = base + fee (fixed + percent of base). The
    // transaction amount is the payable total, so gateway
    // initiation and SMS/provider amount matching expect the total
    // the payer actually sends.
    let gateway_config = match GatewayId::from_str(&req.gateway) {
        Some(id) => gateway_config_for(&state, &req.merchant_id, id).await,
        None => None,
    };
    check_gateway_limits(
        gateway_config.as_ref(),
        req.gateway.trim(),
        req.amount_minor,
    )?;
    let fee_minor = gateway_config
        .as_ref()
        .map(|config| config.fee_for(req.amount_minor))
        .unwrap_or(0);
    let total_minor = req.amount_minor.saturating_add(fee_minor);
    let amount = Money::new(total_minor, currency);

    let now = Utc::now();
    let mut transaction = Transaction {
        id: ids::transaction_id(),
        merchant_id: req.merchant_id.clone(),
        gateway: req.gateway.trim().to_ascii_lowercase(),
        amount,
        status: TxStatus::Pending,
        customer_name: customer_name.clone(),
        customer_email: req.customer_email.clone(),
        customer_phone: req.customer_phone.clone(),
        provider_trx_id: None,
        sender_number: None,
        reference: req.reference.clone(),
        metadata: metadata.clone(),
        base_amount_minor: req.amount_minor,
        fee_minor,
        discount_minor: 0,
        total_minor,
        return_url: return_url.clone(),
        cancel_url: cancel_url.clone(),
        webhook_url: webhook_url.clone(),
        proof_files: Vec::new(),
        proof_submitted_at: None,
        created_at: now,
        updated_at: now,
    };

    let payment_request = PaymentRequest {
        merchant_id: req.merchant_id.clone(),
        amount,
        reference: req
            .reference
            .clone()
            .unwrap_or_else(|| transaction.id.clone()),
        customer_name: customer_name.clone(),
        customer_email: req.customer_email.clone(),
        customer_phone: req.customer_phone.clone(),
        callback_url: return_url.clone(),
        metadata: metadata.clone(),
    };

    let initiated = match &gateway {
        Some(gateway) => gateway.initiate(&payment_request).await,
        None => crate::plugins::plugin_initiate(&state, &req.gateway, &payment_request).await,
    }
    .map_err(|err| match err {
        // v0.0.7: an unconfigured gateway answers with the
        // structured body {"error":"gateway_not_configured",
        // "gateway":<id>,"message":…} — previously the bare gateway
        // id was the whole error message.
        GatewayError::NotConfigured(_) => ApiError::GatewayNotConfigured(
            req.gateway.trim().to_ascii_lowercase(),
            format!("gateway not configured: {}", req.gateway.trim()),
        ),
        other => ApiError::BadRequest(other.to_string()),
    })?;

    transaction.status = TxStatus::Processing;
    transaction.provider_trx_id = Some(initiated.provider_ref.clone());
    transaction.updated_at = Utc::now();

    state
        .transactions
        .write()
        .await
        .insert(transaction.id.clone(), transaction.clone());
    state.assess_risk(&transaction).await;

    for event_type in ["payment.created", "payment.processing"] {
        state
            .record_webhook_event(WebhookEvent {
                id: ids::webhook_event_id(),
                merchant_id: transaction.merchant_id.clone(),
                event_type: event_type.to_string(),
                payload: AppState::tx_webhook_payload(&transaction, json!({})),
                created_at: Utc::now(),
            })
            .await;
    }

    Ok((
        StatusCode::CREATED,
        Json(json!({
            "transaction": transaction,
            "initiated": {
                "redirect_url": initiated.redirect_url,
                "instructions": initiated.instructions,
            },
        })),
    ))
}

/// Fetch one transaction by id.
///
/// The caller must own the transaction's merchant (admins may fetch
/// any transaction).
pub async fn get_payment(
    auth: Option<AuthUser>,
    headers: HeaderMap,
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<Value>, ApiError> {
    let auth = resolve_caller(&state, auth, &headers, ApiScope::PaymentsRead).await?;
    let transaction = {
        let transactions = state.transactions.read().await;
        transactions.get(&id).cloned()
    }
    .ok_or_else(|| ApiError::NotFound(format!("transaction not found: {id}")))?;

    if !owns_merchant(&state, &auth, &transaction.merchant_id).await {
        return Err(ApiError::Forbidden(
            "transaction does not belong to the caller".to_string(),
        ));
    }

    Ok(Json(json!({ "transaction": transaction })))
}

/// List transactions visible to the caller, newest first.
///
/// Optional `merchant_id` and `status` query filters narrow the
/// result; at most 100 transactions are returned.
pub async fn list_payments(
    auth: Option<AuthUser>,
    headers: HeaderMap,
    State(state): State<AppState>,
    ApiQuery(query): ApiQuery<ListQ>,
) -> Result<Json<Value>, ApiError> {
    let auth = resolve_caller(&state, auth, &headers, ApiScope::PaymentsRead).await?;
    let status_filter = match query.status.as_deref() {
        Some(raw) => Some(
            parse_status(raw)
                .ok_or_else(|| ApiError::BadRequest(format!("unknown status filter: {raw}")))?,
        ),
        None => None,
    };

    // Non-admin callers only ever see their own merchants' payments,
    // even when they ask for another merchant explicitly.
    let visible_merchants: Option<Vec<String>> = if is_admin(&auth) {
        None
    } else {
        let mut ids: Vec<String> =
            crate::access::accessible_merchant_ids(&state, &auth, crate::access::VIEWER)
                .await
                .into_iter()
                .collect();
        if let Some(own) = auth.merchant_id.clone() {
            if !ids.contains(&own) {
                ids.push(own);
            }
        }
        Some(ids)
    };

    let mut transactions: Vec<Transaction> = {
        let store = state.transactions.read().await;
        store.values().cloned().collect()
    };

    transactions.retain(|tx| {
        if let Some(merchant_id) = query.merchant_id.as_deref() {
            if tx.merchant_id != merchant_id {
                return false;
            }
        }
        if let Some(status) = status_filter {
            if tx.status != status {
                return false;
            }
        }
        if let Some(visible) = visible_merchants.as_ref() {
            if !visible.iter().any(|id| id == &tx.merchant_id) {
                return false;
            }
        }
        true
    });

    transactions.sort_by_key(|a| std::cmp::Reverse(a.created_at));
    transactions.truncate(100);

    Ok(Json(json!({ "transactions": transactions })))
}

// ---------------------------------------------------------------------------
// Public hosted-checkout handlers (no auth)
// ---------------------------------------------------------------------------

/// Public checkout summary for one transaction.
///
/// Returns only what the hosted checkout page needs to render: the
/// transaction id, the display amount, the gateway, the current
/// status, the merchant's business name, and the merchant's
/// receiving number for the gateway (`receiving_number`, `null`
/// when none is configured — see the lookup below for why that one
/// config value is payer-safe). It also returns `gateways` — the
/// gateway ids the merchant offers, computed with the same rule as
/// the public payment-link view — and `receiving_numbers`, the
/// per-gateway receiving numbers for those offered gateways, so
/// the page can offer the payer a real gateway choice and update
/// the receiving number (and the gateway-specific payment
/// instructions) when the payer switches gateway. No customer
/// contact details, credentials, or other internal fields are
/// exposed.
pub async fn checkout_details(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
    ApiQuery(query): ApiQuery<CheckoutQ>,
) -> Result<Json<Value>, ApiError> {
    let transaction = {
        let transactions = state.transactions.read().await;
        transactions.get(&id).cloned()
    }
    .ok_or_else(|| ApiError::NotFound(format!("transaction not found: {id}")))?;
    // v0.0.8 W5: under a merchant's custom domain, another
    // merchant's transaction is the same 404 as an unknown one.
    if !crate::custom_domain::visible_under_host(&state, &headers, &transaction.merchant_id).await {
        return Err(ApiError::NotFound(format!("transaction not found: {id}")));
    }

    let business_name = {
        let merchants = state.merchants.read().await;
        merchants
            .get(&transaction.merchant_id)
            .map(|merchant| merchant.business_name.clone())
            .unwrap_or_default()
    };

    // The merchant's receiving number for this transaction's
    // gateway: the account number the payer sends money to for
    // mobile-money gateways. This is payer-safe by design — it is
    // the number the merchant publicly asks payers to pay into —
    // and it is taken ONLY from `GatewayConfig::merchant_number`
    // through the Stream A spec §2.2 predicate
    // (`exposed_receiving_number`): EXPOSED gateways only, enabled
    // config, non-blank, adapter-valid identifier. Credentials
    // (`api_key` / `api_secret`) and free-form `extra` config are
    // never exposed on this public surface. `null` whenever the
    // predicate does not pass.
    let receiving_number = {
        let all_configs = state.gateway_configs.read().await;
        GatewayId::from_str(&transaction.gateway).and_then(|gateway| {
            all_configs
                .get(&transaction.merchant_id)
                .and_then(|configs| exposed_receiving_number(configs, gateway))
        })
    };

    // Gateways offered to the payer, and the receiving number for
    // each of them — the same rule and shape as the public
    // payment-link view, so /checkout and /pay/<slug> present the
    // identical gateway choice for the same merchant.
    let offered = offered_gateway_ids(&state, &transaction.merchant_id);
    let mut gateways: Vec<String> = offered.iter().map(|id| id.as_str().to_string()).collect();
    // Plugin-lane gateways are platform-level (not per-merchant):
    // fold in every gateway a usable plugin provides so the picker
    // offers exactly the gateways `submit_checkout` accepts
    // (v0.0.4 Stream B FINDING-1). They carry no receiving number —
    // `receiving_numbers` below stays native-config only.
    for id in crate::plugins::plugin_gateway_ids(&state).await {
        if !gateways.iter().any(|g| g.eq_ignore_ascii_case(&id)) {
            gateways.push(id);
        }
    }
    let receiving_numbers = receiving_numbers_for(&state, &transaction.merchant_id, &offered).await;

    // Crypto rail (v0.0.8 W2): the assets the merchant accepts
    // (`crypto_assets`, names only — the payer's menu) and the
    // receiving address of the ONE asset the payer selected
    // (`crypto_address`, via `?asset=`, else the asset recorded at
    // submit, else the merchant's only asset when they configured
    // exactly one). No selection → no address: the unselected
    // assets' addresses never appear on this public surface, and
    // no other crypto config value crosses (see
    // `exposed_crypto_address`).
    let (crypto_assets, crypto_asset, crypto_address) = {
        let all_configs = state.gateway_configs.read().await;
        match all_configs.get(&transaction.merchant_id) {
            Some(configs) => {
                let assets = exposed_crypto_assets(configs);
                let selected = query
                    .asset
                    .as_deref()
                    .and_then(miraclepay_gateways::crypto::normalize_asset)
                    .or_else(|| {
                        transaction
                            .metadata
                            .get("crypto_asset")
                            .and_then(|value| value.as_str())
                            .and_then(miraclepay_gateways::crypto::normalize_asset)
                    })
                    .or_else(|| {
                        if assets.len() == 1 {
                            assets.first().cloned()
                        } else {
                            None
                        }
                    });
                let address = selected
                    .as_deref()
                    .and_then(|asset| exposed_crypto_address(configs, asset));
                let selected = if address.is_some() { selected } else { None };
                (assets, selected, address)
            }
            None => (Vec::new(), None, None),
        }
    };

    // Wave 98 correction: hosted checkout uses the same merchant
    // branding shape as the public payment-link view. Settings are
    // optional; an unbranded merchant gets null fields and the
    // platform default look.
    let branding = {
        let all_settings = state.merchant_settings.read().await;
        match all_settings.get(&transaction.merchant_id) {
            Some(settings) => json!({
                "display_name": settings.brand_name,
                "brand_name": settings.brand_name,
                "brand_color": settings.brand_color,
                "logo_url": settings.logo_url,
                "checkout_message": settings.checkout_message,
            }),
            None => json!({
                "display_name": null,
                "brand_name": null,
                "brand_color": null,
                "logo_url": null,
                "checkout_message": null,
            }),
        }
    };

    // Challenge Wave 4 — contract fields the checkout page already
    // renders, wired from REAL stored data only:
    //
    // * `instructions`: the selected gateway config's merchant
    //   instructions — `GatewayConfig::extra["instructions"]`, the
    //   exact field the manual gateway adapter uses verbatim
    //   (`manual.rs`). PaymentLink has NO instructions field, so
    //   there is no link-level fallback to wire. `null` when unset.
    // * `description`: the originating payment link's description
    //   (link transactions carry the slug in
    //   `metadata["payment_link_slug"]` and as `reference`), else
    //   the paid invoice's line-item descriptions joined, else null.
    // * `expires_at`: the transaction has no stored expiry; the
    //   checkout session expiry is `created_at` + the platform
    //   `checkout_session_minutes` setting.
    // * `support_email`: platform settings (`settings.support_email`).
    // * `redirect_url`: NO stored source exists — gateway initiate
    //   results are never persisted on the transaction (only the
    //   provider reference is), and neither GatewayConfig,
    //   PaymentLink nor MerchantSettings carries a redirect URL.
    //   The key is therefore OMITTED (not faked) and the checkout
    //   page's dead redirect branch was removed in Wave 4.
    let instructions: Option<String> = {
        let all_configs = state.gateway_configs.read().await;
        GatewayId::from_str(&transaction.gateway).and_then(|gateway| {
            all_configs
                .get(&transaction.merchant_id)
                .and_then(|configs| {
                    configs
                        .iter()
                        .rev()
                        .find(|c| c.gateway == gateway)
                        .and_then(|c| c.extra.get("instructions"))
                        .and_then(|v| v.as_str())
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                })
        })
    };
    let link_slug: Option<String> = transaction
        .metadata
        .get("payment_link_slug")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .or_else(|| transaction.reference.clone());
    let origin_link = match &link_slug {
        Some(slug) => {
            let links = state.payment_links.read().await;
            links.values().find(|l| &l.slug == slug).cloned()
        }
        None => None,
    };
    let description: Option<String> = match origin_link
        .as_ref()
        .and_then(|l| l.description.clone())
        .filter(|s| !s.trim().is_empty())
    {
        Some(d) => Some(d),
        None => {
            let invoices = state.invoices.read().await;
            invoices
                .values()
                .find(|inv| {
                    inv.paid_transaction_id.as_deref() == Some(transaction.id.as_str())
                        || transaction.reference.as_deref() == Some(inv.number.as_str())
                        || transaction
                            .metadata
                            .get("invoice_id")
                            .and_then(|v| v.as_str())
                            == Some(inv.id.as_str())
                })
                .map(|inv| {
                    inv.items
                        .iter()
                        .map(|item| item.description.clone())
                        .collect::<Vec<_>>()
                        .join("; ")
                })
                .filter(|s| !s.trim().is_empty())
        }
    };
    let (expires_at, support_email) = {
        let settings = state.settings.read().await;
        (
            transaction.created_at + chrono::Duration::minutes(settings.checkout_session_minutes),
            settings.public_support_email().to_string(),
        )
    };
    let proof_file_names: Vec<String> = transaction
        .proof_files
        .iter()
        .map(|f| f.name.clone())
        .collect();

    // v0.0.9 Wave A: signed return/cancel redirect targets. The
    // raw merchant URLs never cross; only the signed result URL
    // for the state the payment is actually in.
    let status_str = serde_json::to_value(transaction.status)
        .ok()
        .and_then(|v| v.as_str().map(str::to_string))
        .unwrap_or_default();
    let secret = return_signing_secret(&state, &transaction.merchant_id).await;
    let return_redirect_url = match (&transaction.return_url, transaction.status) {
        (Some(url), TxStatus::Completed) => Some(signed_result_url(
            url,
            &secret,
            &transaction.id,
            &status_str,
        )),
        _ => None,
    };
    let cancel_redirect_url = match (&transaction.cancel_url, transaction.status) {
        (Some(url), TxStatus::Cancelled | TxStatus::Failed | TxStatus::Expired) => Some(
            signed_result_url(url, &secret, &transaction.id, &status_str),
        ),
        _ => None,
    };

    Ok(Json(json!({
        "transaction_id": transaction.id,
        "instructions": instructions,
        "description": description,
        "expires_at": expires_at,
        "support_email": support_email,
        "has_proof": !transaction.proof_files.is_empty(),
        "proof_file_names": proof_file_names,
        "proof_submitted_at": transaction.proof_submitted_at,
        "amount": transaction.amount.format_display(),
        "amount_display": transaction.amount.format_display(),
        "amount_minor": transaction.effective_total_minor(),
        "base_amount_minor": transaction.effective_base_minor(),
        "fee_minor": transaction.fee_minor,
        "discount_minor": transaction.discount_minor,
        "total_minor": transaction.effective_total_minor(),
        "currency": transaction.amount.currency.code(),
        "gateway": transaction.gateway,
        "has_return_url": transaction.return_url.is_some(),
        "has_cancel_url": transaction.cancel_url.is_some(),
        "return_redirect_url": return_redirect_url,
        "cancel_redirect_url": cancel_redirect_url,
        "gateways": gateways,
        "receiving_number": receiving_number,
        "receiving_numbers": receiving_numbers,
        "crypto_assets": crypto_assets,
        "crypto_asset": crypto_asset,
        "crypto_address": crypto_address,
        "status": transaction.status,
        "merchant": business_name.clone(),
        "merchant_name": business_name.clone(),
        "business_name": business_name,
        "branding": branding.clone(),
        "brand_color": branding["brand_color"],
        "logo_url": branding["logo_url"],
        "checkout_message": branding["checkout_message"],
    })))
}

/// Public checkout submission.
///
/// The customer reports the number they sent the payment from and
/// the provider transaction id from their confirmation. Only a
/// `Pending` transaction may be submitted; submitting one that has
/// already moved on is a conflict. On success the transaction is
/// `Processing`, awaiting verification.
///
/// The customer may also name the gateway they actually paid
/// through (`gateway`, optional). The chosen gateway matters: it
/// drives the payment instructions the payer followed and the
/// settlement matching that later pairs the incoming money with
/// this transaction, so it is recorded on the transaction before
/// the status moves to `Processing` — and because only a `Pending`
/// transaction can be submitted, it can never be changed after
/// submission.
///
/// Validation (Stream B spec §2.3, in this order — sender, TrxID,
/// existence, status, then gateway; a rejected gateway stores
/// nothing, so the payer can correct the choice and resubmit):
///
/// * `gateway` absent, `null`, or blank after trimming keeps the
///   creation gateway byte-identical.
/// * A present, non-blank gateway is normalized
///   (`trim().to_ascii_lowercase()`). Keeping the creation gateway
///   (candidate == current, normalized) is always accepted — the
///   no-op rule — and canonicalises a verbatim-stored spelling.
/// * A gateway an enabled plugin provides is also accepted,
///   mirroring `create_payment`'s plugin lane — for plugin ids
///   only; an id that parses as a native gateway must be in the
///   merchant's offered set (B6 F4 guard).
/// * Otherwise an id [`GatewayId::from_str`] does not know is
///   `400 "unknown gateway: {candidate}"`, and a known id outside
///   the merchant's offered set (the same rule as
///   `checkout_details`) is `400 "gateway is not offered for this
///   merchant: {candidate}"`. Validation prevents pointing a
///   payment at a gateway the merchant doesn't offer, where its
///   money could never be matched or settled.
pub async fn submit_checkout(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
    ApiJson(req): ApiJson<SubmitReq>,
) -> Result<Json<Value>, ApiError> {
    if req.sender_number.trim().is_empty() {
        return Err(ApiError::BadRequest(
            "sender_number must not be empty".to_string(),
        ));
    }
    if req.provider_trx_id.trim().is_empty() {
        return Err(ApiError::BadRequest(
            "provider_trx_id must not be empty".to_string(),
        ));
    }

    // Snapshot the transaction under a read lock: existence (404)
    // and status (409) are checked BEFORE gateway validation, and
    // the offered set depends only on the merchant id, so the
    // (async) gateway validation runs without holding the write
    // lock. The write-lock status check below stays authoritative.
    let (merchant_id, status, current_gateway, base_minor, fee_minor) = {
        let transactions = state.transactions.read().await;
        let transaction = transactions
            .get(&id)
            .ok_or_else(|| ApiError::NotFound(format!("transaction not found: {id}")))?;
        (
            transaction.merchant_id.clone(),
            transaction.status,
            transaction.gateway.clone(),
            transaction.effective_base_minor(),
            transaction.fee_minor,
        )
    };
    // v0.0.8 W5: custom-host scoping, same 404 as an unknown id.
    if !crate::custom_domain::visible_under_host(&state, &headers, &merchant_id).await {
        return Err(ApiError::NotFound(format!("transaction not found: {id}")));
    }
    // v0.0.7 (audit F5): payments created via POST /payments sit in
    // Processing (initiation already happened) — the payer's submit
    // must still be accepted so it can record the sender/TrxID and
    // be settled by the confirmation SMS. The gateway, however,
    // still cannot CHANGE once a transaction is Processing (the
    // checkout-picker invariant): a submit naming a different
    // gateway is a 409, exactly as before.
    if status == TxStatus::Processing {
        if let Some(raw) = req.gateway.as_deref().filter(|r| !r.trim().is_empty()) {
            if !raw.trim().eq_ignore_ascii_case(current_gateway.trim()) {
                return Err(ApiError::Conflict(format!(
                    "transaction {id} is already submitted and its gateway cannot be changed"
                )));
            }
        }
    }
    if !matches!(status, TxStatus::Pending | TxStatus::Processing) {
        return Err(ApiError::Conflict(format!(
            "transaction {id} is not pending and cannot be submitted"
        )));
    }

    // Resolve the optional gateway choice to the value to store.
    let chosen_gateway: Option<String> = match req.gateway.as_deref() {
        Some(raw) if !raw.trim().is_empty() => {
            let candidate = raw.trim().to_ascii_lowercase();
            let current = current_gateway.trim().to_ascii_lowercase();
            if candidate == current {
                // No-op rule: keeping the creation gateway is never
                // an error; store the canonical spelling when the
                // id is a native one.
                Some(
                    GatewayId::from_str(&candidate)
                        .map(|gateway| gateway.as_str().to_string())
                        .unwrap_or(candidate),
                )
            } else if GatewayId::from_str(&candidate).is_none()
                && crate::plugins::plugin_provides_gateway(&state, &candidate).await
            {
                // Plugin lane — plugin ids only. An id that parses
                // as a native gateway must go through the offered
                // set below, so a plugin can never shadow a native
                // gateway into an unoffered switch (B6 F4).
                Some(candidate)
            } else {
                match GatewayId::from_str(&candidate) {
                    None => {
                        return Err(ApiError::BadRequest(format!(
                            "unknown gateway: {candidate}"
                        )));
                    }
                    Some(gateway) => {
                        let offered = offered_gateway_ids(&state, &merchant_id);
                        if !offered.contains(&gateway) {
                            return Err(ApiError::BadRequest(format!(
                                "gateway is not offered for this merchant: {candidate}"
                            )));
                        }
                        Some(gateway.as_str().to_string())
                    }
                }
            }
        }
        // Absent, null, or blank: keep the creation gateway.
        _ => None,
    };

    // v0.0.9 Wave A: checkout gateway switch must respect the
    // chosen gateway's limits, and its fee must match the fee
    // already priced into the payable total (the payer cannot be
    // re-priced at submit time).
    if let Some(chosen) = chosen_gateway.as_deref() {
        if !chosen.eq_ignore_ascii_case(&current_gateway) {
            if let Some(gateway_id) = GatewayId::from_str(chosen) {
                let config = gateway_config_for(&state, &merchant_id, gateway_id).await;
                check_gateway_limits(config.as_ref(), chosen, base_minor)?;
                let chosen_fee = config.as_ref().map(|c| c.fee_for(base_minor)).unwrap_or(0);
                if chosen_fee != fee_minor {
                    return Err(ApiError::CodedBadRequest(
                        "gateway_fee_mismatch",
                        format!(
                            "gateway {chosen} fee {chosen_fee} does not match the fee {fee_minor} priced into this payment"
                        ),
                    ));
                }
            }
        }
    }

    // Crypto asset choice (v0.0.8 W2): only meaningful when the
    // transaction's effective gateway is `crypto`. A present,
    // non-blank asset must name a supported asset and — when the
    // merchant has an enabled crypto config — one they actually
    // configured an address for; anything else is a 400 and stores
    // nothing, mirroring the gateway validation above. The
    // validated asset is recorded on the transaction so the
    // merchant knows which wallet to check before confirming, and
    // so the checkout view can keep showing that asset's address.
    let chosen_asset: Option<String> = match req.asset.as_deref() {
        Some(raw) if !raw.trim().is_empty() => {
            let effective = chosen_gateway
                .clone()
                .unwrap_or_else(|| current_gateway.trim().to_ascii_lowercase());
            if GatewayId::from_str(&effective) == Some(GatewayId::Crypto) {
                let asset = miraclepay_gateways::crypto::normalize_asset(raw).ok_or_else(|| {
                    ApiError::BadRequest(format!("unsupported crypto asset: {}", raw.trim()))
                })?;
                let all_configs = state.gateway_configs.read().await;
                if let Some(configs) = all_configs.get(&merchant_id) {
                    if configs
                        .iter()
                        .any(|c| c.gateway == GatewayId::Crypto && c.enabled)
                        && exposed_crypto_address(configs, &asset).is_none()
                    {
                        return Err(ApiError::BadRequest(format!(
                            "crypto asset is not configured for this merchant: {asset}"
                        )));
                    }
                }
                Some(asset)
            } else {
                None
            }
        }
        _ => None,
    };

    let mut transactions = state.transactions.write().await;
    let transaction = transactions
        .get_mut(&id)
        .ok_or_else(|| ApiError::NotFound(format!("transaction not found: {id}")))?;

    if !matches!(transaction.status, TxStatus::Pending | TxStatus::Processing) {
        return Err(ApiError::Conflict(format!(
            "transaction {id} is not pending and cannot be submitted"
        )));
    }

    if let Some(chosen) = chosen_gateway {
        transaction.gateway = chosen;
    }
    if let Some(asset) = chosen_asset {
        if !transaction.metadata.is_object() {
            transaction.metadata = json!({});
        }
        transaction.metadata["crypto_asset"] = json!(asset);
    }
    let was_pending = transaction.status == TxStatus::Pending;
    transaction.sender_number = Some(req.sender_number.trim().to_string());
    transaction.provider_trx_id = Some(req.provider_trx_id.trim().to_string());
    transaction.status = TxStatus::Processing;
    transaction.updated_at = Utc::now();
    let submitted = transaction.clone();
    drop(transactions);
    if was_pending {
        state
            .record_webhook_event(WebhookEvent {
                id: ids::webhook_event_id(),
                merchant_id: submitted.merchant_id.clone(),
                event_type: "payment.processing".to_string(),
                payload: AppState::tx_webhook_payload(&submitted, json!({})),
                created_at: Utc::now(),
            })
            .await;
    }

    Ok(Json(
        json!({ "transaction": public_transaction_view(&submitted) }),
    ))
}

/// Public checkout cancel (v0.0.9 Wave A).
///
/// `POST /api/v1/checkout/:id/cancel` — the payer abandons a
/// Pending/Processing checkout: the transaction moves to
/// `Cancelled`, `payment.cancelled` is emitted, and the response
/// carries the signed `cancel_redirect_url` when the merchant set
/// a `cancel_url` (else `null`). Terminal/completed payments are
/// a 409 — a completed payment can never be cancelled here.
pub async fn cancel_checkout(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Result<Json<Value>, ApiError> {
    let merchant_id = {
        let transactions = state.transactions.read().await;
        transactions
            .get(&id)
            .map(|tx| tx.merchant_id.clone())
            .ok_or_else(|| ApiError::NotFound(format!("transaction not found: {id}")))?
    };
    if !crate::custom_domain::visible_under_host(&state, &headers, &merchant_id).await {
        return Err(ApiError::NotFound(format!("transaction not found: {id}")));
    }
    let cancelled = state
        .transition_payment_terminal(&id, TxStatus::Cancelled, "payer_cancelled")
        .await
        .ok_or_else(|| {
            ApiError::Conflict(format!(
                "transaction {id} cannot be cancelled in its current status"
            ))
        })?;
    let secret = return_signing_secret(&state, &cancelled.merchant_id).await;
    let cancel_redirect_url = cancelled
        .cancel_url
        .as_deref()
        .map(|url| signed_result_url(url, &secret, &cancelled.id, "cancelled"));
    Ok(Json(json!({
        "transaction": public_transaction_view(&cancelled),
        "status": "cancelled",
        "cancel_redirect_url": cancel_redirect_url,
    })))
}

/// Public checkout proof submission (Challenge Wave 4).
///
/// `POST /api/v1/checkout/:id/proof` — the payer attaches a payment
/// slip / screenshot reference to a transaction that is still
/// `Pending` or `Processing` (the SMS-failure fallback: proof can
/// arrive before or after the TrxID form is submitted). Mirrors the
/// dispute evidence-file contract (`disputes::add_evidence_file`):
/// the body is `{name, url}`, the platform stores the REFERENCE
/// (an HTTPS URL to a hosted file), never the bytes, and the same
/// validation rules apply — name 1..=200 chars, URL must be an
/// `https://` URL of at most 2000 chars (a non-HTTPS URL is the
/// wrong type and an over-long name/URL is oversize; both are
/// `400`). Any other status is `409 Conflict`.
///
/// Same public access model as `checkout_details` / `submit_checkout`
/// (no auth; the transaction id is the capability). The stored refs
/// ride on the transaction itself (`proof_files` +
/// `proof_submitted_at`), so owner-side transaction detail/list
/// responses expose proof presence and file names to the merchant.
pub async fn submit_proof(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
    ApiJson(req): ApiJson<ProofFileReq>,
) -> Result<Json<Value>, ApiError> {
    if req.name.trim().is_empty() || req.name.chars().count() > 200 {
        return Err(ApiError::BadRequest(
            "proof file name must be 1..=200 characters".to_string(),
        ));
    }
    if !req.url.starts_with("https://") || req.url.len() > 2_000 {
        return Err(ApiError::BadRequest(
            "proof file url must be an https URL of at most 2000 characters".to_string(),
        ));
    }
    // v0.0.8 W5: custom-host scoping, checked before any mutation.
    {
        let transactions = state.transactions.read().await;
        let merchant_id = transactions
            .get(&id)
            .map(|tx| tx.merchant_id.clone())
            .ok_or_else(|| ApiError::NotFound(format!("transaction not found: {id}")))?;
        if !crate::custom_domain::visible_under_host(&state, &headers, &merchant_id).await {
            return Err(ApiError::NotFound(format!("transaction not found: {id}")));
        }
    }
    let now = Utc::now();
    let mut transactions = state.transactions.write().await;
    let transaction = transactions
        .get_mut(&id)
        .ok_or_else(|| ApiError::NotFound(format!("transaction not found: {id}")))?;
    if !matches!(transaction.status, TxStatus::Pending | TxStatus::Processing) {
        return Err(ApiError::Conflict(format!(
            "transaction {id} is {:?} and cannot accept proof",
            transaction.status
        )));
    }
    transaction
        .proof_files
        .push(miraclepay_domain::transaction::ProofFile {
            name: req.name.trim().to_string(),
            url: req.url.clone(),
            added_at: now,
        });
    transaction.proof_submitted_at = Some(now);
    transaction.updated_at = now;
    Ok(Json(json!({
        "transaction": public_transaction_view(transaction),
        "has_proof": true,
        "proof_file_names": transaction.proof_files.iter().map(|f| f.name.clone()).collect::<Vec<_>>(),
        "proof_submitted_at": transaction.proof_submitted_at,
    })))
}
