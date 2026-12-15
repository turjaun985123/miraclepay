//! Invoice handlers for MiraclePay v0.0.1.
//!
//! Original, clean-room implementation.
//!
//! Endpoints (mounted by the API router under `/invoices`):
//!
//! - `POST /invoices` — create a draft invoice for an owned merchant.
//! - `GET /invoices` — list invoices of the caller's merchants,
//!   optionally filtered by `merchant_id` and/or `status`.
//! - `GET /invoices/{id}` — fetch one invoice of the caller's merchants.
//! - `POST /invoices/{id}/send` — move a draft invoice to `sent` and
//!   queue an email notification for the customer.
//! - `POST /invoices/{id}/pay` — **public** (no authentication): pay a
//!   `sent` or `overdue` invoice, creating a processing transaction and
//!   marking the invoice paid.
//! - `POST /invoices/{id}/cancel` — cancel an invoice that has not been
//!   paid.
//! - `GET /invoices/public/{token}` — **public** (v0.0.9 Wave C):
//!   payer-safe view of the invoice behind its tokenised pay link.
//! - `POST /invoices/public/{token}/pay` — **public**: pay through
//!   the pay link (same semantics as `POST /invoices/{id}/pay`).
//!
//! Every invoice carries an unguessable `pay_token` minted at
//! creation; the send email and the PDF embed the absolute public
//! pay URL built from it, so a customer can pay without an
//! account and without knowing the invoice id.
//!
//! All amounts are integer minor units. An invoice's total is never
//! stored as a separate field: it is always derived from the line
//! items, discount and tax rate through [`Invoice::total`], so a
//! response can never disagree with the invoice it describes.

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use chrono::{Duration, Utc};
use serde::{Deserialize, Serialize};

use miraclepay_domain::ids::{invoice_id, new_id, transaction_id};
use miraclepay_domain::invoice::{new_pay_token, Invoice, InvoiceItem, InvoiceStatus};
use miraclepay_domain::money::Currency;
use miraclepay_domain::notification::{invoice_pay_link_body, Notification, NotificationChannel};
use miraclepay_domain::transaction::{Transaction, TxStatus};

use axum::http::HeaderMap;
use miraclepay_domain::api_key::ApiScope;

use crate::auth_middleware::AuthUser;
use crate::dto::{ApiError, ApiJson, ApiQuery};
use crate::key_auth::authenticate_api_key;
use crate::state::AppState;

/// Challenge Wave 6 — API-key scope wiring for invoices.
///
/// Write operations (`create`, `send`, `cancel`, and an
/// authenticated `pay`) accept a JWT **or** an API key carrying
/// [`ApiScope::InvoicesWrite`]. Reads (`list`, `get`, PDF) accept a
/// JWT or a key carrying [`ApiScope::PaymentsRead`] **or**
/// `InvoicesWrite` — a merchant's invoice-integration key should be
/// able to read back what it created, and a payments-read key is
/// the platform's general read credential. `pay` additionally
/// remains public when *no* credential is presented at all: the
/// payer is the merchant's customer, who has no platform account
/// (the same access model as the hosted checkout submit).
async fn resolve_invoice_caller(
    state: &AppState,
    auth: Option<AuthUser>,
    headers: &HeaderMap,
    write: bool,
) -> Result<AuthUser, ApiError> {
    if let Some(user) = auth {
        return Ok(user);
    }
    if write {
        return authenticate_api_key(state, headers, ApiScope::InvoicesWrite).await;
    }
    match authenticate_api_key(state, headers, ApiScope::PaymentsRead).await {
        Ok(user) => Ok(user),
        Err(ApiError::Forbidden(_)) => {
            authenticate_api_key(state, headers, ApiScope::InvoicesWrite).await
        }
        Err(other) => Err(other),
    }
}

// ---------------------------------------------------------------------------
// Request / response payloads
// ---------------------------------------------------------------------------

