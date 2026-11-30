//! v0.0.7 fix-wave regression tests — one or more per audited
//! defect fixed in the wave. Each test names the audit finding it
//! pins. They drive the real router in-process (plus, for the
//! webhook executor, a real local TCP sink).

use std::path::PathBuf;
use std::time::Duration;

use axum::body::{to_bytes, Body};
use axum::http::{header, Method, Request, StatusCode};
use axum::Router;
use serde_json::{json, Value};
use tower::ServiceExt;

use miraclepay_api::{build_router, AppState};

const TEST_SECRET: &str = "v007-test-secret";
const CUSTOMER_PHONE: &str = "01712345678";

fn app_with_state() -> (Router, AppState) {
    let state = AppState::new(TEST_SECRET.to_string()).with_sandbox_mode(true);
    (build_router(state.clone()), state)
}

fn app() -> Router {
    app_with_state().0
}

fn request(
    method: Method,
    uri: &str,
    token: Option<&str>,
    device_key: Option<&str>,
    body: Option<Value>,
) -> Request<Body> {
    let mut builder = Request::builder().method(method).uri(uri);
    if let Some(token) = token {
        builder = builder.header(header::AUTHORIZATION, format!("Bearer {token}"));
    }
    if let Some(device_key) = device_key {
        builder = builder.header("x-device-key", device_key);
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
    let response = app.clone().oneshot(req).await.expect("router must answer");
    let status = response.status();
    let bytes = to_bytes(response.into_body(), usize::MAX)
        .await
        .expect("body readable");
    let body = if bytes.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&bytes).unwrap_or(Value::Null)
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
            None,
            Some(json!({"name": "V007 Merchant", "email": email, "password": "password123"})),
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
            None,
            Some(json!({"email": email, "password": "password123"})),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "login: {body}");
    body["token"].as_str().expect("token").to_string()
}

