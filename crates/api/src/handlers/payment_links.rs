//! Payment-link handlers for MiraclePay v0.0.1.
//!
//! Original clean-room implementation. A payment link is a
//! merchant-owned, slug-addressed page a customer can open to pay.
//! The authenticated handlers manage links for merchants the caller
//! owns; the two `public_*` / `pay_*` handlers are unauthenticated
//! and are addressed by the link's public slug, never by its id.
//!
//! Routes served here:
//!
//! * `POST   /payment-links`               — [`create_link`]
//! * `GET    /payment-links`               — [`list_links`]
//! * `GET    /payment-links/{id}`          — [`get_link`]
//! * `POST   /payment-links/{id}/deactivate` — [`deactivate_link`]
//! * `GET    /payment-links/public/{slug}`      — [`public_link`]
//! * `POST   /payment-links/public/{slug}/pay`  — [`pay_link`]
//!
//! (Before v0.0.3.3 the two public handlers were mounted on
//! `/pay/{slug}` — outside the versioned API, and shadowing the
//! hosted pay page's own browser URL. The canonical contract is
//! the `/api/v1/payment-links/public/…` pair above, which is what
//! the frontend has always called; `/pay/{slug}` is now purely
//! the browser page, served by the embedded frontend.)

use axum::extract::{Path, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use chrono::Utc;
use serde::{Deserialize, Serialize};

use miraclepay_domain::errors::DomainError;
use miraclepay_domain::ids::{payment_link_id, transaction_id};
use miraclepay_domain::money::{Currency, Money};
use miraclepay_domain::payment_link::{slugify, PaymentLink, Recurrence, RecurringInstance};
use miraclepay_domain::transaction::{Transaction, TxStatus};
use miraclepay_gateways::types::GatewayId;

use crate::auth_middleware::AuthUser;
use crate::dto::{ApiError, ApiJson, ApiQuery};
use crate::state::AppState;

// ---------------------------------------------------------------------------
// Request / response bodies
// ---------------------------------------------------------------------------

/// Body of `POST /payment-links`.
#[derive(Debug, Deserialize)]
pub struct CreateLinkRequest {
    /// Merchant that will own the new link. Must belong to the caller.
    pub merchant_id: String,
    /// Human-readable title shown to the customer; also slugified
    /// into the link's public slug.
    pub title: String,
    /// Optional longer description shown to the customer.
    pub description: Option<String>,
    /// Fixed amount, in minor units. `None` makes the link
    /// open-amount: the customer chooses the amount when paying.
    pub amount_minor: Option<i64>,
    /// ISO 4217 currency code for `amount_minor`, e.g. `"BDT"`.
    pub currency: String,
    /// Whether checkout must collect the customer's phone number.
    pub collect_phone: bool,
    /// Whether checkout must collect the customer's email address.
    pub collect_email: bool,
    /// Optional cap on the number of times the link may be used.
    /// `Some(1)` makes the link one-time (Wave 15). `Some(0)` is
    /// rejected: a link that can never be used is a mistake.
    pub max_uses: Option<u32>,
    /// Wave 15: absolute expiry for the link (RFC 3339). Must be in
    /// the future. Takes precedence over `expires_in_hours`.
    pub expires_at: Option<chrono::DateTime<Utc>>,
    /// Wave 15: relative expiry — hours from creation. Must be > 0.
    pub expires_in_hours: Option<i64>,
    /// v0.0.9 Wave C: recurrence interval in days (1..=366).
    /// Setting it makes the link recurring: each payment settles
    /// one cycle and the next payable instance falls due one
    /// interval later. Requires a fixed `amount_minor`.
    #[serde(default)]
    pub recurrence_interval_days: Option<u32>,
    /// v0.0.9 Wave C: maximum number of recurring cycles
    /// (`None` = until deactivated/expired). Only meaningful
    /// with `recurrence_interval_days`.
    #[serde(default)]
    pub recurrence_max_cycles: Option<u32>,
}

/// Validate + build the recurrence schedule from a create
/// request (v0.0.9 Wave C). Pure — unit-tested.
fn resolve_recurrence(req: &CreateLinkRequest) -> Result<Option<Recurrence>, ApiError> {
    match req.recurrence_interval_days {
        None => {
            if req.recurrence_max_cycles.is_some() {
                return Err(ApiError::BadRequest(
                    "recurrence_max_cycles requires recurrence_interval_days".to_string(),
                ));
            }
            Ok(None)
        }
        Some(interval_days) => {
            if !(1..=366).contains(&interval_days) {
                return Err(ApiError::BadRequest(
                    "recurrence_interval_days must be between 1 and 366".to_string(),
                ));
            }
            if req.recurrence_max_cycles == Some(0) {
                return Err(ApiError::BadRequest(
                    "recurrence_max_cycles must be at least 1 when set".to_string(),
                ));
            }
            if req.amount_minor.is_none() {
                return Err(ApiError::BadRequest(
                    "a recurring link requires a fixed amount_minor".to_string(),
                ));
            }
            Ok(Some(Recurrence {
                interval_days,
                max_cycles: req.recurrence_max_cycles,
            }))
        }
    }
}

/// Resolve a link's expiry from the create request (Wave 15).
///
/// Explicit `expires_at` wins over `expires_in_hours`; both must
/// describe a future moment or the request is rejected.
fn resolve_expiry(
    req: &CreateLinkRequest,
    now: chrono::DateTime<Utc>,
) -> Result<Option<chrono::DateTime<Utc>>, ApiError> {
    if let Some(at) = req.expires_at {
        if at <= now {
            return Err(ApiError::BadRequest(
                "expires_at must be in the future".to_string(),
            ));
        }
        return Ok(Some(at));
    }
    if let Some(hours) = req.expires_in_hours {
        if hours <= 0 {
            return Err(ApiError::BadRequest(
                "expires_in_hours must be greater than zero".to_string(),
            ));
        }
        return Ok(Some(now + chrono::Duration::hours(hours)));
    }
    Ok(None)
}

/// Query of `GET /payment-links`.
#[derive(Debug, Deserialize)]
pub struct ListLinksQuery {
    /// Restrict the listing to a single merchant, when given.
    pub merchant_id: Option<String>,
    /// Wave 11: optional 1-based page number (see `pagination`).
    pub page: Option<u32>,
    /// Wave 11: optional page size (clamped to 1..=100).
    pub per_page: Option<u32>,
}

/// Public, unauthenticated view of a usable payment link.
///
/// Deliberately omits internal fields (id, use counts, caps,
/// timestamps): a customer only needs to know what they are paying
/// for, how much, to whom, and what contact details are collected.
#[derive(Debug, Serialize)]
pub struct PublicLinkView {
    /// Title shown to the customer.
    pub title: String,
    /// Optional description shown to the customer.
    pub description: Option<String>,
    /// Fixed amount, or `None` for an open-amount link.
    pub amount: Option<Money>,
    /// Trading name of the merchant being paid.
    pub merchant_name: String,
    /// Whether checkout must collect the customer's phone number.
    pub collect_phone: bool,
    /// Whether checkout must collect the customer's email address.
    pub collect_email: bool,
    /// Gateway ids the payer may choose from: the merchant's
    /// configured gateways when they have configured any, otherwise
    /// every supported gateway (the merchant has not restricted the
    /// choice). Ids only — never credentials or config values.
    pub gateways: Vec<String>,
    /// Receiving numbers for the offered gateways, so the pay page
    /// can tell the payer which account number to send money to
    /// once they pick a gateway. Only gateways that actually have a
    /// merchant number configured appear here. Payer-safe by
    /// design: a receiving number is the account the merchant
    /// publicly asks payers to pay into, and each entry carries
    /// ONLY the gateway id and that number — never `api_key`,
    /// `api_secret`, or any other config value.
    pub receiving_numbers: Vec<ReceivingNumber>,
    /// Crypto assets the merchant accepts through the `crypto`
    /// gateway (v0.0.8 W2), as tickers (`["btc", "usdt"]`) — NAMES
    /// ONLY, so the pay page can offer the asset choice. Receiving
    /// addresses are deliberately NOT listed here: a payer sees
    /// exactly one address — the selected asset's — on the hosted
    /// checkout view, never the full set. Empty when crypto is not
    /// offered / configured.
    pub crypto_assets: Vec<String>,
    /// Per-merchant checkout branding (Wave 37).
    pub branding: PublicBranding,
    /// Platform support email (Challenge Wave 4) from platform
    /// settings, for the pay page's trust/recourse block.
    pub support_email: String,
    /// Whether this is a recurring link (v0.0.9 Wave C): each
    /// payment settles one cycle and the next instance falls due
    /// `recurrence_interval_days` later.
    pub recurring: bool,
    /// Recurrence interval in days, for recurring links.
    pub recurrence_interval_days: Option<u32>,
    /// When the next cycle falls due; `None` before the first
    /// payment (cycle 1 is due immediately) and for one-off links.
    pub next_due_at: Option<chrono::DateTime<Utc>>,
    /// Merchant instructions per gateway (Challenge Wave 4): the
    /// `extra["instructions"]` of each offered gateway's config,
    /// for gateways that set it. Only the instruction TEXT the
    /// merchant wrote for payers crosses — no other config value.
    pub gateway_instructions: Vec<GatewayInstruction>,
    /// Per-gateway payer fee schedule (Wave D1 F11): only gateways
    /// whose config charges a fee appear, carrying ONLY the two fee
    /// numbers the checkout fee row already discloses after
    /// creation — so the pay page can show the same fee row before
    /// the payer commits. No other config value crosses.
    pub gateway_fees: Vec<GatewayFee>,
}

/// One gateway's payer fee schedule, as exposed on the public pay
/// page. Mirrors `GatewayConfig::fee_for`: payable = base +
/// fee_fixed_minor + round(base * fee_percent_bps / 10_000).
#[derive(Debug, Serialize)]
pub struct GatewayFee {
    pub gateway: String,
    pub fee_fixed_minor: i64,
    pub fee_percent_bps: u32,
}

/// One gateway's receiving (merchant / agent) account number, as
/// exposed on the public pay page. See
/// [`PublicLinkView::receiving_numbers`] for the payer-safety
/// rationale.
/// One merchant instruction entry of [`PublicLinkView`] (Wave 4).
#[derive(Debug, Clone, Serialize)]
pub struct GatewayInstruction {
    pub gateway: String,
    pub instructions: String,
}

#[derive(Debug, Serialize)]
pub struct ReceivingNumber {
    /// Gateway id, e.g. `"bkash"` — matches an entry of
    /// [`PublicLinkView::gateways`].
    pub gateway: String,
    /// The merchant's account number at that gateway, taken solely
    /// from `GatewayConfig::merchant_number`.
    pub number: String,
}

/// The branding slice of [`PublicLinkView`]: everything optional —
/// an unbranded merchant gets all `None` and the platform default
/// look.
#[derive(Debug, Clone, Serialize)]
pub struct PublicBranding {
    pub display_name: Option<String>,
    pub brand_color: Option<String>,
    pub logo_url: Option<String>,
    pub checkout_message: Option<String>,
}

/// Body of `POST /payment-links/public/{slug}/pay`.
#[derive(Debug, Deserialize)]
pub struct PayLinkRequest {
    /// Amount in minor units. Required for open-amount links;
    /// ignored when the link carries a fixed amount.
    pub amount_minor: Option<i64>,
    /// Customer's phone number, when collected / supplied.
    pub customer_phone: Option<String>,
    /// Customer's email address, when collected / supplied.
    pub customer_email: Option<String>,
    /// Gateway the customer chose to pay through, e.g. `"bkash"`.
    pub gateway: String,
}

/// Response of `POST /payment-links/public/{slug}/pay`: the pending
/// transaction that the payment attempt created.
#[derive(Debug, Serialize)]
pub struct PayLinkResponse {
    /// Identifier of the newly created transaction.
    pub transaction_id: String,
    /// Status of that transaction (always `pending` at creation).
    pub status: TxStatus,
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/// Map a poisoned-lock failure onto an internal API error.
fn lock_error() -> ApiError {
    ApiError::Internal("internal state lock poisoned".to_string())
}

/// Fail with `Forbidden` unless `merchant_id` names a merchant owned
/// by `auth`; `NotFound` when no such merchant exists at all.
fn ensure_merchant_owned(
    state: &AppState,
    auth: &AuthUser,
    merchant_id: &str,
) -> Result<(), ApiError> {
    ensure_merchant_access(state, auth, merchant_id, crate::access::VIEWER)
}

/// v0.0.9 Wave B: role-aware variant (viewer reads, staff writes).
fn ensure_merchant_access(
    state: &AppState,
    auth: &AuthUser,
    merchant_id: &str,
    min: u8,
) -> Result<(), ApiError> {
    let merchants = state.merchants.try_read().map_err(|_| lock_error())?;
    if !merchants.contains_key(merchant_id) {
        return Err(ApiError::NotFound(format!(
            "merchant {merchant_id} not found"
        )));
    }
    drop(merchants);
    match crate::access::merchant_access_sync(state, auth, merchant_id) {
        Some(level) if level >= min => Ok(()),
        _ => Err(ApiError::Forbidden(
            "merchant belongs to another user".to_string(),
        )),
    }
}

/// Whether `merchant_id` names a merchant owned by `auth`
/// (a merchant missing from the map is treated as not owned).
fn merchant_owned(state: &AppState, auth: &AuthUser, merchant_id: &str) -> bool {
    crate::access::merchant_access_sync(state, auth, merchant_id)
        .is_some_and(|level| level >= crate::access::VIEWER)
}

/// Trading name of a merchant, or an empty string when the merchant
/// record is gone (a public page should not fail over that).
fn merchant_name(state: &AppState, merchant_id: &str) -> String {
    match state.merchants.try_read() {
        Ok(merchants) => merchants
            .get(merchant_id)
            .map(|merchant| merchant.business_name.clone())
            .unwrap_or_default(),
        Err(_) => String::new(),
    }
}

/// Translate a [`DomainError`] raised while using a link into the
/// API error that best describes it to the caller.
fn map_link_use_error(error: DomainError) -> ApiError {
    match error {
        DomainError::LinkInactive => ApiError::Conflict("payment link is inactive".to_string()),
        DomainError::LinkExhausted => {
            ApiError::Conflict("payment link has reached its maximum number of uses".to_string())
        }
        other => ApiError::BadRequest(other.to_string()),
    }
}

// ---------------------------------------------------------------------------
// Authenticated handlers
// ---------------------------------------------------------------------------

/// Create a payment link for a merchant the caller owns.
///
/// The public slug is the slugified title plus a hyphen and the last
/// six characters of the freshly minted link id, which keeps slugs
/// readable while making collisions between same-titled links
/// unlikely; a slug that is still taken is a `409 Conflict`.
///
/// Returns `201 Created` with the stored link.
pub async fn create_link(
    auth: AuthUser,
    State(state): State<AppState>,
    ApiJson(req): ApiJson<CreateLinkRequest>,
) -> Result<(StatusCode, Json<PaymentLink>), ApiError> {
    if req.title.trim().is_empty() {
        return Err(ApiError::BadRequest("title must not be empty".to_string()));
    }
    if req.max_uses == Some(0) {
        return Err(ApiError::BadRequest(
            "max_uses must be at least 1 when set".to_string(),
        ));
    }
    let expires_at = resolve_expiry(&req, Utc::now())?;
    let recurrence = resolve_recurrence(&req)?;
    ensure_merchant_access(&state, &auth, &req.merchant_id, crate::access::STAFF)?;

    // A fixed amount needs a supported currency; an open-amount link
    // carries no amount at all.
    let amount = match req.amount_minor {
        Some(amount_minor) => {
            if amount_minor <= 0 {
                return Err(ApiError::BadRequest(
                    "amount_minor must be greater than zero".to_string(),
                ));
            }
            let currency = Currency::from_code(&req.currency).ok_or_else(|| {
                ApiError::BadRequest(format!("unsupported currency: {}", req.currency))
            })?;
            Some(Money::new(amount_minor, currency))
        }
        None => None,
    };

    let id = payment_link_id();
    let base = slugify(&req.title);
    let base = if base.is_empty() {
        "link".to_string()
    } else {
        base
    };
    // The id is long, ASCII and well over six characters, so taking
    // its last six bytes is always on a char boundary.
    let suffix = &id[id.len().saturating_sub(6)..];
    let slug = format!("{base}-{suffix}");

    let link = PaymentLink {
        id: id.clone(),
        merchant_id: req.merchant_id.clone(),
        slug: slug.clone(),
        title: req.title.clone(),
        description: req.description.clone(),
        amount,
        collect_phone: req.collect_phone,
        collect_email: req.collect_email,
        max_uses: req.max_uses,
        uses: 0,
        active: true,
        expires_at,
        recurrence,
        cycles_completed: 0,
        next_due_at: None,
        created_at: Utc::now(),
    };

    {
        let mut links = state.payment_links.write().await;
        if links.values().any(|existing| existing.slug == slug) {
            return Err(ApiError::Conflict(format!(
                "payment link slug already exists: {slug}"
            )));
        }
        links.insert(id, link.clone());
    }

    Ok((StatusCode::CREATED, Json(link)))
}

/// List payment links belonging to merchants the caller owns,
/// optionally restricted to one merchant.
pub async fn list_links(
    auth: AuthUser,
    State(state): State<AppState>,
    ApiQuery(query): ApiQuery<ListLinksQuery>,
) -> Result<Json<Vec<PaymentLink>>, ApiError> {
    let links = state.payment_links.read().await;
    let mut out: Vec<PaymentLink> = links
        .values()
        .filter(|link| match &query.merchant_id {
            Some(merchant_id) => &link.merchant_id == merchant_id,
            None => true,
        })
        .filter(|link| merchant_owned(&state, &auth, &link.merchant_id))
        .cloned()
        .collect();
    out.sort_by_key(|link| link.created_at);
    let out = crate::pagination::apply_page(out, query.page, query.per_page);
    Ok(Json(out))
}

/// Fetch one payment link by id. The link's merchant must belong to
/// the caller.
pub async fn get_link(
    auth: AuthUser,
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<PaymentLink>, ApiError> {
    let link = {
        let links = state.payment_links.read().await;
        links
            .get(&id)
            .cloned()
            .ok_or_else(|| ApiError::NotFound(format!("payment link {id} not found")))?
    };
    ensure_merchant_owned(&state, &auth, &link.merchant_id)?;
    Ok(Json(link))
}

/// Deactivate a payment link: it stops being usable by customers
/// immediately, but the record (and its use count) is kept.
pub async fn deactivate_link(
    auth: AuthUser,
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<PaymentLink>, ApiError> {
    let merchant_id = {
        let links = state.payment_links.read().await;
        links
            .get(&id)
            .map(|link| link.merchant_id.clone())
            .ok_or_else(|| ApiError::NotFound(format!("payment link {id} not found")))?
    };
    ensure_merchant_access(&state, &auth, &merchant_id, crate::access::STAFF)?;

    let mut links = state.payment_links.write().await;
    let link = links
        .get_mut(&id)
        .ok_or_else(|| ApiError::NotFound(format!("payment link {id} not found")))?;
    link.active = false;
    Ok(Json(link.clone()))
}

/// `GET /payment-links/{id}/instances` — the derived payable
/// instances of a recurring link (v0.0.9 Wave C): paid cycles,
/// the currently-due cycle and upcoming cycles. Owner-scoped
/// exactly like [`get_link`]; a non-recurring link returns an
/// empty list.
pub async fn link_instances(
    auth: AuthUser,
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<Vec<RecurringInstance>>, ApiError> {
    let link = {
        let links = state.payment_links.read().await;
        links
            .get(&id)
            .cloned()
            .ok_or_else(|| ApiError::NotFound(format!("payment link {id} not found")))?
    };
    ensure_merchant_owned(&state, &auth, &link.merchant_id)?;
    Ok(Json(link.recurring_instances(Utc::now())))
}

/// Render `url` as a standalone SVG QR code (Challenge Wave 2).
///
/// Pure helper so the encoding can be unit-tested without HTTP.
/// The SVG uses the `qrcode` crate's vector renderer: dark modules
/// on a light background, with the standard quiet zone.
pub fn qr_svg_for_url(url: &str) -> Result<String, ApiError> {
    let code = qrcode::QrCode::new(url.as_bytes())
        .map_err(|error| ApiError::Internal(format!("rendering QR code: {error}")))?;
    let svg = code
        .render::<qrcode::render::svg::Color>()
        .min_dimensions(240, 240)
        .build();
    Ok(svg)
}

/// Absolute public pay URL for `slug`, built from the request's
/// `Host` header (and `x-forwarded-proto` when a proxy supplies it),
/// matching the browser page path the frontend links to: `/pay/<slug>`.
fn pay_url_from_headers(headers: &HeaderMap, slug: &str) -> String {
    let host = headers
        .get(header::HOST)
        .and_then(|value| value.to_str().ok())
        .filter(|host| !host.trim().is_empty())
        .unwrap_or("localhost:8080");
    let scheme = headers
        .get("x-forwarded-proto")
        .and_then(|value| value.to_str().ok())
        .map(|proto| proto.split(',').next().unwrap_or("http").trim())
        .filter(|proto| *proto == "http" || *proto == "https")
        .unwrap_or("http");
    format!("{scheme}://{host}/pay/{slug}")
}

/// `GET /payment-links/{id}/qr.svg` — an SVG QR code encoding the
/// link's absolute public pay URL (Challenge Wave 2).
///
/// Authenticated and owner-scoped exactly like [`get_link`]: the
/// link's merchant must belong to the caller.
pub async fn link_qr_svg(
    auth: AuthUser,
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Result<Response, ApiError> {
    let link = {
        let links = state.payment_links.read().await;
        links
            .get(&id)
            .cloned()
            .ok_or_else(|| ApiError::NotFound(format!("payment link {id} not found")))?
    };
    ensure_merchant_owned(&state, &auth, &link.merchant_id)?;
    let svg = qr_svg_for_url(&pay_url_from_headers(&headers, &link.slug))?;
    Ok(([(header::CONTENT_TYPE, "image/svg+xml")], svg).into_response())
}

// ---------------------------------------------------------------------------
// Public handlers (no authentication; addressed by slug)
// ---------------------------------------------------------------------------

/// Public view of a payment link, addressed by its slug.
///
/// A link that does not exist — or exists but is inactive, expired
/// or exhausted — is reported the same way, as
/// `404 NotFound("link not available")`, so the public endpoint does
/// not reveal which slugs exist but are switched off.
pub async fn public_link(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(slug): Path<String>,
) -> Result<Json<PublicLinkView>, ApiError> {
    let link = {
        let links = state.payment_links.read().await;
        links.values().find(|link| link.slug == slug).cloned()
    };
    let link = match link {
        Some(link) if link.is_usable(Utc::now()) => link,
        _ => return Err(ApiError::NotFound("link not available".to_string())),
    };
    // v0.0.8 W5: under a merchant's custom domain, only that
    // merchant's slugs resolve; another merchant's slug is the
    // same 404 as an unknown one.
    if !crate::custom_domain::visible_under_host(&state, &headers, &link.merchant_id).await {
        return Err(ApiError::NotFound("link not available".to_string()));
    }

    // Wave 111: count public views for link analytics.
    {
        let mut views = state.link_views.write().await;
        *views.entry(link.id.clone()).or_insert(0) += 1;
    }

    let branding = {
        let all_settings = state.merchant_settings.read().await;
        match all_settings.get(&link.merchant_id) {
            Some(settings) => PublicBranding {
                display_name: settings.brand_name.clone(),
                brand_color: settings.brand_color.clone(),
                logo_url: settings.logo_url.clone(),
                checkout_message: settings.checkout_message.clone(),
            },
            None => PublicBranding {
                display_name: None,
                brand_color: None,
                logo_url: None,
                checkout_message: None,
            },
        }
    };

    // Gateways offered to the payer: the merchant's configured
    // gateways when any are configured, else every supported
    // gateway in their registry (unconfigured = unrestricted).
    let registry = state.registry_for(&link.merchant_id);
    let configured = registry.configured_ids();
    let offered = if configured.is_empty() {
        registry.list()
    } else {
        configured
    };
    let mut gateways: Vec<String> = offered.iter().map(|id| id.as_str().to_string()).collect();
    // Plugin-lane gateways (platform-level) are offered too, so the
    // pay page never hides a gateway the platform would accept —
    // same rule as `checkout_details` (v0.0.4 Stream B FINDING-1).
    for id in crate::plugins::plugin_gateway_ids(&state).await {
        if !gateways.iter().any(|g| g.eq_ignore_ascii_case(&id)) {
            gateways.push(id);
        }
    }

    // Receiving numbers for the offered gateways, in `gateways`
    // order, through the shared Stream A spec §2.2 predicate
    // (`exposed_receiving_number` in payments.rs): EXPOSED
    // gateways only, enabled config, non-blank, adapter-valid
    // identifier. Only the gateway id and the number cross to the
    // public view — credentials and `extra` config never leave the
    // server.
    let receiving_numbers: Vec<ReceivingNumber> = {
        let all_configs = state.gateway_configs.read().await;
        match all_configs.get(&link.merchant_id) {
            Some(configs) => offered
                .iter()
                .filter_map(|gateway| {
                    super::payments::exposed_receiving_number(configs, *gateway).map(|number| {
                        ReceivingNumber {
                            gateway: gateway.as_str().to_string(),
                            number,
                        }
                    })
                })
                .collect(),
            None => Vec::new(),
        }
    };

    let gateway_instructions: Vec<GatewayInstruction> = {
        let all_configs = state.gateway_configs.read().await;
        match all_configs.get(&link.merchant_id) {
            Some(configs) => offered
                .iter()
                .filter_map(|gateway| {
                    configs
                        .iter()
                        .rev()
                        .find(|c| c.gateway == *gateway)
                        .and_then(|c| c.extra.get("instructions"))
                        .and_then(|v| v.as_str())
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                        .map(|instructions| GatewayInstruction {
                            gateway: gateway.as_str().to_string(),
                            instructions,
                        })
                })
                .collect(),
            None => Vec::new(),
        }
    };
    // Crypto assets (names only — see the field's documentation):
    // populated only when `crypto` is among the offered gateways.
    let crypto_assets: Vec<String> = if offered.contains(&GatewayId::Crypto) {
        let all_configs = state.gateway_configs.read().await;
        match all_configs.get(&link.merchant_id) {
            Some(configs) => super::payments::exposed_crypto_assets(configs),
            None => Vec::new(),
        }
    } else {
        Vec::new()
    };

    // Payer fee schedules for the offered gateways (Wave D1 F11),
    // using the same config selection as payment creation
    // (`gateway_config_for`: latest config per gateway wins).
    let gateway_fees: Vec<GatewayFee> = {
        let all_configs = state.gateway_configs.read().await;
        match all_configs.get(&link.merchant_id) {
            Some(configs) => offered
                .iter()
                .filter_map(|gateway| {
                    let config = configs.iter().rev().find(|c| c.gateway == *gateway)?;
                    let fee_fixed_minor = config.fee_fixed_minor.unwrap_or(0).max(0);
                    let fee_percent_bps = config.fee_percent_bps.unwrap_or(0);
                    (fee_fixed_minor > 0 || fee_percent_bps > 0).then(|| GatewayFee {
                        gateway: gateway.as_str().to_string(),
                        fee_fixed_minor,
                        fee_percent_bps,
                    })
                })
                .collect(),
            None => Vec::new(),
        }
    };

    let support_email = state
        .settings
        .read()
        .await
        .public_support_email()
        .to_string();

    Ok(Json(PublicLinkView {
        title: link.title.clone(),
        description: link.description.clone(),
        amount: link.amount,
        merchant_name: merchant_name(&state, &link.merchant_id),
        collect_phone: link.collect_phone,
        collect_email: link.collect_email,
        gateways,
        receiving_numbers,
        crypto_assets,
        branding,
        support_email,
        gateway_instructions,
        gateway_fees,
        recurring: link.is_recurring(),
        recurrence_interval_days: link.recurrence.map(|r| r.interval_days),
        next_due_at: link.next_due_at,
    }))
}

/// Pay through a payment link, addressed by its slug.
///
/// The amount is the link's fixed amount when it has one, otherwise
/// the amount the customer supplied in the request; having neither
/// is a `400 BadRequest`. One use of the link is recorded (domain
/// errors from [`PaymentLink::record_use`] are mapped onto API
/// errors), and a `Pending` transaction referencing the slug is
/// stored. Returns `201 Created` with the transaction id and status.
pub async fn pay_link(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(slug): Path<String>,
    ApiJson(req): ApiJson<PayLinkRequest>,
) -> Result<(StatusCode, Json<PayLinkResponse>), ApiError> {
    if req.gateway.trim().is_empty() {
        return Err(ApiError::BadRequest(
            "gateway must not be empty".to_string(),
        ));
    }
    // v0.0.8 W5: resolve the custom-host scope up front — under a
    // merchant's custom domain a pay attempt against another
    // merchant's slug must 404 BEFORE any use is recorded.
    let host_merchant = crate::custom_domain::host_merchant(&state, &headers).await;
    let now = Utc::now();

    // v0.0.9 Wave A: peek the link to enforce gateway limits
    // BEFORE a use is recorded, so a limit rejection never
    // consumes a link use. Missing/unusable links fall through
    // to the write-lock path's existing 404.
    {
        let peek = {
            let links = state.payment_links.read().await;
            links
                .values()
                .find(|link| link.slug == slug)
                .filter(|link| link.is_usable(now))
                .and_then(|link| {
                    let base = match link.amount {
                        Some(fixed) => Some(fixed.amount_minor),
                        None => req.amount_minor.filter(|v| *v > 0),
                    }?;
                    Some((link.merchant_id.clone(), base))
                })
        };
        if let Some((peek_merchant, base_minor)) = peek {
            if host_merchant
                .as_deref()
                .is_none_or(|owner| owner == peek_merchant)
            {
                let config = match GatewayId::from_str(&req.gateway) {
                    Some(gateway_id) => {
                        super::payments::gateway_config_for(&state, &peek_merchant, gateway_id)
                            .await
                    }
                    None => None,
                };
                super::payments::check_gateway_limits(
                    config.as_ref(),
                    req.gateway.trim(),
                    base_minor,
                )?;
            }
        }
    }

    // Resolve everything the transaction needs while holding the
    // write lock, record the use, then release the lock before
    // touching the transactions map.
    let (merchant_id, amount, cycle) = {
        let mut links = state.payment_links.write().await;
        let link = links
            .values_mut()
            .find(|link| link.slug == slug)
            .ok_or_else(|| ApiError::NotFound("link not available".to_string()))?;
        if let Some(owner) = host_merchant.as_deref() {
            if owner != link.merchant_id {
                return Err(ApiError::NotFound("link not available".to_string()));
            }
        }
        if !link.is_usable(now) {
            return Err(ApiError::NotFound("link not available".to_string()));
        }

        let amount = match link.amount {
            Some(fixed) => fixed,
            None => match req.amount_minor {
                Some(amount_minor) if amount_minor > 0 => {
                    // An open-amount link carries no currency; the
                    // platform's primary currency (BDT) applies.
                    Money::new(amount_minor, Currency::BDT)
                }
                _ => {
                    return Err(ApiError::BadRequest(
                        "amount_minor is required for an open-amount link".to_string(),
                    ));
                }
            },
        };

        link.record_use().map_err(map_link_use_error)?;
        // v0.0.9 Wave C: a recurring link's payment settles one
        // cycle and regenerates the next payable instance.
        let cycle = if link.is_recurring() {
            let cycle = link.cycles_completed + 1;
            link.record_cycle_payment(now);
            Some(cycle)
        } else {
            None
        };
        (link.merchant_id.clone(), amount, cycle)
    };

    // v0.0.9 Wave A: per-gateway fee at checkout creation
    // (limits were enforced on the peek above).
    let gateway_config = match GatewayId::from_str(&req.gateway) {
        Some(gateway_id) => {
            super::payments::gateway_config_for(&state, &merchant_id, gateway_id).await
        }
        None => None,
    };
    let fee_minor = gateway_config
        .as_ref()
        .map(|config| config.fee_for(amount.amount_minor))
        .unwrap_or(0);
    let base_amount_minor = amount.amount_minor;
    let total_minor = base_amount_minor.saturating_add(fee_minor);
    let amount = Money::new(total_minor, amount.currency);
    let id = transaction_id();
    let transaction = Transaction {
        id: id.clone(),
        merchant_id,
        gateway: req.gateway.clone(),
        amount,
        status: TxStatus::Pending,
        customer_name: None,
        customer_email: req.customer_email.clone(),
        customer_phone: req.customer_phone.clone(),
        provider_trx_id: None,
        sender_number: None,
        reference: Some(slug.clone()),
        metadata: match cycle {
            Some(cycle) => serde_json::json!({
                "payment_link_slug": slug,
                "recurring_cycle": cycle,
            }),
            None => serde_json::json!({ "payment_link_slug": slug }),
        },
        base_amount_minor,
        fee_minor,
        discount_minor: 0,
        total_minor,
        return_url: None,
        cancel_url: None,
        webhook_url: None,
        proof_files: Vec::new(),
        proof_submitted_at: None,
        created_at: now,
        updated_at: now,
    };

    {
        let mut transactions = state.transactions.write().await;
        transactions.insert(id.clone(), transaction.clone());
    }
    state.assess_risk(&transaction).await;

    // v0.0.7 (audit F8): payment-link pays emit `payment.created`
    // exactly like `POST /payments` does — subscribers must see
    // every new payment, however it was created.
    state
        .record_webhook_event(miraclepay_domain::webhook::WebhookEvent {
            id: miraclepay_domain::ids::webhook_event_id(),
            merchant_id: transaction.merchant_id.clone(),
            event_type: "payment.created".to_string(),
            payload: AppState::tx_webhook_payload(
                &transaction,
                serde_json::json!({ "via": "payment_link" }),
            ),
            created_at: Utc::now(),
        })
        .await;

    Ok((
        StatusCode::CREATED,
        Json(PayLinkResponse {
            transaction_id: id,
            status: TxStatus::Pending,
        }),
    ))
}

#[cfg(test)]
mod expiry_tests {
    use super::*;
    use chrono::TimeZone;

    fn req(expires_at: Option<chrono::DateTime<Utc>>, hours: Option<i64>) -> CreateLinkRequest {
        CreateLinkRequest {
            merchant_id: "m-1".to_string(),
            title: "Test".to_string(),
            description: None,
            amount_minor: None,
            currency: "BDT".to_string(),
            collect_phone: false,
            collect_email: false,
            max_uses: None,
            expires_at,
            expires_in_hours: hours,
            recurrence_interval_days: None,
            recurrence_max_cycles: None,
        }
    }

    fn now() -> chrono::DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 11, 26, 4, 0, 0).unwrap()
    }

    #[test]
    fn no_expiry_fields_means_no_expiry() {
        assert_eq!(resolve_expiry(&req(None, None), now()).unwrap(), None);
    }

    #[test]
    fn explicit_future_expiry_wins_over_hours() {
        let at = now() + chrono::Duration::days(2);
        assert_eq!(
            resolve_expiry(&req(Some(at), Some(1)), now()).unwrap(),
            Some(at)
        );
    }

    #[test]
    fn past_expiry_is_rejected() {
        let at = now() - chrono::Duration::hours(1);
        assert!(resolve_expiry(&req(Some(at), None), now()).is_err());
    }

    #[test]
    fn recurrence_validation() {
        let mut r = req(None, None);
        assert_eq!(resolve_recurrence(&r).unwrap(), None);
        // max_cycles without an interval is a mistake.
        r.recurrence_max_cycles = Some(3);
        assert!(resolve_recurrence(&r).is_err());
        // Recurring requires a fixed amount.
        r.recurrence_interval_days = Some(30);
        assert!(resolve_recurrence(&r).is_err());
        r.amount_minor = Some(50_000);
        assert_eq!(
            resolve_recurrence(&r).unwrap(),
            Some(Recurrence {
                interval_days: 30,
                max_cycles: Some(3)
            })
        );
        // Interval and cycle bounds.
        r.recurrence_interval_days = Some(0);
        assert!(resolve_recurrence(&r).is_err());
        r.recurrence_interval_days = Some(367);
        assert!(resolve_recurrence(&r).is_err());
        r.recurrence_interval_days = Some(30);
        r.recurrence_max_cycles = Some(0);
        assert!(resolve_recurrence(&r).is_err());
    }

    #[test]
    fn relative_hours_resolve_from_now() {
        let got = resolve_expiry(&req(None, Some(48)), now()).unwrap();
        assert_eq!(got, Some(now() + chrono::Duration::hours(48)));
        assert!(resolve_expiry(&req(None, Some(0)), now()).is_err());
        assert!(resolve_expiry(&req(None, Some(-5)), now()).is_err());
    }
}

#[cfg(test)]
mod qr_tests {
    use super::*;

    #[test]
    fn qr_svg_is_an_svg_document() {
        let svg = qr_svg_for_url("http://localhost:8080/pay/coaching-abc123").unwrap();
        assert!(svg.contains("<svg"), "not an svg document: {svg:.80}");
        assert!(svg.contains("</svg>"));
    }

    #[test]
    fn qr_svg_differs_by_url() {
        let a = qr_svg_for_url("http://example.com/pay/one").unwrap();
        let b = qr_svg_for_url("http://example.com/pay/two").unwrap();
        assert_ne!(a, b);
    }

    #[test]
    fn pay_url_uses_host_header_and_defaults() {
        let mut headers = HeaderMap::new();
        headers.insert(header::HOST, "pay.example.com".parse().unwrap());
        assert_eq!(
            pay_url_from_headers(&headers, "slug-1"),
            "http://pay.example.com/pay/slug-1"
        );
        headers.insert("x-forwarded-proto", "https".parse().unwrap());
        assert_eq!(
            pay_url_from_headers(&headers, "slug-1"),
            "https://pay.example.com/pay/slug-1"
        );
        let empty = HeaderMap::new();
        assert_eq!(
            pay_url_from_headers(&empty, "slug-1"),
            "http://localhost:8080/pay/slug-1"
        );
    }
}