/// Body of `POST /invoices`.
#[derive(Debug, Clone, Deserialize)]
pub struct CreateInvoiceRequest {
    /// Merchant issuing the invoice. Must belong to the caller.
    pub merchant_id: String,
    /// Name of the customer being billed.
    pub customer_name: String,
    /// Email address of the customer being billed.
    pub customer_email: String,
    /// Line items making up the invoice. Must not be empty.
    pub items: Vec<InvoiceItem>,
    /// Tax rate in basis points (`10_000` = 100%), applied to the
    /// subtotal after the discount.
    pub tax_bps: u32,
    /// Flat discount in minor units, subtracted before tax.
    pub discount_minor: i64,
    /// ISO 4217 currency code, e.g. `"BDT"`.
    pub currency: String,
    /// Days from creation until payment is due. `None` (or omitted)
    /// means the invoice has no due date.
    pub due_days: Option<i64>,
}

/// Query parameters of `GET /invoices`.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct ListInvoicesQuery {
    /// Restrict the result to a single merchant.
    pub merchant_id: Option<String>,
    /// Restrict the result to a single lifecycle status, spelled as in
    /// the domain type: `draft`, `sent`, `paid`, `overdue`,
    /// `cancelled` or `void`.
    pub status: Option<String>,
    /// Wave 11: optional 1-based page number (see `pagination`).
    pub page: Option<u32>,
    /// Wave 11: optional page size (clamped to 1..=100).
    pub per_page: Option<u32>,
}

/// Body of `POST /invoices/{id}/pay`.
#[derive(Debug, Clone, Deserialize)]
pub struct PayInvoiceRequest {
    /// Gateway the customer pays through, e.g. `"bkash"`.
    pub gateway: String,
    /// Number the payment was sent from, for sender-verified gateways.
    pub sender_number: Option<String>,
}

/// An [`Invoice`] together with its computed amounts.
///
/// The invoice itself is flattened into the response, so every field of
/// the stored invoice is present alongside `subtotal_minor`,
/// `tax_minor` and `total_minor`.
#[derive(Debug, Clone, Serialize)]
pub struct InvoiceView {
    /// The stored invoice, flattened into the response object.
    #[serde(flatten)]
    pub invoice: Invoice,
    /// Sum of the line items, in minor units, before discount and tax.
    pub subtotal_minor: i64,
    /// Tax owed, in minor units.
    pub tax_minor: i64,
    /// Grand total payable, in minor units.
    pub total_minor: i64,
    /// Grand total payable, formatted for display, e.g. `"BDT 2,300.00"`.
    pub total_display: String,
    /// Platform-relative public pay-link path for this invoice
    /// (v0.0.9 Wave C), e.g.
    /// `"/api/v1/invoices/public/invpay_…"`. `None` only for a
    /// pre-Wave-C record whose token has not been backfilled yet
    /// (the send path backfills it).
    pub pay_url_path: Option<String>,
}

impl From<&Invoice> for InvoiceView {
    fn from(invoice: &Invoice) -> Self {
        Self {
            invoice: invoice.clone(),
            subtotal_minor: invoice.subtotal_minor(),
            tax_minor: invoice.tax_minor(),
            total_minor: invoice.total_minor(),
            total_display: invoice.total().format_display(),
            pay_url_path: pay_url_path(invoice),
        }
    }
}

impl From<Invoice> for InvoiceView {
    fn from(invoice: Invoice) -> Self {
        InvoiceView::from(&invoice)
    }
}

/// Body returned by a successful `POST /invoices/{id}/pay`.
#[derive(Debug, Clone, Serialize)]
pub struct PayInvoiceResponse {
    /// Identifier of the transaction created for this payment.
    pub transaction_id: String,
    /// Identifier of the invoice that was paid.
    pub invoice_id: String,
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/// Parse a `status` query value into an [`InvoiceStatus`].
fn parse_status(raw: &str) -> Result<InvoiceStatus, ApiError> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "draft" => Ok(InvoiceStatus::Draft),
        "sent" => Ok(InvoiceStatus::Sent),
        "paid" => Ok(InvoiceStatus::Paid),
        "overdue" => Ok(InvoiceStatus::Overdue),
        "cancelled" => Ok(InvoiceStatus::Cancelled),
        "void" => Ok(InvoiceStatus::Void),
        other => Err(ApiError::BadRequest(format!(
            "unknown invoice status: {other}"
        ))),
    }
}

