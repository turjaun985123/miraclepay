//! Challenge Wave 6 integration tests — API / SDK / webhooks /
//! plugin-distribution parity:
//!
//! * API-key scope wiring on invoices, refunds, transactions and
//!   webhook endpoints (right scope succeeds, wrong scope is 403,
//!   JWT keeps working);
//! * test keys (`mp_test_…`) — rejected unless sandbox mode is on;
//! * the charges façade (create → checkout_url → read → refund);
//! * webhook endpoints with per-event subscriptions + delivery
//!   fan-out (filters, multiple endpoints, legacy fallback);
//! * plugin zip install (valid archive, traversal, bad manifest,
//!   non-admin).

use std::io::Write as _;
use std::path::PathBuf;

use axum::body::{to_bytes, Body};
use axum::http::{header, Method, Request, StatusCode};
use axum::Router;
use base64::Engine as _;
use chrono::Utc;
use serde_json::{json, Value};
use tower::ServiceExt;

use miraclepay_api::auth_middleware::create_token_for;
use miraclepay_api::{build_router, AppState};
use miraclepay_domain::api_key::{ApiKey, ApiScope};
use miraclepay_domain::money::{Currency, Money};
use miraclepay_domain::transaction::{Transaction, TxStatus};

const TEST_SECRET: &str = "wave6-test-secret";

// ---------------------------------------------------------------------------
// Harness
// ---------------------------------------------------------------------------

fn app_with_state() -> (Router, AppState) {
    app_with_sandbox(false)
}

fn app_with_sandbox(sandbox: bool) -> (Router, AppState) {
    let state = AppState::new(TEST_SECRET.to_string()).with_sandbox_mode(sandbox);
    (build_router(state.clone()), state)
}

