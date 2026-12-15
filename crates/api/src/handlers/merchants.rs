//! Merchant HTTP handlers for MiraclePay v0.0.1.
//!
//! Original clean-room implementation built on Axum 0.7.
//!
//! These handlers manage the merchant (business) records owned by the
//! authenticated user:
//!
//! * `POST   /merchants`                — [`create_merchant`]
//! * `GET    /merchants`                — [`list_my_merchants`]
//! * `GET    /merchants/{id}`           — [`get_merchant`]
//! * `PATCH  /merchants/{id}`           — [`update_merchant`]
//! * `GET    /merchants/{id}/balance`   — [`merchant_balance`]
//!
//! Ownership rules are enforced here, in the handler layer:
//!
//! * A merchant is always created for the authenticated user; any
//!   `owner_user_id` supplied in the request body is discarded.
//! * Listing only ever returns the caller's own merchants.
//! * Reading a merchant or its balance requires being its owner or a
//!   platform admin. Anyone else gets `404 Not Found` rather than
//!   `403 Forbidden`, so the existence of other users' merchants is
//!   not leaked.
//! * Updating a merchant is owner-only (admins who do not own the
//!   merchant cannot edit it) and likewise answers `404` for
//!   non-owners.
//!
//! All state lives in the shared [`AppState`](crate::state::AppState)
//! in-memory maps; the handlers below are the only writers of the
//! `merchants` map in this module.

use axum::{
    extract::{Path, State},
    http::StatusCode,
    Json,
};
use chrono::Utc;
use serde::Deserialize;

use miraclepay_domain::{
    ids::merchant_id,
    merchant::{validate_create, CreateMerchant, Merchant, MerchantStatus},
    money::Currency,
    settings,
    stats::{compute_balance, MerchantBalance},
};

use miraclepay_plugin_spi::PluginKind;

use crate::{auth_middleware::AuthUser, dto::ApiError, dto::ApiJson, state::AppState};

/// Request body for [`update_merchant`].
///
/// Every field is optional: a field left out (or sent as `null`) is
/// left unchanged on the stored merchant, while a supplied field
/// replaces the stored value. There is deliberately no way to change
/// `id`, `owner_user_id`, `email`, `country`, `status`, or
/// `created_at` through this endpoint.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct UpdateReq {
    /// New legal / trading name of the business.
    pub business_name: Option<String>,
    /// New contact phone number.
    pub phone: Option<String>,
    /// New URL notified about payment events for this merchant.
    pub webhook_url: Option<String>,
}

/// `POST /merchants` — create a merchant owned by the caller.
///
/// The owner is forced to the authenticated user, whatever the body
/// claims. The input is validated with the domain rules
/// ([`validate_create`]); every validation problem is reported at
/// once as a single `400 Bad Request` message. New merchants start
/// out [`MerchantStatus::Active`].
///
/// Responds `201 Created` with the stored merchant as JSON.
pub async fn create_merchant(
    auth: AuthUser,
    State(state): State<AppState>,
    Json(mut input): Json<CreateMerchant>,
) -> Result<(StatusCode, Json<Merchant>), ApiError> {
    // Ownership comes from the authenticated session, never the body.
    input.owner_user_id = auth.user_id.clone();

    validate_create(&input).map_err(|errors| ApiError::BadRequest(errors.join("; ")))?;

    let merchant = Merchant {
        id: merchant_id(),
        owner_user_id: input.owner_user_id,
        business_name: input.business_name,
        email: input.email,
        phone: input.phone,
        country: input.country,
        status: MerchantStatus::Active,
        webhook_url: input.webhook_url,
        custom_domain: None,
        created_at: Utc::now(),
    };

    state
        .merchants
        .write()
        .await
        .insert(merchant.id.clone(), merchant.clone());

    Ok((StatusCode::CREATED, Json(merchant)))
}

/// `GET /merchants` — list the merchants owned by the caller.
///
/// Merchants belonging to anyone else are never included, including
/// for admins: this is the "my merchants" view. Results are ordered
/// by creation time so the response is stable between calls.
pub async fn list_my_merchants(
    auth: AuthUser,
    State(state): State<AppState>,
) -> Result<Json<Vec<Merchant>>, ApiError> {
    // v0.0.9 Wave B: merchants the caller owns OR is an active
    // team member of (so staff/viewers can open the dashboard).
    let accessible =
        crate::access::accessible_merchant_ids(&state, &auth, crate::access::VIEWER).await;
    let merchants = state.merchants.read().await;

    let mut mine: Vec<Merchant> = merchants
        .values()
        .filter(|merchant| {
            merchant.owner_user_id == auth.user_id || accessible.contains(&merchant.id)
        })
        .cloned()
        .collect();
    mine.sort_by_key(|merchant| merchant.created_at);

    Ok(Json(mine))
}