/// Fail unless `merchant_id` names a merchant owned by `auth`.
///
/// A merchant that does not exist is `404`; one that exists but belongs
/// to another user is `403`, so a caller can never act on — or probe
/// through — somebody else's merchant by guessing its id here.
async fn ensure_merchant_owned(
    state: &AppState,
    auth: &AuthUser,
    merchant_id: &str,
) -> Result<(), ApiError> {
    ensure_merchant_access(state, auth, merchant_id, crate::access::VIEWER).await
}

/// v0.0.9 Wave B: viewer reads invoices, staff creates/sends/cancels.
async fn ensure_merchant_access(
    state: &AppState,
    auth: &AuthUser,
    merchant_id: &str,
    min: u8,
) -> Result<(), ApiError> {
    if !state.merchants.read().await.contains_key(merchant_id) {
        return Err(ApiError::NotFound(format!(
            "merchant not found: {merchant_id}"
        )));
    }
    if !crate::access::has_access(state, auth, merchant_id, min).await {
        return Err(ApiError::Forbidden(
            "merchant does not belong to the authenticated user".to_string(),
        ));
    }
    Ok(())
}

/// Whether `merchant_id` names a merchant owned by `auth`.
async fn merchant_is_owned(state: &AppState, auth: &AuthUser, merchant_id: &str) -> bool {
    crate::access::has_access(state, auth, merchant_id, crate::access::VIEWER).await
}

/// Fetch the invoice `id` and check that it belongs to one of the
/// caller's merchants.
///
/// A missing invoice is `404`. An invoice whose merchant belongs to
/// another user is also reported as `404`, so invoice ids cannot be
/// used to probe other merchants' billing.
async fn load_owned_invoice(
    state: &AppState,
    auth: &AuthUser,
    id: &str,
) -> Result<Invoice, ApiError> {
    let invoice = {
        let invoices = state.invoices.read().await;
        invoices
            .get(id)
            .cloned()
            .ok_or_else(|| ApiError::NotFound(format!("invoice not found: {id}")))?
    };
    if !merchant_is_owned(state, auth, &invoice.merchant_id).await {
        return Err(ApiError::NotFound(format!("invoice not found: {id}")));
    }
    Ok(invoice)
}

/// Like [`load_owned_invoice`] but operate-level (staff+):
/// sending/cancelling an invoice is a write, viewers are read-only.
async fn load_invoice_for_write(
    state: &AppState,
    auth: &AuthUser,
    id: &str,
) -> Result<Invoice, ApiError> {
    let invoice = load_owned_invoice(state, auth, id).await?;
    if !crate::access::has_access(state, auth, &invoice.merchant_id, crate::access::STAFF).await {
        return Err(ApiError::Forbidden(
            "viewers cannot modify invoices".to_string(),
        ));
    }
    Ok(invoice)
}

/// Short, human-facing suffix for an invoice number: the last eight
/// characters of the generated id, upper-cased.
fn short_suffix(id: &str) -> String {
    let tail: String = id
        .chars()
        .rev()
        .take(8)
        .collect::<String>()
        .chars()
        .rev()
        .collect();
    tail.to_ascii_uppercase()
}

/// Platform-relative public pay-link path for `invoice`, when it
/// carries a pay token.
fn pay_url_path(invoice: &Invoice) -> Option<String> {
    if invoice.pay_token.trim().is_empty() {
        None
    } else {
        Some(format!("/api/v1/invoices/public/{}", invoice.pay_token))
    }
}

/// Absolute public pay URL for `invoice`, built from the request's
/// `Host` header (and `x-forwarded-proto` when a proxy supplies
/// it) — the same origin rule as the payment-link QR URL.
fn pay_url_from_headers(headers: &HeaderMap, invoice: &Invoice) -> Option<String> {
    let path = pay_url_path(invoice)?;
    let host = headers
        .get(axum::http::header::HOST)
        .and_then(|value| value.to_str().ok())
        .filter(|host| !host.trim().is_empty())
        .unwrap_or("localhost:8080");
    let scheme = headers
        .get("x-forwarded-proto")
        .and_then(|value| value.to_str().ok())
        .map(|proto| proto.split(',').next().unwrap_or("http").trim())
        .filter(|proto| *proto == "http" || *proto == "https")
        .unwrap_or("http");
    Some(format!("{scheme}://{host}{path}"))
}

