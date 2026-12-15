//! Transaction and refund handlers for MiraclePay v0.0.1.
//!
//! Original clean-room implementation. Axum 0.7.
//!
//! Endpoints:
//!
//! * `list_transactions` — list transactions, newest first. A
//!   non-admin caller only ever sees transactions belonging to their
//!   own merchant; an admin sees every merchant's transactions.
//! * `get_transaction` — fetch one transaction by id (owner or admin).
//! * `create_refund` — refund (part of) a completed transaction,
//!   through the same gateway that processed the payment when that
//!   gateway supports refunds, and as a locally recorded, manually
//!   processed refund when it does not.
//! * `list_refunds` — list refunds, owner-scoped like the
//!   transaction list.
//!
//! All state is held in [`crate::state::AppState`]; every handler is
//! a thin, individually callable unit over the shared domain types.

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::Json;
use chrono::Utc;
use serde::Deserialize;
use serde_json::{json, Value};

use miraclepay_domain::errors::DomainError;
use miraclepay_domain::ids::{refund_id, webhook_event_id};
use miraclepay_domain::money::Money;
use miraclepay_domain::refund::{validate_refund, Refund, RefundStatus};
use miraclepay_domain::transaction::{Transaction, TxStatus};
use miraclepay_domain::webhook::WebhookEvent;
use miraclepay_gateways::types::{GatewayError, RefundRequest};

use axum::http::HeaderMap;
use miraclepay_domain::api_key::ApiScope;

use crate::auth_middleware::AuthUser;
use crate::dto::{ApiError, ApiJson, ApiQuery};
use crate::key_auth::resolve_caller;
use crate::state::AppState;

// ---------------------------------------------------------------------------
// Query / request bodies
// ---------------------------------------------------------------------------

/// Query parameters for `list_transactions`.
#[derive(Debug, Clone, Deserialize)]
pub struct ListQ {
    /// Restrict to one merchant. Honoured for admins; for non-admin
    /// callers it can only narrow their own merchant's transactions,
    /// never widen the scope to another merchant.
    pub merchant_id: Option<String>,
    /// Restrict to one transaction status, in its serialised form
    /// (for example `"completed"` or `"partially_refunded"`).
    pub status: Option<String>,
    /// Restrict to one gateway identifier (for example `"bkash"`).
    pub gateway: Option<String>,
    /// Challenge Wave 2: free-text search — a case-insensitive
    /// substring matched against the transaction id, customer email
    /// / phone, provider transaction id, sender number and reference.
    pub q: Option<String>,
    /// Challenge Wave 2: inclusive lower bound on `created_at`.
    /// RFC 3339 timestamp, or a plain `YYYY-MM-DD` date (start of
    /// that UTC day).
    pub from: Option<String>,
    /// Challenge Wave 2: inclusive upper bound on `created_at`.
    /// RFC 3339 timestamp, or a plain `YYYY-MM-DD` date (the whole
    /// of that UTC day is included).
    pub to: Option<String>,
    /// Maximum number of transactions to return. Defaults to 50 and
    /// is capped at 200.
    pub limit: Option<usize>,
    /// Wave 11: 1-based page number. When `page` or `per_page` is
    /// supplied, paging (see `pagination::apply_page`) replaces the
    /// `limit` behaviour.
    pub page: Option<u32>,
    /// Wave 11: page size (clamped to 1..=100 by `PageQuery`).
    pub per_page: Option<u32>,
}

/// Query parameters for `list_refunds`.
#[derive(Debug, Clone, Deserialize)]
pub struct ListRefundsQuery {
    /// Restrict to one merchant, with the same owner-scoping rule as
    /// [`ListQ::merchant_id`].
    pub merchant_id: Option<String>,
}

/// Request body for `create_refund`.
#[derive(Debug, Clone, Deserialize)]
pub struct RefundReq {
    /// Amount to refund, in the transaction currency's minor unit.
    /// When omitted, the full remaining refundable amount of the
    /// transaction is refunded.
    pub amount_minor: Option<i64>,
    /// Optional free-text reason for the refund.
    pub reason: Option<String>,
}

