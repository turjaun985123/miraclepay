//! Charges façade (Challenge Wave 6) — the PipraPay-style simple
//! flow: create a charge, send the payer to its `checkout_url`,
//! then read the charge back (or refund it) by id.
//!
//! A charge *is* a payment transaction under the hood: creation
//! delegates to [`payments::create_payment`], reads are owner-scoped
//! reads of the stored transaction, and refunds delegate to
//! [`transactions::create_refund`]. The façade only changes the
//! shape of the conversation — one call in, a flat charge object
//! out — never the payment semantics.
//!
//! Endpoints (mounted by the router):
//!
//! * `POST /charges` — JWT or a `PaymentsWrite` API key.
//! * `GET /charges/:id` — JWT or a `PaymentsRead` API key,
//!   owner-scoped.
//! * `POST /charges/:id/refund` — JWT or a `RefundsWrite` API key,
//!   owner-scoped.

use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};

use miraclepay_domain::api_key::ApiScope;
use miraclepay_domain::transaction::Transaction;

use crate::auth_middleware::AuthUser;
use crate::dto::{ApiError, ApiJson};
use crate::key_auth::resolve_caller;
use crate::state::AppState;

use super::payments::{create_payment, CreatePaymentReq};
use super::transactions::{create_refund, RefundReq};

/// Body of `POST /charges`.
#[derive(Debug, Clone, Deserialize)]
pub struct CreateChargeReq {
    /// Merchant the charge is collected for. Must belong to the
    /// caller (or be the API key's merchant).
    pub merchant_id: String,
    /// Gateway identifier, e.g. `"bkash"`.
    pub gateway: String,
    /// Amount in the currency's minor unit. Optional when the V2
    /// `amount` string is supplied instead (v0.0.9 Wave A).
    #[serde(default)]
    pub amount_minor: Option<i64>,
    /// V2 compat (v0.0.9 Wave A): decimal amount as a string
    /// (`"100.00"`) or number, in major units. Converted to minor
    /// units (2 decimal places); `amount_minor` wins when both set.
    #[serde(default)]
    pub amount: Option<Value>,
    /// ISO 4217 currency code; defaults to `"BDT"`.
    #[serde(default)]
    pub currency: Option<String>,
    /// Customer's name, when known (v0.0.9 Wave A).
    #[serde(default)]
    pub customer_name: Option<String>,
    /// V2/V3 alias for `customer_name`.
    #[serde(default)]
    pub full_name: Option<String>,
    /// Customer's email address, when known.
    pub customer_email: Option<String>,
    /// Customer's phone number, when known.
    pub customer_phone: Option<String>,
    /// V2 compat (v0.0.9 Wave A): email-or-mobile in one field;
    /// mapped to email when it contains `@`, else to phone.
    /// Explicit customer_email/customer_phone win.
    #[serde(default)]
    pub email_mobile: Option<String>,
    /// Caller's own reference for this charge.
    pub reference: Option<String>,
    /// Caller metadata JSON object, size-capped (v0.0.9 Wave A).
    #[serde(default)]
    pub metadata: Option<Value>,
    /// Redirect target after checkout completion (v0.0.9 Wave A).
    #[serde(default)]
    pub return_url: Option<String>,
    /// V2 alias for `return_url`.
    #[serde(default)]
    pub redirect_url: Option<String>,
    /// Redirect target for the checkout cancel path (v0.0.9).
    #[serde(default)]
    pub cancel_url: Option<String>,
    /// Per-payment webhook URL (v0.0.9 Wave A).
    #[serde(default)]
    pub webhook_url: Option<String>,
}

