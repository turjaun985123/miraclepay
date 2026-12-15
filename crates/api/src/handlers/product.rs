//! Product-depth endpoints (Waves 96–113).
//!
//! - Wave 96: `GET /merchants/:id/onboarding` — a checklist derived
//!   from live state (nothing is stored; every step is computed).
//! - Wave 102: merchant team members — list / invite / remove.
//! - Wave 105: `GET /transactions/export.csv` — CSV download.
//! - Wave 106: `GET /search` — transactions, links and invoices.
//! - Wave 108: `POST /gateways/:provider/test` — live credential
//!   check (bKash grant / PayPal OAuth / Stripe balance); without
//!   credentials the honest answer is NotConfigured.
//! - Wave 111: `GET /payment-links/:id/stats` — views + payments.
//! - Wave 112: `GET /transactions/:id/receipt.pdf`.
//! - Wave 113: admin user management — list / suspend / activate.

use axum::extract::{Path, State};
use axum::http::{header, StatusCode};
use axum::response::IntoResponse;
use axum::Json;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use miraclepay_domain::api_key::ApiScope;

use crate::auth_middleware::AuthUser;
use crate::dto::{ApiError, ApiJson, ApiQuery};
use crate::state::AppState;

/// Read access (owner / platform admin / any active team member).
/// v0.0.9 Wave B: team roles are enforced via `crate::access`;
/// write paths below require staff/admin explicitly.
async fn merchant_owned(state: &AppState, auth: &AuthUser, merchant_id: &str) -> bool {
    crate::access::has_access(state, auth, merchant_id, crate::access::VIEWER).await
}

fn require_admin(auth: &AuthUser) -> Result<(), ApiError> {
    if auth.role == "admin" {
        Ok(())
    } else {
        Err(ApiError::Forbidden("admin only".to_string()))
    }
}

// ---------------------------------------------------------------------
// Wave 96 — onboarding checklist
// ---------------------------------------------------------------------

/// `GET /merchants/:id/onboarding`
pub async fn onboarding(
    auth: AuthUser,
    State(state): State<AppState>,
    Path(merchant_id): Path<String>,
) -> Result<Json<Value>, ApiError> {
    if !merchant_owned(&state, &auth, &merchant_id).await {
        return Err(ApiError::Forbidden("forbidden".to_string()));
    }
    let merchant = state
        .merchants
        .read()
        .await
        .get(&merchant_id)
        .cloned()
        .ok_or_else(|| ApiError::NotFound("merchant".to_string()))?;
    let owner = state
        .users
        .read()
        .await
        .get(&merchant.owner_user_id)
        .cloned();
    let steps = [
        (
            "email_verified",
            "Verify your email address",
            owner.map(|u| u.email_verified).unwrap_or(false),
        ),
        (
            "webhook_configured",
            "Set your webhook URL",
            merchant
                .webhook_url
                .as_deref()
                .map(|url| !url.trim().is_empty())
                .unwrap_or(false),
        ),
        (
            "gateway_configured",
            "Configure a payment gateway",
            state
                .gateway_configs
                .read()
                .await
                .get(&merchant_id)
                .map(|v| !v.is_empty())
                .unwrap_or(false),
        ),
        (
            "kyc_submitted",
            "Submit KYC documents",
            state
                .kyc_profiles
                .read()
                .await
                .values()
                .any(|k| k.merchant_id == merchant_id),
        ),
        (
            "payment_link_created",
            "Create your first payment link",
            state
                .payment_links
                .read()
                .await
                .values()
                .any(|l| l.merchant_id == merchant_id),
        ),
        (
            "api_key_created",
            "Create an API key",
            state
                .api_keys
                .read()
                .await
                .values()
                .any(|k| k.merchant_id == merchant_id),
        ),
        (
            "branding_set",
            "Set your checkout branding",
            state
                .merchant_settings
                .read()
                .await
                .get(&merchant_id)
                .map(|s| s.brand_name.is_some())
                .unwrap_or(false),
        ),
        (
            "first_payment",
            "Receive your first payment",
            state
                .transactions
                .read()
                .await
                .values()
                // v0.0.7: only a COMPLETED payment completes this
                // step (previously any transaction, even a merely
                // processing one, counted).
                .any(|t| {
                    t.merchant_id == merchant_id
                        && t.status == miraclepay_domain::transaction::TxStatus::Completed
                }),
        ),
    ];
    let done = steps.iter().filter(|(_, _, done)| *done).count();
    let total = steps.len();
    Ok(Json(json!({
        "merchant_id": merchant_id,
        "steps": steps.iter().map(|(id, label, done)| json!({"id": id, "label": label, "done": done})).collect::<Vec<_>>(),
        "completed": done,
        "total": total,
        "percent": (done * 100).checked_div(total).unwrap_or(100),
    })))
}

