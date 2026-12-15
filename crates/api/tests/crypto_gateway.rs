//! Integration tests for the v0.0.8 W2 crypto rail — the native
//! manual crypto gateway (`crypto`) in the manual-bank-transfer
//! pattern:
//!
//! * the merchant configures per-asset receiving addresses
//!   (`extra.addresses = {btc, usdt}`);
//! * the public surfaces expose asset NAMES only, plus — on the
//!   hosted checkout — the address of the ONE asset the payer
//!   selected (`?asset=`), never the other asset's address, never
//!   credentials, never any other config value (field audit);
//! * the full loop settles ONLY through the merchant confirm path:
//!   public link → pay → checkout submit (tx hash) → `Processing`
//!   → merchant `POST /transactions/:id/confirm` → `completed`.
//!   The verify endpoint honestly reports the payment unverified
//!   (no on-chain verification exists) and settles nothing.
//!
//! The harness mirrors `receiving_number.rs`: the real router from
//! [`miraclepay_api::build_router`] is driven in-process via
//! `tower::ServiceExt::oneshot` over a fresh in-memory state.

use axum::body::{to_bytes, Body};
use axum::http::{header, Method, Request, StatusCode};
use axum::Router;
use serde_json::{json, Value};
use tower::ServiceExt;

use miraclepay_api::{build_router, AppState};

/// Signing secret for the throwaway in-memory state of each test.
const TEST_SECRET: &str = "crypto-gateway-test-secret";

/// The merchant's BTC receiving address (fictional test value).
const BTC_ADDRESS: &str = "bc1qxy2kgdygjrsqtzq2n0yrf2493p83kkfjhx0wlh";
/// The merchant's USDT receiving address (fictional test value) —
/// deliberately unmistakably different from [`BTC_ADDRESS`] so a
/// leak of the wrong asset's address is observable.
const USDT_ADDRESS: &str = "TJk3FakeUsdtAddressForTestsOnly123456";

/// Distinctive credential stored on the crypto config. It must
/// never appear in any public response body.
const CRYPTO_API_SECRET: &str = "crypto-secret-DISTINCTIVE-5b2c";

/// The payer's own wallet address (the checkout `sender_number`).
const PAYER_ADDRESS: &str = "bc1qpayerfakeaddressfortestsonly000000";
/// The on-chain transaction hash the payer submits at checkout.
const TX_HASH: &str = "a1b2c3d4e5f6a1b2c3d4e5f6a1b2c3d4e5f6a1b2c3d4e5f6a1b2c3d4e5f6a1b2";

/// Payment amount: 1,250.00 BDT, in minor units (poisha).
const AMOUNT_MINOR: i64 = 125_000;

// ---------------------------------------------------------------------------
// Harness helpers (mirroring receiving_number.rs)
// ---------------------------------------------------------------------------

fn app() -> Router {
    build_router(AppState::new(TEST_SECRET.to_string()))
}

fn request(method: Method, uri: &str, token: Option<&str>, body: Option<Value>) -> Request<Body> {
    let mut builder = Request::builder().method(method).uri(uri);
    if let Some(token) = token {
        builder = builder.header(header::AUTHORIZATION, format!("Bearer {token}"));
    }
    let body = match body {
        Some(value) => {
            builder = builder.header(header::CONTENT_TYPE, "application/json");
            Body::from(value.to_string())
        }
        None => Body::empty(),
    };
    builder.body(body).expect("request must build")
}

async fn send(app: &Router, req: Request<Body>) -> (StatusCode, Value) {
    let response = app
        .clone()
        .oneshot(req)
        .await
        .expect("router must answer in-process requests");
    let status = response.status();
    let bytes = to_bytes(response.into_body(), usize::MAX)
        .await
        .expect("response body must be readable");
    let body = if bytes.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&bytes).expect("response body must be JSON")
    };
    (status, body)
}

