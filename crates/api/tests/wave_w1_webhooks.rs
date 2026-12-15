//! v0.0.8 W1 integration tests:
//! * the aamarPay IPN: without store credentials it records
//!   `verified: false` and settles nothing; a non-Successful
//!   pay_status likewise settles nothing;
//! * the Paytm callback: unconfigured → 503, bad checksum → 400
//!   with no settlement, valid checksum settles by order id +
//!   amount (idempotently), amount mismatch settles nothing;
//! * the PhonePe callback: unconfigured → 503, bad X-VERIFY →
//!   400 with no settlement, valid checksum settles by merchant
//!   transaction id + amount (idempotently), amount mismatch
//!   settles nothing.

use axum::body::{to_bytes, Body};
use axum::http::{header, Method, Request, StatusCode};
use axum::Router;
use chrono::Utc;
use serde_json::{json, Value};
use tower::ServiceExt;

use miraclepay_api::handlers::provider_webhooks::{generate_paytm_checksum, phonepe_checksum};
use miraclepay_api::{build_router, AppState};
use miraclepay_domain::money::{Currency, Money};
use miraclepay_domain::transaction::{Transaction, TxStatus};

const TEST_SECRET: &str = "wave-w1-test-secret";
const PAYTM_KEY: &str = "1234567890abcdef";
const PHONEPE_SALT: &str = "wave-w1-salt";