fn request(
    method: Method,
    uri: &str,
    token: Option<&str>,
    api_key: Option<&str>,
    body: Option<Value>,
) -> Request<Body> {
    let mut builder = Request::builder().method(method).uri(uri);
    if let Some(token) = token {
        builder = builder.header(header::AUTHORIZATION, format!("Bearer {token}"));
    }
    if let Some(key) = api_key {
        builder = builder.header("x-api-key", key);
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
            Some(json!({"name":"Wave6 Merchant","email":email,"password":"password123"})),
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

async fn create_merchant(app: &Router, token: &str, webhook_url: Option<&str>) -> String {
    let (status, body) = send(
        app,
        request(
            Method::POST,
            "/api/v1/merchants",
            Some(token),
            None,
            Some(json!({
                "business_name": "Wave6 Shop",
                "email": "shop@wave6.test",
                "country": "BD",
                "webhook_url": webhook_url,
            })),
        ),
    )
    .await;
    assert!(
        status == StatusCode::CREATED || status == StatusCode::OK,
        "create merchant: {status} {body}"
    );
    body["id"].as_str().expect("merchant id").to_string()
}

/// Create an API key through the real endpoint and return the raw
/// key (shown once, at creation).
async fn create_api_key(
    app: &Router,
    token: &str,
    merchant_id: &str,
    scopes: &[&str],
    mode: Option<&str>,
) -> String {
    let mut body = json!({
        "merchant_id": merchant_id,
        "name": "wave6 key",
        "scopes": scopes,
    });
    if let Some(mode) = mode {
        body["mode"] = json!(mode);
    }
    let (status, body) = send(
        app,
        request(
            Method::POST,
            "/api/v1/api-keys",
            Some(token),
            None,
            Some(body),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "create api key: {body}");
    body["key"].as_str().expect("raw key").to_string()
}

async fn configure_bkash(app: &Router, token: &str, merchant_id: &str) {
    let (status, body) = send(
        app,
        request(
            Method::PUT,
            &format!("/api/v1/merchants/{merchant_id}/gateways"),
            Some(token),
            None,
            Some(json!({
                "gateway": "bkash",
                "merchant_number": "01700000000",
                "api_key": null,
                "api_secret": null,
                "extra": {},
                "sandbox": true,
                "enabled": true,
            })),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "configure bkash: {body}");
}

fn seed_tx(id: &str, merchant_id: &str, status: TxStatus, amount_minor: i64) -> Transaction {
    let now = Utc::now();
    Transaction {
        id: id.to_string(),
        merchant_id: merchant_id.to_string(),
        gateway: "manual".to_string(),
        amount: Money::new(amount_minor, Currency::BDT),
        status,
        customer_name: None,
        customer_email: None,
        customer_phone: None,
        provider_trx_id: None,
        sender_number: None,
        reference: None,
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

/// A merchant + JWT owner, ready for scope tests.
async fn merchant_setup(app: &Router, email: &str) -> (String, String) {
    let token = register_and_login(app, email).await;
    let merchant_id = create_merchant(app, &token, None).await;
    (token, merchant_id)
}

// ---------------------------------------------------------------------------
// 1. Scope wiring — invoices
// ---------------------------------------------------------------------------

#[tokio::test]
async fn invoice_write_scope_key_works_wrong_scope_403_jwt_still_works() {
    let (app, _state) = app_with_state();
    let (token, merchant_id) = merchant_setup(&app, "inv@wave6.test").await;
    let write_key = create_api_key(&app, &token, &merchant_id, &["invoices_write"], None).await;
    let read_key = create_api_key(&app, &token, &merchant_id, &["payments_read"], None).await;

    let invoice_body = json!({
        "merchant_id": merchant_id,
        "customer_name": "Karim",
        "customer_email": "karim@example.com",
        "items": [{"description": "Rice", "quantity": 1, "unit_amount_minor": 5000}],
        "tax_bps": 0,
        "discount_minor": 0,
        "currency": "BDT",
    });

    // Wrong scope (payments_read) creating an invoice → 403.
    let (status, body) = send(
        &app,
        request(
            Method::POST,
            "/api/v1/invoices",
            None,
            Some(&read_key),
            Some(invoice_body.clone()),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "wrong scope create: {body}");

    // Right scope → 201.
    let (status, body) = send(
        &app,
        request(
            Method::POST,
            "/api/v1/invoices",
            None,
            Some(&write_key),
            Some(invoice_body.clone()),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "key create: {body}");
    let invoice_id = body["id"].as_str().expect("invoice id").to_string();

    // JWT still works.
    let (status, _) = send(
        &app,
        request(
            Method::POST,
            "/api/v1/invoices",
            Some(&token),
            None,
            Some(invoice_body),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "jwt create");

    // Send + cancel via the write key.
    let (status, body) = send(
        &app,
        request(
            Method::POST,
            &format!("/api/v1/invoices/{invoice_id}/send"),
            None,
            Some(&write_key),
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "key send: {body}");
    assert_eq!(body["status"], json!("sent"));
    let (status, body) = send(
        &app,
        request(
            Method::POST,
            &format!("/api/v1/invoices/{invoice_id}/cancel"),
            None,
            Some(&write_key),
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "key cancel: {body}");
    assert_eq!(body["status"], json!("cancelled"));

    // Reads: payments_read key and invoices_write key both read.
    for key in [&read_key, &write_key] {
        let (status, body) = send(
            &app,
            request(
                Method::GET,
                &format!("/api/v1/invoices/{invoice_id}"),
                None,
                Some(key),
                None,
            ),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "key read: {body}");
        let (status, _) = send(
            &app,
            request(Method::GET, "/api/v1/invoices", None, Some(key), None),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "key list");
    }
    // A key with an unrelated scope cannot read.
    let refund_key = create_api_key(&app, &token, &merchant_id, &["refunds_write"], None).await;
    let (status, _) = send(
        &app,
        request(
            Method::GET,
            &format!("/api/v1/invoices/{invoice_id}"),
            None,
            Some(&refund_key),
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "unrelated scope read");
    // No credential at all → 401.
    let (status, _) = send(
        &app,
        request(
            Method::GET,
            &format!("/api/v1/invoices/{invoice_id}"),
            None,
            None,
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn invoice_pay_accepts_invoices_write_key_and_stays_public_without_one() {
    let (app, _state) = app_with_state();
    let (token, merchant_id) = merchant_setup(&app, "invpay@wave6.test").await;
    let write_key = create_api_key(&app, &token, &merchant_id, &["invoices_write"], None).await;
    let read_key = create_api_key(&app, &token, &merchant_id, &["payments_read"], None).await;

    async fn sent_invoice(app: &Router, token: &str, merchant_id: &str) -> String {
        let (status, body) = send(
            app,
            request(
                Method::POST,
                "/api/v1/invoices",
                Some(token),
                None,
                Some(json!({
                    "merchant_id": merchant_id,
                    "customer_name": "Karim",
                    "customer_email": "karim@example.com",
                    "items": [{"description": "Rice", "quantity": 1, "unit_amount_minor": 5000}],
                    "tax_bps": 0,
                    "discount_minor": 0,
                    "currency": "BDT",
                })),
            ),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED, "create: {body}");
        let id = body["id"].as_str().expect("id").to_string();
        let (status, _) = send(
            app,
            request(
                Method::POST,
                &format!("/api/v1/invoices/{id}/send"),
                Some(token),
                None,
                None,
            ),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "send");
        id
    }

    // Public pay (the payer has no account) still works.
    let id = sent_invoice(&app, &token, &merchant_id).await;
    let (status, body) = send(
        &app,
        request(
            Method::POST,
            &format!("/api/v1/invoices/{id}/pay"),
            None,
            None,
            Some(json!({"gateway": "bkash"})),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "public pay: {body}");

    // A presented key with the wrong scope is refused…
    let id = sent_invoice(&app, &token, &merchant_id).await;
    let (status, _) = send(
        &app,
        request(
            Method::POST,
            &format!("/api/v1/invoices/{id}/pay"),
            None,
            Some(&read_key),
            Some(json!({"gateway": "bkash"})),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "wrong-scope key pay");
    // …and with InvoicesWrite it pays.
    let (status, body) = send(
        &app,
        request(
            Method::POST,
            &format!("/api/v1/invoices/{id}/pay"),
            None,
            Some(&write_key),
            Some(json!({"gateway": "bkash"})),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "key pay: {body}");
}

// ---------------------------------------------------------------------------
// 1. Scope wiring — transactions + refunds
// ---------------------------------------------------------------------------

#[tokio::test]
async fn transactions_and_refunds_respect_key_scopes() {
    let (app, state) = app_with_state();
    let (token, merchant_id) = merchant_setup(&app, "tx@wave6.test").await;
    let read_key = create_api_key(&app, &token, &merchant_id, &["payments_read"], None).await;
    let refund_key = create_api_key(&app, &token, &merchant_id, &["refunds_write"], None).await;

    state.transactions.write().await.insert(
        "txn_w6".to_string(),
        seed_tx("txn_w6", &merchant_id, TxStatus::Completed, 10_000),
    );

    // PaymentsRead key lists + gets.
    let (status, body) = send(
        &app,
        request(
            Method::GET,
            "/api/v1/transactions",
            None,
            Some(&read_key),
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "key list: {body}");
    assert!(body
        .as_array()
        .expect("array")
        .iter()
        .any(|tx| tx["id"] == "txn_w6"));
    let (status, _) = send(
        &app,
        request(
            Method::GET,
            "/api/v1/transactions/txn_w6",
            None,
            Some(&read_key),
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "key get");
    // RefundsWrite key cannot read transactions → 403.
    let (status, _) = send(
        &app,
        request(
            Method::GET,
            "/api/v1/transactions/txn_w6",
            None,
            Some(&refund_key),
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "wrong scope get");

    // Merchant-scoped JWT still works for both reads and refunds.
    let owner_id = {
        let users = state.users.read().await;
        users
            .values()
            .find(|u| u.email == "tx@wave6.test")
            .expect("owner user")
            .id
            .clone()
    };
    let scoped_jwt = create_token_for(
        &owner_id,
        "merchant",
        Some(merchant_id.clone()),
        TEST_SECRET,
    );
    let (status, _) = send(
        &app,
        request(
            Method::GET,
            "/api/v1/transactions/txn_w6",
            Some(&scoped_jwt),
            None,
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "scoped jwt get");

    // PaymentsRead key cannot refund → 403.
    let (status, _) = send(
        &app,
        request(
            Method::POST,
            "/api/v1/transactions/txn_w6/refunds",
            None,
            Some(&read_key),
            Some(json!({"amount_minor": 1000})),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "wrong scope refund");
    // RefundsWrite key refunds → 201.
    let (status, body) = send(
        &app,
        request(
            Method::POST,
            "/api/v1/transactions/txn_w6/refunds",
            None,
            Some(&refund_key),
            Some(json!({"amount_minor": 1000})),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "key refund: {body}");
    // Scoped JWT refunds too.
    let (status, body) = send(
        &app,
        request(
            Method::POST,
            "/api/v1/transactions/txn_w6/refunds",
            Some(&scoped_jwt),
            None,
            Some(json!({"amount_minor": 500})),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "jwt refund: {body}");
}

// ---------------------------------------------------------------------------
// 2. Test keys
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_key_creation_modes_and_prefixes() {
    let (app, _state) = app_with_state();
    let (token, merchant_id) = merchant_setup(&app, "modes@wave6.test").await;

    let test_raw =
        create_api_key(&app, &token, &merchant_id, &["payments_read"], Some("test")).await;
    assert!(test_raw.starts_with("mp_test_"), "{test_raw}");
    let live_raw =
        create_api_key(&app, &token, &merchant_id, &["payments_read"], Some("live")).await;
    assert!(live_raw.starts_with("mp_live_"), "{live_raw}");
    let default_raw = create_api_key(&app, &token, &merchant_id, &["payments_read"], None).await;
    assert!(default_raw.starts_with("mp_live_"), "{default_raw}");

    // The list view reports test_mode.
    let (status, body) = send(
        &app,
        request(
            Method::GET,
            &format!("/api/v1/api-keys?merchant_id={merchant_id}"),
            Some(&token),
            None,
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "list keys: {body}");
    let modes: Vec<bool> = body
        .as_array()
        .expect("keys array")
        .iter()
        .map(|k| k["test_mode"].as_bool().expect("test_mode"))
        .collect();
    assert_eq!(modes.iter().filter(|m| **m).count(), 1, "{modes:?}");

    // Unknown mode → 400.
    let (status, _) = send(
        &app,
        request(
            Method::POST,
            "/api/v1/api-keys",
            Some(&token),
            None,
            Some(json!({
                "merchant_id": merchant_id, "name": "bad",
                "scopes": ["payments_read"], "mode": "staging",
            })),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "unknown mode");
}

#[tokio::test]
async fn test_keys_rejected_without_sandbox_and_accepted_with_it() {
    // Build one test key record and clone it into two states that
    // differ only in the sandbox flag — no env mutation.
    let (raw, prefix, hash) = miraclepay_domain::api_key::generate_key_for(true);
    let record = ApiKey {
        id: "key_w6_test".to_string(),
        merchant_id: "mch_w6".to_string(),
        name: "Sandbox key".to_string(),
        key_prefix: prefix,
        key_hash: hash.clone(),
        scopes: vec![ApiScope::PaymentsRead],
        last_used_at: None,
        revoked: false,
        test_mode: true,
        created_at: Utc::now(),
    };

    for (sandbox, expected) in [(false, StatusCode::UNAUTHORIZED), (true, StatusCode::OK)] {
        let (app, state) = app_with_sandbox(sandbox);
        state
            .api_keys
            .write()
            .await
            .insert(hash.clone(), record.clone());
        let (status, body) = send(
            &app,
            request(Method::GET, "/api/v1/payments", None, Some(&raw), None),
        )
        .await;
        assert_eq!(status, expected, "sandbox={sandbox}: {body}");
    }

    // A live key works in both modes.
    let (live_raw, live_prefix, live_hash) = miraclepay_domain::api_key::generate_key_for(false);
    let live_record = ApiKey {
        key_prefix: live_prefix,
        key_hash: live_hash.clone(),
        test_mode: false,
        ..record.clone()
    };
    for sandbox in [false, true] {
        let (app, state) = app_with_sandbox(sandbox);
        state
            .api_keys
            .write()
            .await
            .insert(live_hash.clone(), live_record.clone());
        let (status, _) = send(
            &app,
            request(Method::GET, "/api/v1/payments", None, Some(&live_raw), None),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "live key sandbox={sandbox}");
    }
}

// ---------------------------------------------------------------------------
// 3. Charges façade
// ---------------------------------------------------------------------------

#[tokio::test]
async fn charges_create_read_refund_with_scope_enforcement() {
    let (app, state) = app_with_state();
    let (token, merchant_id) = merchant_setup(&app, "charges@wave6.test").await;
    configure_bkash(&app, &token, &merchant_id).await;
    let write_key = create_api_key(&app, &token, &merchant_id, &["payments_write"], None).await;
    let read_key = create_api_key(&app, &token, &merchant_id, &["payments_read"], None).await;
    let refund_key = create_api_key(&app, &token, &merchant_id, &["refunds_write"], None).await;

    // Read-scope key cannot create a charge → 403.
    let (status, _) = send(
        &app,
        request(
            Method::POST,
            "/api/v1/charges",
            None,
            Some(&read_key),
            Some(json!({"merchant_id": merchant_id, "gateway": "bkash", "amount_minor": 2500})),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "read key creating charge");

    // Write key creates → flat charge shape with checkout_url.
    let (status, body) = send(
        &app,
        request(
            Method::POST,
            "/api/v1/charges",
            None,
            Some(&write_key),
            Some(json!({
                "merchant_id": merchant_id, "gateway": "bkash",
                "amount_minor": 2500, "reference": "order-9",
            })),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "create charge: {body}");
    let charge_id = body["id"].as_str().expect("charge id").to_string();
    assert_eq!(
        body["checkout_url"],
        json!(format!("/checkout/{charge_id}"))
    );
    assert_eq!(body["amount_minor"], json!(2500));
    assert_eq!(body["currency"], json!("BDT"));
    assert_eq!(body["gateway"], json!("bkash"));
    assert_eq!(body["status"], json!("processing"));

    // Read key reads it back; JWT (owner) reads it too.
    let (status, body) = send(
        &app,
        request(
            Method::GET,
            &format!("/api/v1/charges/{charge_id}"),
            None,
            Some(&read_key),
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "read charge: {body}");
    assert_eq!(body["id"], json!(charge_id));
    let (status, _) = send(
        &app,
        request(
            Method::GET,
            &format!("/api/v1/charges/{charge_id}"),
            Some(&token),
            None,
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "jwt read charge");

    // Another merchant's key cannot read it → 403.
    let (other_token, other_merchant) = merchant_setup(&app, "charges2@wave6.test").await;
    let _ = other_token;
    let foreign_key = create_api_key(
        &app,
        &other_token,
        &other_merchant,
        &["payments_read"],
        None,
    )
    .await;
    let (status, _) = send(
        &app,
        request(
            Method::GET,
            &format!("/api/v1/charges/{charge_id}"),
            None,
            Some(&foreign_key),
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "foreign charge read");

    // Refund through the façade: seed a completed charge, refund
    // with the RefundsWrite key; the write key is refused.
    state.transactions.write().await.insert(
        "chg_done".to_string(),
        seed_tx("chg_done", &merchant_id, TxStatus::Completed, 4000),
    );
    let (status, _) = send(
        &app,
        request(
            Method::POST,
            "/api/v1/charges/chg_done/refund",
            None,
            Some(&write_key),
            Some(json!({"amount_minor": 1000})),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "write key refunding charge");
    let (status, body) = send(
        &app,
        request(
            Method::POST,
            "/api/v1/charges/chg_done/refund",
            None,
            Some(&refund_key),
            Some(json!({"amount_minor": 1000})),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "charge refund: {body}");
    assert_eq!(body["transaction_id"], json!("chg_done"));
}

// ---------------------------------------------------------------------------
// 4. Webhook endpoints + fan-out
// ---------------------------------------------------------------------------

#[tokio::test]
async fn webhook_endpoints_crud_scoping_and_validation() {
    let (app, _state) = app_with_state();
    let (token, merchant_id) = merchant_setup(&app, "hooks@wave6.test").await;
    let manage_key = create_api_key(&app, &token, &merchant_id, &["webhooks_manage"], None).await;
    let read_key = create_api_key(&app, &token, &merchant_id, &["payments_read"], None).await;

    // Wrong scope → 403.
    let (status, _) = send(
        &app,
        request(
            Method::POST,
            "/api/v1/webhooks/endpoints",
            None,
            Some(&read_key),
            Some(json!({"merchant_id": merchant_id, "url": "https://a.example/hook"})),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "read key managing endpoints");

    // Bad URL and unknown event type → 400.
    for bad in [
        json!({"merchant_id": merchant_id, "url": "ftp://a.example/hook"}),
        json!({"merchant_id": merchant_id, "url": "https://a.example/hook", "events": ["payment.exploded"]}),
    ] {
        let (status, body) = send(
            &app,
            request(
                Method::POST,
                "/api/v1/webhooks/endpoints",
                Some(&token),
                None,
                Some(bad),
            ),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "bad endpoint: {body}");
    }

    // Create two endpoints: JWT for one, WebhooksManage key for the other.
    let (status, body) = send(
        &app,
        request(
            Method::POST,
            "/api/v1/webhooks/endpoints",
            Some(&token),
            None,
            Some(json!({
                "merchant_id": merchant_id,
                "url": "https://a.example/hook",
                "events": ["payment.completed"],
            })),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "create endpoint: {body}");
    let first_id = body["id"].as_str().expect("endpoint id").to_string();
    let (status, body) = send(
        &app,
        request(
            Method::POST,
            "/api/v1/webhooks/endpoints",
            None,
            Some(&manage_key),
            Some(json!({"merchant_id": merchant_id, "url": "https://b.example/hook"})),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "key create endpoint: {body}");
    assert_eq!(body["events"], json!([]), "empty filter = all events");
    assert_eq!(body["active"], json!(true));

    // List shows both.
    let (status, body) = send(
        &app,
        request(
            Method::GET,
            &format!("/api/v1/webhooks/endpoints?merchant_id={merchant_id}"),
            Some(&token),
            None,
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body.as_array().expect("endpoints").len(), 2);

    // Another user cannot see, update or delete them.
    let (other_token, _other_merchant) = merchant_setup(&app, "hooks2@wave6.test").await;
    let (status, body) = send(
        &app,
        request(
            Method::GET,
            "/api/v1/webhooks/endpoints",
            Some(&other_token),
            None,
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body.as_array().expect("endpoints").len(), 0, "foreign list");
    let (status, _) = send(
        &app,
        request(
            Method::PUT,
            &format!("/api/v1/webhooks/endpoints/{first_id}"),
            Some(&other_token),
            None,
            Some(json!({"active": false})),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "foreign update hidden");
    let (status, _) = send(
        &app,
        request(
            Method::DELETE,
            &format!("/api/v1/webhooks/endpoints/{first_id}"),
            Some(&other_token),
            None,
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "foreign delete hidden");
    // Creating for someone else's merchant → 403.
    let (status, _) = send(
        &app,
        request(
            Method::POST,
            "/api/v1/webhooks/endpoints",
            Some(&other_token),
            None,
            Some(json!({"merchant_id": merchant_id, "url": "https://evil.example/hook"})),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "foreign merchant create");

    // Update: retarget the filter + toggle active.
    let (status, body) = send(
        &app,
        request(
            Method::PUT,
            &format!("/api/v1/webhooks/endpoints/{first_id}"),
            Some(&token),
            None,
            Some(json!({"events": ["payment.created"], "active": false})),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "update: {body}");
    assert_eq!(body["events"], json!(["payment.created"]));
    assert_eq!(body["active"], json!(false));

    // Delete via the manage key.
    let (status, _) = send(
        &app,
        request(
            Method::DELETE,
            &format!("/api/v1/webhooks/endpoints/{first_id}"),
            None,
            Some(&manage_key),
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "key delete");
    let (status, body) = send(
        &app,
        request(
            Method::GET,
            "/api/v1/webhooks/endpoints",
            Some(&token),
            None,
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body.as_array().expect("endpoints").len(), 1);
}

#[tokio::test]
async fn webhook_fanout_filters_endpoints_and_falls_back_to_legacy() {
    let (app, state) = app_with_state();
    let token = register_and_login(&app, "fanout@wave6.test").await;
    // Merchant WITH a legacy URL and two endpoints.
    let merchant_id = create_merchant(&app, &token, Some("https://legacy.example/hook")).await;
    for (url, events) in [
        ("https://all.example/hook", json!([])),
        ("https://paid.example/hook", json!(["payment.completed"])),
    ] {
        let (status, body) = send(
            &app,
            request(
                Method::POST,
                "/api/v1/webhooks/endpoints",
                Some(&token),
                None,
                Some(json!({"merchant_id": merchant_id, "url": url, "events": events})),
            ),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED, "endpoint: {body}");
    }

    // payment.created → only the all-events endpoint; the legacy
    // URL is NOT used once endpoints exist.
    state.emit_webhook(&merchant_id, "payment.created", json!({"n": 1}));
    // payment.completed → both endpoints.
    state.emit_webhook(&merchant_id, "payment.completed", json!({"n": 2}));
    let deliveries = state.deliveries.read().await;
    let mut urls: Vec<&str> = deliveries.iter().map(|d| d.url.as_str()).collect();
    urls.sort_unstable();
    assert_eq!(
        urls,
        vec![
            "https://all.example/hook",
            "https://all.example/hook",
            "https://paid.example/hook",
        ],
        "fan-out urls (all-events endpoint x2 events, filtered x1, legacy x0)"
    );
    assert!(deliveries
        .iter()
        .all(|d| d.status == miraclepay_domain::webhook::DeliveryStatus::Pending));
    drop(deliveries);

    // Merchant with NO endpoints → legacy URL receives everything.
    let legacy_merchant = create_merchant(&app, &token, Some("https://legacy.example/hook")).await;
    state.emit_webhook(&legacy_merchant, "payment.created", json!({"n": 3}));
    let deliveries = state.deliveries.read().await;
    let legacy_hits: Vec<&str> = deliveries
        .iter()
        .filter(|d| d.url == "https://legacy.example/hook")
        .map(|d| d.url.as_str())
        .collect();
    assert_eq!(legacy_hits.len(), 1, "legacy fallback delivered once");
}

// ---------------------------------------------------------------------------
// 5. Plugin zip install
// ---------------------------------------------------------------------------

fn build_zip(entries: &[(&str, &[u8], Option<u32>)]) -> Vec<u8> {
    let mut writer = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, content, permissions) in entries {
        let mut options = zip::write::SimpleFileOptions::default();
        if let Some(permissions) = permissions {
            options = options.unix_permissions(*permissions);
        }
        writer.start_file(*name, options).expect("zip entry");
        writer.write_all(content).expect("zip content");
    }
    writer.finish().expect("zip finish").into_inner()
}

/// Rewrite one entry's external file attributes in the zip
/// central directory so its Unix file type becomes `mode`
/// (e.g. `0o120_777` for a symlink).
fn force_entry_file_type(bytes: &[u8], entry_name: &str, mode: u32) -> Vec<u8> {
    let mut out = bytes.to_vec();
    let mut cursor = 0usize;
    while let Some(found) = out[cursor..]
        .windows(4)
        .position(|w| w == b"PK\x01\x02")
        .map(|i| cursor + i)
    {
        let name_len = u16::from_le_bytes([out[found + 28], out[found + 29]]) as usize;
        let name = String::from_utf8_lossy(&out[found + 46..found + 46 + name_len]).into_owned();
        if name == entry_name {
            out[found + 38..found + 42].copy_from_slice(&(mode << 16).to_le_bytes());
            return out;
        }
        cursor = found + 4;
    }
    panic!("entry {entry_name} not found in central directory");
}

fn b64(bytes: &[u8]) -> String {
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

fn plugins_dir_env() -> PathBuf {
    // Set once per test process; the install handler reads
    // PLUGINS_DIR at request time.
    static DIR: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    DIR.get_or_init(|| {
        let dir = std::env::temp_dir().join(format!("mp-wave6-plugins-{}", std::process::id()));
        std::env::set_var("PLUGINS_DIR", &dir);
        dir
    })
    .clone()
}

fn admin_token() -> String {
    create_token_for("usr_admin_w6", "admin", None, TEST_SECRET)
}

#[tokio::test]
async fn plugin_zip_install_valid_traversal_bad_manifest_and_non_admin() {
    let dir = plugins_dir_env();
    let (app, state) = app_with_state();
    let admin = admin_token();
    let (merchant_token, _merchant_id) = merchant_setup(&app, "installer@wave6.test").await;

    // The shipped example plugin, zipped in-test.
    let manifest_dir =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../plugins/example-notify");
    let manifest = std::fs::read(manifest_dir.join("plugin.toml")).expect("example manifest");
    let main_js = std::fs::read(manifest_dir.join("main.js")).expect("example main.js");
    let archive = build_zip(&[
        ("example-notify/plugin.toml", &manifest, None),
        ("example-notify/main.js", &main_js, None),
    ]);

    // Non-admin → 403.
    let (status, _) = send(
        &app,
        request(
            Method::POST,
            "/api/v1/admin/plugins/install",
            Some(&merchant_token),
            None,
            Some(json!({"filename": "example-notify.zip", "content_base64": b64(&archive)})),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "non-admin install");

    // Admin installs → hot-loaded, disabled by default.
    let (status, body) = send(
        &app,
        request(
            Method::POST,
            "/api/v1/admin/plugins/install",
            Some(&admin),
            None,
            Some(json!({"filename": "example-notify.zip", "content_base64": b64(&archive)})),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "install: {body}");
    assert_eq!(body["installed"], json!(true));
    assert_eq!(body["id"], json!("example-notify"));
    assert_eq!(body["enabled"], json!(false), "disabled by default");
    assert_eq!(body["restart_required"], json!(false));
    assert!(dir.join("example-notify").join("plugin.toml").exists());
    assert!(dir.join("example-notify").join("main.js").exists());
    {
        let plugins = state.plugins.read().await;
        let plugin = plugins.get("example-notify").expect("hot-loaded");
        assert!(!plugin.enabled, "registry record disabled");
        assert!(plugin.load_error.is_none(), "{:?}", plugin.load_error);
    }

    // Traversal entry → 400, and nothing lands outside the plugin dir.
    let evil = build_zip(&[
        ("plugin.toml", &manifest, None),
        ("../evil.txt", b"pwned", None),
    ]);
    let (status, body) = send(
        &app,
        request(
            Method::POST,
            "/api/v1/admin/plugins/install",
            Some(&admin),
            None,
            Some(json!({"filename": "evil.zip", "content_base64": b64(&evil)})),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "traversal: {body}");
    assert!(!dir.join("evil.txt").exists(), "nothing written outside");
    assert!(
        !dir.parent().expect("parent").join("evil.txt").exists(),
        "nothing written to the parent either"
    );

    // Symlink entry → 400. (The zip writer always ORs in the
    // regular-file type bits, so the central directory's external
    // attributes are patched to the symlink file type afterwards —
    // the shape a `zip`-CLI archive carrying a symlink has.)
    let linked = force_entry_file_type(
        &build_zip(&[
            ("plugin.toml", &manifest, None),
            ("link.js", b"/etc/passwd", None),
        ]),
        "link.js",
        0o120_777,
    );
    let (status, _) = send(
        &app,
        request(
            Method::POST,
            "/api/v1/admin/plugins/install",
            Some(&admin),
            None,
            Some(json!({"filename": "linked.zip", "content_base64": b64(&linked)})),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "symlink entry");

    // Bad manifest → 400.
    let bad = build_zip(&[("plugin.toml", b"this is not [ valid toml", None)]);
    let (status, _) = send(
        &app,
        request(
            Method::POST,
            "/api/v1/admin/plugins/install",
            Some(&admin),
            None,
            Some(json!({"filename": "bad.zip", "content_base64": b64(&bad)})),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "bad manifest");

    // Not a zip at all → 400.
    let (status, _) = send(
        &app,
        request(
            Method::POST,
            "/api/v1/admin/plugins/install",
            Some(&admin),
            None,
            Some(json!({"filename": "nope.zip", "content_base64": b64(b"hello")})),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "not a zip");
}
