//! Challenge Wave 4 integration tests:
//! * checkout_details wires instructions/description/expires_at/
//!   support_email from real stored data, payer-safe;
//! * GET /fx/rates is public for anonymous payers, convert is not;
//! * POST /checkout/:id/proof mirrors the dispute evidence-file
//!   contract and stores proof refs on the transaction.

use axum::body::{to_bytes, Body};
use axum::http::{header, Method, Request, StatusCode};
use axum::Router;
use serde_json::{json, Value};
use tower::ServiceExt;

use miraclepay_api::{build_router, AppState};

const TEST_SECRET: &str = "wave4-test-secret";
const BKASH_NUMBER: &str = "01711111111";
const CUSTOMER_PHONE: &str = "01712345678";
const AMOUNT_MINOR: i64 = 125_000;
const BKASH_TRX_ID: &str = "9HX7K2LMNP";
const BKASH_SMS_BODY: &str = "You have received Tk 1,250.00 from 01712345678. \
    TrxID: 9HX7K2LMNP. Balance: Tk 5,430.50. Thank you for using bKash.";
const SECRET_VALUE: &str = "wave4-api-secret-must-never-leak";
const INSTRUCTIONS: &str = "Send money only, not cash-in. Wave4 merchant note.";

fn app() -> Router {
    build_router(AppState::new(TEST_SECRET.to_string()))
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
            None,
            Some(json!({"name":"Wave4 Merchant","email":email,"password":"password123"})),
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
            Some(json!({"email":email,"password":"password123"})),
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
            Some(json!({"owner_user_id":"ignored","business_name":"Wave4 Shop","email":"shop@example.com","phone":BKASH_NUMBER,"country":"BD","webhook_url":null})),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "merchant: {body}");
    body["id"].as_str().expect("merchant id").to_string()
}