fn app_with_state() -> (Router, AppState) {
    let state = AppState::new(TEST_SECRET.to_string());
    (build_router(state.clone()), state)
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

fn seed_tx(
    id: &str,
    merchant_id: &str,
    gateway: &str,
    reference: &str,
    amount_minor: i64,
    currency: Currency,
) -> Transaction {
    let now = Utc::now();
    Transaction {
        id: id.to_string(),
        merchant_id: merchant_id.to_string(),
        gateway: gateway.to_string(),
        amount: Money::new(amount_minor, currency),
        status: TxStatus::Processing,
        customer_name: None,
        customer_email: None,
        customer_phone: Some("01712345678".to_string()),
        provider_trx_id: None,
        sender_number: None,
        reference: Some(reference.to_string()),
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
// aamarPay IPN
// ---------------------------------------------------------------------------

#[tokio::test]
async fn aamarpay_ipn_without_credentials_settles_nothing() {
    let (app, state) = app_with_state();
    state.transactions.write().await.insert(
        "tx_aamar".to_string(),
        seed_tx(
            "tx_aamar",
            "mch_w1",
            "aamarpay",
            "MP-W1-1",
            50_000,
            Currency::BDT,
        ),
    );
    std::env::remove_var("AAMARPAY_STORE_ID");
    std::env::remove_var("AAMARPAY_SIGNATURE_KEY");

    let form = "pay_status=Successful&mer_txnid=MP-W1-1&amount=500.00&currency=BDT&pg_txnid=PG1";
    let (status, body) = send(
        &app,
        raw_request(
            "/api/v1/webhooks/aamarpay",
            "application/x-www-form-urlencoded",
            &[],
            form.to_string(),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::ACCEPTED, "{body}");
    assert_eq!(body["verified"], json!(false), "{body}");
    assert_eq!(
        state.transactions.read().await["tx_aamar"].status,
        TxStatus::Processing,
        "an unvalidated IPN must never settle"
    );

    // A non-Successful pay_status is likewise recorded, never settled.
    let form = "pay_status=Failed&mer_txnid=MP-W1-1&amount=500.00";
    let (status, body) = send(
        &app,
        raw_request(
            "/api/v1/webhooks/aamarpay",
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
// Paytm callback
// ---------------------------------------------------------------------------

fn paytm_form(order_id: &str, amount: &str, status: &str, key: &str) -> String {
    let params: Vec<(String, String)> = vec![
        ("MID".to_string(), "M123".to_string()),
        ("ORDERID".to_string(), order_id.to_string()),
        ("STATUS".to_string(), status.to_string()),
        ("TXNAMOUNT".to_string(), amount.to_string()),
        ("TXNID".to_string(), "PTXN1".to_string()),
    ];
    let checksum = generate_paytm_checksum(&params, key, "Ab1#").expect("checksum");
    let mut body: String = params
        .iter()
        .map(|(k, v)| format!("{k}={v}"))
        .collect::<Vec<_>>()
        .join("&");
    body.push_str(&format!("&CHECKSUMHASH={}", url_encode(&checksum)));
    body
}

fn url_encode(value: &str) -> String {
    let mut out = String::new();
    for b in value.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

#[tokio::test]
async fn paytm_webhook_503_400_settle_and_idempotent() {
    let (app, state) = app_with_state();
    state.transactions.write().await.insert(
        "tx_paytm".to_string(),
        seed_tx(
            "tx_paytm",
            "mch_w1",
            "paytm",
            "MP-W1-PT",
            50_000,
            Currency::INR,
        ),
    );
    let form = paytm_form("MP-W1-PT", "500.00", "TXN_SUCCESS", PAYTM_KEY);

    // Phase 1: unconfigured (no env key, no gateway config) → 503.
    std::env::remove_var("PAYTM_MERCHANT_KEY");
    let (status, _) = send(
        &app,
        raw_request(
            "/api/v1/webhooks/paytm",
            "application/x-www-form-urlencoded",
            &[],
            form.clone(),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(
        state.transactions.read().await["tx_paytm"].status,
        TxStatus::Processing
    );

    // Phase 2: configured but bad checksum → 400, nothing settles.
    std::env::set_var("PAYTM_MERCHANT_KEY", PAYTM_KEY);
    let bad = form.replace("TXNAMOUNT=500.00", "TXNAMOUNT=5.00");
    let (status, _) = send(
        &app,
        raw_request(
            "/api/v1/webhooks/paytm",
            "application/x-www-form-urlencoded",
            &[],
            bad,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(
        state.transactions.read().await["tx_paytm"].status,
        TxStatus::Processing
    );

    // Phase 3: valid checksum but amount mismatch vs the open
    // transaction → rejected, nothing settles. (A second tx with a
    // different expected amount reuses the same signed form.)
    state.transactions.write().await.insert(
        "tx_paytm2".to_string(),
        seed_tx(
            "tx_paytm2",
            "mch_w1",
            "paytm",
            "MP-W1-PT2",
            60_000,
            Currency::INR,
        ),
    );
    let mismatch = paytm_form("MP-W1-PT2", "500.00", "TXN_SUCCESS", PAYTM_KEY);
    let (status, _) = send(
        &app,
        raw_request(
            "/api/v1/webhooks/paytm",
            "application/x-www-form-urlencoded",
            &[],
            mismatch,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(
        state.transactions.read().await["tx_paytm2"].status,
        TxStatus::Processing
    );

    // Phase 4: valid checksum settles, idempotently.
    let (status, body) = send(
        &app,
        raw_request(
            "/api/v1/webhooks/paytm",
            "application/x-www-form-urlencoded",
            &[],
            form.clone(),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["settled"], json!("tx_paytm"));
    {
        let txs = state.transactions.read().await;
        assert_eq!(txs["tx_paytm"].status, TxStatus::Completed);
        assert_eq!(txs["tx_paytm"].provider_trx_id.as_deref(), Some("PTXN1"));
    }
    let (status, body) = send(
        &app,
        raw_request(
            "/api/v1/webhooks/paytm",
            "application/x-www-form-urlencoded",
            &[],
            form,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        body["settled"],
        json!("tx_paytm"),
        "retry is a no-op success"
    );

    std::env::remove_var("PAYTM_MERCHANT_KEY");
}

// ---------------------------------------------------------------------------
// PhonePe callback
// ---------------------------------------------------------------------------

fn phonepe_body(reference: &str, amount_paise: i64, code: &str) -> String {
    json!({
        "code": code,
        "data": {
            "merchantTransactionId": reference,
            "transactionId": "PP-TXN-1",
            "amount": amount_paise,
            "state": if code == "PAYMENT_SUCCESS" { "COMPLETED" } else { "FAILED" },
        }
    })
    .to_string()
}

#[tokio::test]
async fn phonepe_webhook_503_400_settle_and_idempotent() {
    let (app, state) = app_with_state();
    state.transactions.write().await.insert(
        "tx_phonepe".to_string(),
        seed_tx(
            "tx_phonepe",
            "mch_w1",
            "phonepe",
            "MP-W1-PP",
            50_000,
            Currency::INR,
        ),
    );
    let payload = phonepe_body("MP-W1-PP", 50_000, "PAYMENT_SUCCESS");
    let checksum = phonepe_checksum(&payload, PHONEPE_SALT, "1");

    // Phase 1: unconfigured → 503.
    std::env::remove_var("PHONEPE_SALT_KEY");
    let (status, _) = send(
        &app,
        raw_request(
            "/api/v1/webhooks/phonepe",
            "application/json",
            &[("x-verify", checksum.clone())],
            payload.clone(),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(
        state.transactions.read().await["tx_phonepe"].status,
        TxStatus::Processing
    );

    // Phase 2: configured but bad X-VERIFY → 400, nothing settles.
    std::env::set_var("PHONEPE_SALT_KEY", PHONEPE_SALT);
    std::env::remove_var("PHONEPE_SALT_INDEX");
    let (status, _) = send(
        &app,
        raw_request(
            "/api/v1/webhooks/phonepe",
            "application/json",
            &[("x-verify", "deadbeef###1".to_string())],
            payload.clone(),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(
        state.transactions.read().await["tx_phonepe"].status,
        TxStatus::Processing
    );

    // Phase 3: valid checksum but amount mismatch → rejected.
    let mismatch = phonepe_body("MP-W1-PP", 5_000, "PAYMENT_SUCCESS");
    let mismatch_checksum = phonepe_checksum(&mismatch, PHONEPE_SALT, "1");
    let (status, _) = send(
        &app,
        raw_request(
            "/api/v1/webhooks/phonepe",
            "application/json",
            &[("x-verify", mismatch_checksum)],
            mismatch,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(
        state.transactions.read().await["tx_phonepe"].status,
        TxStatus::Processing
    );

    // Phase 4: valid checksum settles, idempotently.
    let (status, body) = send(
        &app,
        raw_request(
            "/api/v1/webhooks/phonepe",
            "application/json",
            &[("x-verify", checksum.clone())],
            payload.clone(),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["settled"], json!("tx_phonepe"));
    {
        let txs = state.transactions.read().await;
        assert_eq!(txs["tx_phonepe"].status, TxStatus::Completed);
        assert_eq!(
            txs["tx_phonepe"].provider_trx_id.as_deref(),
            Some("PP-TXN-1")
        );
    }
    let (status, body) = send(
        &app,
        raw_request(
            "/api/v1/webhooks/phonepe",
            "application/json",
            &[("x-verify", checksum)],
            payload,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        body["settled"],
        json!("tx_phonepe"),
        "retry is a no-op success"
    );

    std::env::remove_var("PHONEPE_SALT_KEY");
}