/// Parse a V2 decimal amount (`"100.00"`, `"100"`, `100.5`) into
/// minor units. At most 2 decimal places; no sign, no exponent,
/// no thousands separators. `None` when malformed.
pub fn parse_decimal_amount_minor(value: &Value) -> Option<i64> {
    let text = match value {
        Value::String(text) => text.trim().to_string(),
        Value::Number(number) => number.to_string(),
        _ => return None,
    };
    if text.is_empty() || text.starts_with(['-', '+']) {
        return None;
    }
    let (whole, fraction) = match text.split_once('.') {
        Some((whole, fraction)) => (whole, fraction),
        None => (text.as_str(), ""),
    };
    if whole.is_empty()
        || !whole.chars().all(|c| c.is_ascii_digit())
        || fraction.len() > 2
        || !fraction.chars().all(|c| c.is_ascii_digit())
    {
        return None;
    }
    let whole: i64 = whole.parse().ok()?;
    let fraction_minor: i64 = match fraction.len() {
        0 => 0,
        1 => fraction.parse::<i64>().ok()? * 10,
        _ => fraction.parse().ok()?,
    };
    whole.checked_mul(100)?.checked_add(fraction_minor)
}

/// Body of `POST /charges/:id/refund`.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct ChargeRefundReq {
    /// Amount to refund in minor units; omitted = the full
    /// remaining refundable amount.
    pub amount_minor: Option<i64>,
    /// Optional free-text reason.
    pub reason: Option<String>,
}

/// The flat charge view returned by every charges endpoint.
/// `amount_minor` is the base amount; `total_minor` is the
/// payable (base + fee - discount). `checkout_url` is absolute
/// when `PUBLIC_BASE_URL` is configured, else relative.
fn charge_view(state: &AppState, tx: &Transaction) -> Value {
    json!({
        "id": tx.id,
        "status": tx.status,
        "checkout_url": state.checkout_url(&tx.id),
        "amount_minor": tx.effective_base_minor(),
        "base_amount_minor": tx.effective_base_minor(),
        "fee_minor": tx.fee_minor,
        "discount_minor": tx.discount_minor,
        "total_minor": tx.effective_total_minor(),
        "currency": tx.amount.currency.code(),
        "gateway": tx.gateway,
        "merchant_id": tx.merchant_id,
        "customer_name": tx.customer_name,
        "customer_email": tx.customer_email,
        "customer_phone": tx.customer_phone,
        "reference": tx.reference,
        "metadata": tx.metadata,
        "return_url": tx.return_url,
        "cancel_url": tx.cancel_url,
        "webhook_url": tx.webhook_url,
        "provider_trx_id": tx.provider_trx_id,
        "created_at": tx.created_at,
    })
}

/// Whether the caller may act on a charge of `merchant_id`:
/// admins, the merchant's owner (JWT), or an API key scoped to
/// that merchant.
async fn owns_charge_merchant(
    state: &AppState,
    auth: &AuthUser,
    merchant_id: &str,
    min: u8,
) -> bool {
    crate::access::has_access(state, auth, merchant_id, min).await
}

/// Load a transaction and enforce charge ownership (404 when the
/// transaction does not exist, 403 when it is not the caller's).
async fn load_owned_charge(
    state: &AppState,
    auth: &AuthUser,
    id: &str,
) -> Result<Transaction, ApiError> {
    load_charge_at(state, auth, id, crate::access::VIEWER).await
}

async fn load_charge_at(
    state: &AppState,
    auth: &AuthUser,
    id: &str,
    min: u8,
) -> Result<Transaction, ApiError> {
    let tx = state
        .transactions
        .read()
        .await
        .get(id)
        .cloned()
        .ok_or_else(|| ApiError::NotFound(format!("charge not found: {id}")))?;
    if !owns_charge_merchant(state, auth, &tx.merchant_id, min).await {
        return Err(ApiError::Forbidden(
            "charge does not belong to the caller".to_string(),
        ));
    }
    Ok(tx)
}