// ---------------------------------------------------------------------
// Wave 102 — team members
// ---------------------------------------------------------------------

/// A merchant team membership (Wave 102; invite lifecycle and
/// account linking added v0.0.9 Wave B).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TeamMember {
    pub id: String,
    pub merchant_id: String,
    pub email: String,
    /// "admin" | "staff" | "viewer" (merchant-scoped roles).
    pub role: String,
    pub invited_by: String,
    pub created_at: chrono::DateTime<chrono::Utc>,
    /// Linked platform account, set when the invite is accepted.
    /// Legacy roster rows have none and match by email instead.
    #[serde(default)]
    pub user_id: Option<String>,
    /// "invited" (no access yet) | "active". Legacy rows written
    /// before invites existed default to "active": they were added
    /// as members outright.
    #[serde(default = "default_member_status")]
    pub status: String,
    /// SHA-256 hash of the invite token (raw token shown once to
    /// the inviter and emailed to the invitee; never stored raw).
    #[serde(default)]
    pub invite_token_hash: Option<String>,
    /// Invite expiry (7 days from creation).
    #[serde(default)]
    pub invite_expires_at: Option<chrono::DateTime<chrono::Utc>>,
}

fn default_member_status() -> String {
    "active".to_string()
}

fn member_json(m: &TeamMember) -> Value {
    json!({
        "id": m.id, "email": m.email, "role": m.role,
        "status": m.status, "user_id": m.user_id,
        "created_at": m.created_at,
        "invite_expires_at": m.invite_expires_at,
    })
}

#[derive(Debug, Deserialize)]
pub struct InviteReq {
    pub email: String,
    pub role: String,
}

/// `GET /merchants/:id/team`
pub async fn list_team(
    auth: AuthUser,
    State(state): State<AppState>,
    Path(merchant_id): Path<String>,
) -> Result<Json<Value>, ApiError> {
    if !merchant_owned(&state, &auth, &merchant_id).await {
        return Err(ApiError::Forbidden("forbidden".to_string()));
    }
    let mut members: Vec<Value> = state
        .merchant_members
        .read()
        .await
        .values()
        .filter(|m| m.merchant_id == merchant_id)
        .map(member_json)
        .collect();
    members.sort_by(|a, b| a["email"].as_str().cmp(&b["email"].as_str()));
    let owner = state
        .merchants
        .read()
        .await
        .get(&merchant_id)
        .map(|m| m.owner_user_id.clone());
    Ok(Json(json!({"members": members, "owner_user_id": owner})))
}