/// Payer-safe public view of an invoice behind its pay link
/// (v0.0.9 Wave C). Deliberately omits internal fields (invoice
/// id, merchant id, customer email, pay token itself): the payer
/// needs the number, who they are paying, the line items and the
/// total — nothing that helps probe other invoices.
#[derive(Debug, Clone, Serialize)]
pub struct PublicInvoiceView {
    /// Merchant-facing invoice number.
    pub number: String,
    /// Trading name of the merchant being paid.
    pub merchant_name: String,
    /// Name of the customer being billed.
    pub customer_name: String,
    /// Line items making up the invoice.
    pub items: Vec<InvoiceItem>,
    /// ISO 4217 currency code.
    pub currency: String,
    /// Lifecycle status (`sent`, `paid`, …).
    pub status: InvoiceStatus,
    /// Whether the invoice can be paid right now.
    pub payable: bool,
    /// When payment is due, if a due date was set.
    pub due_at: Option<chrono::DateTime<Utc>>,
    /// Sum of the line items, in minor units.
    pub subtotal_minor: i64,
    /// Tax owed, in minor units.
    pub tax_minor: i64,
    /// Grand total payable, in minor units.
    pub total_minor: i64,
    /// Grand total payable, formatted for display.
    pub total_display: String,
    /// Gateway ids the payer may choose from (the merchant's
    /// configured gateways, else every supported gateway). Ids
    /// only — never credentials or config values.
    pub gateways: Vec<String>,
}

// ---------------------------------------------------------------------------
// Handlers
// ---------------------------------------------------------------------------

/// `POST /invoices` — create a draft invoice for an owned merchant.
///
/// The invoice number is derived from the generated id
/// (`INV-<SHORT-SUFFIX>`), the status starts as
/// [`InvoiceStatus::Draft`], and the response is `201 Created` with the
/// invoice and its computed total.
pub async fn create_invoice(
    auth: Option<AuthUser>,
    headers: HeaderMap,
    State(state): State<AppState>,
    ApiJson(req): ApiJson<CreateInvoiceRequest>,
) -> Result<Response, ApiError> {
    let auth = resolve_invoice_caller(&state, auth, &headers, true).await?;
    ensure_merchant_access(&state, &auth, &req.merchant_id, crate::access::STAFF).await?;

    if req.customer_name.trim().is_empty() {
        return Err(ApiError::BadRequest(
            "customer_name must not be empty".to_string(),
        ));
    }
    let customer_email = req.customer_email.trim();
    if customer_email.is_empty() || !customer_email.contains('@') {
        return Err(ApiError::BadRequest(
            "customer_email must be a valid email address".to_string(),
        ));
    }
    if req.items.is_empty() {
        return Err(ApiError::BadRequest(
            "items must contain at least one line item".to_string(),
        ));
    }
    if req.discount_minor < 0 {
        return Err(ApiError::BadRequest(
            "discount_minor must not be negative".to_string(),
        ));
    }
    let currency = Currency::from_code(&req.currency)
        .ok_or_else(|| ApiError::BadRequest(format!("unsupported currency: {}", req.currency)))?;

    let now = Utc::now();
    let id = invoice_id();
    let number = format!("INV-{}", short_suffix(&id));
    let invoice = Invoice {
        id: id.clone(),
        merchant_id: req.merchant_id.clone(),
        number,
        customer_name: req.customer_name.trim().to_string(),
        customer_email: customer_email.to_string(),
        items: req.items,
        currency,
        tax_bps: req.tax_bps,
        discount_minor: req.discount_minor,
        status: InvoiceStatus::Draft,
        due_at: req.due_days.map(|days| now + Duration::days(days)),
        paid_transaction_id: None,
        pay_token: new_pay_token(),
        created_at: now,
    };

    let view = InvoiceView::from(&invoice);
    state
        .invoices
        .write()
        .await
        .insert(invoice.id.clone(), invoice);

    Ok((StatusCode::CREATED, Json(view)).into_response())
}