async fn register_and_login(app: &Router, email: &str) -> String {
    let (status, body) = send(
        app,
        request(
            Method::POST,
            "/api/v1/auth/register",
            None,
            Some(json!({
                "name": "Crypto Merchant",
                "email": email,
                "password": "password123",
            })),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "register: {body}");

    let (status, body) = send(
        app,
        request(
            Method::POST,
            "/api/v1/auth/login",
            None,
            Some(json!({ "email": email, "password": "password123" })),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "login: {body}");
    body["token"]
        .as_str()
        .expect("login response must carry a token")
        .to_string()
}

async fn create_merchant(app: &Router, token: &str) -> String {
    let (status, body) = send(
        app,
        request(
            Method::POST,
            "/api/v1/merchants",
            Some(token),
            Some(json!({
                "owner_user_id": "ignored-by-handler",
                "business_name": "Crypto Shop",
                "email": "shop@example.com",
                "phone": "01711111111",
                "country": "BD",
                "webhook_url": null,
            })),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "create merchant: {body}");
    body["id"]
        .as_str()
        .expect("merchant response must carry an id")
        .to_string()
}

/// Configure the crypto gateway for the merchant with the given
/// per-asset receiving addresses (enabled, sandbox), plus a
/// distinctive API secret that must never leak publicly.
async fn configure_crypto(app: &Router, token: &str, merchant_id: &str, addresses: Value) {
    let (status, body) = send(
        app,
        request(
            Method::PUT,
            &format!("/api/v1/merchants/{merchant_id}/gateways"),
            Some(token),
            Some(json!({
                "gateway": "crypto",
                "merchant_number": null,
                "api_key": null,
                "api_secret": CRYPTO_API_SECRET,
                "extra": { "addresses": addresses },
                "sandbox": true,
                "enabled": true,
            })),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "configure crypto: {body}");
    assert_eq!(body["gateway"], json!("crypto"));
    assert_eq!(
        body["configured"],
        json!(true),
        "crypto with a usable address must report configured: {body}"
    );
    // The stored secret is masked even on the owner's own view.
    assert_eq!(body["api_secret"], json!("***"), "{body}");
}

async fn create_link(app: &Router, token: &str, merchant_id: &str) -> String {
    let (status, body) = send(
        app,
        request(
            Method::POST,
            "/api/v1/payment-links",
            Some(token),
            Some(json!({
                "merchant_id": merchant_id,
                "title": "Crypto Store Pay",
                "description": "One crypto widget",
                "amount_minor": AMOUNT_MINOR,
                "currency": "BDT",
                "collect_phone": true,
                "collect_email": false,
            })),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "create link: {body}");
    body["slug"]
        .as_str()
        .expect("link response must carry a slug")
        .to_string()
}

async fn get_public_link(app: &Router, slug: &str) -> Value {
    let (status, body) = send(
        app,
        request(
            Method::GET,
            &format!("/api/v1/payment-links/public/{slug}"),
            None,
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "public link fetch: {body}");
    body
}

/// Pay through the public link with the crypto gateway; returns
/// the pending transaction id.
async fn pay_via_link(app: &Router, slug: &str) -> String {
    let (status, body) = send(
        app,
        request(
            Method::POST,
            &format!("/api/v1/payment-links/public/{slug}/pay"),
            None,
            Some(json!({
                "gateway": "crypto",
                "customer_phone": "01712345678",
            })),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "public pay: {body}");
    assert_eq!(body["status"], json!("pending"));
    body["transaction_id"]
        .as_str()
        .expect("pay response must carry the transaction id")
        .to_string()
}

/// Fetch the public checkout view, optionally with an asset
/// selection (`?asset=btc`).
async fn get_checkout(app: &Router, transaction_id: &str, asset: Option<&str>) -> Value {
    let uri = match asset {
        Some(asset) => format!("/api/v1/checkout/{transaction_id}?asset={asset}"),
        None => format!("/api/v1/checkout/{transaction_id}"),
    };
    let (status, body) = send(app, request(Method::GET, &uri, None, None)).await;
    assert_eq!(status, StatusCode::OK, "checkout details: {body}");
    body
}

async fn submit_checkout(app: &Router, transaction_id: &str, body: Value) -> (StatusCode, Value) {
    send(
        app,
        request(
            Method::POST,
            &format!("/api/v1/checkout/{transaction_id}/submit"),
            None,
            Some(body),
        ),
    )
    .await
}

// ---------------------------------------------------------------------------
// (1) The full loop: public link → pay → submit tx hash →
//     merchant confirm → completed. Verify settles NOTHING.
// ---------------------------------------------------------------------------

#[tokio::test]
async fn crypto_full_loop_settles_only_via_merchant_confirm() {
    let app = app();
    let token = register_and_login(&app, "crypto-loop@example.com").await;
    let merchant_id = create_merchant(&app, &token).await;
    configure_crypto(
        &app,
        &token,
        &merchant_id,
        json!({ "btc": BTC_ADDRESS, "usdt": USDT_ADDRESS }),
    )
    .await;

    let slug = create_link(&app, &token, &merchant_id).await;

    // Public fetch: crypto is offered with both asset NAMES, and
    // neither address (nor the secret) is anywhere in the body.
    let body = get_public_link(&app, &slug).await;
    let gateways = body["gateways"].as_array().expect("gateways list");
    assert!(
        gateways.iter().any(|g| g == &json!("crypto")),
        "crypto must be offered: {body}"
    );
    assert_eq!(body["crypto_assets"], json!(["btc", "usdt"]), "{body}");
    let serialized = body.to_string();
    assert!(
        !serialized.contains(BTC_ADDRESS),
        "link leaks BTC address: {body}"
    );
    assert!(
        !serialized.contains(USDT_ADDRESS),
        "link leaks USDT address: {body}"
    );
    assert!(
        !serialized.contains(CRYPTO_API_SECRET),
        "link leaks the gateway secret: {body}"
    );

    // Public pay — creates the pending payment.
    let transaction_id = pay_via_link(&app, &slug).await;

    // The merchant cannot confirm before the payer submits: there
    // is no payment to confirm yet.
    let (status, body) = send(
        &app,
        request(
            Method::POST,
            &format!("/api/v1/transactions/{transaction_id}/confirm"),
            Some(&token),
            None,
        ),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::BAD_REQUEST,
        "confirm before submit must fail: {body}"
    );

    // Checkout with the BTC asset selected: exactly that asset's
    // address is exposed (field audit is test 2; here the loop).
    let body = get_checkout(&app, &transaction_id, Some("btc")).await;
    assert_eq!(body["status"], json!("pending"));
    assert_eq!(body["crypto_asset"], json!("btc"), "{body}");
    assert_eq!(body["crypto_address"], json!(BTC_ADDRESS), "{body}");

    // Checkout submit: the payer reports their sending address and
    // the on-chain transaction hash, naming the asset they paid.
    let (status, body) = submit_checkout(
        &app,
        &transaction_id,
        json!({
            "sender_number": PAYER_ADDRESS,
            "provider_trx_id": TX_HASH,
            "asset": "btc",
        }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "checkout submit: {body}");
    assert_eq!(body["transaction"]["status"], json!("processing"));
    assert_eq!(
        body["transaction"]["provider_trx_id"],
        json!(TX_HASH),
        "the submitted tx hash is the provider reference: {body}"
    );
    // v0.0.9 Wave A payer-safety: asset rides top-level in the
    // public view; merchant metadata is not exposed.
    assert_eq!(
        body["transaction"]["crypto_asset"],
        json!("btc"),
        "the paid asset is recorded for the merchant: {body}"
    );
    assert!(body["transaction"].get("metadata").is_none(), "{body}");

    // The verify path honestly reports the crypto payment
    // unverified — there is no on-chain check — and settles
    // NOTHING: the transaction stays Processing.
    let (status, body) = send(
        &app,
        request(
            Method::POST,
            &format!("/api/v1/transactions/{transaction_id}/verify"),
            Some(&token),
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "verify: {body}");
    assert_eq!(body["verified"], json!(false), "{body}");
    assert_eq!(body["status"], json!("unverified"), "{body}");
    let body = get_checkout(&app, &transaction_id, None).await;
    assert_eq!(
        body["status"],
        json!("processing"),
        "verify must not settle a crypto payment: {body}"
    );
    // The recorded asset keeps its address on the checkout view
    // even without an explicit ?asset= selection.
    assert_eq!(body["crypto_address"], json!(BTC_ADDRESS), "{body}");

    // Merchant confirm — the ONLY settlement path — completes it.
    let (status, body) = send(
        &app,
        request(
            Method::POST,
            &format!("/api/v1/transactions/{transaction_id}/confirm"),
            Some(&token),
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "merchant confirm: {body}");
    assert_eq!(body["status"], json!("completed"), "{body}");
    assert_eq!(body["verified"], json!(true), "{body}");

    // Read-back: completed everywhere, with the merchant-confirmed
    // settlement honestly recorded on the transaction.
    let body = get_checkout(&app, &transaction_id, None).await;
    assert_eq!(body["status"], json!("completed"), "{body}");

    let (status, body) = send(
        &app,
        request(
            Method::GET,
            &format!("/api/v1/payments/{transaction_id}"),
            Some(&token),
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "get payment: {body}");
    assert_eq!(body["transaction"]["status"], json!("completed"));
    assert_eq!(
        body["transaction"]["metadata"]["settlement"],
        json!("merchant_confirmed"),
        "settlement source must be recorded honestly: {body}"
    );

    // Confirming again is an idempotent no-op, not an error.
    let (status, body) = send(
        &app,
        request(
            Method::POST,
            &format!("/api/v1/transactions/{transaction_id}/confirm"),
            Some(&token),
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "re-confirm: {body}");
    assert_eq!(body["already"], json!(true), "{body}");
}

// ---------------------------------------------------------------------------
// (2) Field audit: only the SELECTED asset's address is ever
//     exposed on the public checkout surface.
// ---------------------------------------------------------------------------

#[tokio::test]
async fn crypto_checkout_exposes_only_the_selected_asset_address() {
    let app = app();
    let token = register_and_login(&app, "crypto-audit@example.com").await;
    let merchant_id = create_merchant(&app, &token).await;
    configure_crypto(
        &app,
        &token,
        &merchant_id,
        json!({ "btc": BTC_ADDRESS, "usdt": USDT_ADDRESS }),
    )
    .await;
    let slug = create_link(&app, &token, &merchant_id).await;
    let transaction_id = pay_via_link(&app, &slug).await;

    // No selection yet (two assets configured): NO address at all.
    let body = get_checkout(&app, &transaction_id, None).await;
    assert_eq!(body["crypto_assets"], json!(["btc", "usdt"]), "{body}");
    assert!(body["crypto_asset"].is_null(), "{body}");
    assert!(body["crypto_address"].is_null(), "{body}");
    let serialized = body.to_string();
    assert!(!serialized.contains(BTC_ADDRESS), "{body}");
    assert!(!serialized.contains(USDT_ADDRESS), "{body}");

    // BTC selected: the BTC address, and ONLY the BTC address.
    let body = get_checkout(&app, &transaction_id, Some("btc")).await;
    assert_eq!(body["crypto_address"], json!(BTC_ADDRESS), "{body}");
    let serialized = body.to_string();
    assert!(
        !serialized.contains(USDT_ADDRESS),
        "unselected USDT address leaked: {body}"
    );
    assert!(
        !serialized.contains(CRYPTO_API_SECRET),
        "gateway secret leaked: {body}"
    );
    assert!(
        !serialized.contains("api_secret"),
        "credential field name leaked: {body}"
    );
    assert!(
        !serialized.contains(&merchant_id),
        "internal merchant id leaked: {body}"
    );

    // USDT selected (selection is case-insensitive): symmetric.
    let body = get_checkout(&app, &transaction_id, Some("USDT")).await;
    assert_eq!(body["crypto_asset"], json!("usdt"), "{body}");
    assert_eq!(body["crypto_address"], json!(USDT_ADDRESS), "{body}");
    let serialized = body.to_string();
    assert!(
        !serialized.contains(BTC_ADDRESS),
        "unselected BTC address leaked: {body}"
    );
    assert!(!serialized.contains(CRYPTO_API_SECRET), "{body}");

    // An unsupported asset selection exposes nothing.
    let body = get_checkout(&app, &transaction_id, Some("eth")).await;
    assert!(body["crypto_address"].is_null(), "{body}");
    let serialized = body.to_string();
    assert!(!serialized.contains(BTC_ADDRESS), "{body}");
    assert!(!serialized.contains(USDT_ADDRESS), "{body}");
}

// ---------------------------------------------------------------------------
// (3) Submit validation + the authenticated create path.
// ---------------------------------------------------------------------------

#[tokio::test]
async fn crypto_submit_validates_the_asset_choice() {
    let app = app();
    let token = register_and_login(&app, "crypto-validate@example.com").await;
    let merchant_id = create_merchant(&app, &token).await;
    // Only BTC configured.
    configure_crypto(&app, &token, &merchant_id, json!({ "btc": BTC_ADDRESS })).await;
    let slug = create_link(&app, &token, &merchant_id).await;
    let transaction_id = pay_via_link(&app, &slug).await;

    // An unsupported asset is a 400 and stores nothing.
    let (status, body) = submit_checkout(
        &app,
        &transaction_id,
        json!({
            "sender_number": PAYER_ADDRESS,
            "provider_trx_id": TX_HASH,
            "asset": "eth",
        }),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");

    // A supported asset the merchant did not configure is a 400.
    let (status, body) = submit_checkout(
        &app,
        &transaction_id,
        json!({
            "sender_number": PAYER_ADDRESS,
            "provider_trx_id": TX_HASH,
            "asset": "usdt",
        }),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");

    // The transaction is still Pending and submittable afterwards.
    let body = get_checkout(&app, &transaction_id, None).await;
    assert_eq!(body["status"], json!("pending"), "{body}");
    // With exactly one asset configured, it is auto-selected.
    assert_eq!(body["crypto_address"], json!(BTC_ADDRESS), "{body}");

    // The authenticated create path runs the adapter: 201, and the
    // initiated instructions name the asset but embed no address.
    let (status, body) = send(
        &app,
        request(
            Method::POST,
            "/api/v1/payments",
            Some(&token),
            Some(json!({
                "merchant_id": merchant_id,
                "gateway": "crypto",
                "amount_minor": AMOUNT_MINOR,
                "currency": "BDT",
                "customer_email": "customer@example.com",
                "customer_phone": "01712345678",
                "reference": "order-crypto-1",
            })),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "create crypto payment: {body}");
    let instructions = body["initiated"]["instructions"]
        .as_str()
        .expect("crypto initiate must return instructions")
        .to_string();
    assert!(instructions.contains("Bitcoin (BTC)"), "{instructions}");
    assert!(
        !instructions.contains(BTC_ADDRESS),
        "initiate instructions must not embed addresses: {instructions}"
    );
}
