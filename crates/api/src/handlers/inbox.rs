//! Notification inbox + SMTP settings (v0.0.9 Wave B).
//!
//! - `GET /notifications` — the caller's in-app inbox (newest
//!   first) with an unread count; `POST /notifications/:id/read`
//!   and `POST /notifications/read-all` mark entries read.
//! - `GET|PUT /admin/smtp`, `POST /admin/smtp/test` — platform
//!   SMTP config (admin only).
//! - `GET|PUT /merchants/:id/smtp`, `POST /merchants/:id/smtp/test`
//!   — per-merchant SMTP override (owner / team admin).
//!
//! SMTP passwords are write-only: responses carry `password_set`,
//! never the value. An empty/absent password on PUT keeps the
//! stored one, so the settings form never needs to echo it back.
//! Resolution order for sending is merchant → platform →
//! `SMTP_*` env (see `crate::notify`).

use axum::extract::{Path, State};
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};

use miraclepay_domain::notification::NotificationChannel;
use miraclepay_worker::notification_job::NotificationTransport;
use miraclepay_worker::smtp_transport::SmtpTransport;

use crate::auth_middleware::AuthUser;
use crate::dto::{ApiError, ApiJson, ApiQuery};
use crate::notify::StoredSmtp;
use crate::state::AppState;

// ---------------------------------------------------------------------
// Inbox
// ---------------------------------------------------------------------

#[derive(Debug, Default, Deserialize)]
pub struct InboxQuery {
    pub unread_only: Option<bool>,
    pub limit: Option<usize>,
}

/// `GET /notifications` — caller's in-app inbox.
pub async fn list_notifications(
    auth: AuthUser,
    State(state): State<AppState>,
    ApiQuery(query): ApiQuery<InboxQuery>,
) -> Result<Json<Value>, ApiError> {
    let notifications = state.notifications.read().await;
    let mut mine: Vec<_> = notifications
        .iter()
        .filter(|n| {
            n.channel == NotificationChannel::InApp
                && n.user_id.as_deref() == Some(auth.user_id.as_str())
        })
        .filter(|n| !query.unread_only.unwrap_or(false) || n.read_at.is_none())
        .cloned()
        .collect();
    let unread = notifications
        .iter()
        .filter(|n| {
            n.channel == NotificationChannel::InApp
                && n.user_id.as_deref() == Some(auth.user_id.as_str())
                && n.read_at.is_none()
        })
        .count();
    mine.sort_by_key(|n| std::cmp::Reverse(n.created_at));
    mine.truncate(query.limit.unwrap_or(100).clamp(1, 500));
    let items: Vec<Value> = mine
        .iter()
        .map(|n| {
            json!({
                "id": n.id,
                "merchant_id": n.merchant_id,
                "kind": n.kind,
                "subject": n.subject,
                "body": n.body,
                "status": n.status,
                "read": n.read_at.is_some(),
                "read_at": n.read_at,
                "created_at": n.created_at,
            })
        })
        .collect();
    Ok(Json(json!({ "notifications": items, "unread": unread })))
}

