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
    /// Amount in the currency's minor unit.
    pub amount_minor: i64,
    /// ISO 4217 currency code; defaults to `"BDT"`.
    #[serde(default)]
    pub currency: Option<String>,
    /// Customer's email address, when known.
    pub customer_email: Option<String>,
    /// Customer's phone number, when known.
    pub customer_phone: Option<String>,
    /// Caller's own reference for this charge.
    pub reference: Option<String>,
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
fn charge_view(tx: &Transaction) -> Value {
    json!({
        "id": tx.id,
        "status": tx.status,
        "checkout_url": format!("/checkout/{}", tx.id),
        "amount_minor": tx.amount.amount_minor,
        "currency": tx.amount.currency.code(),
        "gateway": tx.gateway,
        "merchant_id": tx.merchant_id,
        "reference": tx.reference,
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
    let (_, body) = create_payment(
        Some(auth),
        HeaderMap::new(),
        State(state),
        ApiJson(CreatePaymentReq {
            merchant_id: req.merchant_id,
            gateway: req.gateway,
            amount_minor: req.amount_minor,
            currency: req.currency.unwrap_or_else(|| "BDT".to_string()),
            customer_email: req.customer_email,
            customer_phone: req.customer_phone,
            reference: req.reference,
        }),
    )
    .await?;
    let tx: Transaction = serde_json::from_value(body["transaction"].clone())
        .map_err(|error| ApiError::Internal(format!("charge transaction shape: {error}")))?;
    Ok((StatusCode::CREATED, Json(charge_view(&tx))))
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
    Ok(Json(charge_view(&tx)))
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
