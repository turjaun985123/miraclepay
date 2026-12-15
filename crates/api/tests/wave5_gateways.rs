//! Challenge Wave 5 integration tests:
//! * the gateway catalogue lists all 29 gateways (incl. the
//!   BD wallets, banks and SSLCommerz, the v0.0.8 crypto rail,
//!   and the v0.0.9 Wave C banks + Binance Pay);
//! * the Razorpay webhook receiver: unconfigured → 503, bad
//!   signature → 400 with no settlement, valid signature settles
//!   a `payment.captured` event by reference (idempotently);
//! * the SSLCommerz IPN: without store credentials it records
//!   `verified: false` and settles nothing;
//! * `GET /api/v1/sms/recent` is owner-scoped and surfaces the
//!   latest parsed balance per gateway;
//! * a refund on a gateway whose adapter reports Unsupported
//!   stays Pending with the "manual processing" note.

use axum::body::{to_bytes, Body};
use axum::http::{header, Method, Request, StatusCode};
use axum::Router;
use chrono::{Duration, Utc};
use hmac::{Hmac, Mac};
use serde_json::{json, Value};
use sha2::Sha256;
use tower::ServiceExt;

use miraclepay_api::state::SmsLogEntry;
use miraclepay_api::{build_router, AppState};
use miraclepay_domain::money::{Currency, Money};
use miraclepay_domain::transaction::{Transaction, TxStatus};

const TEST_SECRET: &str = "wave5-test-secret";

fn app_with_state() -> (Router, AppState) {
    let state = AppState::new(TEST_SECRET.to_string());
    (build_router(state.clone()), state)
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

fn raw_request(
    uri: &str,
    content_type: &str,
    headers: &[(&str, String)],
    body: String,
) -> Request<Body> {
    let mut builder = Request::builder()
        .method(Method::POST)
        .uri(uri)
        .header(header::CONTENT_TYPE, content_type);
    for (name, value) in headers {
        builder = builder.header(*name, value.clone());
    }
    builder.body(Body::from(body)).expect("request must build")
}

async fn send(app: &Router, req: Request<Body>) -> (StatusCode, Value) {
    let response = app.clone().oneshot(req).await.expect("router must answer");
    let status = response.status();
    let bytes = to_bytes(response.into_body(), usize::MAX)
        .await
        .expect("body readable");
    let body = if bytes.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&bytes).expect("body must be JSON")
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
            Some(json!({"name":"Wave5 Merchant","email":email,"password":"password123"})),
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
            Some(json!({"email":email,"password":"password123"})),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "login: {body}");
    body["token"].as_str().expect("token").to_string()
}

async fn create_merchant(app: &Router, token: &str, email: &str) -> String {
    let (status, body) = send(
        app,
        request(
            Method::POST,
            "/api/v1/merchants",
            Some(token),
            Some(json!({"business_name":"Wave5 Shop","email":email,"country":"BD","webhook_url":null})),
        ),
    )
    .await;
    assert!(
        status == StatusCode::CREATED || status == StatusCode::OK,
        "create merchant: {status} {body}"
    );
    body["id"].as_str().expect("merchant id").to_string()
}

fn seed_tx(
    id: &str,
    merchant_id: &str,
    gateway: &str,
    status: TxStatus,
    reference: Option<&str>,
    amount_minor: i64,
) -> Transaction {
    let now = Utc::now();
    Transaction {
        id: id.to_string(),
        merchant_id: merchant_id.to_string(),
        gateway: gateway.to_string(),
        amount: Money::new(amount_minor, Currency::BDT),
        status,
        customer_name: None,
        customer_email: None,
        customer_phone: Some("01712345678".to_string()),
        provider_trx_id: None,
        sender_number: None,
        reference: reference.map(str::to_string),
        metadata: json!({}),
        base_amount_minor: 0,
        fee_minor: 0,
        discount_minor: 0,
        total_minor: 0,
        return_url: None,
        cancel_url: None,
        webhook_url: None,
        proof_files: Vec::new(),
        proof_submitted_at: None,
        created_at: now,
        updated_at: now,
    }
}

// ---------------------------------------------------------------------------
// Catalogue
// ---------------------------------------------------------------------------

