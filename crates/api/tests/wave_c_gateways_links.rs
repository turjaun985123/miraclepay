//! Integration tests for v0.0.9 Wave C (gateways + integrations):
//!
//! * the four manual bank gateways (Bank Asia, EBL, Standard
//!   Chartered, City Bank) configure, are offered on the public
//!   pay page with ONLY their receiving account number exposed
//!   (payer-safe field audit — credentials never cross), and a
//!   payment through one starts pending like the other banks;
//! * Binance Pay without credentials is honestly not configured
//!   (catalogue + payment creation refuse, never fake success),
//!   and its webhook receiver answers 503 unconfigured / 400 on a
//!   bad signature, settling nothing either way;
//! * the tokenised invoice pay link: create mints `pay_token` +
//!   `pay_url_path`, send queues an email carrying the absolute
//!   pay URL, the public view is payer-safe, paying through the
//!   link settles the invoice, a second pay conflicts, and a
//!   draft invoice's link is invisible (404);
//! * recurring payment links: creation validation, public view
//!   flags, paying advances the cycle schedule, the instances
//!   endpoint reports paid/due/upcoming, and the cycle cap
//!   exhausts the link.
//!
//! The harness mirrors `crypto_gateway.rs`: the real router from
//! [`miraclepay_api::build_router`] driven in-process via
//! `tower::ServiceExt::oneshot` over fresh in-memory state.

use axum::body::{to_bytes, Body};
use axum::http::{header, Method, Request, StatusCode};
use axum::Router;
use serde_json::{json, Value};
use tower::ServiceExt;

use miraclepay_api::{build_router, AppState};

const TEST_SECRET: &str = "wave-c-test-secret";

/// Distinctive credential stored on gateway configs. It must
/// never appear in any public response body.
const CONFIG_SECRET: &str = "wave-c-config-secret-must-not-leak";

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
                "name": "Wave C Merchant",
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
                "business_name": "Wave C Shop",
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

