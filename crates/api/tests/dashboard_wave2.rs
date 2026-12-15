//! Challenge Wave 2 integration tests: payment-link QR codes and
//! expiry enforcement, transaction search/date filters, the
//! change-password endpoint, the onboarding `webhook_configured`
//! step, and the customers / reports dashboard aggregates.
//!
//! Same harness style as `integration.rs`: the real router driven
//! in-process via `tower::ServiceExt::oneshot`. Where a scenario
//! needs records the API cannot create directly (an already-expired
//! link, transactions with chosen timestamps), the test seeds
//! `AppState` maps directly — the state is shared with the router.

use axum::body::{to_bytes, Body};
use axum::http::{header, Method, Request, StatusCode};
use axum::Router;
use chrono::{DateTime, Duration, TimeZone, Utc};
use serde_json::{json, Value};
use tower::ServiceExt;

use miraclepay_api::{build_router, AppState};
use miraclepay_domain::money::{Currency, Money};
use miraclepay_domain::payment_link::PaymentLink;
use miraclepay_domain::transaction::{Transaction, TxStatus};

const TEST_SECRET: &str = "wave2-test-secret";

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
        .expect("body must be readable");
    let body = if bytes.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&bytes).expect("response body must be JSON")
    };
    (status, body)
}

/// Raw variant for non-JSON responses (the QR SVG).
async fn send_raw(app: &Router, req: Request<Body>) -> (StatusCode, Option<String>, String) {
    let response = app.clone().oneshot(req).await.expect("router must answer");
    let status = response.status();
    let content_type = response
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .map(str::to_string);
    let bytes = to_bytes(response.into_body(), usize::MAX)
        .await
        .expect("body must be readable");
    (
        status,
        content_type,
        String::from_utf8_lossy(&bytes).into_owned(),
    )
}