/// `GET /merchants/{id}` — fetch one merchant by id.
///
/// Only the owner or a platform admin may read a merchant; for
/// everyone else the merchant is reported as not found.
pub async fn get_merchant(
    auth: AuthUser,
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<Merchant>, ApiError> {
    if !crate::access::has_access(&state, &auth, &id, crate::access::VIEWER).await {
        return Err(ApiError::NotFound(format!("merchant {id} not found")));
    }
    let merchants = state.merchants.read().await;
    let merchant = merchants
        .get(&id)
        .cloned()
        .ok_or_else(|| ApiError::NotFound(format!("merchant {id} not found")))?;

    Ok(Json(merchant))
}

/// `PATCH /merchants/{id}` — update a merchant's editable fields.
///
/// Owner-only: a caller who does not own the merchant (including an
/// admin) gets `404 Not Found`, matching [`get_merchant`]. Only the
/// fields present in the body are changed. A supplied
/// `business_name` must be non-empty and a supplied `webhook_url`
/// must be an `http://` or `https://` URL, mirroring the domain
/// creation rules; violations are `400 Bad Request` and leave the
/// stored merchant untouched.
///
/// Responds with the updated merchant as JSON.
pub async fn update_merchant(
    auth: AuthUser,
    State(state): State<AppState>,
    Path(id): Path<String>,
    ApiJson(update): ApiJson<UpdateReq>,
) -> Result<Json<Merchant>, ApiError> {
    // Validate the supplied fields before touching stored state, so
    // a rejected update is never partially applied.
    if let Some(name) = update.business_name.as_deref() {
        if name.trim().is_empty() {
            return Err(ApiError::BadRequest(
                "business_name must not be empty".to_string(),
            ));
        }
    }
    if let Some(url) = update.webhook_url.as_deref() {
        let url = url.trim();
        if !url.is_empty() && !url.starts_with("http://") && !url.starts_with("https://") {
            return Err(ApiError::BadRequest(
                "webhook_url must start with http:// or https://".to_string(),
            ));
        }
    }

    // Manage-level: owner, platform admin or team admin.
    if !crate::access::has_access(&state, &auth, &id, crate::access::ADMIN).await {
        return Err(ApiError::NotFound(format!("merchant {id} not found")));
    }
    let mut merchants = state.merchants.write().await;

    let merchant = merchants
        .get_mut(&id)
        .ok_or_else(|| ApiError::NotFound(format!("merchant {id} not found")))?;

    if let Some(business_name) = update.business_name {
        merchant.business_name = business_name;
    }
    if let Some(phone) = update.phone {
        merchant.phone = Some(phone);
    }
    if let Some(webhook_url) = update.webhook_url {
        merchant.webhook_url = Some(webhook_url);
    }

    Ok(Json(merchant.clone()))
}

/// `GET /merchants/{id}/balance` — the merchant's balance in BDT.
///
/// Access matches [`get_merchant`]: owner or platform admin, with
/// `404 Not Found` for everyone else (and for unknown ids). The
/// balance itself is pure domain arithmetic
/// ([`compute_balance`]): completed captures minus succeeded refunds
/// minus settlements already paid out, plus the still-pending total,
/// all in Bangladeshi taka — the platform's settlement currency.
pub async fn merchant_balance(
    auth: AuthUser,
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<MerchantBalance>, ApiError> {
    // Existence + access check first, so an unauthorized caller
    // cannot distinguish "no such merchant" from "not yours", and
    // cannot learn a balance for a merchant that does not exist.
    if !crate::access::has_access(&state, &auth, &id, crate::access::VIEWER).await {
        return Err(ApiError::NotFound(format!("merchant {id} not found")));
    }

    // Snapshot the three ledgers, then let the domain do the maths.
    // `compute_balance` itself restricts every sum to this merchant
    // and to the requested currency.
    let transactions: Vec<_> = state.transactions.read().await.values().cloned().collect();
    let refunds: Vec<_> = state.refunds.read().await.values().cloned().collect();
    let settlements: Vec<_> = state.settlements.read().await.values().cloned().collect();

    let balance = compute_balance(&id, &transactions, &refunds, &settlements, Currency::BDT);

    Ok(Json(balance))
}

// ---------------------------------------------------------------------------
// Custom domain registration (v0.0.8 W5, tenancy-lite)
// ---------------------------------------------------------------------------

/// Body of `PUT /merchants/:id/custom-domain`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct CustomDomainReq {
    /// The hostname to register (e.g. `pay.shop.example`), or
    /// `null` / empty to clear the merchant's custom domain.
    pub custom_domain: Option<String>,
}

/// `PUT /merchants/:id/custom-domain` — register (or clear) the
/// merchant's ONE custom domain. Owner-only (non-owners get 404,
/// matching [`get_merchant`]).
///
/// The value is validated and normalised by
/// [`miraclepay_domain::merchant::normalize_custom_domain`]:
/// invalid hostnames are `400 Bad Request`; a domain already
/// registered to a DIFFERENT merchant is `409 Conflict`. Setting
/// the domain the merchant already holds is a no-op success, so
/// retries are safe. The domain is stored on the merchant record
/// itself, so it persists with the `merchants` collection.
pub async fn set_custom_domain(
    auth: AuthUser,
    State(state): State<AppState>,
    Path(id): Path<String>,
    ApiJson(req): ApiJson<CustomDomainReq>,
) -> Result<Json<Merchant>, ApiError> {
    let normalised = match req.custom_domain.as_deref().map(str::trim) {
        None | Some("") => None,
        Some(raw) => Some(
            miraclepay_domain::merchant::normalize_custom_domain(raw)
                .map_err(ApiError::BadRequest)?,
        ),
    };

    if !crate::access::has_access(&state, &auth, &id, crate::access::ADMIN).await {
        return Err(ApiError::NotFound(format!("merchant {id} not found")));
    }
    let mut merchants = state.merchants.write().await;

    if let Some(domain) = normalised.as_deref() {
        if merchants
            .values()
            .any(|other| other.id != id && other.custom_domain.as_deref() == Some(domain))
        {
            return Err(ApiError::Conflict(format!(
                "custom domain {domain} is already registered to another merchant"
            )));
        }
    }

    let merchant = merchants
        .get_mut(&id)
        .ok_or_else(|| ApiError::NotFound(format!("merchant {id} not found")))?;
    merchant.custom_domain = normalised;
    let updated = merchant.clone();
    drop(merchants);
    state.audit(
        Some(auth.user_id.clone()),
        Some(id.clone()),
        "merchant.custom_domain_updated",
        "merchant",
        Some(id),
    );
    Ok(Json(updated))
}

// ---------------------------------------------------------------------------
// Merchant settings incl. checkout branding (Wave 37)
// ---------------------------------------------------------------------------

/// Default settings for a merchant that has never saved any:
/// platform fee applies, notifications on, no branding.
pub fn default_merchant_settings(merchant_id: &str) -> settings::MerchantSettings {
    settings::MerchantSettings {
        merchant_id: merchant_id.to_string(),
        fee_bps: None,
        auto_settle: false,
        settle_threshold_minor: 0,
        notify_on_payment: true,
        notify_on_refund: true,
        brand_name: None,
        brand_color: None,
        logo_url: None,
        checkout_message: None,
        payout_schedule: None,
        payout_day: None,
        webhook_transformer_plugin_id: None,
        allowed_domains: Vec::new(),
    }
}

/// `GET /merchants/:id/settings` — the merchant's settings
/// (defaults when never saved). Owner or admin.
pub async fn get_merchant_settings(
    auth: AuthUser,
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<settings::MerchantSettings>, ApiError> {
    if !crate::access::has_access(&state, &auth, &id, crate::access::VIEWER).await {
        return Err(ApiError::NotFound(format!("merchant {id} not found")));
    }
    let stored = state.merchant_settings.read().await;
    Ok(Json(
        stored
            .get(&id)
            .cloned()
            .unwrap_or_else(|| default_merchant_settings(&id)),
    ))
}

/// `PUT /merchants/:id/settings` — replace the merchant's
/// settings. Owner-only. Domain validation errors are returned
/// together as a 400.
pub async fn update_merchant_settings(
    auth: AuthUser,
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(mut body): Json<settings::MerchantSettings>,
) -> Result<Json<settings::MerchantSettings>, ApiError> {
    {
        if !state.merchants.read().await.contains_key(&id) {
            return Err(ApiError::NotFound(format!("merchant {id} not found")));
        }
        if !crate::access::has_access(&state, &auth, &id, crate::access::ADMIN).await {
            return Err(ApiError::Forbidden(
                "only the merchant owner or a team admin can change settings".to_string(),
            ));
        }
    }
    body.merchant_id = id.clone();
    // v0.0.9 Wave A: normalise the domain whitelist on save
    // (lower-case, strip `*.`/trailing dot, dedupe) so stored
    // entries always match the gate's comparison form.
    {
        let mut normalised: Vec<String> = Vec::new();
        for entry in &body.allowed_domains {
            let domain = settings::normalize_allowed_domain(entry).map_err(ApiError::BadRequest)?;
            if !normalised.contains(&domain) {
                normalised.push(domain);
            }
        }
        body.allowed_domains = normalised;
    }
    settings::validate_merchant_settings(&body).map_err(|errors| {
        ApiError::BadRequest(format!("invalid merchant settings: {}", errors.join("; ")))
    })?;
    // Stream D (spec §3.2): the webhook-transformer opt-in must
    // name a real, loadable `webhook_transformer` plugin. The
    // domain layer checks only the id charset (it cannot see
    // plugins); existence, kind and load state are checked here,
    // after domain validation and before the settings are stored.
    // `enabled` is deliberately NOT required at PUT time — an
    // admin may temporarily disable the plugin; dispatch then
    // skips it and keeps the original payload, so a settings value
    // survives plugin maintenance.
    if let Some(plugin_id) = body.webhook_transformer_plugin_id.as_deref() {
        let plugins = state.plugins.read().await;
        let names_transformer = plugins.values().any(|plugin| {
            plugin.id() == plugin_id
                && plugin.kind() == Some(PluginKind::WebhookTransformer)
                && plugin.load_error.is_none()
        });
        if !names_transformer {
            return Err(ApiError::BadRequest(format!(
                "webhook_transformer_plugin_id does not name a webhook_transformer plugin: {plugin_id}"
            )));
        }
    }
    state
        .merchant_settings
        .write()
        .await
        .insert(id.clone(), body.clone());
    state.audit(
        Some(auth.user_id.clone()),
        Some(id.clone()),
        "merchant.settings_updated",
        "merchant",
        None,
    );
    Ok(Json(body))
}

// ---------------------------------------------------------------------------
// Merchant analytics (Wave 41) — feeds the dashboard chart
// ---------------------------------------------------------------------------

/// Query for [`merchant_analytics`].
#[derive(Debug, Clone, Default, serde::Deserialize)]
pub struct MerchantAnalyticsQuery {
    /// Days of daily series (clamped 1..=90, default 14).
    pub days: Option<u32>,
}

/// `GET /merchants/:id/analytics` — the merchant's own daily
/// series (same aggregation as the admin platform analytics,
/// scoped to one merchant). Owner or admin.
pub async fn merchant_analytics(
    auth: AuthUser,
    State(state): State<AppState>,
    Path(id): Path<String>,
    axum::extract::Query(query): axum::extract::Query<MerchantAnalyticsQuery>,
) -> Result<Json<serde_json::Value>, ApiError> {
    if !crate::access::has_access(&state, &auth, &id, crate::access::VIEWER).await {
        return Err(ApiError::NotFound(format!("merchant {id} not found")));
    }
    let days = query.days.unwrap_or(14).clamp(1, 90);
    let transactions = state.transactions.read().await;
    let txs: Vec<_> = transactions
        .values()
        .filter(|tx| tx.merchant_id == id)
        .cloned()
        .collect();
    drop(transactions);
    let daily = miraclepay_domain::analytics::daily_series(&txs, days, Utc::now());
    let total_volume: i64 = daily.iter().map(|day| day.volume_minor).sum();
    let total_completed: u64 = daily.iter().map(|day| day.completed).sum();
    Ok(Json(serde_json::json!({
        "days": days,
        "daily": daily,
        "total_volume_minor": total_volume,
        "total_completed": total_completed,
    })))
}
