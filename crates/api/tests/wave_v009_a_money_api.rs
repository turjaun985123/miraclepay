//! v0.0.9 Wave A — backend money/checkout/API gap fixes:
//! per-gateway fee+limits, customer_name/metadata/return/cancel/
//! per-payment webhook, domain whitelist, new webhook events,
//! W8-F1 structured gateway_not_configured, OpenAPI completeness,
//! V2 compat aliases, absolute checkout_url.

use axum::body::{to_bytes, Body};
use axum::http::{header, Method, Request, StatusCode};
use axum::Router;
use chrono::{Duration, Utc};
use serde_json::{json, Value};
use tower::ServiceExt;

use miraclepay_api::{build_router, AppState};
use miraclepay_domain::money::{Currency, Money};
use miraclepay_domain::transaction::{Transaction, TxStatus};

const TEST_SECRET: &str = "wave-v009-a-test-secret";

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

async fn setup(app: &Router, email: &str) -> (String, String) {
    let (status, body) = send(
        app,
        request(
            Method::POST,
            "/api/v1/auth/register",
            None,
            Some(json!({"name":"Wave A","email":email,"password":"password123"})),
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
    let token = body["token"].as_str().expect("token").to_string();
    let (status, body) = send(
        app,
        request(
            Method::POST,
            "/api/v1/merchants",
            Some(&token),
            Some(json!({"business_name":"Wave A Shop","email":"shop@wavea.test","country":"BD"})),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "merchant: {body}");
    (token, body["id"].as_str().expect("merchant id").to_string())
}

async fn configure_gateway(
    app: &Router,
    token: &str,
    merchant_id: &str,
    gateway: &str,
    extra_fields: Value,
) -> (StatusCode, Value) {
    let mut body = json!({
        "gateway": gateway,
        "merchant_number": "01700000000",
        "api_key": null,
        "api_secret": null,
        "extra": {},
        "sandbox": true,
        "enabled": true,
    });
    if let (Some(obj), Some(extra)) = (body.as_object_mut(), extra_fields.as_object()) {
        for (k, v) in extra {
            obj.insert(k.clone(), v.clone());
        }
    }
    send(
        app,
        request(
            Method::PUT,
            &format!("/api/v1/merchants/{merchant_id}/gateways"),
            Some(token),
            Some(body),
        ),
    )
    .await
}

async fn event_types(state: &AppState) -> Vec<String> {
    state
        .webhook_events
        .read()
        .await
        .iter()
        .map(|e| e.event_type.clone())
        .collect()
}

#[tokio::test]
async fn gateway_fee_and_limits_apply_to_charge_and_webhook() {
    let (app, state) = app_with_state();
    let (token, merchant_id) = setup(&app, "fee@wavea.test").await;
    let (status, body) = configure_gateway(
        &app,
        &token,
        &merchant_id,
        "bkash",
        json!({"fee_fixed_minor": 500, "fee_percent_bps": 150,
               "min_amount_minor": 1000, "max_amount_minor": 100000}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "configure: {body}");
    assert_eq!(body["fee_fixed_minor"], json!(500));
    assert_eq!(body["min_amount_minor"], json!(1000));

    // Below minimum / above maximum: structured 400 codes.
    for (amount, code) in [
        (999, "amount_below_gateway_minimum"),
        (100001, "amount_above_gateway_maximum"),
    ] {
        let (status, body) = send(
            &app,
            request(
                Method::POST,
                "/api/v1/charges",
                Some(&token),
                Some(json!({"merchant_id": merchant_id, "gateway": "bkash",
                            "amount_minor": amount})),
            ),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
        assert_eq!(body["code"], json!(code), "{body}");
    }

    // Base 10000: fee = 500 + 1.5% of 10000 = 650; total 10650.
    let (status, body) = send(
        &app,
        request(
            Method::POST,
            "/api/v1/charges",
            Some(&token),
            Some(json!({"merchant_id": merchant_id, "gateway": "bkash",
                        "amount_minor": 10000, "customer_name": "Karim",
                        "metadata": {"order_id": "ord-1"},
                        "webhook_url": "https://hooks.example.com/pay"})),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "charge: {body}");
    assert_eq!(body["amount_minor"], json!(10000));
    assert_eq!(body["fee_minor"], json!(650));
    assert_eq!(body["discount_minor"], json!(0));
    assert_eq!(body["total_minor"], json!(10650));
    assert_eq!(body["customer_name"], json!("Karim"));
    assert_eq!(body["metadata"]["order_id"], json!("ord-1"));
    let tx_id = body["id"].as_str().unwrap().to_string();

    // Checkout shows payable total + breakdown, payer-safe.
    let (status, checkout) = send(
        &app,
        request(
            Method::GET,
            &format!("/api/v1/checkout/{tx_id}"),
            None,
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(checkout["amount_minor"], json!(10650));
    assert_eq!(checkout["fee_minor"], json!(650));
    assert!(checkout.get("customer_name").is_none());
    assert!(checkout.get("metadata").is_none());
    assert!(checkout.get("webhook_url").is_none());

    // Events: created + processing, payload carries fee fields,
    // per-payment webhook got deliveries.
    let types = event_types(&state).await;
    assert!(types.contains(&"payment.created".to_string()), "{types:?}");
    assert!(
        types.contains(&"payment.processing".to_string()),
        "{types:?}"
    );
    let events = state.webhook_events.read().await;
    let created = events
        .iter()
        .find(|e| e.event_type == "payment.created")
        .unwrap();
    assert_eq!(created.payload["fee_minor"], json!(650));
    assert_eq!(created.payload["total_minor"], json!(10650));
    assert_eq!(created.payload["customer_name"], json!("Karim"));
    assert_eq!(created.payload["metadata"]["order_id"], json!("ord-1"));
    drop(events);
    let deliveries = state.deliveries.read().await;
    assert!(
        deliveries
            .iter()
            .any(|d| d.url == "https://hooks.example.com/pay"),
        "per-payment webhook delivery missing"
    );
}

#[tokio::test]
async fn return_cancel_urls_signed_redirect_and_cancel_event() {
    let (app, state) = app_with_state();
    let (token, merchant_id) = setup(&app, "urls@wavea.test").await;
    configure_gateway(&app, &token, &merchant_id, "bkash", json!({})).await;

    let (status, body) = send(
        &app,
        request(
            Method::POST,
            "/api/v1/charges",
            Some(&token),
            Some(json!({"merchant_id": merchant_id, "gateway": "bkash",
                        "amount_minor": 5000,
                        "return_url": "https://shop.example.com/thanks",
                        "cancel_url": "https://shop.example.com/cancelled"})),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let tx_id = body["id"].as_str().unwrap().to_string();

    // Cancel at checkout -> cancelled + signed cancel redirect.
    let (status, body) = send(
        &app,
        request(
            Method::POST,
            &format!("/api/v1/checkout/{tx_id}/cancel"),
            None,
            Some(json!({})),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["status"], json!("cancelled"));
    let redirect = body["cancel_redirect_url"].as_str().expect("redirect");
    assert!(
        redirect.starts_with("https://shop.example.com/cancelled?"),
        "{redirect}"
    );
    assert!(
        redirect.contains(&format!("payment_id={tx_id}")),
        "{redirect}"
    );
    assert!(redirect.contains("status=cancelled"), "{redirect}");
    assert!(redirect.contains("signature="), "{redirect}");
    // Payer-safe: no merchant URLs/metadata in the public view.
    assert!(body["transaction"].get("cancel_url").is_none());
    assert!(body["transaction"].get("metadata").is_none());
    assert!(event_types(&state)
        .await
        .contains(&"payment.cancelled".to_string()));

    // Second cancel is a conflict, no double event.
    let (status, _) = send(
        &app,
        request(
            Method::POST,
            &format!("/api/v1/checkout/{tx_id}/cancel"),
            None,
            Some(json!({})),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(
        event_types(&state)
            .await
            .iter()
            .filter(|t| *t == "payment.cancelled")
            .count(),
        1
    );

    // Invalid URL rejected with structured code.
    let (status, body) = send(
        &app,
        request(
            Method::POST,
            "/api/v1/charges",
            Some(&token),
            Some(json!({"merchant_id": merchant_id, "gateway": "bkash",
                        "amount_minor": 5000, "return_url": "ftp://x.example/"})),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["code"], json!("invalid_url"));
}

#[tokio::test]
async fn domain_whitelist_gates_urls() {
    let (app, _state) = app_with_state();
    let (token, merchant_id) = setup(&app, "wl@wavea.test").await;
    configure_gateway(&app, &token, &merchant_id, "bkash", json!({})).await;

    // Save settings with a whitelist (normalised on save).
    let (status, settings) = send(
        &app,
        request(
            Method::GET,
            &format!("/api/v1/merchants/{merchant_id}/settings"),
            Some(&token),
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{settings}");
    let mut settings = settings;
    settings["allowed_domains"] = json!(["*.Shop.Example.com"]);
    let (status, body) = send(
        &app,
        request(
            Method::PUT,
            &format!("/api/v1/merchants/{merchant_id}/settings"),
            Some(&token),
            Some(settings),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["allowed_domains"], json!(["shop.example.com"]));

    // Subdomain allowed; other domain rejected structured.
    let (status, body) = send(
        &app,
        request(
            Method::POST,
            "/api/v1/charges",
            Some(&token),
            Some(json!({"merchant_id": merchant_id, "gateway": "bkash",
                        "amount_minor": 5000,
                        "return_url": "https://pay.shop.example.com/thanks"})),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");

    for field in ["return_url", "cancel_url", "webhook_url"] {
        let mut charge = json!({"merchant_id": merchant_id, "gateway": "bkash",
                                "amount_minor": 5000});
        charge[field] = json!("https://evil.example.net/x");
        let (status, body) = send(
            &app,
            request(Method::POST, "/api/v1/charges", Some(&token), Some(charge)),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{field}: {body}");
        assert_eq!(body["code"], json!("domain_not_allowed"), "{field}");
    }
}

#[tokio::test]
async fn w8f1_unconfigured_gateway_structured_regardless_of_configs() {
    let (app, _state) = app_with_state();
    let (token, merchant_id) = setup(&app, "w8@wavea.test").await;

    // No configs at all: structured gateway_not_configured.
    let (status, body) = send(
        &app,
        request(
            Method::POST,
            "/api/v1/charges",
            Some(&token),
            Some(json!({"merchant_id": merchant_id, "gateway": "stripe",
                        "amount_minor": 5000})),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert_eq!(body["error"], json!("gateway_not_configured"));
    assert_eq!(body["gateway"], json!("stripe"));

    // Merchant has SOME config (bkash), asks for stripe: same body
    // (previously "unknown gateway").
    configure_gateway(&app, &token, &merchant_id, "bkash", json!({})).await;
    let (status, body) = send(
        &app,
        request(
            Method::POST,
            "/api/v1/charges",
            Some(&token),
            Some(json!({"merchant_id": merchant_id, "gateway": "stripe",
                        "amount_minor": 5000})),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert_eq!(body["error"], json!("gateway_not_configured"));
    assert_eq!(body["gateway"], json!("stripe"));
    assert_eq!(body["code"], json!("gateway_not_configured"));
}

#[tokio::test]
async fn v2_aliases_email_mobile_and_string_amount() {
    let (app, _state) = app_with_state();
    let (token, merchant_id) = setup(&app, "v2@wavea.test").await;
    configure_gateway(&app, &token, &merchant_id, "bkash", json!({})).await;

    let (status, body) = send(
        &app,
        request(
            Method::POST,
            "/api/v1/charges",
            Some(&token),
            Some(json!({"merchant_id": merchant_id, "gateway": "bkash",
                        "amount": "100.50", "email_mobile": "01700000000",
                        "full_name": "Rahim"})),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(body["amount_minor"], json!(10050));
    assert_eq!(body["customer_phone"], json!("01700000000"));
    assert_eq!(body["customer_name"], json!("Rahim"));

    let (status, body) = send(
        &app,
        request(
            Method::POST,
            "/api/v1/charges",
            Some(&token),
            Some(json!({"merchant_id": merchant_id, "gateway": "bkash",
                        "amount": "10", "email_mobile": "a@b.example"})),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(body["amount_minor"], json!(1000));
    assert_eq!(body["customer_email"], json!("a@b.example"));

    // Malformed amount / metadata rejected.
    let (status, body) = send(
        &app,
        request(
            Method::POST,
            "/api/v1/charges",
            Some(&token),
            Some(json!({"merchant_id": merchant_id, "gateway": "bkash",
                        "amount": "10.999"})),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["code"], json!("invalid_amount"));

    let (status, body) = send(
        &app,
        request(
            Method::POST,
            "/api/v1/charges",
            Some(&token),
            Some(json!({"merchant_id": merchant_id, "gateway": "bkash",
                        "amount_minor": 1000, "metadata": [1, 2]})),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["code"], json!("metadata_must_be_object"));
}

#[tokio::test]
async fn absolute_checkout_url_when_public_base_configured() {
    let state = AppState::new(TEST_SECRET.to_string())
        .with_public_base_url(Some("https://pay.example.com/".to_string()));
    let app = build_router(state);
    let (token, merchant_id) = setup(&app, "abs@wavea.test").await;
    configure_gateway(&app, &token, &merchant_id, "bkash", json!({})).await;
    let (status, body) = send(
        &app,
        request(
            Method::POST,
            "/api/v1/charges",
            Some(&token),
            Some(json!({"merchant_id": merchant_id, "gateway": "bkash",
                        "amount_minor": 5000})),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let url = body["checkout_url"].as_str().unwrap();
    assert!(
        url.starts_with("https://pay.example.com/checkout/"),
        "{url}"
    );
}

#[tokio::test]
async fn expiry_sweep_and_failed_transition_emit_events() {
    let (_app, state) = app_with_state();
    let now = Utc::now();
    let stale = Transaction {
        id: "txn_stale".to_string(),
        merchant_id: "mch_1".to_string(),
        gateway: "bkash".to_string(),
        amount: Money::new(5000, Currency::BDT),
        status: TxStatus::Pending,
        customer_name: None,
        customer_email: None,
        customer_phone: None,
        provider_trx_id: None,
        sender_number: None,
        reference: None,
        metadata: json!({}),
        base_amount_minor: 5000,
        fee_minor: 0,
        discount_minor: 0,
        total_minor: 5000,
        return_url: None,
        cancel_url: None,
        webhook_url: None,
        proof_files: Vec::new(),
        proof_submitted_at: None,
        created_at: now - Duration::minutes(90),
        updated_at: now - Duration::minutes(90),
    };
    state
        .transactions
        .write()
        .await
        .insert(stale.id.clone(), stale);
    let expired = state.expire_stale_transactions(now, 30).await;
    assert_eq!(expired, vec!["txn_stale".to_string()]);
    // Idempotent: second sweep expires nothing, no double event.
    assert!(state.expire_stale_transactions(now, 30).await.is_empty());
    let types = event_types(&state).await;
    assert_eq!(types.iter().filter(|t| *t == "payment.expired").count(), 1);

    // Failed transition on a fresh payment; terminal is a no-op.
    let mut fresh = state.transactions.read().await["txn_stale"].clone();
    fresh.id = "txn_fresh".to_string();
    fresh.status = TxStatus::Processing;
    state
        .transactions
        .write()
        .await
        .insert(fresh.id.clone(), fresh);
    assert!(state
        .transition_payment_terminal("txn_fresh", TxStatus::Failed, "provider_reported")
        .await
        .is_some());
    assert!(state
        .transition_payment_terminal("txn_fresh", TxStatus::Failed, "again")
        .await
        .is_none());
    assert!(event_types(&state)
        .await
        .contains(&"payment.failed".to_string()));
}

#[tokio::test]
async fn invoice_paid_event_and_openapi_completeness() {
    let (app, state) = app_with_state();
    let (token, merchant_id) = setup(&app, "inv@wavea.test").await;
    configure_gateway(&app, &token, &merchant_id, "bkash", json!({})).await;

    let (status, body) = send(
        &app,
        request(
            Method::POST,
            "/api/v1/invoices",
            Some(&token),
            Some(json!({"merchant_id": merchant_id, "customer_name": "Karim",
                        "customer_email": "k@example.com",
                        "items": [{"description": "Work", "quantity": 1,
                                   "unit_amount_minor": 10000}],
                        "tax_bps": 0, "discount_minor": 0,
                        "currency": "BDT"})),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "invoice: {body}");
    let invoice_id = body["id"].as_str().unwrap().to_string();
    let (status, body) = send(
        &app,
        request(
            Method::POST,
            &format!("/api/v1/invoices/{invoice_id}/send"),
            Some(&token),
            Some(json!({})),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "send: {body}");
    let (status, body) = send(
        &app,
        request(
            Method::POST,
            &format!("/api/v1/invoices/{invoice_id}/pay"),
            None,
            Some(json!({"gateway": "bkash"})),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "pay: {body}");
    let types = event_types(&state).await;
    assert!(types.contains(&"invoice.paid".to_string()), "{types:?}");
    assert!(
        types.contains(&"payment.processing".to_string()),
        "{types:?}"
    );

    // OpenAPI documents the previously-undocumented ops.
    let (status, spec) = send(&app, request(Method::GET, "/openapi.json", None, None)).await;
    assert_eq!(status, StatusCode::OK);
    for path in [
        "/health/live",
        "/health/ready",
        "/openapi.json",
        "/api/v1/sms/recent",
        "/api/v1/webhooks/razorpay",
        "/api/v1/webhooks/sslcommerz",
        "/api/v1/checkout/{id}/cancel",
    ] {
        assert!(spec["paths"].get(path).is_some(), "missing {path}");
    }
    let ops: usize = spec["paths"]
        .as_object()
        .unwrap()
        .values()
        .map(|v| v.as_object().unwrap().len())
        .sum();
    // 149 after Wave A; Waves B (+13) and C (+4) merged on top.
    assert_eq!(ops, 166);
}