/// `POST /merchants/:id/team` — invite by email + role
/// (v0.0.9 Wave B). Creates an `invited` membership with a
/// single-use token (7-day expiry): the raw token is returned
/// once to the inviter and queued as an email to the invitee.
/// The invite grants no access until accepted via
/// `POST /team/invites/accept`. Team management requires the
/// owner or a team `admin`.
pub async fn invite_team_member(
    auth: AuthUser,
    State(state): State<AppState>,
    Path(merchant_id): Path<String>,
    ApiJson(req): ApiJson<InviteReq>,
) -> Result<(StatusCode, Json<Value>), ApiError> {
    crate::access::require_access(&state, &auth, &merchant_id, crate::access::ADMIN).await?;
    if !matches!(req.role.as_str(), "admin" | "staff" | "viewer") {
        return Err(ApiError::BadRequest(
            "role must be admin, staff or viewer".to_string(),
        ));
    }
    let email = req.email.trim().to_lowercase();
    if !email.contains('@') {
        return Err(ApiError::BadRequest("invalid email".to_string()));
    }
    // The owner cannot be invited to their own merchant.
    {
        let merchants = state.merchants.read().await;
        let users = state.users.read().await;
        if let Some(merchant) = merchants.get(&merchant_id) {
            if let Some(owner) = users.get(&merchant.owner_user_id) {
                if owner.email.eq_ignore_ascii_case(&email) {
                    return Err(ApiError::Conflict(
                        "the merchant owner already has full access".to_string(),
                    ));
                }
            }
        }
    }
    let raw_token = {
        use rand_core::{OsRng, RngCore};
        let mut bytes = [0u8; 32];
        OsRng.fill_bytes(&mut bytes);
        let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
        format!("mpinv_{hex}")
    };
    let member = TeamMember {
        id: miraclepay_domain::ids::new_id("tmb"),
        merchant_id: merchant_id.clone(),
        email: email.clone(),
        role: req.role.clone(),
        invited_by: auth.user_id.clone(),
        created_at: chrono::Utc::now(),
        user_id: None,
        status: "invited".to_string(),
        invite_token_hash: Some(crate::refresh::hash_refresh_token(&raw_token)),
        invite_expires_at: Some(chrono::Utc::now() + chrono::Duration::days(7)),
    };
    {
        let mut members = state.merchant_members.write().await;
        if members
            .values()
            .any(|m| m.merchant_id == merchant_id && m.email == email)
        {
            return Err(ApiError::Conflict("already a team member".to_string()));
        }
        members.insert(member.id.clone(), member.clone());
    }
    let business = state
        .merchants
        .read()
        .await
        .get(&merchant_id)
        .map(|m| m.business_name.clone())
        .unwrap_or_else(|| merchant_id.clone());
    crate::notify::queue_email(
        &state,
        Some(merchant_id.clone()),
        None,
        "team.invite",
        &email,
        &format!("You were invited to {business} on MiraclePay"),
        format!(
            "You were invited to join {business} as {} on MiraclePay.\n\
             Accept the invite with this token (valid 7 days): {raw_token}\n\
             Invite: {}",
            member.role, member.id
        ),
        &member.id,
    )
    .await;
    state.audit(
        Some(auth.user_id.clone()),
        Some(merchant_id.clone()),
        "team.invite",
        "team_member",
        Some(member.id.clone()),
    );
    Ok((
        StatusCode::CREATED,
        Json(json!({
            "id": member.id, "email": member.email, "role": member.role,
            "status": member.status,
            // Shown once to the inviter (also emailed); only the
            // hash is stored.
            "invite_token": raw_token,
            "invite_expires_at": member.invite_expires_at,
        })),
    ))
}

/// Body of `POST /team/invites/accept`.
#[derive(Debug, Deserialize)]
pub struct AcceptInviteReq {
    pub token: String,
}

/// `POST /team/invites/accept` (v0.0.9 Wave B) — the signed-in
/// user accepts an invite, linking their account to the
/// membership. Works for an existing account or one just
/// registered with the invited email; the account email must
/// match the invite email.
pub async fn accept_team_invite(
    auth: AuthUser,
    State(state): State<AppState>,
    ApiJson(req): ApiJson<AcceptInviteReq>,
) -> Result<Json<Value>, ApiError> {
    let hash = crate::refresh::hash_refresh_token(req.token.trim());
    let user_email = state
        .users
        .read()
        .await
        .get(&auth.user_id)
        .map(|u| u.email.clone())
        .ok_or(ApiError::Unauthorized)?;
    let accepted = {
        let mut members = state.merchant_members.write().await;
        let member = members
            .values_mut()
            .find(|m| m.invite_token_hash.as_deref() == Some(hash.as_str()))
            .ok_or_else(|| ApiError::NotFound("invite".to_string()))?;
        if member.status != "invited" {
            return Err(ApiError::Conflict("invite already accepted".to_string()));
        }
        if member
            .invite_expires_at
            .is_some_and(|exp| exp <= chrono::Utc::now())
        {
            return Err(ApiError::Conflict("invite expired".to_string()));
        }
        if !member.email.eq_ignore_ascii_case(&user_email) {
            return Err(ApiError::Forbidden(
                "this invite was issued to a different email address".to_string(),
            ));
        }
        member.status = "active".to_string();
        member.user_id = Some(auth.user_id.clone());
        member.invite_token_hash = None;
        member.invite_expires_at = None;
        member.clone()
    };
    state.audit(
        Some(auth.user_id.clone()),
        Some(accepted.merchant_id.clone()),
        "team.invite_accepted",
        "team_member",
        Some(accepted.id.clone()),
    );
    Ok(Json(json!({
        "ok": true,
        "merchant_id": accepted.merchant_id,
        "role": accepted.role,
        "status": accepted.status,
    })))
}

/// Body of `PATCH /merchants/:id/team/:member_id`.
#[derive(Debug, Deserialize)]
pub struct UpdateTeamRoleReq {
    pub role: String,
}