/// `POST /charges` — create a charge (a payment) and return it
/// with its hosted-checkout URL. `201 Created`.
pub async fn create_charge(
    auth: Option<AuthUser>,
    headers: HeaderMap,
    State(state): State<AppState>,
    ApiJson(req): ApiJson<CreateChargeReq>,
) -> Result<(StatusCode, Json<Value>), ApiError> {
    let auth = resolve_caller(&state, auth, &headers, ApiScope::PaymentsWrite).await?;
    // V2 compat resolution (v0.0.9 Wave A).
    let amount_minor = match (req.amount_minor, &req.amount) {
        (Some(minor), _) => minor,
        (None, Some(amount)) => parse_decimal_amount_minor(amount).ok_or_else(|| {
            ApiError::CodedBadRequest(
                "invalid_amount",
                "amount must be a decimal string like \"100.00\"".to_string(),
            )
        })?,
        (None, None) => {
            return Err(ApiError::CodedBadRequest(
                "invalid_amount",
                "amount_minor or amount is required".to_string(),
            ))
        }
    };
    let (mut customer_email, mut customer_phone) = (req.customer_email, req.customer_phone);
    if let Some(email_mobile) = req
        .email_mobile
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
    {
        if email_mobile.contains('@') {
            if customer_email.is_none() {
                customer_email = Some(email_mobile.to_string());
            }
        } else if customer_phone.is_none() {
            customer_phone = Some(email_mobile.to_string());
        }
    }
    let (_, body) = create_payment(
        Some(auth),
        HeaderMap::new(),
        State(state.clone()),
        ApiJson(CreatePaymentReq {
            merchant_id: req.merchant_id,
            gateway: req.gateway,
            amount_minor,
            currency: req.currency.unwrap_or_else(|| "BDT".to_string()),
            customer_name: req.customer_name.or(req.full_name),
            customer_email,
            customer_phone,
            reference: req.reference,
            metadata: req.metadata,
            return_url: req.return_url.or(req.redirect_url),
            cancel_url: req.cancel_url,
            webhook_url: req.webhook_url,
        }),
    )
    .await?;
    let tx: Transaction = serde_json::from_value(body["transaction"].clone())
        .map_err(|error| ApiError::Internal(format!("charge transaction shape: {error}")))?;
    Ok((StatusCode::CREATED, Json(charge_view(&state, &tx))))
}

/// `GET /charges/:id` — read one of the caller's charges back,
/// including its current status.
pub async fn get_charge(
    auth: Option<AuthUser>,
    headers: HeaderMap,
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<Value>, ApiError> {
    let auth = resolve_caller(&state, auth, &headers, ApiScope::PaymentsRead).await?;
    let tx = load_owned_charge(&state, &auth, &id).await?;
    Ok(Json(charge_view(&state, &tx)))
}

/// `POST /charges/:id/refund` — refund (part of) a charge through
/// the platform refund flow. The refund record is returned with
/// `201 Created`, exactly as `POST /transactions/:id/refunds`
/// returns it.
pub async fn refund_charge(
    auth: Option<AuthUser>,
    headers: HeaderMap,
    State(state): State<AppState>,
    Path(id): Path<String>,
    ApiJson(req): ApiJson<ChargeRefundReq>,
) -> Result<(StatusCode, Json<Value>), ApiError> {
    let auth = resolve_caller(&state, auth, &headers, ApiScope::RefundsWrite).await?;
    let tx = load_charge_at(&state, &auth, &id, crate::access::STAFF).await?;
    // Delegate with the caller re-scoped to the charge's merchant,
    // so the refund handler's merchant-scope ownership rule applies
    // to the ownership verdict already reached above (JWT owners
    // carry no merchant scope on their token).
    let scoped = AuthUser {
        merchant_id: Some(tx.merchant_id.clone()),
        ..auth
    };
    create_refund(
        Some(scoped),
        HeaderMap::new(),
        State(state),
        Path(id),
        ApiJson(RefundReq {
            amount_minor: req.amount_minor,
            reason: req.reason,
        }),
    )
    .await
}
