//! Webhook handlers for MiraclePay v0.0.1.
//!
//! Original clean-room implementation (Axum 0.7).
//!
//! Endpoints (wired up by the router in `crate::routes`):
//!
//! - `GET  /webhooks/events`                 — [`list_events`]
//! - `GET  /webhooks/deliveries`             — [`list_deliveries`]
//! - `POST /webhooks/events/:event_id/redeliver` — [`redeliver`]
//! - `POST /webhooks/test-signature`         — [`test_signature`]
//!
//! Visibility rule shared by every handler in this module: a
//! non-admin caller only ever sees events (and their deliveries) that
//! belong to merchants they own; an admin sees everything.
//!
//! These handlers never perform outbound HTTP themselves. Creating a
//! delivery only records it as [`DeliveryStatus::Pending`]; the
//! background worker is responsible for picking pending deliveries up,
//! signing their payloads, POSTing them to the merchant's webhook URL,
//! and applying the domain retry/backoff policy.

use std::collections::HashSet;

use axum::{
    extract::{Path, State},
    http::StatusCode,
    Json,
};
use chrono::Utc;
use miraclepay_domain::{
    ids,
    webhook::{verify_signature, WebhookDelivery, WebhookEvent},
};
use serde::{Deserialize, Serialize};

use axum::http::HeaderMap;
use miraclepay_domain::api_key::ApiScope;
use miraclepay_domain::webhook::{WebhookEndpoint, EVENT_TYPES};

use crate::key_auth::resolve_caller;
use crate::{
    auth_middleware::AuthUser, dto::ApiError, dto::ApiJson, dto::ApiQuery, state::AppState,
};

// ---------------------------------------------------------------------------
// Query / body / response types
// ---------------------------------------------------------------------------

/// Query parameters for [`list_events`].
#[derive(Debug, Clone, Default, Deserialize)]
pub struct ListEventsQuery {
    /// Restrict the result to a single merchant, when given. The
    /// merchant must still be owned by the caller (unless the caller
    /// is an admin) — filtering by an unowned merchant yields an
    /// empty list, never that merchant's events.
    pub merchant_id: Option<String>,
    /// Wave 11: optional 1-based page number (see `pagination`).
    pub page: Option<u32>,
    /// Wave 11: optional page size (clamped to 1..=100).
    pub per_page: Option<u32>,
}

/// Query parameters for [`list_deliveries`].
#[derive(Debug, Clone, Default, Deserialize)]
pub struct ListDeliveriesQuery {
    /// Restrict the result to deliveries of a single event, when given.
    pub event_id: Option<String>,
    /// Wave 11: optional 1-based page number (see `pagination`).
    pub page: Option<u32>,
    /// Wave 11: optional page size (clamped to 1..=100).
    pub per_page: Option<u32>,
}

/// Request body for [`test_signature`].
#[derive(Debug, Clone, Deserialize)]
pub struct SigReq {
    /// Webhook signing secret the signature is claimed to be keyed by.
    pub secret: String,
    /// Raw payload bytes, as a UTF-8 string, exactly as they were signed.
    pub payload: String,
    /// Hex-encoded HMAC-SHA256 signature to check.
    pub signature: String,
}

/// Response body for [`test_signature`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SigResp {
    /// Whether `signature` is a valid signature of `payload` under `secret`.
    pub valid: bool,
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/// Whether `auth` belongs to a platform administrator.
fn is_admin(auth: &AuthUser) -> bool {
    auth.is_admin()
}

/// Ids of every merchant owned by the caller.
async fn owned_merchant_ids(state: &AppState, auth: &AuthUser) -> HashSet<String> {
    crate::access::accessible_merchant_ids(state, auth, crate::access::VIEWER).await
}

/// Whether the caller may see content belonging to `merchant_id`:
/// admins may see everything, everyone else only their own merchants.
fn may_see(auth: &AuthUser, owned: &HashSet<String>, merchant_id: &str) -> bool {
    is_admin(auth) || owned.contains(merchant_id)
}