// ---------------------------------------------------------------------------
// Ownership helpers
// ---------------------------------------------------------------------------

/// Whether the caller is a platform admin (sees every merchant).
fn is_admin(auth: &AuthUser) -> bool {
    auth.is_admin()
}

/// The merchant the caller acts for, if they are merchant-scoped.
fn caller_merchant(auth: &AuthUser) -> Option<&str> {
    auth.merchant_id.as_deref()
}

/// Whether the caller may access a record owned by `merchant_id`:
/// admins may access everything, everyone else only their own
/// merchant's records.
fn may_access(auth: &AuthUser, merchant_id: &str) -> bool {
    is_admin(auth) || caller_merchant(auth) == Some(merchant_id)
}

/// v0.0.7 (audit F1): ids of every merchant the caller owns,
/// resolved from state. Issued JWTs carry only sub/role/exp — no
/// merchant claim — so merchant scoping for JWT callers must be
/// resolved from the merchants they OWN, not from a claim that is
/// never issued. API keys carry their merchant scope directly and
/// are unaffected (their owned set is simply empty).
pub async fn owned_merchant_ids(
    state: &AppState,
    auth: &AuthUser,
) -> std::collections::HashSet<String> {
    // v0.0.9 Wave B: owned + active team memberships (viewer+).
    crate::access::accessible_merchant_ids(state, auth, crate::access::VIEWER).await
}

/// Whether the caller may access a record owned by `merchant_id`,
/// honouring both the token's merchant claim (API keys) and the
/// caller's owned merchants (JWT owners).
fn may_access_scoped(
    auth: &AuthUser,
    owned: &std::collections::HashSet<String>,
    merchant_id: &str,
) -> bool {
    may_access(auth, merchant_id) || owned.contains(merchant_id)
}

/// The effective merchant filter for a list call.
///
/// * Admin: the requested `merchant_id` filter, if any.
/// * Non-admin: always their own merchant, whatever was requested —
///   a request naming another merchant simply matches nothing,
///   because the two filters are combined by the caller.
fn effective_merchant_filter<'a>(
    auth: &'a AuthUser,
    requested: Option<&'a str>,
) -> Option<&'a str> {
    if is_admin(auth) {
        requested
    } else {
        caller_merchant(auth)
    }
}

/// Challenge Wave 2: whether `tx` contains the (already
/// lowercased, non-empty) search needle in any searchable field:
/// id, customer email / phone, provider transaction id, sender
/// number, or reference.
pub fn tx_matches_search(tx: &Transaction, needle: &str) -> bool {
    let fields = [
        Some(tx.id.as_str()),
        tx.customer_email.as_deref(),
        tx.customer_phone.as_deref(),
        tx.provider_trx_id.as_deref(),
        tx.sender_number.as_deref(),
        tx.reference.as_deref(),
    ];
    fields
        .into_iter()
        .flatten()
        .any(|field| field.to_ascii_lowercase().contains(needle))
}

/// Challenge Wave 2: parse one `from` / `to` range bound.
///
/// Accepts an RFC 3339 timestamp, or a plain `YYYY-MM-DD` date —
/// for `from` the date means the start of that UTC day, for `to`
/// the end of it (so a same-day `from`/`to` pair covers the day).
pub fn parse_range_bound(raw: &str, is_upper: bool) -> Result<chrono::DateTime<Utc>, ApiError> {
    let raw = raw.trim();
    if let Ok(parsed) = chrono::DateTime::parse_from_rfc3339(raw) {
        return Ok(parsed.with_timezone(&Utc));
    }
    if let Ok(date) = chrono::NaiveDate::parse_from_str(raw, "%Y-%m-%d") {
        let day = if is_upper {
            date + chrono::Duration::days(1)
        } else {
            date
        };
        let start = day
            .and_hms_opt(0, 0, 0)
            .ok_or_else(|| ApiError::BadRequest(format!("invalid date: {raw}")))?;
        // For an upper date bound, step back one microsecond so the
        // named day itself is fully included.
        let bound = if is_upper {
            start - chrono::Duration::microseconds(1)
        } else {
            start
        };
        return Ok(chrono::DateTime::<Utc>::from_naive_utc_and_offset(
            bound, Utc,
        ));
    }
    Err(ApiError::BadRequest(format!(
        "invalid date filter: {raw} (expected RFC 3339 or YYYY-MM-DD)"
    )))
}