/// `PATCH /merchants/:id/team/:member_id` — change a member's
/// role (owner / team admin only).
pub async fn update_team_member_role(
    auth: AuthUser,
    State(state): State<AppState>,
    Path((merchant_id, member_id)): Path<(String, String)>,
    ApiJson(req): ApiJson<UpdateTeamRoleReq>,
) -> Result<Json<Value>, ApiError> {
    crate::access::require_access(&state, &auth, &merchant_id, crate::access::ADMIN).await?;
    if !matches!(req.role.as_str(), "admin" | "staff" | "viewer") {
        return Err(ApiError::BadRequest(
            "role must be admin, staff or viewer".to_string(),
        ));
    }
    let mut members = state.merchant_members.write().await;
    let member = members
        .get_mut(&member_id)
        .filter(|m| m.merchant_id == merchant_id)
        .ok_or_else(|| ApiError::NotFound("team member".to_string()))?;
    member.role = req.role.clone();
    Ok(Json(member_json(member)))
}

/// `DELETE /merchants/:id/team/:member_id`
pub async fn remove_team_member(
    auth: AuthUser,
    State(state): State<AppState>,
    Path((merchant_id, member_id)): Path<(String, String)>,
) -> Result<Json<Value>, ApiError> {
    crate::access::require_access(&state, &auth, &merchant_id, crate::access::ADMIN).await?;
    let mut members = state.merchant_members.write().await;
    match members.get(&member_id) {
        Some(m) if m.merchant_id == merchant_id => {
            members.remove(&member_id);
            Ok(Json(json!({"ok": true})))
        }
        _ => Err(ApiError::NotFound("team member".to_string())),
    }
}

// ---------------------------------------------------------------------
// Wave 105 — CSV export
// ---------------------------------------------------------------------

#[derive(Debug, Deserialize)]
pub struct ExportQuery {
    /// v0.0.7: optional — defaults to the caller's own merchant
    /// (token scope, else first owned) when absent.
    pub merchant_id: Option<String>,
}

/// v0.0.7 (audit F1/F10): resolve the merchant a search/export
/// call applies to — the explicit `merchant_id` when given, else
/// the caller's token-scoped merchant, else their first owned
/// merchant. `None` when the caller has no merchant at all.
async fn default_merchant_id(
    state: &AppState,
    auth: &AuthUser,
    requested: Option<String>,
) -> Option<String> {
    if requested.is_some() {
        return requested;
    }
    if let Some(scoped) = auth.merchant_id.clone() {
        return Some(scoped);
    }
    let accessible =
        crate::access::accessible_merchant_ids(&state, auth, crate::access::VIEWER).await;
    let merchants = state.merchants.read().await;
    let mut owned: Vec<&miraclepay_domain::merchant::Merchant> = merchants
        .values()
        .filter(|merchant| accessible.contains(&merchant.id))
        .collect();
    owned.sort_by_key(|merchant| merchant.created_at);
    owned.first().map(|merchant| merchant.id.clone())
}

fn csv_escape(field: &str) -> String {
    if field.contains(',') || field.contains('"') || field.contains('\n') {
        format!("\"{}\"", field.replace('"', "\"\""))
    } else {
        field.to_string()
    }
}

/// `GET /transactions/export.csv?merchant_id=`
pub async fn export_transactions_csv(
    auth: AuthUser,
    State(state): State<AppState>,
    ApiQuery(query): ApiQuery<ExportQuery>,
) -> Result<impl IntoResponse, ApiError> {
    let merchant_id = default_merchant_id(&state, &auth, query.merchant_id)
        .await
        .ok_or_else(|| {
            ApiError::Unprocessable(
                "merchant_id is required and the caller has no merchant".to_string(),
            )
        })?;
    if !merchant_owned(&state, &auth, &merchant_id).await {
        return Err(ApiError::Forbidden("forbidden".to_string()));
    }
    let mut rows = vec!["id,created_at,gateway,amount_minor,currency,status,reference".to_string()];
    let mut txs: Vec<_> = state
        .transactions
        .read()
        .await
        .values()
        .filter(|t| t.merchant_id == merchant_id)
        .cloned()
        .collect();
    txs.sort_by_key(|t| t.created_at);
    for tx in txs {
        rows.push(
            [
                tx.id.clone(),
                tx.created_at.to_rfc3339(),
                tx.gateway.clone(),
                tx.amount.amount_minor.to_string(),
                tx.amount.currency.code().to_string(),
                format!("{:?}", tx.status),
                tx.reference.clone().unwrap_or_default(),
            ]
            .iter()
            .map(|f| csv_escape(f))
            .collect::<Vec<_>>()
            .join(","),
        );
    }
    Ok((
        [
            (header::CONTENT_TYPE, "text/csv; charset=utf-8"),
            (
                header::CONTENT_DISPOSITION,
                "attachment; filename=\"transactions.csv\"",
            ),
        ],
        rows.join("\n"),
    ))
}