/// Serialises an event's payload exactly as it would be sent to a
/// merchant's webhook endpoint.
///
/// This is a pure helper (no state, no I/O) so the worker, tests, and
/// debugging views all render the same preview for a given event.
/// A `serde_json::Value` always serialises successfully; the fallback
/// only guards against a future payload type change.
pub fn event_payload_preview(event: &WebhookEvent) -> String {
    serde_json::to_string(&event.payload).unwrap_or_default()
}

// ---------------------------------------------------------------------------
// Handlers
// ---------------------------------------------------------------------------

/// Lists webhook events for merchants owned by the caller.
///
/// Admins see events for every merchant. Results are newest first
/// (by `created_at`, descending) and capped at 100 entries. When
/// `merchant_id` is given the result is restricted to that merchant,
/// still subject to the ownership rule above.
pub async fn list_events(
    auth: AuthUser,
    State(state): State<AppState>,
    ApiQuery(query): ApiQuery<ListEventsQuery>,
) -> Result<Json<Vec<WebhookEvent>>, ApiError> {
    let owned = owned_merchant_ids(&state, &auth).await;

    let mut events: Vec<WebhookEvent> = state
        .webhook_events
        .read()
        .await
        .iter()
        .filter(|event| may_see(&auth, &owned, &event.merchant_id))
        .filter(|event| {
            query
                .merchant_id
                .as_deref()
                .is_none_or(|merchant_id| event.merchant_id == merchant_id)
        })
        .cloned()
        .collect();

    // Newest first, capped so one response stays bounded.
    events.sort_by_key(|a| std::cmp::Reverse(a.created_at));
    if query.page.is_some() || query.per_page.is_some() {
        events = crate::pagination::apply_page(events, query.page, query.per_page);
    } else {
        events.truncate(100);
    }

    Ok(Json(events))
}

/// Lists webhook deliveries visible to the caller.
///
/// A delivery is visible when its event belongs to a merchant owned
/// by the caller (admins see all deliveries). When `event_id` is
/// given the result is restricted to deliveries of that one event.
/// Results are newest first (most recently recorded first).
pub async fn list_deliveries(
    auth: AuthUser,
    State(state): State<AppState>,
    ApiQuery(query): ApiQuery<ListDeliveriesQuery>,
) -> Result<Json<Vec<WebhookDelivery>>, ApiError> {
    let owned = owned_merchant_ids(&state, &auth).await;

    // Ids of the events this caller is allowed to see; deliveries are
    // visible exactly when their event is in this set.
    let visible_event_ids: HashSet<String> = state
        .webhook_events
        .read()
        .await
        .iter()
        .filter(|event| may_see(&auth, &owned, &event.merchant_id))
        .map(|event| event.id.clone())
        .collect();

    let deliveries: Vec<WebhookDelivery> = state
        .deliveries
        .read()
        .await
        .iter()
        .rev()
        .filter(|delivery| visible_event_ids.contains(&delivery.event_id))
        .filter(|delivery| {
            query
                .event_id
                .as_deref()
                .is_none_or(|event_id| delivery.event_id == event_id)
        })
        .cloned()
        .collect();
    let deliveries = crate::pagination::apply_page(deliveries, query.page, query.per_page);

    Ok(Json(deliveries))
}