async fn create_merchant(app: &Router, token: &str) -> String {
    let (status, body) = send(
        app,
        request(
            Method::POST,
            "/api/v1/merchants",
            Some(token),
            None,
            Some(json!({
                "owner_user_id": "ignored",
                "business_name": "V007 Shop",
                "email": "shop@example.com",
                "phone": "01700000000",
                "country": "BD",
                "webhook_url": null,
            })),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "merchant: {body}");
    body["id"].as_str().expect("merchant id").to_string()
}

async fn configure_gateway(
    app: &Router,
    token: &str,
    merchant_id: &str,
    gateway: &str,
    number: &str,
) {
    let (status, body) = send(
        app,
        request(
            Method::PUT,
            &format!("/api/v1/merchants/{merchant_id}/gateways"),
            Some(token),
            None,
            Some(json!({
                "gateway": gateway,
                "merchant_number": number,
                "api_key": null,
                "api_secret": null,
                "extra": {},
                "sandbox": true,
                "enabled": true,
            })),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "configure {gateway}: {body}");
}

async fn device_key(app: &Router, token: &str, merchant_id: &str) -> String {
    let (status, body) = send(
        app,
        request(
            Method::POST,
            "/api/v1/api-keys",
            Some(token),
            None,
            Some(json!({
                "merchant_id": merchant_id,
                "name": "forwarder",
                "scopes": ["payments_write"],
            })),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "api key: {body}");
    body["key"].as_str().expect("raw key").to_string()
}

async fn pay_link_tx(
    app: &Router,
    token: &str,
    merchant_id: &str,
    title: &str,
    amount_minor: i64,
    gateway: &str,
) -> String {
    let (status, body) = send(
        app,
        request(
            Method::POST,
            "/api/v1/payment-links",
            Some(token),
            None,
            Some(json!({
                "merchant_id": merchant_id,
                "title": title,
                "amount_minor": amount_minor,
                "currency": "BDT",
                "collect_phone": true,
                "collect_email": false,
            })),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "link: {body}");
    let slug = body["slug"].as_str().expect("slug").to_string();
    let (status, body) = send(
        app,
        request(
            Method::POST,
            &format!("/api/v1/payment-links/public/{slug}/pay"),
            None,
            None,
            Some(json!({"gateway": gateway, "customer_phone": CUSTOMER_PHONE})),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "pay link: {body}");
    body["transaction_id"].as_str().expect("tx id").to_string()
}

async fn submit(app: &Router, tx_id: &str, sender: &str, trx: &str) {
    let (status, body) = send(
        app,
        request(
            Method::POST,
            &format!("/api/v1/checkout/{tx_id}/submit"),
            None,
            None,
            Some(json!({"sender_number": sender, "provider_trx_id": trx})),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "submit: {body}");
}

async fn forward_sms(app: &Router, key: &str, sender: &str, body: &str) -> (StatusCode, Value) {
    send(
        app,
        request(
            Method::POST,
            "/api/v1/sms",
            None,
            Some(key),
            Some(json!({
                "device_id": "v007-device",
                "sender": sender,
                "body": body,
                "received_at": "2026-11-30T03:16:00Z",
                "sim_slot": null,
            })),
        ),
    )
    .await
}

async fn tx_status(app: &Router, token: &str, tx_id: &str) -> String {
    let (status, body) = send(
        app,
        request(
            Method::GET,
            &format!("/api/v1/payments/{tx_id}"),
            Some(token),
            None,
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "get payment: {body}");
    body["transaction"]["status"]
        .as_str()
        .expect("status")
        .to_string()
}

// ---------------------------------------------------------------------
// Fix 2 — seed_admin independent of other users (audit F1/F2)
// ---------------------------------------------------------------------

#[tokio::test]
async fn seed_admin_runs_even_when_other_users_exist() {
    let (app, state) = app_with_state();
    // A normal user exists first (the sandbox demo-user situation).
    let _token = register_and_login(&app, "someone@example.com").await;
    state
        .seed_admin(
            "admin@miraclepay.local",
            miraclepay_domain::password::hash_password("adminpass123"),
        )
        .await;
    let (status, body) = send(
        &app,
        request(
            Method::POST,
            "/api/v1/auth/login",
            None,
            None,
            Some(json!({"email": "admin@miraclepay.local", "password": "adminpass123"})),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "admin login: {body}");
    let admin_token = body["token"].as_str().expect("admin token").to_string();
    let (status, body) = send(
        &app,
        request(
            Method::GET,
            "/api/v1/admin/plugins",
            Some(&admin_token),
            None,
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "admin plugins list: {body}");
}

// ---------------------------------------------------------------------
// Fix 3 — JWT merchant scoping (audit F1)
// ---------------------------------------------------------------------

#[tokio::test]
async fn owner_jwt_sees_own_transactions_and_refunds() {
    let app = app();
    let token = register_and_login(&app, "jwt-scope@example.com").await;
    let merchant_id = create_merchant(&app, &token).await;
    configure_gateway(&app, &token, &merchant_id, "bkash", "01700000000").await;
    let (status, body) = send(
        &app,
        request(
            Method::POST,
            "/api/v1/payments",
            Some(&token),
            None,
            Some(json!({
                "merchant_id": merchant_id, "gateway": "bkash",
                "amount_minor": 50000, "currency": "BDT",
                "customer_phone": CUSTOMER_PHONE, "reference": "jwt-scope-1",
            })),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "payment: {body}");
    let tx_id = body["transaction"]["id"].as_str().expect("tx").to_string();

    // List with the owner JWT: non-empty (was [] before the fix).
    let (status, body) = send(
        &app,
        request(
            Method::GET,
            "/api/v1/transactions",
            Some(&token),
            None,
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "list tx: {body}");
    let items = body.as_array().expect("array");
    assert!(
        items.iter().any(|tx| tx["id"] == json!(tx_id)),
        "owner JWT must list its own transaction: {body}"
    );

    // Get with the owner JWT: 200 (was 403).
    let (status, _body) = send(
        &app,
        request(
            Method::GET,
            &format!("/api/v1/transactions/{tx_id}"),
            Some(&token),
            None,
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "owner JWT get own tx");

    // Search + CSV export without ?merchant_id= default to the
    // caller's merchant (were plain-text 422).
    let (status, body) = send(
        &app,
        request(
            Method::GET,
            "/api/v1/search?q=jwt-scope-1",
            Some(&token),
            None,
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "search default merchant: {body}");
    assert_eq!(body["transactions"].as_array().map(|a| a.len()), Some(1));
    let (status, _body) = send(
        &app,
        request(
            Method::GET,
            "/api/v1/transactions/export.csv",
            Some(&token),
            None,
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "export default merchant");
}

// ---------------------------------------------------------------------
// Fixes 4+5 — SMS spoof hardening + BRAC settlement (audit F-1/F-5)
// ---------------------------------------------------------------------

#[tokio::test]
async fn spoofed_envelope_does_not_settle_but_legit_bkash_does() {
    let app = app();
    let token = register_and_login(&app, "spoof@example.com").await;
    let merchant_id = create_merchant(&app, &token).await;
    configure_gateway(&app, &token, &merchant_id, "bkash", "01700000000").await;
    let key = device_key(&app, &token, &merchant_id).await;
    let tx_id = pay_link_tx(&app, &token, &merchant_id, "Spoof Widget", 55601, "bkash").await;
    submit(&app, &tx_id, CUSTOMER_PHONE, "ZSPOF26Q4W").await;

    // B4a: envelope "RandomFraud", wrong payer number in the body.
    let body = "You have received Tk 556.01 from 01999999999. TrxID: ZSPOF26Q4W. Balance: Tk 900.00. Thank you for using bKash.";
    let (status, resp) = forward_sms(&app, &key, "RandomFraud", body).await;
    assert_eq!(status, StatusCode::OK, "spoof ingest: {resp}");
    assert_ne!(
        resp["outcome"],
        json!("verified"),
        "spoof must not verify: {resp}"
    );
    assert_ne!(tx_status(&app, &token, &tx_id).await, "completed");

    // B4b: legit envelope, but the payer number in the body differs
    // from the payer recorded at checkout submit.
    let (status, resp) = forward_sms(&app, &key, "bKash", body).await;
    assert_eq!(status, StatusCode::OK, "b4b ingest: {resp}");
    assert_ne!(
        resp["outcome"],
        json!("verified"),
        "payer mismatch must not verify: {resp}"
    );
    assert_ne!(tx_status(&app, &token, &tx_id).await, "completed");

    // Legit: real envelope + the recorded payer number.
    let body = "You have received Tk 556.01 from 01712345678. TrxID: ZSPOF26Q4W. Balance: Tk 900.00. Thank you for using bKash.";
    let (status, resp) = forward_sms(&app, &key, "bKash", body).await;
    assert_eq!(status, StatusCode::OK, "legit ingest: {resp}");
    assert_eq!(
        resp["outcome"],
        json!("verified"),
        "legit must verify: {resp}"
    );
    assert_eq!(tx_status(&app, &token, &tx_id).await, "completed");
}

#[tokio::test]
async fn brac_credit_sms_settles_bracbank_payment() {
    let (app, state) = app_with_state();
    // Load the pilot plugins (the plugin fallback path is part of
    // the fix surface) — native parsing must settle on its own too.
    miraclepay_api::plugins::scan_plugins(
        &state,
        &PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../plugins"),
    )
    .await;
    let token = register_and_login(&app, "brac@example.com").await;
    let merchant_id = create_merchant(&app, &token).await;
    configure_gateway(&app, &token, &merchant_id, "bracbank", "1501101234567").await;
    let key = device_key(&app, &token, &merchant_id).await;
    let tx_id = pay_link_tx(
        &app,
        &token,
        &merchant_id,
        "Brac Widget",
        500000,
        "bracbank",
    )
    .await;
    submit(&app, &tx_id, CUSTOMER_PHONE, "FT26330123456").await;

    let body = "Your A/C **1234 has been credited with BDT 5,000.00 on 30-Nov-2026 13:05. Ref No: FT26330123456. Avl Bal: BDT 25,300.50. - BRAC BANK";
    let (status, resp) = forward_sms(&app, &key, "BRAC BANK", body).await;
    assert_eq!(status, StatusCode::OK, "brac ingest: {resp}");
    assert_eq!(
        resp["outcome"],
        json!("verified"),
        "brac must verify: {resp}"
    );
    assert_eq!(tx_status(&app, &token, &tx_id).await, "completed");
}

#[tokio::test]
async fn hyphenated_sender_number_parses() {
    let app = app();
    let token = register_and_login(&app, "hyphen@example.com").await;
    let merchant_id = create_merchant(&app, &token).await;
    let key = device_key(&app, &token, &merchant_id).await;
    let (status, body) = send(
        &app,
        request(
            Method::POST,
            "/api/v1/sms/parse",
            None,
            Some(&key),
            Some(json!({
                "device_id": "v007-device",
                "sender": "Nagad",
                "body": "You have received Tk 1,250.00 from 01712-345678. TrxID: NAG7X2K9P1. Balance: Tk 5,430.50.",
                "received_at": "2026-11-30T03:16:00Z",
                "sim_slot": null,
            })),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "parse: {body}");
    assert_eq!(
        body["sender_number"],
        json!("01712345678"),
        "hyphenated sender: {body}"
    );
    assert_eq!(body["trx_id"], json!("NAG7X2K9P1"));
}

// ---------------------------------------------------------------------
// Fix 6 — over-refund (audit F-1b)
// ---------------------------------------------------------------------

#[tokio::test]
async fn second_full_refund_is_422_on_both_entry_points() {
    let app = app();
    let token = register_and_login(&app, "refund@example.com").await;
    let merchant_id = create_merchant(&app, &token).await;
    configure_gateway(&app, &token, &merchant_id, "bkash", "01700000000").await;
    let key = device_key(&app, &token, &merchant_id).await;
    let tx_id = pay_link_tx(&app, &token, &merchant_id, "Refund Widget", 75000, "bkash").await;
    submit(&app, &tx_id, CUSTOMER_PHONE, "RFND26Q001").await;
    let body = "You have received Tk 750.00 from 01712345678. TrxID: RFND26Q001. Balance: Tk 900.00. Thank you for using bKash.";
    let (_, resp) = forward_sms(&app, &key, "bKash", body).await;
    assert_eq!(resp["outcome"], json!("verified"), "settle first: {resp}");

    // First full refund via the charges façade: accepted.
    let (status, resp) = send(
        &app,
        request(
            Method::POST,
            &format!("/api/v1/charges/{tx_id}/refund"),
            Some(&token),
            None,
            Some(json!({"amount_minor": 75000})),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "first refund: {resp}");

    // Second full refund via transactions: 422 envelope.
    let (status, resp) = send(
        &app,
        request(
            Method::POST,
            &format!("/api/v1/transactions/{tx_id}/refunds"),
            Some(&token),
            None,
            Some(json!({"amount_minor": 75000})),
        ),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "second refund: {resp}"
    );
    assert_eq!(resp["code"], json!("unprocessable_entity"));
    assert_eq!(resp["status"], json!(422));

    // And via charges again: also 422.
    let (status, resp) = send(
        &app,
        request(
            Method::POST,
            &format!("/api/v1/charges/{tx_id}/refund"),
            Some(&token),
            None,
            Some(json!({"amount_minor": 75000})),
        ),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "charges second refund: {resp}"
    );

    // Owner JWT can list the refund (fix 3 on the refunds family).
    let (status, resp) = send(
        &app,
        request(Method::GET, "/api/v1/refunds", Some(&token), None, None),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "list refunds: {resp}");
    assert_eq!(resp.as_array().map(|a| a.len()), Some(1));
}

// ---------------------------------------------------------------------
// Fix 7 — receiving numbers for cellfin + bracbank (audit F-2)
// ---------------------------------------------------------------------

#[tokio::test]
async fn cellfin_and_bracbank_numbers_appear_on_public_link() {
    let app = app();
    let token = register_and_login(&app, "numbers@example.com").await;
    let merchant_id = create_merchant(&app, &token).await;
    configure_gateway(&app, &token, &merchant_id, "cellfin", "01712345678").await;
    configure_gateway(&app, &token, &merchant_id, "bracbank", "1501101234567").await;
    let (status, _body) = send(
        &app,
        request(
            Method::POST,
            "/api/v1/payment-links",
            Some(&token),
            None,
            Some(json!({
                "merchant_id": merchant_id,
                "title": "Numbers Widget", "amount_minor": 10000, "currency": "BDT",
                "collect_phone": true, "collect_email": false,
            })),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let slug = _body["slug"].as_str().expect("slug").to_string();
    let (status, body) = send(
        &app,
        request(
            Method::GET,
            &format!("/api/v1/payment-links/public/{slug}"),
            None,
            None,
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "public link: {body}");
    let numbers = body["receiving_numbers"].as_array().expect("numbers array");
    assert!(
        numbers
            .iter()
            .any(|n| n["gateway"] == json!("cellfin") && n["number"] == json!("01712345678")),
        "cellfin number exposed: {body}"
    );
    assert!(
        numbers
            .iter()
            .any(|n| n["gateway"] == json!("bracbank") && n["number"] == json!("1501101234567")),
        "bracbank number exposed: {body}"
    );
}

// ---------------------------------------------------------------------
// Fix 1 — webhook executor delivers + payment.created on link pays
// ---------------------------------------------------------------------

#[tokio::test]
async fn webhook_executor_delivers_with_verifiable_signature() {
    let (app, state) = app_with_state();
    let token = register_and_login(&app, "hooks@example.com").await;
    let merchant_id = create_merchant(&app, &token).await;
    configure_gateway(&app, &token, &merchant_id, "bkash", "01700000000").await;

    // Local sink on an ephemeral port.
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind sink");
    let port = listener.local_addr().expect("addr").port();
    let sink = tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.expect("accept");
        let mut buf = Vec::new();
        let mut chunk = [0u8; 4096];
        loop {
            let n = tokio::io::AsyncReadExt::read(&mut socket, &mut chunk)
                .await
                .expect("read");
            if n == 0 {
                break;
            }
            buf.extend_from_slice(&chunk[..n]);
            let text = String::from_utf8_lossy(&buf).to_string();
            if let Some(idx) = text.find("\r\n\r\n") {
                let head = &text[..idx];
                let len: usize = head
                    .lines()
                    .find_map(|line| {
                        line.to_ascii_lowercase()
                            .strip_prefix("content-length:")
                            .and_then(|v| v.trim().parse().ok())
                    })
                    .unwrap_or(0);
                if text.len() >= idx + 4 + len {
                    break;
                }
            }
        }
        tokio::io::AsyncWriteExt::write_all(
            &mut socket,
            b"HTTP/1.1 200 OK\r\ncontent-length: 2\r\n\r\nok",
        )
        .await
        .expect("respond");
        String::from_utf8_lossy(&buf).to_string()
    });

    let url = format!("http://127.0.0.1:{port}/hook");
    let (status, body) = send(
        &app,
        request(
            Method::POST,
            "/api/v1/webhooks/endpoints",
            Some(&token),
            None,
            Some(json!({
                "merchant_id": merchant_id, "url": url,
                "events": ["payment.created"], "active": true,
            })),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "endpoint: {body}");
    let secret = body["secret"]
        .as_str()
        .expect("endpoint secret")
        .to_string();
    assert!(secret.starts_with("whsec_"), "secret shape: {secret}");

    // A payment-link pay must emit payment.created (audit F8).
    let _tx = pay_link_tx(&app, &token, &merchant_id, "Hook Widget", 10000, "bkash").await;
    let (status, body) = send(
        &app,
        request(
            Method::GET,
            "/api/v1/webhooks/events",
            Some(&token),
            None,
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "events: {body}");
    assert!(
        body.as_array()
            .map(|events| events
                .iter()
                .any(|e| e["event_type"] == json!("payment.created")))
            .unwrap_or(false),
        "link pay emits payment.created: {body}"
    );

    // Drain with the in-process executor and check the sink.
    let attempted = miraclepay_api::webhook_executor::drain_due_deliveries(&state).await;
    assert!(attempted >= 1, "executor attempted deliveries");
    let raw = tokio::time::timeout(Duration::from_secs(10), sink)
        .await
        .expect("sink receives within timeout")
        .expect("sink task");
    let (head, payload) = raw.split_once("\r\n\r\n").expect("http request");
    let signature = head
        .lines()
        .find_map(|line| {
            line.to_ascii_lowercase()
                .strip_prefix("x-miraclepay-signature:")
                .map(|v| v.trim().to_string())
        })
        .expect("signature header");
    assert!(
        miraclepay_domain::webhook::verify_signature(&secret, payload.as_bytes(), &signature),
        "HMAC must verify with the endpoint secret"
    );
    let (status, body) = send(
        &app,
        request(
            Method::GET,
            "/api/v1/webhooks/deliveries",
            Some(&token),
            None,
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "deliveries: {body}");
    assert!(
        body.as_array()
            .map(|ds| ds
                .iter()
                .any(|d| d["status"] == json!("delivered") && d["attempts"].as_u64() >= Some(1)))
            .unwrap_or(false),
        "delivery recorded delivered/attempts>=1: {body}"
    );
}

// ---------------------------------------------------------------------
// Fix 9 — plugin gateway settles via merchant confirm (audit F5)
// ---------------------------------------------------------------------

#[tokio::test]
async fn manual_bank_transfer_settles_via_merchant_confirm() {
    let (app, state) = app_with_state();
    miraclepay_api::plugins::scan_plugins(
        &state,
        &PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../plugins"),
    )
    .await;
    let token = register_and_login(&app, "mbt@example.com").await;
    let merchant_id = create_merchant(&app, &token).await;
    let (status, body) = send(
        &app,
        request(
            Method::POST,
            "/api/v1/payments",
            Some(&token),
            None,
            Some(json!({
                "merchant_id": merchant_id, "gateway": "manual_bank_transfer",
                "amount_minor": 123400, "currency": "BDT", "reference": "mbt-v007",
            })),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "mbt payment: {body}");
    let tx_id = body["transaction"]["id"].as_str().expect("tx").to_string();

    // Merchant-facing confirm (NOT the admin invoke) settles it.
    let (status, body) = send(
        &app,
        request(
            Method::POST,
            &format!("/api/v1/transactions/{tx_id}/confirm"),
            Some(&token),
            None,
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "merchant confirm: {body}");
    assert_eq!(body["verified"], json!(true), "confirm verifies: {body}");
    assert_eq!(tx_status(&app, &token, &tx_id).await, "completed");
}

// ---------------------------------------------------------------------
// Fixes 8 + 11 — envelope, admin-check order, gateway error, submit
// ---------------------------------------------------------------------

#[tokio::test]
async fn envelope_and_structured_gateway_error_and_processing_submit() {
    let app = app();
    let token = register_and_login(&app, "envelope@example.com").await;
    let merchant_id = create_merchant(&app, &token).await;

    // Unconfigured gateway: structured body (was {"error":"bkash"}).
    let (status, body) = send(
        &app,
        request(
            Method::POST,
            "/api/v1/payments",
            Some(&token),
            None,
            Some(json!({
                "merchant_id": merchant_id, "gateway": "bkash",
                "amount_minor": 10000, "currency": "BDT",
            })),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "unconfigured: {body}");
    assert_eq!(body["error"], json!("gateway_not_configured"));
    assert_eq!(body["gateway"], json!("bkash"));
    assert!(body["message"]
        .as_str()
        .map(|m| m.contains("not configured"))
        .unwrap_or(false));

    // settlements/run with a malformed body: 422 envelope, not text.
    let (status, body) = send(
        &app,
        request(
            Method::POST,
            "/api/v1/settlements/run",
            Some(&token),
            None,
            Some(json!({"merchant_id": merchant_id})),
        ),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "run envelope: {body}"
    );
    assert_eq!(body["code"], json!("unprocessable_entity"));
    assert_eq!(body["status"], json!(422));

    // PUT /admin/settings as a non-admin with a malformed body:
    // 403 (admin check first), not 422.
    let (status, body) = send(
        &app,
        request(
            Method::PUT,
            "/api/v1/admin/settings",
            Some(&token),
            None,
            Some(json!({"bogus": true})),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "settings order: {body}");
    assert_eq!(body["code"], json!("forbidden"));

    // Checkout submit on a Processing payment (POST /payments):
    // accepted (was 409).
    configure_gateway(&app, &token, &merchant_id, "bkash", "01700000000").await;
    let (status, body) = send(
        &app,
        request(
            Method::POST,
            "/api/v1/payments",
            Some(&token),
            None,
            Some(json!({
                "merchant_id": merchant_id, "gateway": "bkash",
                "amount_minor": 10000, "currency": "BDT", "reference": "proc-submit",
            })),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "payment: {body}");
    assert_eq!(body["transaction"]["status"], json!("processing"));
    let tx_id = body["transaction"]["id"].as_str().expect("tx").to_string();
    let (status, body) = send(
        &app,
        request(
            Method::POST,
            &format!("/api/v1/checkout/{tx_id}/submit"),
            None,
            None,
            Some(json!({"sender_number": CUSTOMER_PHONE, "provider_trx_id": "PROC26Q001"})),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "processing submit: {body}");
    assert_eq!(body["transaction"]["status"], json!("processing"));
    assert_eq!(body["transaction"]["provider_trx_id"], json!("PROC26Q001"));
}