async fn configure_gateway(
    app: &Router,
    token: &str,
    merchant_id: &str,
    gateway: &str,
    merchant_number: Option<&str>,
    api_key: Option<&str>,
    api_secret: Option<&str>,
) -> Value {
    let (status, body) = send(
        app,
        request(
            Method::PUT,
            &format!("/api/v1/merchants/{merchant_id}/gateways"),
            Some(token),
            Some(json!({
                "gateway": gateway,
                "merchant_number": merchant_number,
                "api_key": api_key,
                "api_secret": api_secret,
                "extra": null,
                "sandbox": true,
                "enabled": true,
            })),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "configure {gateway}: {body}");
    body
}

async fn create_link(app: &Router, token: &str, merchant_id: &str, extra: Value) -> Value {
    let mut payload = json!({
        "merchant_id": merchant_id,
        "title": "Wave C Pay",
        "description": "Wave C widget",
        "amount_minor": 125_000,
        "currency": "BDT",
        "collect_phone": true,
        "collect_email": false,
    });
    if let (Some(base), Some(extra)) = (payload.as_object_mut(), extra.as_object()) {
        for (k, v) in extra {
            base.insert(k.clone(), v.clone());
        }
    }
    let (status, body) = send(
        app,
        request(
            Method::POST,
            "/api/v1/payment-links",
            Some(token),
            Some(payload),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "create link: {body}");
    body
}

// ---------------------------------------------------------------------------
// (1) Four manual banks: configure → offered with receiving number
//     only → payment starts pending. Field audit on the public view.
// ---------------------------------------------------------------------------

#[tokio::test]
async fn wave_c_banks_are_offered_with_receiving_numbers_only() {
    let (app, _state) = app_with_state();
    let token = register_and_login(&app, "wave-c-banks@example.com").await;
    let merchant_id = create_merchant(&app, &token).await;

    let banks = [
        ("bankasia", "0123401234567"),
        ("ebl", "1011234567890"),
        ("standardchartered", "0112345678901"),
        ("citybank", "1101234567890"),
    ];
    for (gateway, account) in banks {
        let body = configure_gateway(
            &app,
            &token,
            &merchant_id,
            gateway,
            Some(account),
            None,
            Some(CONFIG_SECRET),
        )
        .await;
        assert_eq!(body["configured"], json!(true), "{gateway}: {body}");
        assert_eq!(body["api_secret"], json!("***"), "{gateway}: {body}");
    }

    let link = create_link(&app, &token, &merchant_id, json!({})).await;
    let slug = link["slug"].as_str().expect("slug").to_string();

    let (status, body) = send(
        &app,
        request(
            Method::GET,
            &format!("/api/v1/payment-links/public/{slug}"),
            None,
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "public link: {body}");
    let gateways = body["gateways"].as_array().expect("gateways list");
    for (gateway, _) in banks {
        assert!(
            gateways.iter().any(|g| g == &json!(gateway)),
            "{gateway} must be offered: {body}"
        );
    }
    // Each bank's receiving account is exposed (payer must know
    // where to transfer); the stored secret never crosses.
    let receiving = body["receiving_numbers"]
        .as_array()
        .expect("receiving list");
    for (gateway, account) in banks {
        assert!(
            receiving
                .iter()
                .any(|r| r["gateway"] == json!(gateway) && r["number"] == json!(account)),
            "{gateway} receiving number missing: {body}"
        );
    }
    assert!(
        !body.to_string().contains(CONFIG_SECRET),
        "config secret leaked into public view: {body}"
    );

    // Paying through a Wave C bank starts a pending payment,
    // exactly like the existing manual banks.
    let (status, body) = send(
        &app,
        request(
            Method::POST,
            &format!("/api/v1/payment-links/public/{slug}/pay"),
            None,
            Some(json!({ "gateway": "citybank", "customer_phone": "01712345678" })),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "pay via citybank: {body}");
    assert_eq!(body["status"], json!("pending"));
}

// ---------------------------------------------------------------------------
// (2) Binance Pay: unconfigured honesty + webhook receiver guards.
// ---------------------------------------------------------------------------

#[tokio::test]
async fn binance_pay_unconfigured_never_fakes_success() {
    let (app, state) = app_with_state();
    let token = register_and_login(&app, "wave-c-binance@example.com").await;
    let merchant_id = create_merchant(&app, &token).await;

    // Catalogue lists binancepay among the 29 gateways.
    let (status, body) = send(&app, request(Method::GET, "/api/v1/gateways", None, None)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let ids: Vec<&str> = body
        .as_array()
        .expect("catalogue array")
        .iter()
        .map(|g| g["id"].as_str().expect("gateway id"))
        .collect();
    assert_eq!(ids.len(), 29, "{ids:?}");
    assert!(ids.contains(&"binancepay"), "{ids:?}");

    // Configuring with only an API key (no secret) is NOT
    // configured; a payment attempt refuses instead of faking a
    // hosted checkout.
    let body = configure_gateway(
        &app,
        &token,
        &merchant_id,
        "binancepay",
        None,
        Some("binance-api-key"),
        None,
    )
    .await;
    assert_eq!(body["configured"], json!(false), "{body}");

    // Seed an open transaction the webhook could match, so the
    // receiver guards (not the no-transaction path) are exercised.
    {
        use miraclepay_domain::money::{Currency, Money};
        use miraclepay_domain::transaction::{Transaction, TxStatus};
        let now = chrono::Utc::now();
        let tx = Transaction {
            id: "txn_wave_c_binance".to_string(),
            merchant_id: merchant_id.clone(),
            gateway: "binancepay".to_string(),
            amount: Money::new(2_500, Currency::USD),
            status: TxStatus::Pending,
            customer_name: None,
            customer_email: None,
            customer_phone: None,
            provider_trx_id: None,
            sender_number: None,
            reference: Some("MP-WAVE-C-BINANCE".to_string()),
            metadata: json!({}),
            base_amount_minor: 2_500,
            fee_minor: 0,
            discount_minor: 0,
            total_minor: 2_500,
            return_url: None,
            cancel_url: None,
            webhook_url: None,
            proof_files: Vec::new(),
            proof_submitted_at: None,
            created_at: now,
            updated_at: now,
        };
        state.transactions.write().await.insert(tx.id.clone(), tx);
    }

    let webhook_body = json!({
        "bizType": "PAY",
        "bizStatus": "PAY_SUCCESS",
        "data": json!({
            "merchantTradeNo": "MP-WAVE-C-BINANCE",
            "totalFee": "25.00",
            "currency": "USDT",
        })
        .to_string(),
    })
    .to_string();

    // No secret anywhere (config has none, env unset in tests):
    // 503, nothing settles.
    let req = Request::builder()
        .method(Method::POST)
        .uri("/api/v1/webhooks/binancepay")
        .header(header::CONTENT_TYPE, "application/json")
        .header(
            "binancepay-timestamp",
            chrono::Utc::now().timestamp_millis().to_string(),
        )
        .header("binancepay-nonce", "nonce123")
        .header("binancepay-signature", "DEADBEEF")
        .body(Body::from(webhook_body.clone()))
        .expect("request builds");
    let (status, body) = send(&app, req).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{body}");
    assert_eq!(body["verified"], json!(false), "{body}");

    // With a secret configured, a bad signature is 400 and still
    // settles nothing.
    configure_gateway(
        &app,
        &token,
        &merchant_id,
        "binancepay",
        None,
        Some("binance-api-key"),
        Some(CONFIG_SECRET),
    )
    .await;
    let req = Request::builder()
        .method(Method::POST)
        .uri("/api/v1/webhooks/binancepay")
        .header(header::CONTENT_TYPE, "application/json")
        .header(
            "binancepay-timestamp",
            chrono::Utc::now().timestamp_millis().to_string(),
        )
        .header("binancepay-nonce", "nonce123")
        .header("binancepay-signature", "DEADBEEF")
        .body(Body::from(webhook_body))
        .expect("request builds");
    let (status, _body) = send(&app, req).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let transactions = state.transactions.read().await;
    let tx = transactions.get("txn_wave_c_binance").expect("seeded tx");
    assert_eq!(
        tx.status,
        miraclepay_domain::transaction::TxStatus::Pending,
        "unverified Binance webhook must settle nothing"
    );
}

// ---------------------------------------------------------------------------
// (3) Invoice pay link: mint → send email carries URL → public
//     view payer-safe → pay settles → second pay conflicts.
//     Draft link invisible.
// ---------------------------------------------------------------------------

#[tokio::test]
async fn invoice_pay_link_full_loop() {
    let (app, state) = app_with_state();
    let token = register_and_login(&app, "wave-c-invoice@example.com").await;
    let merchant_id = create_merchant(&app, &token).await;

    let (status, body) = send(
        &app,
        request(
            Method::POST,
            "/api/v1/invoices",
            Some(&token),
            Some(json!({
                "merchant_id": merchant_id,
                "customer_name": "Rahim Uddin",
                "customer_email": "rahim@example.com",
                "items": [{ "description": "Hosting", "quantity": 1, "unit_amount_minor": 150_000 }],
                "tax_bps": 0,
                "discount_minor": 0,
                "currency": "BDT",
                "due_days": 7,
            })),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "create invoice: {body}");
    let invoice_id = body["id"].as_str().expect("invoice id").to_string();
    let pay_token = body["pay_token"]
        .as_str()
        .expect("pay_token minted")
        .to_string();
    assert!(pay_token.starts_with("invpay_"), "{body}");
    assert_eq!(
        body["pay_url_path"],
        json!(format!("/api/v1/invoices/public/{pay_token}")),
        "{body}"
    );

    // A draft invoice's pay link is invisible.
    let (status, _body) = send(
        &app,
        request(
            Method::GET,
            &format!("/api/v1/invoices/public/{pay_token}"),
            None,
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // Send: the queued customer email carries the absolute pay URL.
    let req = Request::builder()
        .method(Method::POST)
        .uri(format!("/api/v1/invoices/{invoice_id}/send"))
        .header(header::AUTHORIZATION, format!("Bearer {token}"))
        .header(header::HOST, "pay.example.com")
        .header("x-forwarded-proto", "https")
        .body(Body::empty())
        .expect("request builds");
    let (status, body) = send(&app, req).await;
    assert_eq!(status, StatusCode::OK, "send invoice: {body}");
    {
        let notifications = state.notifications.read().await;
        let email = notifications
            .iter()
            .find(|n| n.recipient == "rahim@example.com")
            .expect("invoice email queued");
        let expected_url = format!("https://pay.example.com/api/v1/invoices/public/{pay_token}");
        assert!(
            email.body.contains(&expected_url),
            "email must carry the pay link: {}",
            email.body
        );
    }

    // Public view: payer-safe (no invoice id, merchant id,
    // customer email or token in the body).
    let (status, body) = send(
        &app,
        request(
            Method::GET,
            &format!("/api/v1/invoices/public/{pay_token}"),
            None,
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "public invoice: {body}");
    assert_eq!(body["payable"], json!(true), "{body}");
    assert_eq!(body["total_minor"], json!(150_000), "{body}");
    assert_eq!(body["merchant_name"], json!("Wave C Shop"), "{body}");
    let raw = body.to_string();
    assert!(!raw.contains(&invoice_id), "invoice id leaked: {body}");
    assert!(!raw.contains(&merchant_id), "merchant id leaked: {body}");
    assert!(
        !raw.contains("rahim@example.com"),
        "customer email leaked: {body}"
    );
    assert!(!raw.contains(&pay_token), "pay token echoed: {body}");

    // Unknown token: same 404 as a draft.
    let (status, _body) = send(
        &app,
        request(
            Method::GET,
            "/api/v1/invoices/public/invpay_doesnotexist",
            None,
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // Pay through the link: invoice settles to paid.
    let (status, body) = send(
        &app,
        request(
            Method::POST,
            &format!("/api/v1/invoices/public/{pay_token}/pay"),
            None,
            Some(json!({ "gateway": "bkash", "sender_number": "01712345678" })),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "pay via link: {body}");
    assert_eq!(body["invoice_id"], json!(invoice_id), "{body}");

    let (status, body) = send(
        &app,
        request(
            Method::GET,
            &format!("/api/v1/invoices/public/{pay_token}"),
            None,
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["status"], json!("paid"), "{body}");
    assert_eq!(body["payable"], json!(false), "{body}");

    // Second pay through the link conflicts — no double charge.
    let (status, _body) = send(
        &app,
        request(
            Method::POST,
            &format!("/api/v1/invoices/public/{pay_token}/pay"),
            None,
            Some(json!({ "gateway": "bkash" })),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
}

// ---------------------------------------------------------------------------
// (4) Recurring links: validation, cycle advance, instances,
//     cycle-cap exhaustion.
// ---------------------------------------------------------------------------

#[tokio::test]
async fn recurring_link_cycles_and_instances() {
    let (app, _state) = app_with_state();
    let token = register_and_login(&app, "wave-c-recurring@example.com").await;
    let merchant_id = create_merchant(&app, &token).await;

    // Validation: recurring without a fixed amount is rejected.
    let (status, body) = send(
        &app,
        request(
            Method::POST,
            "/api/v1/payment-links",
            Some(&token),
            Some(json!({
                "merchant_id": merchant_id,
                "title": "Open Amount Recurring",
                "amount_minor": null,
                "currency": "BDT",
                "collect_phone": false,
                "collect_email": false,
                "recurrence_interval_days": 30,
            })),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");

    let link = create_link(
        &app,
        &token,
        &merchant_id,
        json!({ "recurrence_interval_days": 30, "recurrence_max_cycles": 2 }),
    )
    .await;
    let link_id = link["id"].as_str().expect("link id").to_string();
    let slug = link["slug"].as_str().expect("slug").to_string();
    assert_eq!(link["recurrence"]["interval_days"], json!(30), "{link}");
    assert_eq!(link["cycles_completed"], json!(0), "{link}");

    // Public view flags the recurrence; cycle 1 due immediately.
    let (status, body) = send(
        &app,
        request(
            Method::GET,
            &format!("/api/v1/payment-links/public/{slug}"),
            None,
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["recurring"], json!(true), "{body}");
    assert_eq!(body["recurrence_interval_days"], json!(30), "{body}");
    assert_eq!(body["next_due_at"], Value::Null, "{body}");

    // Instances before payment: cycle 1 due, cycle 2 upcoming.
    let (status, body) = send(
        &app,
        request(
            Method::GET,
            &format!("/api/v1/payment-links/{link_id}/instances"),
            Some(&token),
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let instances = body.as_array().expect("instances list");
    assert_eq!(instances.len(), 2, "{body}");
    assert_eq!(instances[0]["status"], json!("due"), "{body}");
    assert_eq!(instances[1]["status"], json!("upcoming"), "{body}");

    // Pay cycle 1: schedule advances ~30 days.
    let (status, body) = send(
        &app,
        request(
            Method::POST,
            &format!("/api/v1/payment-links/public/{slug}/pay"),
            None,
            Some(json!({ "gateway": "bkash", "customer_phone": "01712345678" })),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "pay cycle 1: {body}");

    let (status, body) = send(
        &app,
        request(
            Method::GET,
            &format!("/api/v1/payment-links/{link_id}"),
            Some(&token),
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["cycles_completed"], json!(1), "{body}");
    assert!(
        body["next_due_at"].is_string(),
        "next cycle scheduled: {body}"
    );

    let (status, body) = send(
        &app,
        request(
            Method::GET,
            &format!("/api/v1/payment-links/{link_id}/instances"),
            Some(&token),
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let instances = body.as_array().expect("instances list");
    assert_eq!(instances[0]["status"], json!("paid"), "{body}");
    assert_eq!(instances[1]["status"], json!("upcoming"), "{body}");

    // Pay cycle 2 (the cap): link exhausts and stops being usable.
    let (status, _body) = send(
        &app,
        request(
            Method::POST,
            &format!("/api/v1/payment-links/public/{slug}/pay"),
            None,
            Some(json!({ "gateway": "bkash", "customer_phone": "01712345678" })),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);

    let (status, _body) = send(
        &app,
        request(
            Method::GET,
            &format!("/api/v1/payment-links/public/{slug}"),
            None,
            None,
        ),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::NOT_FOUND,
        "cycle-capped link must stop being usable"
    );

    let (status, body) = send(
        &app,
        request(
            Method::GET,
            &format!("/api/v1/payment-links/{link_id}/instances"),
            Some(&token),
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let instances = body.as_array().expect("instances list");
    assert!(
        instances.iter().all(|i| i["status"] == json!("paid")),
        "{body}"
    );
}