/// Queues a fresh delivery attempt for an existing event.
///
/// The event must exist and belong to a merchant owned by the caller
/// (admins may redeliver any merchant's events), and that merchant
/// must have a webhook URL configured. On success a new
/// [`WebhookDelivery`] in [`DeliveryStatus::Pending`] with zero
/// attempts and `next_retry_at` set to now is recorded and returned
/// with `202 Accepted`.
///
/// Note: this handler does **not** send any HTTP request. Actually
/// POSTing the (signed) payload to the merchant's webhook URL is the
/// background worker's job; this handler only enqueues the delivery
/// for the worker to pick up.
pub async fn redeliver(
    auth: AuthUser,
    State(state): State<AppState>,
    Path(event_id): Path<String>,
) -> Result<(StatusCode, Json<WebhookDelivery>), ApiError> {
    // Find the event to redeliver.
    let event = state
        .webhook_events
        .read()
        .await
        .iter()
        .find(|event| event.id == event_id)
        .cloned()
        .ok_or_else(|| ApiError::NotFound(format!("webhook event {event_id} not found")))?;

    // Resolve its merchant and enforce ownership + webhook URL.
    let merchant = state
        .merchants
        .read()
        .await
        .values()
        .find(|merchant| merchant.id == event.merchant_id)
        .cloned()
        .ok_or_else(|| ApiError::NotFound(format!("merchant {} not found", event.merchant_id)))?;

    if !crate::access::has_access(&state, &auth, &merchant.id, crate::access::STAFF).await {
        return Err(ApiError::Forbidden(
            "webhook event belongs to a merchant you cannot operate".to_string(),
        ));
    }

    // Challenge Wave 6: redelivery fans out exactly like a fresh
    // event — one delivery per matching endpoint, or the legacy
    // `webhook_url` when the merchant has no endpoints.
    let endpoints: Vec<WebhookEndpoint> = state
        .webhook_endpoints
        .read()
        .await
        .values()
        .cloned()
        .collect();
    let deliveries =
        crate::state::fan_out_deliveries(&event, &endpoints, merchant.webhook_url.as_deref());
    let first = deliveries
        .first()
        .cloned()
        .ok_or_else(|| ApiError::BadRequest("merchant has no webhook endpoint".to_string()))?;
    state.deliveries.write().await.extend(deliveries);

    // 202 Accepted: the deliveries are queued, not yet sent — the
    // worker performs the actual HTTP send (see the handler docs
    // above). The first queued delivery is returned.
    Ok((StatusCode::ACCEPTED, Json(first)))
}

// ---------------------------------------------------------------------------
// Webhook endpoints (Challenge Wave 6): per-merchant endpoints with
// per-event subscriptions. Management accepts a JWT or an API key
// carrying `WebhooksManage`, owner-scoped exactly like the event /
// delivery reads above.
// ---------------------------------------------------------------------------

/// Body for creating / updating a webhook endpoint.
#[derive(Debug, Clone, Deserialize)]
pub struct EndpointReq {
    /// Merchant the endpoint belongs to (create only; on update the
    /// stored merchant is kept).
    pub merchant_id: Option<String>,
    /// Destination URL; must start with `http://` or `https://`.
    pub url: Option<String>,
    /// Subscribed event types; empty (or omitted) = all events.
    /// Every entry must be in the 13-type catalogue
    /// ([`EVENT_TYPES`]).
    #[serde(default)]
    pub events: Option<Vec<String>>,
    /// Whether the endpoint receives deliveries (default `true`).
    pub active: Option<bool>,
}

/// Query parameters for [`list_endpoints`].
#[derive(Debug, Clone, Default, Deserialize)]
pub struct ListEndpointsQuery {
    /// Restrict the result to a single merchant.
    pub merchant_id: Option<String>,
}

/// Whether the caller may manage content belonging to
/// `merchant_id`: admins, JWT owners of the merchant, and API keys
/// scoped to it.
fn may_manage(auth: &AuthUser, owned: &HashSet<String>, merchant_id: &str) -> bool {
    is_admin(auth)
        || owned.contains(merchant_id)
        || auth.merchant_id.as_deref() == Some(merchant_id)
}

/// Validate an endpoint URL: non-empty, `http://` or `https://`.
fn validate_endpoint_url(raw: &str) -> Result<String, ApiError> {
    let url = raw.trim();
    if url.is_empty() || !(url.starts_with("http://") || url.starts_with("https://")) {
        return Err(ApiError::BadRequest(
            "webhook endpoint url must start with http:// or https://".to_string(),
        ));
    }
    Ok(url.to_string())
}

/// Validate an event-type filter against the 13-type catalogue.
fn validate_endpoint_events(raw: &[String]) -> Result<Vec<String>, ApiError> {
    for event in raw {
        if !EVENT_TYPES.contains(&event.as_str()) {
            return Err(ApiError::BadRequest(format!(
                "unknown webhook event type: {event}"
            )));
        }
    }
    Ok(raw.to_vec())
}