/// `GET /invoices` — list the caller's invoices.
///
/// Only invoices belonging to merchants owned by the caller are ever
/// returned. The optional `merchant_id` and `status` query parameters
/// narrow the result further.
pub async fn list_invoices(
    auth: Option<AuthUser>,
    headers: HeaderMap,
    State(state): State<AppState>,
    ApiQuery(query): ApiQuery<ListInvoicesQuery>,
) -> Result<Response, ApiError> {
    let auth = resolve_invoice_caller(&state, auth, &headers, false).await?;
    let status_filter = match query.status.as_deref() {
        Some(raw) => Some(parse_status(raw)?),
        None => None,
    };
    if let Some(merchant_id) = query.merchant_id.as_deref() {
        ensure_merchant_owned(&state, &auth, merchant_id).await?;
    }

    // Snapshot the caller's merchant ids first, so no lock is held
    // while the invoice map is scanned.
    let owned_merchant_ids: Vec<String> =
        crate::access::accessible_merchant_ids(&state, &auth, crate::access::VIEWER)
            .await
            .into_iter()
            .collect();

    let invoices = state.invoices.read().await;
    let mut views: Vec<InvoiceView> = invoices
        .values()
        .filter(|invoice| owned_merchant_ids.contains(&invoice.merchant_id))
        .filter(|invoice| {
            query
                .merchant_id
                .as_deref()
                .map(|merchant_id| invoice.merchant_id == merchant_id)
                .unwrap_or(true)
        })
        .filter(|invoice| {
            status_filter
                .map(|status| invoice.status == status)
                .unwrap_or(true)
        })
        .map(InvoiceView::from)
        .collect();
    // Newest first; the id tie-break keeps the order deterministic.
    views.sort_by(|a, b| {
        b.invoice
            .created_at
            .cmp(&a.invoice.created_at)
            .then_with(|| a.invoice.id.cmp(&b.invoice.id))
    });
    let views = crate::pagination::apply_page(views, query.page, query.per_page);

    Ok(Json(views).into_response())
}

