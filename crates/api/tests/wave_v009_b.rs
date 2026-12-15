//! v0.0.9 Wave B integration tests: scheduler, notifications,
//! SMTP settings, team RBAC and TOTP recovery codes.

use axum::body::{to_bytes, Body};
use axum::http::{header, Method, Request, StatusCode};
use axum::Router;
use chrono::{Duration, Utc};
use serde_json::{json, Value};
use tower::ServiceExt;

use miraclepay_api::{build_router, AppState};
use miraclepay_domain::money::{Currency, Money};
use miraclepay_domain::settings::MerchantSettings;
use miraclepay_domain::subscription::{BillingInterval, Plan, Subscription, SubscriptionStatus};
use miraclepay_domain::transaction::{Transaction, TxStatus};

const TEST_SECRET: &str = "wave-v009-b-test-secret";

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
            Some(json!({"name":"User","email":email,"password":"password123"})),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "register: {body}");
    login(app, email, None, None).await
}

async fn login(
    app: &Router,
    email: &str,
    totp_code: Option<&str>,
    recovery_code: Option<&str>,
) -> String {
    let (status, body) = send(
        app,
        request(
            Method::POST,
            "/api/v1/auth/login",
            None,
            Some(json!({
                "email": email, "password": "password123",
                "totp_code": totp_code, "recovery_code": recovery_code,
            })),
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
            Some(json!({"business_name":"Shop","email":"shop@example.com","country":"BD","webhook_url":null})),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "merchant: {body}");
    body["id"].as_str().expect("merchant id").to_string()
}

fn tx(
    id: &str,
    merchant_id: &str,
    status: TxStatus,
    created_at: chrono::DateTime<Utc>,
) -> Transaction {
    Transaction {
        id: id.to_string(),
        merchant_id: merchant_id.to_string(),
        gateway: "bkash".to_string(),
        amount: Money::new(100_000, Currency::BDT),
        status,
        customer_name: None,
        customer_email: None,
        customer_phone: None,
        provider_trx_id: None,
        sender_number: None,
        reference: None,
        metadata: json!({}),
        base_amount_minor: 100_000,
        fee_minor: 0,
        discount_minor: 0,
        total_minor: 100_000,
        return_url: None,
        cancel_url: None,
        webhook_url: None,
        proof_files: Vec::new(),
        proof_submitted_at: None,
        created_at,
        updated_at: created_at,
    }
}

#[tokio::test]
async fn team_invite_accept_and_role_enforcement() {
    let state = AppState::new(TEST_SECRET.to_string());
    let app = build_router(state.clone());
    let owner = register_and_login(&app, "owner@example.com").await;
    let merchant_id = create_merchant(&app, &owner).await;
    let viewer = register_and_login(&app, "viewer@example.com").await;

    // Invite as viewer; before acceptance the invitee has no access.
    let (status, body) = send(
        &app,
        request(
            Method::POST,
            &format!("/api/v1/merchants/{merchant_id}/team"),
            Some(&owner),
            Some(json!({"email":"viewer@example.com","role":"viewer"})),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "invite: {body}");
    assert_eq!(body["status"], "invited");
    let invite_token = body["invite_token"].as_str().expect("token").to_string();
    let member_id = body["id"].as_str().expect("member id").to_string();

    let (status, _) = send(
        &app,
        request(
            Method::GET,
            &format!("/api/v1/merchants/{merchant_id}"),
            Some(&viewer),
            None,
        ),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::NOT_FOUND,
        "unaccepted invite grants nothing"
    );

    // Wrong-email account cannot accept.
    let stranger = register_and_login(&app, "stranger@example.com").await;
    let (status, _) = send(
        &app,
        request(
            Method::POST,
            "/api/v1/team/invites/accept",
            Some(&stranger),
            Some(json!({"token": invite_token})),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    // The invited account accepts and can now read, not write.
    let (status, body) = send(
        &app,
        request(
            Method::POST,
            "/api/v1/team/invites/accept",
            Some(&viewer),
            Some(json!({"token": invite_token})),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "accept: {body}");
    assert_eq!(body["role"], "viewer");

    let (status, _) = send(
        &app,
        request(
            Method::GET,
            &format!("/api/v1/merchants/{merchant_id}"),
            Some(&viewer),
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "viewer reads merchant");
    let (status, body) = send(
        &app,
        request(Method::GET, "/api/v1/merchants", Some(&viewer), None),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        body.as_array().map(|a| a.len()),
        Some(1),
        "team merchant listed: {body}"
    );

    // Viewer cannot create a payment link (operate) or invite (manage).
    let (status, _) = send(
        &app,
        request(
            Method::POST,
            "/api/v1/payment-links",
            Some(&viewer),
            Some(
                json!({"merchant_id":merchant_id,"title":"X","amount_minor":1000,"currency":"BDT","collect_phone":false,"collect_email":false}),
            ),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "viewer is read-only");
    let (status, _) = send(
        &app,
        request(
            Method::POST,
            &format!("/api/v1/merchants/{merchant_id}/team"),
            Some(&viewer),
            Some(json!({"email":"x@example.com","role":"staff"})),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "viewer cannot manage team");

    // Promote to staff: operate works, manage still does not.
    let (status, body) = send(
        &app,
        request(
            Method::PATCH,
            &format!("/api/v1/merchants/{merchant_id}/team/{member_id}"),
            Some(&owner),
            Some(json!({"role":"staff"})),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "promote: {body}");
    let (status, body) = send(
        &app,
        request(
            Method::POST,
            "/api/v1/payment-links",
            Some(&viewer),
            Some(json!({"merchant_id":merchant_id,"title":"Staff link","amount_minor":1000,"currency":"BDT","collect_phone":false,"collect_email":false})),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "staff operates: {body}");
    let (status, _) = send(
        &app,
        request(
            Method::PUT,
            &format!("/api/v1/merchants/{merchant_id}/settings"),
            Some(&viewer),
            Some(json!({
                "merchant_id": merchant_id, "fee_bps": null, "auto_settle": false,
                "settle_threshold_minor": 0, "notify_on_payment": true,
                "notify_on_refund": true, "brand_name": null,
                "brand_color": null, "logo_url": null,
                "checkout_message": null, "payout_schedule": null,
                "payout_day": null, "webhook_transformer_plugin_id": null
            })),
        ),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::FORBIDDEN,
        "staff cannot manage settings"
    );

    // Owner behaviour unchanged.
    let (status, _) = send(
        &app,
        request(
            Method::GET,
            &format!("/api/v1/merchants/{merchant_id}/team"),
            Some(&owner),
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn scheduler_bills_subscriptions_expires_payments_and_settles() {
    let state = AppState::new(TEST_SECRET.to_string());
    let app = build_router(state.clone());
    let owner = register_and_login(&app, "sched@example.com").await;
    let merchant_id = create_merchant(&app, &owner).await;
    let now = Utc::now();

    // Due subscription + plan.
    state.plans.write().await.insert(
        "plan_1".into(),
        Plan::new(
            "plan_1",
            merchant_id.clone(),
            "Pro",
            Money::new(50_000, Currency::BDT),
            BillingInterval::Monthly,
            0,
            true,
        ),
    );
    state.subscriptions.write().await.insert(
        "sub_1".into(),
        Subscription::new(
            "sub_1",
            "plan_1",
            merchant_id.clone(),
            "customer@example.com",
            SubscriptionStatus::Active,
            now - Duration::hours(1),
            false,
            now - Duration::days(30),
        ),
    );
    // Stale pending payment (checkout window default 30m) + a
    // completed payment for the auto-settlement.
    state.transactions.write().await.insert(
        "txn_stale".into(),
        tx(
            "txn_stale",
            &merchant_id,
            TxStatus::Pending,
            now - Duration::hours(2),
        ),
    );
    state.transactions.write().await.insert(
        "txn_done".into(),
        tx(
            "txn_done",
            &merchant_id,
            TxStatus::Completed,
            now - Duration::hours(1),
        ),
    );
    state.merchant_settings.write().await.insert(
        merchant_id.clone(),
        MerchantSettings {
            merchant_id: merchant_id.clone(),
            fee_bps: None,
            auto_settle: true,
            settle_threshold_minor: 10_000,
            notify_on_payment: true,
            notify_on_refund: true,
            brand_name: None,
            brand_color: None,
            logo_url: None,
            checkout_message: None,
            payout_schedule: None,
            payout_day: None,
            webhook_transformer_plugin_id: None,
            allowed_domains: Vec::new(),
        },
    );

    let report = miraclepay_api::scheduler::run_scheduler_once(&state, now).await;
    assert_eq!(report.subscriptions_renewed, 1, "{report:?}");
    assert_eq!(report.invoices_created, 1);
    assert_eq!(report.payments_expired, 1);
    assert_eq!(report.settlements_created, 1);
    // Invoice email queued, no SMTP in test env: honest queue note.
    assert_eq!(report.notifications.queued_no_smtp, 1, "{report:?}");

    let sub = state
        .subscriptions
        .read()
        .await
        .get("sub_1")
        .cloned()
        .unwrap();
    assert!(sub.current_period_end > now, "period advanced");
    let invoices: Vec<_> = state.invoices.read().await.values().cloned().collect();
    assert_eq!(invoices.len(), 1);
    assert_eq!(invoices[0].customer_email, "customer@example.com");
    assert_eq!(
        state.transactions.read().await["txn_stale"].status,
        TxStatus::Expired
    );
    assert!(state
        .webhook_events
        .read()
        .await
        .iter()
        .any(|e| e.event_type == "payment.expired"));
    assert_eq!(state.settlements.read().await.len(), 1);

    // Second tick is idempotent: no double invoice/settlement/expiry.
    let report2 = miraclepay_api::scheduler::run_scheduler_once(&state, now).await;
    assert_eq!(report2.invoices_created, 0, "{report2:?}");
    assert_eq!(report2.settlements_created, 0);
    assert_eq!(report2.payments_expired, 0);
}

#[tokio::test]
async fn payment_completion_queues_email_and_inbox_honouring_toggle() {
    let state = AppState::new(TEST_SECRET.to_string());
    let app = build_router(state.clone());
    let owner = register_and_login(&app, "notify@example.com").await;
    let merchant_id = create_merchant(&app, &owner).await;
    let done = tx("txn_pay", &merchant_id, TxStatus::Completed, Utc::now());

    miraclepay_api::notify::queue_payment_completed(&state, &done).await;
    let (status, body) = send(
        &app,
        request(Method::GET, "/api/v1/notifications", Some(&owner), None),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["unread"], 1);
    assert_eq!(body["notifications"][0]["kind"], "payment.completed");
    let id = body["notifications"][0]["id"].as_str().unwrap().to_string();

    let (status, _) = send(
        &app,
        request(
            Method::POST,
            &format!("/api/v1/notifications/{id}/read"),
            Some(&owner),
            Some(json!({})),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (_, body) = send(
        &app,
        request(Method::GET, "/api/v1/notifications", Some(&owner), None),
    )
    .await;
    assert_eq!(body["unread"], 0);

    // Email was queued for the owner (dispatch leaves it queued
    // without SMTP, with the honest note).
    let report = miraclepay_api::notify::dispatch_notifications(&state).await;
    assert_eq!(report.queued_no_smtp, 1, "{report:?}");
    assert!(state.notifications.read().await.iter().any(|n| {
        n.recipient == "notify@example.com"
            && n.delivery_note.as_deref() == Some("smtp_not_configured")
    }));
}

#[tokio::test]
async fn smtp_settings_write_only_password_and_test_requires_config() {
    let state = AppState::new(TEST_SECRET.to_string());
    // Seed a platform admin.
    state
        .seed_admin(
            "admin@example.com",
            miraclepay_domain::password::hash_password("password123"),
        )
        .await;
    let app = build_router(state.clone());
    let admin = login(&app, "admin@example.com", None, None).await;
    let owner = register_and_login(&app, "smtp-owner@example.com").await;
    let merchant_id = create_merchant(&app, &owner).await;

    // Merchant SMTP PUT: password never echoed.
    let (status, body) = send(
        &app,
        request(
            Method::PUT,
            &format!("/api/v1/merchants/{merchant_id}/smtp"),
            Some(&owner),
            Some(json!({
                "host":"smtp.example.com","port":587,"from":"pay@example.com",
                "user":"pay@example.com","password":"topsecret-value","tls":"starttls"
            })),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["password_set"], true);
    assert!(!body.to_string().contains("topsecret-value"), "{body}");

    let (status, body) = send(
        &app,
        request(
            Method::GET,
            &format!("/api/v1/merchants/{merchant_id}/smtp"),
            Some(&owner),
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["source"], "merchant");
    assert!(!body.to_string().contains("topsecret-value"));

    // Blank password on re-PUT keeps the stored one.
    let (status, body) = send(
        &app,
        request(
            Method::PUT,
            &format!("/api/v1/merchants/{merchant_id}/smtp"),
            Some(&owner),
            Some(json!({"host":"smtp2.example.com","from":"pay@example.com"})),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["password_set"], true, "password kept: {body}");

    // Non-admin cannot touch platform SMTP; admin can.
    let (status, _) = send(
        &app,
        request(Method::GET, "/api/v1/admin/smtp", Some(&owner), None),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, body) = send(
        &app,
        request(
            Method::PUT,
            "/api/v1/admin/smtp",
            Some(&admin),
            Some(json!({"host":"mail.example.com","from":"noreply@example.com"})),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["source"], "platform");

    // Scheduler manual trigger is admin-only and reports counts.
    let (status, _) = send(
        &app,
        request(
            Method::POST,
            "/api/v1/admin/scheduler/run",
            Some(&owner),
            Some(json!({})),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, body) = send(
        &app,
        request(
            Method::POST,
            "/api/v1/admin/scheduler/run",
            Some(&admin),
            Some(json!({})),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(body.get("payments_expired").is_some(), "{body}");
}

#[tokio::test]
async fn totp_recovery_codes_single_use_and_regenerate() {
    let state = AppState::new(TEST_SECRET.to_string());
    let app = build_router(state.clone());
    let token = register_and_login(&app, "secure@example.com").await;

    let (status, body) = send(
        &app,
        request(
            Method::POST,
            "/api/v1/auth/2fa/setup",
            Some(&token),
            Some(json!({})),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let secret = body["secret"].as_str().unwrap().to_string();
    let code_now = |secret: &str| {
        let bytes = miraclepay_domain::totp::base32_decode(secret).unwrap();
        miraclepay_domain::totp::totp_at(&bytes, Utc::now().timestamp().max(0) as u64)
    };
    let (status, body) = send(
        &app,
        request(
            Method::POST,
            "/api/v1/auth/2fa/enable",
            Some(&token),
            Some(json!({"code": code_now(&secret)})),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "enable: {body}");
    let codes: Vec<String> = body["recovery_codes"]
        .as_array()
        .expect("recovery codes issued on enable")
        .iter()
        .map(|c| c.as_str().unwrap().to_string())
        .collect();
    assert_eq!(codes.len(), 10);

    // Login without a second factor is refused; recovery code works once.
    let (status, _) = send(
        &app,
        request(
            Method::POST,
            "/api/v1/auth/login",
            None,
            Some(json!({"email":"secure@example.com","password":"password123"})),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let _ = login(&app, "secure@example.com", None, Some(&codes[0])).await;
    let (status, _) = send(
        &app,
        request(
            Method::POST,
            "/api/v1/auth/login",
            None,
            Some(json!({
                "email":"secure@example.com","password":"password123",
                "recovery_code": codes[0],
            })),
        ),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::UNAUTHORIZED,
        "recovery code is single-use"
    );

    // Regenerate invalidates the old set.
    let token = login(&app, "secure@example.com", Some(&code_now(&secret)), None).await;
    let (status, body) = send(
        &app,
        request(
            Method::POST,
            "/api/v1/auth/2fa/recovery-codes/regenerate",
            Some(&token),
            Some(json!({"code": code_now(&secret)})),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "regenerate: {body}");
    assert_eq!(body["recovery_codes"].as_array().map(|a| a.len()), Some(10));
    let (status, _) = send(
        &app,
        request(
            Method::POST,
            "/api/v1/auth/login",
            None,
            Some(json!({
                "email":"secure@example.com","password":"password123",
                "recovery_code": codes[1],
            })),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "old codes invalidated");

    // /auth/me reports remaining count, never the codes/hashes.
    let (_, body) = send(
        &app,
        request(Method::GET, "/api/v1/auth/me", Some(&token), None),
    )
    .await;
    assert_eq!(body["recovery_codes_remaining"], 10, "{body}");
    assert!(!body.to_string().contains(&codes[2]));
}