// ---------------------------------------------------------------------
// Wave 106 — dashboard search
// ---------------------------------------------------------------------

#[derive(Debug, Deserialize)]
pub struct SearchQuery {
    pub q: String,
    /// v0.0.7: optional — defaults like [`ExportQuery::merchant_id`].
    pub merchant_id: Option<String>,
}

/// `GET /search?q=&merchant_id=`
pub async fn search(
    auth: AuthUser,
    State(state): State<AppState>,
    ApiQuery(query): ApiQuery<SearchQuery>,
) -> Result<Json<Value>, ApiError> {
    let merchant_id = default_merchant_id(&state, &auth, query.merchant_id)
        .await
        .ok_or_else(|| {
            ApiError::Unprocessable(
                "merchant_id is required and the caller has no merchant".to_string(),
            )
        })?;
    if !merchant_owned(&state, &auth, &merchant_id).await {
        return Err(ApiError::Forbidden("forbidden".to_string()));
    }
    let needle = query.q.trim().to_lowercase();
    if needle.is_empty() {
        return Ok(Json(
            json!({"transactions": [], "payment_links": [], "invoices": []}),
        ));
    }
    let transactions: Vec<Value> = state
        .transactions
        .read()
        .await
        .values()
        .filter(|t| t.merchant_id == merchant_id)
        .filter(|t| {
            t.id.to_lowercase().contains(&needle)
                || t.reference
                    .as_deref()
                    .map(|r| r.to_lowercase().contains(&needle))
                    .unwrap_or(false)
        })
        .take(20)
        .map(|t| json!({"id": t.id, "status": format!("{:?}", t.status), "amount_minor": t.amount.amount_minor}))
        .collect();
    let payment_links: Vec<Value> = state
        .payment_links
        .read()
        .await
        .values()
        .filter(|l| l.merchant_id == merchant_id)
        .filter(|l| {
            l.slug.to_lowercase().contains(&needle) || l.title.to_lowercase().contains(&needle)
        })
        .take(20)
        .map(|l| json!({"id": l.id, "slug": l.slug, "title": l.title}))
        .collect();
    let invoices: Vec<Value> = state
        .invoices
        .read()
        .await
        .values()
        .filter(|i| i.merchant_id == merchant_id)
        .filter(|i| {
            i.id.to_lowercase().contains(&needle) || i.number.to_lowercase().contains(&needle)
        })
        .take(20)
        .map(|i| json!({"id": i.id, "number": i.number, "status": format!("{:?}", i.status)}))
        .collect();
    Ok(Json(json!({
        "transactions": transactions,
        "payment_links": payment_links,
        "invoices": invoices,
    })))
}

// ---------------------------------------------------------------------
// Wave 108 — gateway test connection
// ---------------------------------------------------------------------

#[derive(Debug, Deserialize)]
pub struct TestGatewayReq {
    pub merchant_id: String,
}

/// `POST /gateways/:provider/test`
pub async fn test_gateway(
    auth: AuthUser,
    State(state): State<AppState>,
    Path(provider): Path<String>,
    ApiJson(req): ApiJson<TestGatewayReq>,
) -> Result<Json<Value>, ApiError> {
    crate::access::require_access(&state, &auth, &req.merchant_id, crate::access::STAFF).await?;
    let configs = state
        .gateway_configs
        .read()
        .await
        .get(&req.merchant_id)
        .cloned()
        .unwrap_or_default();
    let config = configs
        .iter()
        .find(|c| c.gateway.as_str() == provider.as_str())
        .cloned()
        .ok_or_else(|| {
            ApiError::BadRequest(format!("no {provider} configuration for this merchant"))
        })?;
    let transport = miraclepay_gateways::transport::ReqwestTransport::default();
    let detail = miraclepay_gateways::transport::test_connection(&transport, &config)
        .map_err(|e| ApiError::BadRequest(e.to_string()))?;
    Ok(Json(
        json!({"ok": true, "provider": provider, "detail": detail}),
    ))
}

// ---------------------------------------------------------------------
// Wave 111 — payment link stats
// ---------------------------------------------------------------------