/// `GET /invoices/{id}/pdf` — download the invoice as a PDF
/// (Wave 14). Owner-scoped exactly like [`get_invoice`]; the PDF is
/// rendered by `miraclepay_domain::invoice_pdf`.
pub async fn get_invoice_pdf(
    auth: Option<AuthUser>,
    headers: HeaderMap,
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Response, ApiError> {
    let auth = resolve_invoice_caller(&state, auth, &headers, false).await?;
    let invoice = load_owned_invoice(&state, &auth, &id).await?;
    // v0.0.9 Wave C: the PDF carries the tokenised pay link, so a
    // forwarded printout still has a way to pay.
    let pay_url = pay_url_from_headers(&headers, &invoice);
    let pdf = miraclepay_domain::invoice_pdf::render_invoice_pdf_with_pay_url(
        &invoice,
        pay_url.as_deref(),
    );
    let filename = format!("{}.pdf", invoice.number);
    Ok((
        StatusCode::OK,
        [
            (
                axum::http::header::CONTENT_TYPE,
                "application/pdf".to_string(),
            ),
            (
                axum::http::header::CONTENT_DISPOSITION,
                format!("attachment; filename=\"{filename}\""),
            ),
        ],
        pdf,
    )
        .into_response())
}

/// `GET /invoices/{id}` — fetch one of the caller's invoices.
pub async fn get_invoice(
    auth: Option<AuthUser>,
    headers: HeaderMap,
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Response, ApiError> {
    let auth = resolve_invoice_caller(&state, auth, &headers, false).await?;
    let invoice = load_owned_invoice(&state, &auth, &id).await?;
    Ok(Json(InvoiceView::from(&invoice)).into_response())
}

/// `POST /invoices/{id}/send` — issue a draft invoice to its customer.
///
/// Only a [`InvoiceStatus::Draft`] invoice can be sent; sending one in
/// any other state is a `409 Conflict`. On success the invoice moves to
/// [`InvoiceStatus::Sent`] and an email [`Notification`] built with
/// [`invoice_sent_body`] is queued for the customer.
pub async fn send_invoice(
    auth: Option<AuthUser>,
    headers: HeaderMap,
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Response, ApiError> {
    let request_headers = headers.clone();
    let auth = resolve_invoice_caller(&state, auth, &headers, true).await?;
    // Check ownership + operate role before mutating anything.
    load_invoice_for_write(&state, &auth, &id).await?;

    let sent = {
        let mut invoices = state.invoices.write().await;
        let invoice = invoices
            .get_mut(&id)
            .ok_or_else(|| ApiError::NotFound(format!("invoice not found: {id}")))?;
        if invoice.status != InvoiceStatus::Draft {
            return Err(ApiError::Conflict(format!(
                "invoice {} cannot be sent from status {:?}",
                invoice.number, invoice.status
            )));
        }
        invoice.status = InvoiceStatus::Sent;
        // v0.0.9 Wave C: backfill the pay-link token on records
        // persisted before it existed, so the email below always
        // carries a working pay URL.
        if invoice.pay_token.trim().is_empty() {
            invoice.pay_token = new_pay_token();
        }
        invoice.clone()
    };

    let mut notification = Notification::new(
        new_id("ntf"),
        Some(sent.merchant_id.clone()),
        NotificationChannel::Email,
        sent.customer_email.clone(),
        Some(format!("Invoice {}", sent.number)),
        // v0.0.9 Wave C: the customer email carries the tokenised
        // public pay link (absolute URL from the request origin).
        invoice_pay_link_body(
            &sent.number,
            &sent.total().format_display(),
            pay_url_from_headers(&request_headers, &sent)
                .as_deref()
                .unwrap_or_default(),
        ),
    );
    notification.kind = Some("invoice.sent".to_string());
    state.notifications.write().await.push(notification);
    // v0.0.9 Wave B: auto-dispatch now when SMTP is configured;
    // otherwise the mail stays queued with an honest
    // `smtp_not_configured` note for the scheduler.
    crate::notify::dispatch_notifications(&state).await;

    Ok(Json(InvoiceView::from(&sent)).into_response())
}

/// `POST /invoices/{id}/pay` — pay an invoice. **Public**: no
/// authentication is required, because the payer is the customer, who
/// has no platform account.
///
/// Only a [`InvoiceStatus::Sent`] or [`InvoiceStatus::Overdue`] invoice
/// can be paid; anything else is a `409 Conflict`. A transaction for
/// the invoice total is created in
/// [`TxStatus::Processing`], the invoice is marked
/// [`InvoiceStatus::Paid`] with `paid_transaction_id` pointing at that
/// transaction, and the transaction id is returned.
pub async fn pay_invoice(
    auth: Option<AuthUser>,
    headers: HeaderMap,
    State(state): State<AppState>,
    Path(id): Path<String>,
    ApiJson(req): ApiJson<PayInvoiceRequest>,
) -> Result<Response, ApiError> {
    // Challenge Wave 6: a presented credential must resolve with
    // InvoicesWrite (key) or be a valid JWT; with no credential at
    // all the endpoint stays public for the payer (see
    // `resolve_invoice_caller`).
    let credential_presented = headers.contains_key("x-api-key")
        || headers.contains_key(axum::http::header::AUTHORIZATION);
    if credential_presented {
        resolve_invoice_caller(&state, auth, &headers, true).await?;
    }
    pay_invoice_by_id(&state, &id, &req).await
}

/// Shared invoice-payment core behind `POST /invoices/{id}/pay`
/// and the public pay-link `POST /invoices/public/{token}/pay`
/// (v0.0.9 Wave C): identical status rules, transaction shape and
/// conflict semantics whichever address the payer used.
async fn pay_invoice_by_id(
    state: &AppState,
    id: &str,
    req: &PayInvoiceRequest,
) -> Result<Response, ApiError> {
    if req.gateway.trim().is_empty() {
        return Err(ApiError::BadRequest(
            "gateway must not be empty".to_string(),
        ));
    }

    let invoice = {
        let invoices = state.invoices.read().await;
        invoices
            .get(id)
            .cloned()
            .ok_or_else(|| ApiError::NotFound(format!("invoice not found: {id}")))?
    };
    if !matches!(invoice.status, InvoiceStatus::Sent | InvoiceStatus::Overdue) {
        return Err(ApiError::Conflict(format!(
            "invoice {} cannot be paid from status {:?}",
            invoice.number, invoice.status
        )));
    }

    // v0.0.9 Wave A: per-gateway fee/limits on the invoice total.
    // Base is grossed up by the invoice discount so the invariant
    // total = base + fee - discount holds with discount recorded.
    let invoice_total = invoice.total();
    let gateway_config = match miraclepay_gateways::types::GatewayId::from_str(&req.gateway) {
        Some(gateway_id) => {
            super::payments::gateway_config_for(&state, &invoice.merchant_id, gateway_id).await
        }
        None => None,
    };
    super::payments::check_gateway_limits(
        gateway_config.as_ref(),
        req.gateway.trim(),
        invoice_total.amount_minor,
    )?;
    let fee_minor = gateway_config
        .as_ref()
        .map(|config| config.fee_for(invoice_total.amount_minor))
        .unwrap_or(0);
    let total_minor = invoice_total.amount_minor.saturating_add(fee_minor);
    let now = Utc::now();
    let transaction = Transaction {
        id: transaction_id(),
        merchant_id: invoice.merchant_id.clone(),
        gateway: req.gateway.trim().to_string(),
        amount: miraclepay_domain::money::Money::new(total_minor, invoice_total.currency),
        status: TxStatus::Processing,
        customer_name: Some(invoice.customer_name.clone()),
        customer_email: Some(invoice.customer_email.clone()),
        customer_phone: None,
        provider_trx_id: None,
        sender_number: req.sender_number.clone(),
        reference: Some(invoice.number.clone()),
        metadata: serde_json::json!({
            "invoice_id": invoice.id,
            "invoice_number": invoice.number,
        }),
        base_amount_minor: invoice_total.amount_minor + invoice.discount_minor,
        fee_minor,
        discount_minor: invoice.discount_minor,
        total_minor,
        return_url: None,
        cancel_url: None,
        webhook_url: None,
        proof_files: Vec::new(),
        proof_submitted_at: None,
        created_at: now,
        updated_at: now,
    };
    let transaction_id = transaction.id.clone();
    let transaction_for_event = transaction.clone();
    state
        .transactions
        .write()
        .await
        .insert(transaction.id.clone(), transaction);

    // Re-check under the write lock: the invoice may have been paid or
    // cancelled by a concurrent request since the read above. If it is
    // no longer payable, the transaction just created stays on record
    // for reconciliation and the caller still gets the conflict.
    {
        let mut invoices = state.invoices.write().await;
        let stored = invoices
            .get_mut(id)
            .ok_or_else(|| ApiError::NotFound(format!("invoice not found: {id}")))?;
        if !matches!(stored.status, InvoiceStatus::Sent | InvoiceStatus::Overdue) {
            return Err(ApiError::Conflict(format!(
                "invoice {} cannot be paid from status {:?}",
                stored.number, stored.status
            )));
        }
        stored.status = InvoiceStatus::Paid;
        stored.paid_transaction_id = Some(transaction_id.clone());
    }

    // v0.0.9 Wave A: invoice.paid (+ payment.processing) events.
    for event_type in ["payment.processing", "invoice.paid"] {
        state
            .record_webhook_event(miraclepay_domain::webhook::WebhookEvent {
                id: miraclepay_domain::ids::webhook_event_id(),
                merchant_id: invoice.merchant_id.clone(),
                event_type: event_type.to_string(),
                payload: AppState::tx_webhook_payload(
                    &transaction_for_event,
                    serde_json::json!({
                        "invoice_id": invoice.id,
                        "invoice_number": invoice.number,
                    }),
                ),
                created_at: Utc::now(),
            })
            .await;
    }

    Ok(Json(PayInvoiceResponse {
        transaction_id,
        invoice_id: id.to_string(),
    })
    .into_response())
}

/// `POST /invoices/{id}/cancel` — cancel one of the caller's invoices.
///
/// A [`InvoiceStatus::Paid`] invoice can never be cancelled (`409
/// Conflict`); it must be refunded instead. Any other invoice moves to
/// [`InvoiceStatus::Cancelled`].
pub async fn cancel_invoice(
    auth: Option<AuthUser>,
    headers: HeaderMap,
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Response, ApiError> {
    let auth = resolve_invoice_caller(&state, auth, &headers, true).await?;
    load_invoice_for_write(&state, &auth, &id).await?;

    let cancelled = {
        let mut invoices = state.invoices.write().await;
        let invoice = invoices
            .get_mut(&id)
            .ok_or_else(|| ApiError::NotFound(format!("invoice not found: {id}")))?;
        if invoice.status == InvoiceStatus::Paid {
            return Err(ApiError::Conflict(format!(
                "invoice {} has already been paid and cannot be cancelled",
                invoice.number
            )));
        }
        invoice.status = InvoiceStatus::Cancelled;
        invoice.clone()
    };

    Ok(Json(InvoiceView::from(&cancelled)).into_response())
}

/// Resolve the invoice behind a public pay-link token. An unknown
/// token — and a draft invoice, which has not been issued to the
/// customer yet — are the same `404`, so the public endpoint does
/// not reveal which tokens exist.
async fn load_invoice_by_pay_token(state: &AppState, token: &str) -> Result<Invoice, ApiError> {
    if token.trim().is_empty() {
        return Err(ApiError::NotFound("invoice link not available".to_string()));
    }
    let invoices = state.invoices.read().await;
    invoices
        .values()
        .find(|invoice| {
            !invoice.pay_token.is_empty()
                && invoice.pay_token == token
                && invoice.status != InvoiceStatus::Draft
        })
        .cloned()
        .ok_or_else(|| ApiError::NotFound("invoice link not available".to_string()))
}

/// `GET /invoices/public/{token}` — payer-safe view of the
/// invoice behind its tokenised pay link (v0.0.9 Wave C).
/// **Public**: the token is the capability.
pub async fn public_invoice(
    State(state): State<AppState>,
    Path(token): Path<String>,
) -> Result<Response, ApiError> {
    let invoice = load_invoice_by_pay_token(&state, &token).await?;
    let merchant_name = {
        let merchants = state.merchants.read().await;
        merchants
            .get(&invoice.merchant_id)
            .map(|merchant| merchant.business_name.clone())
            .unwrap_or_default()
    };
    // Same offered-gateway rule as the public payment-link view:
    // the merchant's configured gateways when any are configured,
    // else every supported gateway. Ids only.
    let registry = state.registry_for(&invoice.merchant_id);
    let configured = registry.configured_ids();
    let offered = if configured.is_empty() {
        registry.list()
    } else {
        configured
    };
    let gateways: Vec<String> = offered.iter().map(|id| id.as_str().to_string()).collect();
    Ok(Json(PublicInvoiceView {
        number: invoice.number.clone(),
        merchant_name,
        customer_name: invoice.customer_name.clone(),
        items: invoice.items.clone(),
        currency: invoice.currency.code().to_string(),
        status: invoice.status,
        payable: matches!(invoice.status, InvoiceStatus::Sent | InvoiceStatus::Overdue),
        due_at: invoice.due_at,
        subtotal_minor: invoice.subtotal_minor(),
        tax_minor: invoice.tax_minor(),
        total_minor: invoice.total_minor(),
        total_display: invoice.total().format_display(),
        gateways,
    })
    .into_response())
}

/// `POST /invoices/public/{token}/pay` — pay through the
/// tokenised pay link (v0.0.9 Wave C). **Public**: the token is
/// the capability; semantics are exactly
/// [`pay_invoice_by_id`]'s.
pub async fn pay_public_invoice(
    State(state): State<AppState>,
    Path(token): Path<String>,
    ApiJson(req): ApiJson<PayInvoiceRequest>,
) -> Result<Response, ApiError> {
    let invoice = load_invoice_by_pay_token(&state, &token).await?;
    pay_invoice_by_id(&state, &invoice.id, &req).await
}