/// Configure bkash with a merchant_number, a credential that must
/// never leak, and merchant instructions in `extra`.
async fn configure_bkash(app: &Router, token: &str, merchant_id: &str) {
    let (status, body) = send(
        app,
        request(
            Method::PUT,
            &format!("/api/v1/merchants/{merchant_id}/gateways"),
            Some(token),
            None,
            Some(json!({
                "gateway":"bkash","merchant_number":BKASH_NUMBER,
                "api_key":"wave4-api-key","api_secret":SECRET_VALUE,
                "extra":{"instructions":INSTRUCTIONS},
                "sandbox":true,"enabled":true
            })),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "configure: {body}");
}

async fn create_link(app: &Router, token: &str, merchant_id: &str) -> String {
    let (status, body) = send(
        app,
        request(
            Method::POST,
            "/api/v1/payment-links",
            Some(token),
            None,
            Some(json!({"merchant_id":merchant_id,"title":"Wave4 Widget","description":"One wave-4 widget, delivered","amount_minor":AMOUNT_MINOR,"currency":"BDT","collect_phone":true,"collect_email":false})),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "link: {body}");
    body["slug"].as_str().expect("slug").to_string()
}

async fn public_pay(app: &Router, slug: &str) -> String {
    let (status, body) = send(
        app,
        request(
            Method::POST,
            &format!("/api/v1/payment-links/public/{slug}/pay"),
            None,
            None,
            Some(json!({"gateway":"bkash","customer_phone":CUSTOMER_PHONE})),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "pay: {body}");
    body["transaction_id"].as_str().expect("tx id").to_string()
}

async fn setup(app: &Router, email: &str) -> (String, String, String) {
    let token = register_and_login(app, email).await;
    let merchant_id = create_merchant(app, &token).await;
    configure_bkash(app, &token, &merchant_id).await;
    let slug = create_link(app, &token, &merchant_id).await;
    (token, merchant_id, slug)
}

async fn get_checkout(app: &Router, tx: &str) -> (StatusCode, Value) {
    send(
        app,
        request(
            Method::GET,
            &format!("/api/v1/checkout/{tx}"),
            None,
            None,
            None,
        ),
    )
    .await
}

async fn post_proof(app: &Router, tx: &str, body: Value) -> (StatusCode, Value) {
    send(
        app,
        request(
            Method::POST,
            &format!("/api/v1/checkout/{tx}/proof"),
            None,
            None,
            Some(body),
        ),
    )
    .await
}

#[tokio::test]
async fn checkout_details_wires_contract_fields_from_real_data() {
    let app = app();
    let (_token, _mid, slug) = setup(&app, "w4-contract@example.com").await;
    let tx = public_pay(&app, &slug).await;
    let (status, body) = get_checkout(&app, &tx).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    // instructions from the gateway config's extra["instructions"]
    assert_eq!(body["instructions"], json!(INSTRUCTIONS), "{body}");
    // description from the originating payment link
    assert_eq!(
        body["description"],
        json!("One wave-4 widget, delivered"),
        "{body}"
    );
    // support_email from platform settings (default seed)
    assert_eq!(
        body["support_email"],
        json!("support@example.com"),
        "{body}"
    );
    // expires_at = created_at + checkout_session_minutes (30m default)
    let expires = body["expires_at"].as_str().expect("expires_at string");
    let parsed = chrono::DateTime::parse_from_rfc3339(expires).expect("rfc3339 expires_at");
    let created = chrono::DateTime::parse_from_rfc3339(
        body["created_at"]
            .as_str()
            .unwrap_or("1970-01-01T00:00:00Z"),
    )
    .unwrap_or(parsed);
    let _ = created; // created_at is not part of the public shape; range-check below instead
    assert!(
        parsed.timestamp() > chrono::Utc::now().timestamp(),
        "expiry should be in the future: {expires}"
    );
    // No redirect_url key: no stored source exists (Wave 4 decision).
    assert!(
        body.get("redirect_url").is_none(),
        "redirect_url must be omitted, not faked: {body}"
    );
    // Payer-safety: credentials / internal config never leak.
    let raw = body.to_string();
    assert!(!raw.contains(SECRET_VALUE), "api_secret leaked: {raw}");
    assert!(!raw.contains("wave4-api-key"), "api_key leaked: {raw}");
    assert!(!raw.contains("api_secret"), "field name leaked: {raw}");
}

#[tokio::test]
async fn public_link_view_carries_support_email_and_gateway_instructions() {
    let app = app();
    let (_token, _mid, slug) = setup(&app, "w4-linkview@example.com").await;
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
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        body["support_email"],
        json!("support@example.com"),
        "{body}"
    );
    let gi = body["gateway_instructions"]
        .as_array()
        .expect("gateway_instructions list");
    assert!(
        gi.iter()
            .any(|e| e["gateway"] == json!("bkash") && e["instructions"] == json!(INSTRUCTIONS)),
        "{body}"
    );
    assert!(!body.to_string().contains(SECRET_VALUE), "{body}");
}

#[tokio::test]
async fn fx_rates_are_public_for_anonymous_payers_convert_is_not() {
    let app = app();
    let (status, body) = send(
        &app,
        request(Method::GET, "/api/v1/fx/rates", None, None, None),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "anonymous rates: {body}");
    assert_eq!(body["base"], json!("BDT"), "{body}");
    assert!(
        body["rates"].as_array().is_some_and(|r| !r.is_empty()),
        "{body}"
    );
    let (status, _body) = send(
        &app,
        request(
            Method::GET,
            "/api/v1/fx/convert?from=USD&to=BDT&amount_minor=10000",
            None,
            None,
            None,
        ),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::UNAUTHORIZED,
        "convert must stay authenticated"
    );
}

#[tokio::test]
async fn proof_upload_stores_on_transaction_and_owner_sees_it() {
    let app = app();
    let (token, _mid, slug) = setup(&app, "w4-proof@example.com").await;
    let tx = public_pay(&app, &slug).await;

    // Pending: proof accepted.
    let (status, body) = post_proof(
        &app,
        &tx,
        json!({"name":"bkash-slip.png","url":"https://files.example.com/slips/bkash-slip.png"}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["has_proof"], json!(true), "{body}");
    assert_eq!(
        body["proof_file_names"],
        json!(["bkash-slip.png"]),
        "{body}"
    );
    assert!(body["proof_submitted_at"].is_string(), "{body}");
    // v0.0.9 Wave A payer-safety: the public proof response
    // carries names only — proof URLs stay owner-side.
    assert_eq!(
        body["transaction"]["proof_file_names"],
        json!(["bkash-slip.png"]),
        "{body}"
    );
    assert!(body["transaction"].get("proof_files").is_none(), "{body}");

    // Public checkout exposes presence + names (payer-safe).
    let (_s, co) = get_checkout(&app, &tx).await;
    assert_eq!(co["has_proof"], json!(true), "{co}");
    assert_eq!(co["proof_file_names"], json!(["bkash-slip.png"]), "{co}");

    // Owner-side detail exposes the proof refs.
    let (status, body) = send(
        &app,
        request(
            Method::GET,
            &format!("/api/v1/payments/{tx}"),
            Some(&token),
            None,
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        body["transaction"]["proof_files"][0]["url"],
        json!("https://files.example.com/slips/bkash-slip.png"),
        "{body}"
    );
    assert!(
        body["transaction"]["proof_submitted_at"].is_string(),
        "{body}"
    );

    // Processing (after submit): proof still accepted.
    let (status, body) = send(
        &app,
        request(
            Method::POST,
            &format!("/api/v1/checkout/{tx}/submit"),
            None,
            None,
            Some(json!({"sender_number":CUSTOMER_PHONE,"provider_trx_id":BKASH_TRX_ID})),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "submit: {body}");
    let (status, body) = post_proof(
        &app,
        &tx,
        json!({"name":"sms-shot.jpg","url":"https://files.example.com/slips/sms-shot.jpg"}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "processing proof: {body}");
    assert_eq!(
        body["proof_file_names"].as_array().map(|a| a.len()),
        Some(2),
        "{body}"
    );
}

#[tokio::test]
async fn proof_rejects_oversize_and_wrong_type_per_evidence_rules() {
    let app = app();
    let (_token, _mid, slug) = setup(&app, "w4-proof-rules@example.com").await;
    let tx = public_pay(&app, &slug).await;
    // Oversize name (>200 chars)
    let (status, _) = post_proof(
        &app,
        &tx,
        json!({"name":"x".repeat(201),"url":"https://files.example.com/a.png"}),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    // Empty name
    let (status, _) = post_proof(
        &app,
        &tx,
        json!({"name":"  ","url":"https://files.example.com/a.png"}),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    // Wrong type: non-HTTPS URL
    let (status, _) = post_proof(
        &app,
        &tx,
        json!({"name":"slip.png","url":"http://files.example.com/a.png"}),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    // Oversize URL (>2000 chars)
    let long_url = format!("https://files.example.com/{}", "a".repeat(2000));
    let (status, _) = post_proof(&app, &tx, json!({"name":"slip.png","url":long_url})).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    // Unknown transaction
    let (status, _) = post_proof(
        &app,
        "txn_missing",
        json!({"name":"slip.png","url":"https://files.example.com/a.png"}),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    // Nothing was stored by the rejected attempts.
    let (_s, co) = get_checkout(&app, &tx).await;
    assert_eq!(co["has_proof"], json!(false), "{co}");
}

#[tokio::test]
async fn proof_rejected_once_transaction_is_completed() {
    let app = app();
    let (token, merchant_id, slug) = setup(&app, "w4-proof-state@example.com").await;
    let tx = public_pay(&app, &slug).await;
    // Submit, then settle via the real SMS intake -> Completed.
    let (status, body) = send(
        &app,
        request(
            Method::POST,
            &format!("/api/v1/checkout/{tx}/submit"),
            None,
            None,
            Some(json!({"sender_number":CUSTOMER_PHONE,"provider_trx_id":BKASH_TRX_ID})),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "submit: {body}");
    let (status, body) = send(
        &app,
        request(
            Method::POST,
            "/api/v1/api-keys",
            Some(&token),
            None,
            Some(json!({"merchant_id":merchant_id,"name":"Android SMS forwarder","scopes":["payments_write"]})),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "api key: {body}");
    let device_key = body["key"].as_str().expect("raw key").to_string();
    let (status, body) = send(
        &app,
        request(
            Method::POST,
            "/api/v1/sms",
            None,
            Some(&device_key),
            Some(json!({"device_id":"w4-device","sender":"bKash","body":BKASH_SMS_BODY,"received_at":"2026-11-26T03:16:00Z","sim_slot":null})),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "sms: {body}");
    let (_s, co) = get_checkout(&app, &tx).await;
    assert_eq!(co["status"], json!("completed"), "settled: {co}");
    let (status, body) = post_proof(
        &app,
        &tx,
        json!({"name":"late.png","url":"https://files.example.com/late.png"}),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "completed proof: {body}");
}