/// Serialised (snake_case) form of a transaction status, used to
/// compare a status against the `status` query filter without
/// depending on the variant's `Debug` spelling.
fn status_label(status: TxStatus) -> String {
    serde_json::to_value(status)
        .ok()
        .and_then(|value| value.as_str().map(str::to_owned))
        .unwrap_or_default()
}

// ---------------------------------------------------------------------------
// Transactions
// ---------------------------------------------------------------------------

/// List transactions, newest first.
///
/// Owner-scoped: a non-admin caller only sees their own merchant's
/// transactions; an admin sees all of them and may narrow the list
/// with the `merchant_id` query parameter. The `status` and
/// `gateway` parameters filter further. At most `limit`
/// transactions are returned (default 50, maximum 200).
pub async fn list_transactions(
    auth: Option<AuthUser>,
    headers: HeaderMap,
    State(state): State<AppState>,
    ApiQuery(query): ApiQuery<ListQ>,
) -> Result<Json<Vec<Transaction>>, ApiError> {
    // Challenge Wave 6: JWT or a PaymentsRead API key.
    let auth = resolve_caller(&state, auth, &headers, ApiScope::PaymentsRead).await?;
    let owned = owned_merchant_ids(&state, &auth).await;
    let limit = match query.limit {
        None | Some(0) => 50,
        Some(limit) => limit.min(200),
    };
    let merchant_filter = effective_merchant_filter(&auth, query.merchant_id.as_deref());
    let status_filter = query
        .status
        .as_deref()
        .map(|status| status.trim().to_ascii_lowercase());
    let gateway_filter = query
        .gateway
        .as_deref()
        .map(|gateway| gateway.trim().to_ascii_lowercase());
    // Challenge Wave 2: text search + created_at range.
    let search_filter = query
        .q
        .as_deref()
        .map(|q| q.trim().to_ascii_lowercase())
        .filter(|q| !q.is_empty());
    let from_filter = match query.from.as_deref() {
        Some(raw) => Some(parse_range_bound(raw, false)?),
        None => None,
    };
    let to_filter = match query.to.as_deref() {
        Some(raw) => Some(parse_range_bound(raw, true)?),
        None => None,
    };

    let transactions = state.transactions.read().await;
    let mut items: Vec<Transaction> = transactions
        .values()
        .filter(|tx| may_access_scoped(&auth, &owned, &tx.merchant_id))
        .filter(|tx| match merchant_filter {
            Some(merchant_id) => tx.merchant_id == merchant_id,
            None => true,
        })
        // A non-admin who explicitly asked for another merchant's
        // transactions gets an empty list, not that merchant's data.
        .filter(|tx| match query.merchant_id.as_deref() {
            Some(requested) if !is_admin(&auth) => tx.merchant_id == requested,
            _ => true,
        })
        .filter(|tx| match status_filter.as_deref() {
            Some(status) => status_label(tx.status) == status,
            None => true,
        })
        .filter(|tx| match gateway_filter.as_deref() {
            Some(gateway) => tx.gateway.to_ascii_lowercase() == gateway,
            None => true,
        })
        .filter(|tx| match search_filter.as_deref() {
            Some(needle) => tx_matches_search(tx, needle),
            None => true,
        })
        .filter(|tx| match from_filter {
            Some(from) => tx.created_at >= from,
            None => true,
        })
        .filter(|tx| match to_filter {
            Some(to) => tx.created_at <= to,
            None => true,
        })
        .cloned()
        .collect();
    // Newest first.
    items.sort_by_key(|a| std::cmp::Reverse(a.created_at));
    if query.page.is_some() || query.per_page.is_some() {
        items = crate::pagination::apply_page(items, query.page, query.per_page);
    } else {
        items.truncate(limit);
    }
    Ok(Json(items))
}