/// `GET /payment-links/:id/stats`
pub async fn link_stats(
    auth: AuthUser,
    State(state): State<AppState>,
    Path(link_id): Path<String>,
) -> Result<Json<Value>, ApiError> {
    let link = state
        .payment_links
        .read()
        .await
        .get(&link_id)
        .cloned()
        .ok_or_else(|| ApiError::NotFound("payment link".to_string()))?;
    if !merchant_owned(&state, &auth, &link.merchant_id).await {
        return Err(ApiError::Forbidden("forbidden".to_string()));
    }
    let views = state
        .link_views
        .read()
        .await
        .get(&link_id)
        .copied()
        .unwrap_or(0);
    let (payments, completed) = {
        let link = &link;
        let txs = state.transactions.read().await;
        let mine: Vec<_> = txs
            .values()
            .filter(|t| {
                t.metadata.get("payment_link_slug").and_then(|v| v.as_str())
                    == Some(link.slug.as_str())
            })
            .collect();
        (
            mine.len(),
            mine.iter()
                .filter(|t| t.status == miraclepay_domain::transaction::TxStatus::Completed)
                .count(),
        )
    };
    Ok(Json(json!({
        "link_id": link_id,
        "views": views,
        "payments": payments,
        "completed_payments": completed,
        "conversion_percent": if views == 0 { 0 } else { completed as u64 * 100 / views.max(1) },
    })))
}

// ---------------------------------------------------------------------
// Wave 112 — receipt PDF
// ---------------------------------------------------------------------

/// `GET /transactions/:id/receipt.pdf`
pub async fn receipt_pdf(
    auth: AuthUser,
    State(state): State<AppState>,
    Path(tx_id): Path<String>,
) -> Result<impl IntoResponse, ApiError> {
    let tx = state
        .transactions
        .read()
        .await
        .get(&tx_id)
        .cloned()
        .ok_or_else(|| ApiError::NotFound("transaction".to_string()))?;
    if !merchant_owned(&state, &auth, &tx.merchant_id).await {
        return Err(ApiError::Forbidden("forbidden".to_string()));
    }
    let bytes = miraclepay_domain::invoice_pdf::render_receipt_pdf(&tx);
    Ok(([(header::CONTENT_TYPE, "application/pdf")], bytes))
}

// ---------------------------------------------------------------------
// Wave 113 — admin user management
// ---------------------------------------------------------------------

/// `GET /admin/users`
pub async fn admin_list_users(
    auth: AuthUser,
    State(state): State<AppState>,
) -> Result<Json<Value>, ApiError> {
    require_admin(&auth)?;
    let users: Vec<Value> = state
        .users
        .read()
        .await
        .values()
        .map(|u| {
            json!({
                "id": u.id, "name": u.name, "email": u.email,
                "role": format!("{:?}", u.role).to_lowercase(),
                "email_verified": u.email_verified, "suspended": u.suspended,
                "created_at": u.created_at,
            })
        })
        .collect();
    Ok(Json(json!({"users": users})))
}

async fn set_suspended(
    auth: &AuthUser,
    state: &AppState,
    user_id: &str,
    suspended: bool,
) -> Result<Json<Value>, ApiError> {
    require_admin(auth)?;
    if auth.user_id == user_id && suspended {
        return Err(ApiError::BadRequest(
            "an admin cannot suspend their own account".to_string(),
        ));
    }
    let mut users = state.users.write().await;
    let user = users
        .get_mut(user_id)
        .ok_or_else(|| ApiError::NotFound("user".to_string()))?;
    user.suspended = suspended;
    state.audit(
        Some(auth.user_id.clone()),
        None,
        if suspended {
            "admin.user_suspended"
        } else {
            "admin.user_activated"
        },
        "user",
        Some(user_id.to_string()),
    );
    Ok(Json(json!({"ok": true, "suspended": suspended})))
}

/// `POST /admin/users/:id/suspend`
pub async fn admin_suspend_user(
    auth: AuthUser,
    State(state): State<AppState>,
    Path(user_id): Path<String>,
) -> Result<Json<Value>, ApiError> {
    set_suspended(&auth, &state, &user_id, true).await
}

/// `POST /admin/users/:id/activate`
pub async fn admin_activate_user(
    auth: AuthUser,
    State(state): State<AppState>,
    Path(user_id): Path<String>,
) -> Result<Json<Value>, ApiError> {
    set_suspended(&auth, &state, &user_id, false).await
}

// Re-export so route wiring can scope-check API keys in one place.
pub fn payments_read_scope() -> ApiScope {
    ApiScope::PaymentsRead
}