/// Resolve the caller for endpoint management (JWT or a
/// `WebhooksManage` API key) — the shared `resolve_caller`
/// treatment from `key_auth`.
async fn resolve_endpoint_caller(
    state: &AppState,
    auth: Option<AuthUser>,
    headers: &HeaderMap,
) -> Result<AuthUser, ApiError> {
    resolve_caller(state, auth, headers, ApiScope::WebhooksManage).await
}

/// `GET /webhooks/endpoints` — list the caller's merchants'
/// endpoints, oldest first.
pub async fn list_endpoints(
    auth: Option<AuthUser>,
    headers: HeaderMap,
    State(state): State<AppState>,
    ApiQuery(query): ApiQuery<ListEndpointsQuery>,
) -> Result<Json<Vec<WebhookEndpoint>>, ApiError> {
    let auth = resolve_endpoint_caller(&state, auth, &headers).await?;
    let owned = owned_merchant_ids(&state, &auth).await;
    let mut endpoints: Vec<WebhookEndpoint> = state
        .webhook_endpoints
        .read()
        .await
        .values()
        .filter(|endpoint| may_manage(&auth, &owned, &endpoint.merchant_id))
        .filter(|endpoint| {
            query
                .merchant_id
                .as_deref()
                .is_none_or(|merchant_id| endpoint.merchant_id == merchant_id)
        })
        .cloned()
        .collect();
    endpoints.sort_by_key(|endpoint| endpoint.created_at);
    Ok(Json(endpoints))
}

/// `POST /webhooks/endpoints` — create an endpoint for a merchant
/// the caller owns (or is key-scoped to). `201 Created`.
pub async fn create_endpoint(
    auth: Option<AuthUser>,
    headers: HeaderMap,
    State(state): State<AppState>,
    ApiJson(req): ApiJson<EndpointReq>,
) -> Result<(StatusCode, Json<WebhookEndpoint>), ApiError> {
    let auth = resolve_endpoint_caller(&state, auth, &headers).await?;
    let merchant_id = req
        .merchant_id
        .clone()
        .or_else(|| auth.merchant_id.clone())
        .ok_or_else(|| ApiError::BadRequest("merchant_id is required".to_string()))?;
    let owned = owned_merchant_ids(&state, &auth).await;
    // Existence is checked before ownership, mirroring the invoice
    // handlers: unknown merchant → 404, someone else's → 403.
    if !state.merchants.read().await.contains_key(&merchant_id) {
        return Err(ApiError::NotFound(format!(
            "merchant not found: {merchant_id}"
        )));
    }
    if !may_manage(&auth, &owned, &merchant_id)
        || !crate::access::has_access(&state, &auth, &merchant_id, crate::access::STAFF).await
    {
        return Err(ApiError::Forbidden(
            "merchant does not belong to the caller".to_string(),
        ));
    }
    let url = validate_endpoint_url(req.url.as_deref().unwrap_or(""))?;
    let events = validate_endpoint_events(req.events.as_deref().unwrap_or(&[]))?;
    let endpoint = WebhookEndpoint {
        id: ids::webhook_endpoint_id(),
        merchant_id: merchant_id.clone(),
        url,
        events,
        active: req.active.unwrap_or(true),
        // v0.0.7: every endpoint gets its own CSPRNG signing secret
        // so receivers can verify deliveries (audit F3).
        secret: generate_endpoint_secret(),
        created_at: Utc::now(),
    };
    state
        .webhook_endpoints
        .write()
        .await
        .insert(endpoint.id.clone(), endpoint.clone());
    state.audit(
        Some(auth.user_id.clone()),
        Some(merchant_id),
        "webhook_endpoint.created",
        "webhook_endpoint",
        Some(endpoint.id.clone()),
    );
    Ok((StatusCode::CREATED, Json(endpoint)))
}