/// `POST /notifications/:id/read`
pub async fn mark_notification_read(
    auth: AuthUser,
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<Value>, ApiError> {
    let mut notifications = state.notifications.write().await;
    let entry = notifications
        .iter_mut()
        .find(|n| {
            n.id == id
                && n.channel == NotificationChannel::InApp
                && n.user_id.as_deref() == Some(auth.user_id.as_str())
        })
        .ok_or_else(|| ApiError::NotFound("notification".to_string()))?;
    if entry.read_at.is_none() {
        entry.read_at = Some(chrono::Utc::now());
    }
    Ok(Json(json!({ "ok": true, "id": id, "read": true })))
}

/// `POST /notifications/read-all`
pub async fn mark_all_notifications_read(
    auth: AuthUser,
    State(state): State<AppState>,
) -> Result<Json<Value>, ApiError> {
    let now = chrono::Utc::now();
    let mut marked = 0u64;
    for n in state.notifications.write().await.iter_mut() {
        if n.channel == NotificationChannel::InApp
            && n.user_id.as_deref() == Some(auth.user_id.as_str())
            && n.read_at.is_none()
        {
            n.read_at = Some(now);
            marked += 1;
        }
    }
    Ok(Json(json!({ "ok": true, "marked_read": marked })))
}

// ---------------------------------------------------------------------
// SMTP settings
// ---------------------------------------------------------------------

/// Body of the SMTP PUT endpoints. `password` absent/empty keeps
/// the stored password (write-only field).
#[derive(Debug, Deserialize)]
pub struct SmtpReq {
    pub host: String,
    pub port: Option<u16>,
    pub from: String,
    pub user: Option<String>,
    pub password: Option<String>,
    pub tls: Option<String>,
    pub helo: Option<String>,
}

fn stored_from_req(req: SmtpReq, existing: Option<&StoredSmtp>) -> Result<StoredSmtp, ApiError> {
    let password = match req.password.as_deref().map(str::trim) {
        Some(p) if !p.is_empty() => Some(p.to_string()),
        _ => existing.and_then(|e| e.pass.clone()),
    };
    let stored = StoredSmtp {
        host: req.host.trim().to_string(),
        port: req.port.unwrap_or(587),
        from: req.from.trim().to_string(),
        user: req
            .user
            .map(|u| u.trim().to_string())
            .filter(|u| !u.is_empty()),
        pass: password,
        tls: req
            .tls
            .map(|t| t.trim().to_ascii_lowercase())
            .filter(|t| !t.is_empty())
            .unwrap_or_else(|| "auto".to_string()),
        helo: req
            .helo
            .map(|h| h.trim().to_string())
            .filter(|h| !h.is_empty())
            .unwrap_or_else(|| "miraclepay.local".to_string()),
    };
    stored
        .validate()
        .map_err(|errors| ApiError::BadRequest(errors.join("; ")))?;
    Ok(stored)
}

async fn smtp_view(state: &AppState, merchant_id: Option<&str>) -> Value {
    if let Some(mid) = merchant_id {
        if let Some(stored) = state.merchant_smtp.read().await.get(mid) {
            return stored.view("merchant");
        }
    }
    if let Some(stored) = state.platform_smtp.read().await.as_ref() {
        return stored.view("platform");
    }
    match miraclepay_worker::smtp_transport::SmtpConfig::from_env() {
        Ok(config) => json!({
            "configured": true, "source": "env",
            "host": config.host, "port": config.port, "from": config.from,
            "user": config.user,
            "password_set": config.pass.as_deref().is_some_and(|p| !p.is_empty()),
        }),
        Err(_) => json!({ "configured": false, "source": null }),
    }
}

#[derive(Debug, Deserialize)]
pub struct SmtpTestReq {
    pub to: Option<String>,
}

async fn send_test(
    state: &AppState,
    merchant_id: Option<&str>,
    auth: &AuthUser,
    to: Option<String>,
) -> Result<Json<Value>, ApiError> {
    let (config, source) = crate::notify::resolve_smtp(state, merchant_id)
        .await
        .ok_or_else(|| {
            ApiError::Conflict(
                "SMTP not configured: set SMTP settings or SMTP_HOST/SMTP_FROM".to_string(),
            )
        })?;
    let recipient = match to.map(|t| t.trim().to_string()).filter(|t| !t.is_empty()) {
        Some(to) => to,
        None => state
            .users
            .read()
            .await
            .get(&auth.user_id)
            .map(|u| u.email.clone())
            .ok_or(ApiError::Unauthorized)?,
    };
    if !recipient.contains('@') {
        return Err(ApiError::BadRequest("invalid recipient email".to_string()));
    }
    let transport = SmtpTransport { config };
    transport
        .send(
            NotificationChannel::Email,
            &recipient,
            Some("MiraclePay SMTP test"),
            "This is a test email from MiraclePay. Your SMTP settings work.",
        )
        .await
        .map_err(|err| ApiError::BadRequest(format!("SMTP test failed: {err}")))?;
    Ok(Json(json!({
        "ok": true, "sent_to": recipient, "source": source,
    })))
}

fn require_admin(auth: &AuthUser) -> Result<(), ApiError> {
    if auth.is_admin() {
        Ok(())
    } else {
        Err(ApiError::Forbidden("admin only".to_string()))
    }
}

/// `GET /admin/smtp`
pub async fn get_platform_smtp(
    auth: AuthUser,
    State(state): State<AppState>,
) -> Result<Json<Value>, ApiError> {
    require_admin(&auth)?;
    Ok(Json(smtp_view(&state, None).await))
}

/// `PUT /admin/smtp`
pub async fn put_platform_smtp(
    auth: AuthUser,
    State(state): State<AppState>,
    ApiJson(req): ApiJson<SmtpReq>,
) -> Result<Json<Value>, ApiError> {
    require_admin(&auth)?;
    let existing = state.platform_smtp.read().await.clone();
    let stored = stored_from_req(req, existing.as_ref())?;
    let view = stored.view("platform");
    *state.platform_smtp.write().await = Some(stored);
    state.audit(
        Some(auth.user_id.clone()),
        None,
        "admin.smtp_updated",
        "smtp",
        None,
    );
    Ok(Json(view))
}

/// `POST /admin/smtp/test`
pub async fn test_platform_smtp(
    auth: AuthUser,
    State(state): State<AppState>,
    ApiJson(req): ApiJson<SmtpTestReq>,
) -> Result<Json<Value>, ApiError> {
    require_admin(&auth)?;
    send_test(&state, None, &auth, req.to).await
}

/// `GET /merchants/:id/smtp` (owner / team admin)
pub async fn get_merchant_smtp(
    auth: AuthUser,
    State(state): State<AppState>,
    Path(merchant_id): Path<String>,
) -> Result<Json<Value>, ApiError> {
    crate::access::require_access(&state, &auth, &merchant_id, crate::access::ADMIN).await?;
    Ok(Json(smtp_view(&state, Some(&merchant_id)).await))
}

/// `PUT /merchants/:id/smtp` (owner / team admin)
pub async fn put_merchant_smtp(
    auth: AuthUser,
    State(state): State<AppState>,
    Path(merchant_id): Path<String>,
    ApiJson(req): ApiJson<SmtpReq>,
) -> Result<Json<Value>, ApiError> {
    crate::access::require_access(&state, &auth, &merchant_id, crate::access::ADMIN).await?;
    let existing = state
        .merchant_smtp
        .read()
        .await
        .get(&merchant_id)
        .cloned();
    let stored = stored_from_req(req, existing.as_ref())?;
    let view = stored.view("merchant");
    state
        .merchant_smtp
        .write()
        .await
        .insert(merchant_id.clone(), stored);
    state.audit(
        Some(auth.user_id.clone()),
        Some(merchant_id),
        "merchant.smtp_updated",
        "smtp",
        None,
    );
    Ok(Json(view))
}

/// `POST /merchants/:id/smtp/test` (owner / team admin)
pub async fn test_merchant_smtp(
    auth: AuthUser,
    State(state): State<AppState>,
    Path(merchant_id): Path<String>,
    ApiJson(req): ApiJson<SmtpTestReq>,
) -> Result<Json<Value>, ApiError> {
    crate::access::require_access(&state, &auth, &merchant_id, crate::access::ADMIN).await?;
    send_test(&state, Some(&merchant_id), &auth, req.to).await
}