/// Fetch a single transaction by id.
///
/// Only the merchant who owns the transaction, or an admin, may read
/// it; anyone else is refused with `403 Forbidden`.
pub async fn get_transaction(
    auth: Option<AuthUser>,
    headers: HeaderMap,
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<Transaction>, ApiError> {
    // Challenge Wave 6: JWT or a PaymentsRead API key.
    let auth = resolve_caller(&state, auth, &headers, ApiScope::PaymentsRead).await?;
    let owned = owned_merchant_ids(&state, &auth).await;
    let transactions = state.transactions.read().await;
    let tx = transactions
        .get(&id)
        .ok_or_else(|| ApiError::NotFound(format!("transaction {id} not found")))?;
    if !may_access_scoped(&auth, &owned, &tx.merchant_id) {
        return Err(ApiError::Forbidden("forbidden".to_string()));
    }
    Ok(Json(tx.clone()))
}

// ---------------------------------------------------------------------------
// Refunds
// ---------------------------------------------------------------------------

/// Create a refund against the transaction named in the path.
///
/// The transaction must be `Completed` or `PartiallyRefunded`;
/// refunding a transaction in any other state is a `409 Conflict`.
/// The amount defaults to the transaction's remaining refundable
/// balance and is validated with
/// [`miraclepay_domain::refund::validate_refund`] against the total
/// already refunded (refunds in `Succeeded` or `Processing` state),
/// with a validation failure reported as `400 Bad Request`.
///
/// The refund is recorded as `Pending`, then submitted to the
/// gateway that processed the transaction (looked up through the
/// merchant's gateway registry) when that gateway is registered:
///
/// * on success the refund stores the provider's refund
///   identifier and moves to `Succeeded` when the provider reports
///   a terminal status (Stripe `"succeeded"`, Razorpay
///   `"processed"`, PayPal `"COMPLETED"` — see
///   [`refund_status_for_provider`]; Challenge Wave 5 wired real
///   adapter refunds for those three gateways), or to `Processing`
///   while the provider's verdict is still in flight;
/// * when the gateway does not support refunds (or is not
///   registered / configured for the merchant) the refund stays
///   `Pending` and the response carries a `"manual processing"`
///   note, because a human must return the money out of band.
///
/// The transaction's own status is advanced to `PartiallyRefunded`,
/// or to `Refunded` when this refund covers the full remaining
/// balance, and a `payment.refunded` webhook event is queued for the
/// merchant. The created refund is returned with `201 Created`.
pub async fn create_refund(
    auth: Option<AuthUser>,
    headers: HeaderMap,
    State(state): State<AppState>,
    Path(tx_id): Path<String>,
    ApiJson(body): ApiJson<RefundReq>,
) -> Result<(StatusCode, Json<Value>), ApiError> {
    // Challenge Wave 6: JWT or a RefundsWrite API key.
    let auth = resolve_caller(&state, auth, &headers, ApiScope::RefundsWrite).await?;
    // Load the transaction and check ownership before revealing or
    // changing anything about it. The lock is dropped before the
    // (potentially slow) gateway call below.
    let tx = {
        let transactions = state.transactions.read().await;
        let tx = transactions
            .get(&tx_id)
            .ok_or_else(|| ApiError::NotFound(format!("transaction {tx_id} not found")))?;
        if !may_access_scoped(
            &auth,
            &owned_merchant_ids(&state, &auth).await,
            &tx.merchant_id,
        ) {
            return Err(ApiError::Forbidden("forbidden".to_string()));
        }
        tx.clone()
    };

    // Refunds are operate-level: viewers are read-only.
    crate::access::require_access(&state, &auth, &tx.merchant_id, crate::access::STAFF).await?;

    if !matches!(tx.status, TxStatus::Completed | TxStatus::PartiallyRefunded) {
        return Err(ApiError::Conflict(format!(
            "transaction {tx_id} is not refundable in its current state"
        )));
    }

    // Total already on its way back to the customer: refunds that
    // succeeded, refunds the gateway is still processing, AND
    // refunds still Pending (v0.0.7, audit F-1b: manual refunds sit
    // in Pending, and excluding them let two full-amount refunds
    // be accepted on one payment — an over-refund).
    let already_refunded: i64 = {
        let refunds = state.refunds.read().await;
        refunds
            .values()
            .filter(|refund| refund.transaction_id == tx_id)
            .filter(|refund| {
                matches!(
                    refund.status,
                    RefundStatus::Succeeded | RefundStatus::Processing | RefundStatus::Pending
                )
            })
            .map(|refund| refund.amount.amount_minor)
            .sum()
    };

    let total_minor = tx.amount.amount_minor;
    if already_refunded >= total_minor {
        return Err(ApiError::Unprocessable(format!(
            "refund exceeds the payment amount: {already_refunded} of {total_minor} already refunded or in flight"
        )));
    }
    let amount_minor = body.amount_minor.unwrap_or(total_minor - already_refunded);
    validate_refund(total_minor, already_refunded, amount_minor).map_err(
        |error: DomainError| match error {
            // v0.0.7: an over-refund is a semantic rejection of a
            // well-formed request — 422 in the envelope.
            DomainError::RefundExceedsTransaction => ApiError::Unprocessable(error.to_string()),
            other => ApiError::BadRequest(other.to_string()),
        },
    )?;

    let mut refund = Refund::new(
        refund_id(),
        tx_id.clone(),
        tx.merchant_id.clone(),
        Money::new(amount_minor, tx.amount.currency),
        body.reason.clone(),
    );

    // Submit the refund to the gateway that took the payment, if one
    // is registered for this merchant. `provider_ref` is the
    // provider's own transaction reference when we have it, falling
    // back to our transaction id.
    let gateway_request = RefundRequest {
        provider_ref: tx.provider_trx_id.clone().unwrap_or_else(|| tx.id.clone()),
        amount_minor,
        reason: body.reason.clone(),
    };
    let registry = state.registry_for(&tx.merchant_id);
    let gateway = registry.get_by_str(&tx.gateway);
    let mut manual_processing = false;
    // Waves 118-120: plugin-lane gateways refund through the
    // plugin when the native registry does not know the id.
    if gateway.is_none() && crate::plugins::plugin_provides_gateway(&state, &tx.gateway).await {
        match crate::plugins::plugin_refund(&state, &tx.gateway, &gateway_request).await {
            Ok(result) => {
                refund.status = refund_status_for_provider(&result.status);
                refund.provider_refund_id = Some(result.provider_refund_id);
            }
            Err(_) => {
                manual_processing = true;
            }
        }
    }
    match gateway {
        Some(gateway) => match gateway.refund(&gateway_request).await {
            Ok(result) => {
                refund.status = refund_status_for_provider(&result.status);
                refund.provider_refund_id = Some(result.provider_refund_id);
            }
            Err(GatewayError::Unsupported(_)) | Err(GatewayError::NotConfigured(_)) => {
                // No provider mechanism to reverse this payment:
                // the refund stays Pending for a human to settle.
                manual_processing = true;
            }
            Err(error) => {
                // The provider call failed for another reason. Keep
                // the validated refund on record as Pending and let
                // it be settled manually rather than losing it.
                tracing_note(&error);
                manual_processing = true;
            }
        },
        None => {
            manual_processing = true;
        }
    }

    // Persist the refund itself.
    {
        let mut refunds = state.refunds.write().await;
        refunds.insert(refund.id.clone(), refund.clone());
    }

    // Wave 17: the transaction's status reflects *settled* refunds
    // only. A Pending/Processing refund leaves the status unchanged
    // until the refund actually settles (see `settle_refund`) —
    // previously a merely-created refund flipped the transaction
    // straight to Refunded. Challenge Wave 5: an adapter refund
    // whose provider already reported a terminal status is
    // persisted as Succeeded above, so recomputing *after* the
    // insert lets a completed provider refund complete the
    // transaction's refund status in the same request.
    recompute_tx_refund_status(&state, &tx_id).await;

    // Tell the merchant, through the webhook pipeline, that a refund
    // was issued against one of their payments.
    {
        let event = WebhookEvent {
            id: webhook_event_id(),
            merchant_id: tx.merchant_id.clone(),
            event_type: "payment.refunded".to_string(),
            payload: json!({
                "transaction_id": tx.id,
                "refund_id": refund.id,
                "merchant_id": tx.merchant_id,
                "amount_minor": refund.amount.amount_minor,
                "currency": refund.amount.currency.code(),
                "status": refund.status,
                // Whether issued refunds (incl. this one) cover the
                // full amount; settlement state is separate (Wave 17).
                "refunds_cover_full_amount": already_refunded + amount_minor >= total_minor,
            }),
            created_at: Utc::now(),
        };
        state.record_webhook_event(event).await;
    }

    if refund.status == RefundStatus::Succeeded {
        crate::notify::queue_refund_succeeded(&state, &refund).await;
    }

    let mut response = serde_json::to_value(&refund)
        .map_err(|error| ApiError::Internal(format!("serialising refund: {error}")))?;
    if manual_processing {
        if let Some(object) = response.as_object_mut() {
            object.insert(
                "note".to_string(),
                Value::String("manual processing".to_string()),
            );
        }
    }
    Ok((StatusCode::CREATED, Json(response)))
}

/// Small indirection so a gateway failure is noted in one place
/// (and so this module needs no logging dependency of its own).
fn tracing_note(error: &GatewayError) {
    eprintln!("miraclepay: gateway refund failed, falling back to manual processing: {error}");
}

/// Map a provider's refund status string to the platform refund
/// status (Challenge Wave 5). Providers report terminal success
/// in their own vocabulary — Stripe `"succeeded"`, Razorpay
/// `"processed"`, PayPal `"COMPLETED"` — and only those complete
/// the refund immediately; anything else (`"pending"`,
/// `"processing"`, …) stays in flight as `Processing` until
/// `settle_refund` records the final verdict.
pub fn refund_status_for_provider(provider_status: &str) -> RefundStatus {
    match provider_status.trim().to_ascii_lowercase().as_str() {
        "succeeded" | "processed" | "completed" | "success" => RefundStatus::Succeeded,
        _ => RefundStatus::Processing,
    }
}

/// Recompute a transaction's refund status from its *settled*
/// (Succeeded) refunds (Wave 17): none settled → `Completed`, some
/// but not all → `PartiallyRefunded`, fully covered → `Refunded`.
/// Transactions outside the refundable family are left untouched.
pub async fn recompute_tx_refund_status(state: &AppState, tx_id: &str) {
    let settled: i64 = {
        let refunds = state.refunds.read().await;
        refunds
            .values()
            .filter(|r| r.transaction_id == tx_id && r.status == RefundStatus::Succeeded)
            .map(|r| r.amount.amount_minor)
            .sum()
    };
    let mut transactions = state.transactions.write().await;
    if let Some(stored) = transactions.get_mut(tx_id) {
        if matches!(
            stored.status,
            TxStatus::Completed | TxStatus::PartiallyRefunded | TxStatus::Refunded
        ) {
            stored.status = if settled <= 0 {
                TxStatus::Completed
            } else if settled >= stored.amount.amount_minor {
                TxStatus::Refunded
            } else {
                TxStatus::PartiallyRefunded
            };
            stored.updated_at = Utc::now();
        }
    }
}

/// Body of `POST /refunds/{id}/settle`.
#[derive(Debug, Clone, serde::Deserialize)]
pub struct SettleRefundReq {
    /// `"succeeded"` or `"failed"`.
    pub outcome: String,
}

/// `POST /refunds/{id}/settle` — settle an in-flight refund
/// (Wave 17): the step that makes the refund flow end-to-end.
///
/// Manual gateways leave refunds Pending; gateway refunds sit in
/// Processing until the provider's final verdict is known. This
/// endpoint records that verdict (merchant-owner or admin only),
/// moves the refund to its terminal state, recomputes the parent
/// transaction's status from settled refunds, audits the action,
/// and emits a `refund.succeeded` / `refund.failed` webhook event.
pub async fn settle_refund(
    auth: AuthUser,
    State(state): State<AppState>,
    Path(id): Path<String>,
    ApiJson(body): ApiJson<SettleRefundReq>,
) -> Result<Json<Value>, ApiError> {
    let outcome = match body.outcome.trim().to_ascii_lowercase().as_str() {
        "succeeded" => RefundStatus::Succeeded,
        "failed" => RefundStatus::Failed,
        other => {
            return Err(ApiError::BadRequest(format!(
                "outcome must be \"succeeded\" or \"failed\", got \"{other}\""
            )))
        }
    };

    // Operate-level gate before any mutation (viewers read-only).
    {
        let merchant_id = state
            .refunds
            .read()
            .await
            .get(&id)
            .map(|r| r.merchant_id.clone())
            .ok_or_else(|| ApiError::NotFound(format!("refund {id} not found")))?;
        crate::access::require_access(&state, &auth, &merchant_id, crate::access::STAFF).await?;
    }
    let refund = {
        let mut refunds = state.refunds.write().await;
        let refund = refunds
            .get_mut(&id)
            .ok_or_else(|| ApiError::NotFound(format!("refund {id} not found")))?;
        if !may_access_scoped(
            &auth,
            &owned_merchant_ids(&state, &auth).await,
            &refund.merchant_id,
        ) {
            return Err(ApiError::Forbidden("forbidden".to_string()));
        }
        if !refund.status.is_in_flight() {
            return Err(ApiError::Conflict(format!(
                "refund {id} is already {}",
                refund.status
            )));
        }
        refund.status = outcome;
        refund.clone()
    };

    recompute_tx_refund_status(&state, &refund.transaction_id).await;

    state.audit(
        Some(auth.user_id.clone()),
        Some(refund.merchant_id.clone()),
        if outcome == RefundStatus::Succeeded {
            "refund.succeeded"
        } else {
            "refund.failed"
        },
        "refund",
        Some(refund.id.clone()),
    );

    {
        let event = WebhookEvent {
            id: webhook_event_id(),
            merchant_id: refund.merchant_id.clone(),
            event_type: if outcome == RefundStatus::Succeeded {
                "refund.succeeded".to_string()
            } else {
                "refund.failed".to_string()
            },
            payload: json!({
                "refund_id": refund.id,
                "transaction_id": refund.transaction_id,
                "merchant_id": refund.merchant_id,
                "amount_minor": refund.amount.amount_minor,
                "currency": refund.amount.currency.code(),
            }),
            created_at: Utc::now(),
        };
        state.record_webhook_event(event).await;
    }

    if outcome == RefundStatus::Succeeded {
        crate::notify::queue_refund_succeeded(&state, &refund).await;
    }

    Ok(Json(json!({
        "id": refund.id,
        "status": refund.status,
        "transaction_id": refund.transaction_id,
    })))
}

/// List refunds, newest first.
///
/// Owner-scoped exactly like [`list_transactions`]: a non-admin
/// caller only sees their own merchant's refunds; an admin sees all
/// of them and may narrow the list with the `merchant_id` query
/// parameter.
pub async fn list_refunds(
    auth: AuthUser,
    State(state): State<AppState>,
    ApiQuery(query): ApiQuery<ListRefundsQuery>,
) -> Result<Json<Vec<Refund>>, ApiError> {
    let merchant_filter = effective_merchant_filter(&auth, query.merchant_id.as_deref());
    let owned = owned_merchant_ids(&state, &auth).await;

    let refunds = state.refunds.read().await;
    let mut items: Vec<Refund> = refunds
        .values()
        .filter(|refund| may_access_scoped(&auth, &owned, &refund.merchant_id))
        .filter(|refund| match merchant_filter {
            Some(merchant_id) => refund.merchant_id == merchant_id,
            None => true,
        })
        .filter(|refund| match query.merchant_id.as_deref() {
            Some(requested) if !is_admin(&auth) => refund.merchant_id == requested,
            _ => true,
        })
        .cloned()
        .collect();
    // Newest first.
    items.sort_by_key(|a| std::cmp::Reverse(a.created_at));
    Ok(Json(items))
}

#[cfg(test)]
mod search_filter_tests {
    use super::*;
    use chrono::TimeZone;
    use miraclepay_domain::money::{Currency, Money};

    fn tx() -> Transaction {
        let at = Utc.with_ymd_and_hms(2026, 11, 20, 10, 30, 0).unwrap();
        Transaction {
            id: "txn_ABC123".to_string(),
            merchant_id: "mch_1".to_string(),
            gateway: "bkash".to_string(),
            amount: Money::new(10_000, Currency::BDT),
            status: TxStatus::Completed,
            customer_name: None,
            customer_email: Some("Ayesha@Example.com".to_string()),
            customer_phone: Some("01712345678".to_string()),
            provider_trx_id: Some("9HX7K2LMNP".to_string()),
            sender_number: None,
            reference: Some("order-42".to_string()),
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
            created_at: at,
            updated_at: at,
        }
    }

    #[test]
    fn provider_refund_status_mapping() {
        // Terminal provider vocabularies complete the refund.
        assert_eq!(
            refund_status_for_provider("succeeded"),
            RefundStatus::Succeeded
        );
        assert_eq!(
            refund_status_for_provider("processed"),
            RefundStatus::Succeeded
        );
        assert_eq!(
            refund_status_for_provider("COMPLETED"),
            RefundStatus::Succeeded
        );
        // In-flight statuses stay Processing until settle_refund.
        assert_eq!(
            refund_status_for_provider("pending"),
            RefundStatus::Processing
        );
        assert_eq!(
            refund_status_for_provider("PENDING"),
            RefundStatus::Processing
        );
        assert_eq!(refund_status_for_provider(""), RefundStatus::Processing);
        assert_eq!(
            refund_status_for_provider("failed"),
            RefundStatus::Processing
        );
    }

    #[test]
    fn search_matches_id_customer_and_trx_case_insensitively() {
        let tx = tx();
        assert!(tx_matches_search(&tx, "abc123"));
        assert!(tx_matches_search(&tx, "ayesha@example"));
        assert!(tx_matches_search(&tx, "0171234"));
        assert!(tx_matches_search(&tx, "9hx7k2"));
        assert!(tx_matches_search(&tx, "order-42"));
    }

    #[test]
    fn search_rejects_absent_needles_and_ignores_gateway() {
        let tx = tx();
        assert!(!tx_matches_search(&tx, "nagad"));
        assert!(!tx_matches_search(&tx, "bkash"));
        assert!(!tx_matches_search(&tx, "nobody@elsewhere.test"));
    }

    #[test]
    fn date_only_bounds_cover_the_whole_day() {
        let from = parse_range_bound("2026-11-20", false).unwrap();
        let to = parse_range_bound("2026-11-20", true).unwrap();
        let tx = tx();
        assert!(tx.created_at >= from);
        assert!(tx.created_at <= to);
        let next_day_from = parse_range_bound("2026-11-21", false).unwrap();
        assert!(tx.created_at < next_day_from);
    }

    #[test]
    fn rfc3339_bounds_parse_and_invalid_bounds_are_rejected() {
        let bound = parse_range_bound("2026-11-20T10:30:00Z", false).unwrap();
        assert_eq!(bound, tx().created_at);
        assert!(parse_range_bound("20/11/2026", false).is_err());
        assert!(parse_range_bound("not-a-date", true).is_err());
    }
}