async fn register_and_login(app: &Router, email: &str, password: &str) -> (String, String) {
    let (status, body) = send(
        app,
        request(
            Method::POST,
            "/api/v1/auth/register",
            None,
            Some(json!({ "name": "Wave Two", "email": email, "password": password })),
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
            Some(json!({ "email": email, "password": password })),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "login: {body}");
    let token = body["token"].as_str().expect("token").to_string();
    let refresh = body["refresh_token"].as_str().expect("refresh").to_string();
    (token, refresh)
}

async fn create_merchant(app: &Router, token: &str, webhook_url: Option<&str>) -> String {
    let (status, body) = send(
        app,
        request(
            Method::POST,
            "/api/v1/merchants",
            Some(token),
            Some(json!({
                "owner_user_id": "ignored-by-handler",
                "business_name": "Wave Two Shop",
                "email": "shop@example.com",
                "phone": "01700000000",
                "country": "BD",
                "webhook_url": webhook_url,
            })),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "create merchant: {body}");
    body["id"].as_str().expect("merchant id").to_string()
}

async fn create_link(app: &Router, token: &str, merchant_id: &str, extra: Value) -> Value {
    let mut body = json!({
        "merchant_id": merchant_id,
        "title": "Wave Two Link",
        "currency": "BDT",
        "collect_phone": false,
        "collect_email": false,
    });
    if let (Some(target), Some(extra)) = (body.as_object_mut(), extra.as_object()) {
        for (key, value) in extra {
            target.insert(key.clone(), value.clone());
        }
    }
    let (status, body) = send(
        app,
        request(
            Method::POST,
            "/api/v1/payment-links",
            Some(token),
            Some(body),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "create link: {body}");
    body
}

fn at(day: u32, hour: u32) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 11, day, hour, 0, 0).unwrap()
}

fn seeded_tx(
    id: &str,
    merchant_id: &str,
    email: Option<&str>,
    phone: Option<&str>,
    minor: i64,
    status: TxStatus,
    created_at: DateTime<Utc>,
) -> Transaction {
    Transaction {
        id: id.to_string(),
        merchant_id: merchant_id.to_string(),
        gateway: "bkash".to_string(),
        amount: Money::new(minor, Currency::BDT),
        status,
        customer_name: None,
        customer_email: email.map(str::to_string),
        customer_phone: phone.map(str::to_string),
        provider_trx_id: Some(format!("TRX-{id}")),
        sender_number: None,
        reference: Some(format!("ref-{id}")),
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
        created_at,
        updated_at: created_at,
    }
}

// ---------------------------------------------------------------------------
// 1. QR endpoint
// ---------------------------------------------------------------------------

#[tokio::test]
async fn qr_svg_endpoint_serves_owner_scoped_svg() {
    let (app, _state) = app_with_state();
    let (token, _refresh) = register_and_login(&app, "qr@example.com", "password123").await;
    let merchant_id = create_merchant(&app, &token, None).await;
    let link = create_link(&app, &token, &merchant_id, json!({})).await;
    let link_id = link["id"].as_str().expect("link id");

    let mut req = request(
        Method::GET,
        &format!("/api/v1/payment-links/{link_id}/qr.svg"),
        Some(&token),
        None,
    );
    req.headers_mut()
        .insert(header::HOST, "pay.example.com".parse().unwrap());
    let (status, content_type, body) = send_raw(&app, req).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(content_type.as_deref(), Some("image/svg+xml"));
    assert!(body.contains("<svg"), "QR body must be SVG: {:.80}", body);
    assert!(body.contains("</svg>"));

    // Unauthenticated callers are refused.
    let (status, _ct, _body) = send_raw(
        &app,
        request(
            Method::GET,
            &format!("/api/v1/payment-links/{link_id}/qr.svg"),
            None,
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    // Another user does not own the link's merchant: forbidden.
    let (other, _r) = register_and_login(&app, "qr-other@example.com", "password123").await;
    let (status, _ct, _body) = send_raw(
        &app,
        request(
            Method::GET,
            &format!("/api/v1/payment-links/{link_id}/qr.svg"),
            Some(&other),
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
}

// ---------------------------------------------------------------------------
// 2. Link expiry: create validation + public enforcement
// ---------------------------------------------------------------------------

#[tokio::test]
async fn expired_link_is_not_payable_and_past_expiry_is_rejected() {
    let (app, state) = app_with_state();
    let (token, _refresh) = register_and_login(&app, "expiry@example.com", "password123").await;
    let merchant_id = create_merchant(&app, &token, None).await;

    // Creating a link whose expiry is already past is a 400.
    let past = (Utc::now() - Duration::hours(1)).to_rfc3339();
    let (status, body) = send(
        &app,
        request(
            Method::POST,
            "/api/v1/payment-links",
            Some(&token),
            Some(json!({
                "merchant_id": merchant_id,
                "title": "Already Expired",
                "currency": "BDT",
                "collect_phone": false,
                "collect_email": false,
                "expires_at": past,
            })),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "past expiry: {body}");

    // A link that has since expired (seeded directly, as if time
    // had passed) is unavailable on both public endpoints.
    let expired = PaymentLink {
        id: "link_expired_w2".to_string(),
        merchant_id: merchant_id.clone(),
        slug: "expired-w2".to_string(),
        title: "Expired Link".to_string(),
        description: None,
        amount: Some(Money::new(5_000, Currency::BDT)),
        collect_phone: false,
        collect_email: false,
        max_uses: None,
        uses: 0,
        active: true,
        expires_at: Some(Utc::now() - Duration::minutes(5)),
        recurrence: None,
        cycles_completed: 0,
        next_due_at: None,
        created_at: Utc::now() - Duration::days(2),
    };
    state
        .payment_links
        .write()
        .await
        .insert(expired.id.clone(), expired);

    let (status, body) = send(
        &app,
        request(
            Method::GET,
            "/api/v1/payment-links/public/expired-w2",
            None,
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "public view: {body}");

    let (status, body) = send(
        &app,
        request(
            Method::POST,
            "/api/v1/payment-links/public/expired-w2/pay",
            None,
            Some(json!({ "gateway": "bkash" })),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "pay attempt: {body}");
    assert!(
        body.to_string().contains("link not available"),
        "expired pay must give the clear not-available error: {body}"
    );

    // A live link with a future expiry still pays.
    let future = (Utc::now() + Duration::days(1)).to_rfc3339();
    let link = create_link(
        &app,
        &token,
        &merchant_id,
        json!({ "amount_minor": 2500, "expires_at": future }),
    )
    .await;
    assert!(link["expires_at"].is_string(), "expiry stored: {link}");
    let slug = link["slug"].as_str().expect("slug");
    let (status, body) = send(
        &app,
        request(
            Method::POST,
            &format!("/api/v1/payment-links/public/{slug}/pay"),
            None,
            Some(json!({ "gateway": "bkash" })),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "live link pay: {body}");
}

// ---------------------------------------------------------------------------
// 3. Transaction search + date range (admin sees all merchants)
// ---------------------------------------------------------------------------

#[tokio::test]
async fn transaction_list_supports_search_and_date_range() {
    let (app, state) = app_with_state();
    state
        .seed_admin(
            "admin-w2@example.com",
            miraclepay_domain::password::hash_password("adminpass123"),
        )
        .await;
    let (status, body) = send(
        &app,
        request(
            Method::POST,
            "/api/v1/auth/login",
            None,
            Some(json!({ "email": "admin-w2@example.com", "password": "adminpass123" })),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "admin login: {body}");
    let admin = body["token"].as_str().expect("admin token").to_string();

    let txs = vec![
        seeded_tx(
            "w2tx1",
            "mch_w2",
            Some("ayesha@example.com"),
            None,
            10_000,
            TxStatus::Completed,
            at(20, 10),
        ),
        seeded_tx(
            "w2tx2",
            "mch_w2",
            Some("rahim@example.com"),
            Some("01799999999"),
            20_000,
            TxStatus::Completed,
            at(22, 10),
        ),
        seeded_tx(
            "w2tx3",
            "mch_w2",
            None,
            None,
            30_000,
            TxStatus::Failed,
            at(25, 10),
        ),
    ];
    {
        let mut map = state.transactions.write().await;
        for tx in txs {
            map.insert(tx.id.clone(), tx);
        }
    }

    // q matches the customer email substring.
    let (status, body) = send(
        &app,
        request(
            Method::GET,
            "/api/v1/transactions?q=ayesha",
            Some(&admin),
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let rows = body.as_array().expect("array");
    assert_eq!(rows.len(), 1, "q=ayesha: {body}");
    assert_eq!(rows[0]["id"], json!("w2tx1"));

    // q matches a provider trx id substring.
    let (status, body) = send(
        &app,
        request(
            Method::GET,
            "/api/v1/transactions?q=trx-w2tx2",
            Some(&admin),
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let rows = body.as_array().expect("array");
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["id"], json!("w2tx2"));

    // Date-only range covers whole days at both ends.
    let (status, body) = send(
        &app,
        request(
            Method::GET,
            "/api/v1/transactions?from=2026-11-21&to=2026-11-25",
            Some(&admin),
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let rows = body.as_array().expect("array");
    assert_eq!(rows.len(), 2, "range 21..=25: {body}");

    // An invalid date filter is a 400, not a silent ignore.
    let (status, _body) = send(
        &app,
        request(
            Method::GET,
            "/api/v1/transactions?from=banana",
            Some(&admin),
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

// ---------------------------------------------------------------------------
// 4. Change password
// ---------------------------------------------------------------------------

#[tokio::test]
async fn change_password_verifies_current_and_revokes_other_sessions() {
    let (app, _state) = app_with_state();
    let (token, refresh) = register_and_login(&app, "pw@example.com", "password123").await;
    // A second login = a second session (second refresh token).
    let (status, body) = send(
        &app,
        request(
            Method::POST,
            "/api/v1/auth/login",
            None,
            Some(json!({ "email": "pw@example.com", "password": "password123" })),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let other_refresh = body["refresh_token"]
        .as_str()
        .expect("refresh 2")
        .to_string();

    // Wrong current password: 401.
    let (status, _body) = send(
        &app,
        request(
            Method::POST,
            "/api/v1/auth/change-password",
            Some(&token),
            Some(json!({ "current_password": "wrongpass1", "new_password": "newpassword9" })),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    // Weak new password: 400.
    let (status, _body) = send(
        &app,
        request(
            Method::POST,
            "/api/v1/auth/change-password",
            Some(&token),
            Some(json!({ "current_password": "password123", "new_password": "short" })),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // Happy path, keeping the caller's own refresh token.
    let (status, body) = send(
        &app,
        request(
            Method::POST,
            "/api/v1/auth/change-password",
            Some(&token),
            Some(json!({
                "current_password": "password123",
                "new_password": "newpassword9",
                "keep_refresh_token": refresh,
            })),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "change: {body}");
    assert_eq!(body["ok"], json!(true));
    assert!(
        body["other_sessions_revoked"].as_u64().unwrap_or(0) >= 1,
        "the second session must be revoked: {body}"
    );

    // Old password no longer logs in; the new one does.
    let (status, _body) = send(
        &app,
        request(
            Method::POST,
            "/api/v1/auth/login",
            None,
            Some(json!({ "email": "pw@example.com", "password": "password123" })),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _body) = send(
        &app,
        request(
            Method::POST,
            "/api/v1/auth/login",
            None,
            Some(json!({ "email": "pw@example.com", "password": "newpassword9" })),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    // The other session's refresh token was revoked; the kept one rotates.
    let (status, _body) = send(
        &app,
        request(
            Method::POST,
            "/api/v1/auth/refresh",
            None,
            Some(json!({ "refresh_token": other_refresh })),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _body) = send(
        &app,
        request(
            Method::POST,
            "/api/v1/auth/refresh",
            None,
            Some(json!({ "refresh_token": refresh })),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
}

// ---------------------------------------------------------------------------
// 5. Onboarding webhook step
// ---------------------------------------------------------------------------

#[tokio::test]
async fn onboarding_includes_webhook_configured_step() {
    let (app, _state) = app_with_state();
    let (token, _r) = register_and_login(&app, "onboard@example.com", "password123").await;

    let without = create_merchant(&app, &token, None).await;
    let (status, body) = send(
        &app,
        request(
            Method::GET,
            &format!("/api/v1/merchants/{without}/onboarding"),
            Some(&token),
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "onboarding: {body}");
    let steps = body["steps"].as_array().expect("steps");
    let webhook = steps
        .iter()
        .find(|step| step["id"] == json!("webhook_configured"))
        .expect("webhook_configured step must exist");
    assert_eq!(webhook["done"], json!(false));
    assert_eq!(body["total"], json!(steps.len()));

    let with = create_merchant(&app, &token, Some("https://example.com/hook")).await;
    let (status, body) = send(
        &app,
        request(
            Method::GET,
            &format!("/api/v1/merchants/{with}/onboarding"),
            Some(&token),
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let steps = body["steps"].as_array().expect("steps");
    let webhook = steps
        .iter()
        .find(|step| step["id"] == json!("webhook_configured"))
        .expect("webhook_configured step must exist");
    assert_eq!(webhook["done"], json!(true));
}

// ---------------------------------------------------------------------------
// 6. Customers + reports aggregates
// ---------------------------------------------------------------------------

#[tokio::test]
async fn customers_and_reports_aggregate_the_callers_transactions() {
    let (app, state) = app_with_state();
    let (token, _r) = register_and_login(&app, "agg@example.com", "password123").await;
    let merchant_id = create_merchant(&app, &token, None).await;
    let now = Utc::now();
    let txs = vec![
        seeded_tx(
            "agg1",
            &merchant_id,
            Some("repeat@example.com"),
            None,
            10_000,
            TxStatus::Completed,
            now - Duration::days(1),
        ),
        seeded_tx(
            "agg2",
            &merchant_id,
            Some("repeat@example.com"),
            Some("01711111111"),
            5_000,
            TxStatus::Completed,
            now - Duration::hours(2),
        ),
        seeded_tx(
            "agg3",
            &merchant_id,
            None,
            Some("01822222222"),
            3_000,
            TxStatus::Failed,
            now - Duration::hours(1),
        ),
        // Another merchant's transaction must never leak in.
        seeded_tx(
            "aggX",
            "mch_someone_else",
            Some("stranger@example.com"),
            None,
            99_000,
            TxStatus::Completed,
            now,
        ),
    ];
    {
        let mut map = state.transactions.write().await;
        for tx in txs {
            map.insert(tx.id.clone(), tx);
        }
    }

    let (status, body) = send(
        &app,
        request(
            Method::GET,
            &format!("/api/v1/customers?merchant_id={merchant_id}"),
            Some(&token),
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "customers: {body}");
    assert_eq!(body["total_customers"], json!(2));
    let customers = body["customers"].as_array().expect("customers");
    let repeat = customers
        .iter()
        .find(|c| c["identity"] == json!("repeat@example.com"))
        .expect("repeat customer");
    assert_eq!(repeat["transaction_count"], json!(2));
    assert_eq!(repeat["completed_count"], json!(2));
    assert_eq!(repeat["completed_minor_by_currency"]["BDT"], json!(15_000));

    // Scoping: another user asking for this merchant is forbidden.
    let (other, _r2) = register_and_login(&app, "agg-other@example.com", "password123").await;
    let (status, _body) = send(
        &app,
        request(
            Method::GET,
            &format!("/api/v1/customers?merchant_id={merchant_id}"),
            Some(&other),
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    let (status, body) = send(
        &app,
        request(
            Method::GET,
            &format!("/api/v1/reports/summary?merchant_id={merchant_id}&days=30"),
            Some(&token),
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "report: {body}");
    assert_eq!(body["days"], json!(30));
    assert_eq!(body["totals"]["total_transactions"], json!(3));
    assert_eq!(body["totals"]["completed_transactions"], json!(2));
    assert_eq!(body["totals"]["failed_transactions"], json!(1));
    assert_eq!(body["totals"]["gross_volume_minor"], json!(15_000));
    let daily = body["daily"].as_array().expect("daily");
    assert_eq!(daily.len(), 30);
    let by_gateway = body["by_gateway"].as_array().expect("by_gateway");
    assert_eq!(by_gateway.len(), 1);
    assert_eq!(by_gateway[0]["gateway"], json!("bkash"));
    assert_eq!(by_gateway[0]["count"], json!(3));
}