#[tokio::test]
async fn gateway_catalogue_lists_all_29_gateways() {
    let (app, _state) = app_with_state();
    let (status, body) = send(&app, request(Method::GET, "/api/v1/gateways", None, None)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let ids: Vec<&str> = body
        .as_array()
        .expect("catalogue array")
        .iter()
        .map(|g| g["id"].as_str().expect("gateway id"))
        .collect();
    assert_eq!(ids.len(), 29, "{ids:?}");
    for expected in [
        "cellfin",
        "tap",
        "okwallet",
        "ibbl",
        "dbblbank",
        "bracbank",
        "agrani",
        "sslcommerz",
        "aamarpay",
        "bankasia",
        "ebl",
        "standardchartered",
        "citybank",
        "binancepay",
        "crypto",
    ] {
        assert!(ids.contains(&expected), "missing {expected}: {ids:?}");
    }
    // Bare "dbbl" is not a gateway id (it stays the Rocket SMS alias).
    assert!(!ids.contains(&"dbbl"));
}

// ---------------------------------------------------------------------------
// Razorpay webhook receiver
// ---------------------------------------------------------------------------

fn razorpay_signature(secret: &str, body: &str) -> String {
    let mut mac = Hmac::<Sha256>::new_from_slice(secret.as_bytes()).unwrap();
    mac.update(body.as_bytes());
    mac.finalize()
        .into_bytes()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

#[tokio::test]
async fn razorpay_webhook_verifies_signature_and_settles() {
    let (app, state) = app_with_state();
    state.transactions.write().await.insert(
        "tx_rzp".to_string(),
        seed_tx(
            "tx_rzp",
            "mch_w5",
            "razorpay",
            TxStatus::Processing,
            Some("ref-w5"),
            50_000,
        ),
    );

    let payload = json!({
        "event": "payment.captured",
        "payload": { "payment": { "entity": {
            "id": "pay_W5",
            "order_id": "order_W5",
            "notes": { "reference": "ref-w5" }
        }}}
    })
    .to_string();

    // Phase 1: unconfigured (no env secret) → 503, nothing settles.
    std::env::remove_var("RAZORPAY_WEBHOOK_SECRET");
    let (status, _) = send(
        &app,
        raw_request(
            "/api/v1/webhooks/razorpay",
            "application/json",
            &[(
                "x-razorpay-signature",
                razorpay_signature("s3cret", &payload),
            )],
            payload.clone(),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(
        state.transactions.read().await["tx_rzp"].status,
        TxStatus::Processing
    );

    // Phase 2: configured but bad signature → 400, nothing settles.
    std::env::set_var("RAZORPAY_WEBHOOK_SECRET", "s3cret");
    let (status, _) = send(
        &app,
        raw_request(
            "/api/v1/webhooks/razorpay",
            "application/json",
            &[("x-razorpay-signature", "deadbeef".to_string())],
            payload.clone(),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(
        state.transactions.read().await["tx_rzp"].status,
        TxStatus::Processing
    );

    // Phase 3: valid signature settles by reference, idempotently.
    let signed = razorpay_signature("s3cret", &payload);
    let (status, body) = send(
        &app,
        raw_request(
            "/api/v1/webhooks/razorpay",
            "application/json",
            &[("x-razorpay-signature", signed.clone())],
            payload.clone(),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["settled"], json!("tx_rzp"));
    {
        let txs = state.transactions.read().await;
        assert_eq!(txs["tx_rzp"].status, TxStatus::Completed);
        assert_eq!(txs["tx_rzp"].provider_trx_id.as_deref(), Some("pay_W5"));
    }
    let (status, body) = send(
        &app,
        raw_request(
            "/api/v1/webhooks/razorpay",
            "application/json",
            &[("x-razorpay-signature", signed)],
            payload,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["settled"], json!("tx_rzp"), "retry is a no-op success");

    std::env::remove_var("RAZORPAY_WEBHOOK_SECRET");
}

// ---------------------------------------------------------------------------
// SSLCommerz IPN
// ---------------------------------------------------------------------------

#[tokio::test]
async fn sslcommerz_ipn_without_credentials_settles_nothing() {
    let (app, state) = app_with_state();
    state.transactions.write().await.insert(
        "tx_ssl".to_string(),
        seed_tx(
            "tx_ssl",
            "mch_w5",
            "sslcommerz",
            TxStatus::Pending,
            Some("MP-W5-1"),
            50_000,
        ),
    );
    std::env::remove_var("SSLCOMMERZ_STORE_ID");
    std::env::remove_var("SSLCOMMERZ_STORE_PASSWORD");

    let form = "status=VALID&tran_id=MP-W5-1&val_id=VAL123&amount=500.00&currency=BDT";
    let (status, body) = send(
        &app,
        raw_request(
            "/api/v1/webhooks/sslcommerz",
            "application/x-www-form-urlencoded",
            &[],
            form.to_string(),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::ACCEPTED, "{body}");
    assert_eq!(body["verified"], json!(false), "{body}");
    assert_eq!(
        state.transactions.read().await["tx_ssl"].status,
        TxStatus::Pending,
        "an unvalidated IPN must never settle"
    );

    // A non-VALID IPN status is likewise recorded, never settled.
    let form = "status=FAILED&tran_id=MP-W5-1&val_id=VAL123&amount=500.00";
    let (status, body) = send(
        &app,
        raw_request(
            "/api/v1/webhooks/sslcommerz",
            "application/x-www-form-urlencoded",
            &[],
            form.to_string(),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::ACCEPTED, "{body}");
    assert_eq!(body["verified"], json!(false));
}

// ---------------------------------------------------------------------------
// GET /api/v1/sms/recent
// ---------------------------------------------------------------------------

fn sms_entry(
    id: &str,
    merchant_id: &str,
    gateway: &str,
    balance: Option<i64>,
    hours_ago: i64,
) -> SmsLogEntry {
    SmsLogEntry {
        id: id.to_string(),
        merchant_id: merchant_id.to_string(),
        sender: gateway.to_string(),
        body: "You have received Tk 100.00".to_string(),
        gateway: Some(gateway.to_string()),
        amount_minor: Some(10_000),
        trx_id: Some(format!("TRX-{id}")),
        balance_minor: balance,
        outcome: "verified".to_string(),
        received_at: Utc::now() - Duration::hours(hours_ago),
    }
}

#[tokio::test]
async fn sms_recent_is_owner_scoped_with_last_balances() {
    let (app, state) = app_with_state();
    let token = register_and_login(&app, "wave5-sms@example.com").await;
    let merchant_id = create_merchant(&app, &token, "wave5-sms@example.com").await;

    {
        let mut log = state.sms_log.write().await;
        // Log order is ingest order (oldest first), as recorded.
        log.push(sms_entry("sms_1", &merchant_id, "bkash", Some(100_000), 5));
        log.push(sms_entry("sms_3", &merchant_id, "nagad", Some(75_000), 2));
        log.push(sms_entry("sms_2", &merchant_id, "bkash", Some(250_050), 1));
        // Another merchant's entry must never leak into the response.
        log.push(sms_entry("sms_4", "mch_other", "bkash", Some(999_900), 0));
    }

    let (status, body) = send(
        &app,
        request(Method::GET, "/api/v1/sms/recent", Some(&token), None),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let items = body["items"].as_array().expect("items array");
    assert_eq!(items.len(), 3, "{body}");
    assert_eq!(items[0]["id"], json!("sms_2"), "newest first");
    assert_eq!(
        body["last_balance_by_gateway"]["bkash"]["balance_minor"],
        json!(250_050),
        "latest bkash balance wins: {body}"
    );
    assert_eq!(
        body["last_balance_by_gateway"]["nagad"]["balance_minor"],
        json!(75_000)
    );

    // Unauthenticated callers are refused.
    let (status, _) = send(&app, request(Method::GET, "/api/v1/sms/recent", None, None)).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

// ---------------------------------------------------------------------------
// Refund flow: Unsupported adapter stays Pending (manual)
// ---------------------------------------------------------------------------

#[tokio::test]
async fn refund_on_manual_gateway_stays_pending_for_manual_processing() {
    let (app, state) = app_with_state();
    // The refund endpoint's ownership rule admits admins and
    // merchant-scoped tokens; an admin drives this flow test.
    state
        .seed_admin(
            "wave5-admin@example.com",
            miraclepay_domain::password::hash_password("adminpass123"),
        )
        .await;
    let (status, body) = send(
        &app,
        request(
            Method::POST,
            "/api/v1/auth/login",
            None,
            Some(json!({"email":"wave5-admin@example.com","password":"adminpass123"})),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "admin login: {body}");
    let token = body["token"].as_str().expect("token").to_string();
    state.transactions.write().await.insert(
        "tx_ref".to_string(),
        seed_tx(
            "tx_ref",
            "mch_w5",
            "manual",
            TxStatus::Completed,
            Some("ref-w5-refund"),
            40_000,
        ),
    );

    let (status, body) = send(
        &app,
        request(
            Method::POST,
            "/api/v1/transactions/tx_ref/refunds",
            Some(&token),
            Some(json!({"amount_minor": 40_000, "reason": "wave5 test"})),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(body["status"], json!("pending"), "{body}");
    assert_eq!(body["note"], json!("manual processing"), "{body}");
}
