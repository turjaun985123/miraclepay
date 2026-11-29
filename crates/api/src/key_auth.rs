//! API-key authentication for the public REST API (Wave 103).
//!
//! Merchant API keys (`X-Api-Key: <raw>` or
//! `Authorization: Bearer <raw>`) authenticate as the key's
//! merchant for the endpoints that opt in, with the key's scopes
//! enforced per operation: a read-only key cannot create payments,
//! a revoked key authenticates nothing. The raw key is hashed on
//! arrival and never stored or logged — the same rule the SMS
//! device-key path has always used.

use axum::http::HeaderMap;

use miraclepay_domain::api_key::ApiScope;

use crate::auth_middleware::AuthUser;
use crate::dto::ApiError;
use crate::state::AppState;

/// SHA-256 hex of a raw API key (the domain crate's helper, shared
/// with the device-key path).
pub fn hash_key(raw: &str) -> String {
    miraclepay_domain::api_key::hash_key(raw)
}

/// Resolve a handler's caller (Challenge Wave 6): a JWT user when
/// one was extracted, otherwise an API key carrying `scope` — the
/// same treatment `handlers::payments::resolve_caller` has always
/// applied to the payment endpoints, shared here so the invoice,
/// transaction, refund, webhook-endpoint and charge handlers wire
/// scopes identically. JWT wins when both are presented.
pub async fn resolve_caller(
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

/// Authenticate an API key from the request headers, requiring
/// `scope`. Returns an [`AuthUser`] scoped to the key's merchant
/// (role `"api_key"`), so the handlers' existing ownership checks
/// apply unchanged.
pub async fn authenticate_api_key(
    state: &AppState,
    headers: &HeaderMap,
    scope: ApiScope,
) -> Result<AuthUser, ApiError> {
    let raw = headers
        .get("x-api-key")
        .and_then(|v| v.to_str().ok())
        .map(str::to_string)
        .or_else(|| {
            headers
                .get(axum::http::header::AUTHORIZATION)
                .and_then(|v| v.to_str().ok())
                .and_then(|v| v.strip_prefix("Bearer "))
                .filter(|v| v.starts_with("mp_"))
                .map(str::to_string)
        })
        .ok_or(ApiError::Unauthorized)?;
    let key_hash = hash_key(raw.trim());
    let key = state
        .api_keys
        .read()
        .await
        .get(&key_hash)
        .cloned()
        .ok_or(ApiError::Unauthorized)?;
    if key.revoked {
        return Err(ApiError::Unauthorized);
    }
    // Challenge Wave 6: test keys (`mp_test_…`) authenticate only
    // while the platform runs in sandbox mode; on a live deployment
    // they are rejected like an unknown key.
    if key.test_mode && !state.sandbox_mode {
        return Err(ApiError::Unauthorized);
    }
    // A genuine key that merely lacks the required scope is a 403,
    // not a 401: the caller is authenticated, just not authorised
    // for this operation (Challenge Wave 6 scope wiring).
    if !key.allows(scope) {
        return Err(ApiError::Forbidden(format!(
            "api key lacks the required scope: {scope:?}"
        )));
    }
    if let Some(stored) = state.api_keys.write().await.get_mut(&key_hash) {
        stored.last_used_at = Some(chrono::Utc::now());
    }
    Ok(AuthUser {
        user_id: key.id.clone(),
        role: "api_key".to_string(),
        merchant_id: Some(key.merchant_id.clone()),
    })
}