/// Load an endpoint the caller may manage; invisible endpoints are
/// `404`, exactly like the invoice handlers hide other merchants'
/// records.
async fn load_managed_endpoint(
    state: &AppState,
    auth: &AuthUser,
    id: &str,
) -> Result<WebhookEndpoint, ApiError> {
    let endpoint = state
        .webhook_endpoints
        .read()
        .await
        .get(id)
        .cloned()
        .ok_or_else(|| ApiError::NotFound(format!("webhook endpoint not found: {id}")))?;
    let owned = owned_merchant_ids(state, auth).await;
    if !may_manage(auth, &owned, &endpoint.merchant_id)
        || !crate::access::has_access(state, auth, &endpoint.merchant_id, crate::access::STAFF)
            .await
    {
        return Err(ApiError::NotFound(format!(
            "webhook endpoint not found: {id}"
        )));
    }
    Ok(endpoint)
}

/// `PUT /webhooks/endpoints/:id` — update URL / event filter /
/// active flag of one of the caller's endpoints. Fields left out
/// keep their stored values.
pub async fn update_endpoint(
    auth: Option<AuthUser>,
    headers: HeaderMap,
    State(state): State<AppState>,
    Path(id): Path<String>,
    ApiJson(req): ApiJson<EndpointReq>,
) -> Result<Json<WebhookEndpoint>, ApiError> {
    let auth = resolve_endpoint_caller(&state, auth, &headers).await?;
    load_managed_endpoint(&state, &auth, &id).await?;
    let url = match req.url.as_deref() {
        Some(raw) => Some(validate_endpoint_url(raw)?),
        None => None,
    };
    let events = match req.events.as_deref() {
        Some(raw) => Some(validate_endpoint_events(raw)?),
        None => None,
    };
    let mut endpoints = state.webhook_endpoints.write().await;
    let endpoint = endpoints
        .get_mut(&id)
        .ok_or_else(|| ApiError::NotFound(format!("webhook endpoint not found: {id}")))?;
    if let Some(url) = url {
        endpoint.url = url;
    }
    if let Some(events) = events {
        endpoint.events = events;
    }
    if let Some(active) = req.active {
        endpoint.active = active;
    }
    Ok(Json(endpoint.clone()))
}

/// `DELETE /webhooks/endpoints/:id` — remove one of the caller's
/// endpoints. Once a merchant's last endpoint is removed, its
/// legacy `webhook_url` becomes the delivery destination again.
pub async fn delete_endpoint(
    auth: Option<AuthUser>,
    headers: HeaderMap,
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let auth = resolve_endpoint_caller(&state, auth, &headers).await?;
    let endpoint = load_managed_endpoint(&state, &auth, &id).await?;
    state.webhook_endpoints.write().await.remove(&id);
    state.audit(
        Some(auth.user_id.clone()),
        Some(endpoint.merchant_id.clone()),
        "webhook_endpoint.deleted",
        "webhook_endpoint",
        Some(id.clone()),
    );
    Ok(Json(serde_json::json!({ "deleted": true, "id": id })))
}

/// Generate a webhook endpoint signing secret: `whsec_` + 64 hex
/// chars from the OS CSPRNG (same construction as refresh tokens).
pub fn generate_endpoint_secret() -> String {
    use rand_core::{OsRng, RngCore};
    let mut bytes = [0u8; 32];
    OsRng.fill_bytes(&mut bytes);
    let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    format!("whsec_{hex}")
}

/// Checks a webhook signature without delivering anything.
///
/// Requires authentication (the `AuthUser` extractor rejects
/// unauthenticated calls before this handler runs). Returns
/// `{ "valid": true }` when `signature` is the hex-encoded
/// HMAC-SHA256 of `payload` keyed by `secret`, and
/// `{ "valid": false }` otherwise — including for malformed
/// signatures, which the domain verifier rejects without panicking.
pub async fn test_signature(
    _auth: AuthUser,
    State(_state): State<AppState>,
    ApiJson(req): ApiJson<SigReq>,
) -> Result<Json<SigResp>, ApiError> {
    let valid = verify_signature(&req.secret, req.payload.as_bytes(), &req.signature);
    Ok(Json(SigResp { valid }))
}
