//! Challenge Wave 3 integration tests: the admin-parity backend —
//! platform transaction list, SMS ingest log, attention counters
//! on `/admin/stats`, the admin disputes list, and the gateway
//! summary aggregate.
//!
//! Same harness style as `integration.rs` / `dashboard_wave2.rs`:
//! the real router driven in-process via `tower::ServiceExt::oneshot`,
//! with `AppState` seeded directly where a scenario needs records
//! the API cannot create in the required shape.

use axum::body::{to_bytes, Body};
use axum::http::{header, Method, Request, StatusCode};
use axum::Router;
use chrono::{Duration, Utc};
use serde_json::{json, Value};
use tower::ServiceExt;

use miraclepay_api::state::SmsLogEntry;
use miraclepay_api::{build_router, AppState};
use miraclepay_domain::dispute::{Dispute, DisputeReason, DisputeStatus};
use miraclepay_domain::fraud::{RiskAssessment, RiskLevel};
use miraclepay_domain::kyc::{KycProfile, KycStatus};
use miraclepay_domain::merchant::{Merchant, MerchantStatus};
use miraclepay_domain::money::{Currency, Money};
use miraclepay_domain::password::hash_password;
use miraclepay_domain::refund::{Refund, RefundStatus};
use miraclepay_domain::transaction::{Transaction, TxStatus};
use miraclepay_gateways::types::{GatewayConfig, GatewayId};

const TEST_SECRET: &str = "wave3-test-secret";

const BKASH_SMS_BODY: &str = "You have received Tk 1,250.00 from 01712345678. \
    TrxID: 9HX7K2LMNP. Balance: Tk 5,430.50. Thank you for using bKash.";

// ---------------------------------------------------------------------------
// Harness helpers
// ---------------------------------------------------------------------------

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
        .expect("body must be readable");
    let body = if bytes.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&bytes).expect("response body must be JSON")
    };
    (status, body)
}

async fn login(app: &Router, email: &str, password: &str) -> String {
    let (status, body) = send(
        app,
        request(
            Method::POST,
            "/api/v1/auth/login",
            None,
            None,
            Some(json!({ "email": email, "password": password })),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "login {email}: {body}");
    body["token"].as_str().expect("token").to_string()
}

/// A router whose state has a seeded platform admin; returns the
/// router, the shared state, and the admin's bearer token.
async fn app_with_admin() -> (Router, AppState, String) {
    let state = AppState::new(TEST_SECRET.to_string());
    state
        .seed_admin("admin@example.com", hash_password("adminpass123"))
        .await;
    let app = build_router(state.clone());
    let token = login(&app, "admin@example.com", "adminpass123").await;
    (app, state, token)
}

/// Register + log in a plain (non-admin) merchant user.
async fn merchant_user_token(app: &Router, email: &str) -> String {
    let (status, body) = send(
        app,
        request(
            Method::POST,
            "/api/v1/auth/register",
            None,
            None,
            Some(json!({ "name": "Wave Three", "email": email, "password": "merchantpass123" })),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "register: {body}");
    login(app, email, "merchantpass123").await
}

fn seed_merchant(id: &str, business_name: &str) -> Merchant {
    Merchant {
        id: id.to_string(),
        owner_user_id: "usr_owner".to_string(),
        business_name: business_name.to_string(),
        email: format!("{id}@example.com"),
        phone: None,
        country: "BD".to_string(),
        status: MerchantStatus::Active,
        webhook_url: None,
        custom_domain: None,
        created_at: Utc::now(),
    }
}

fn seed_tx(
    id: &str,
    merchant_id: &str,
    gateway: &str,
    status: TxStatus,
    hours_ago: i64,
) -> Transaction {
    let at = Utc::now() - Duration::hours(hours_ago);
    Transaction {
        id: id.to_string(),
        merchant_id: merchant_id.to_string(),
        gateway: gateway.to_string(),
        amount: Money::new(125_000, Currency::BDT),
        status,
        customer_name: None,
        customer_email: Some(format!("{id}@customer.example.com")),
        customer_phone: Some("01712345678".to_string()),
        provider_trx_id: Some(format!("TRX-{id}")),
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
        created_at: at,
        updated_at: at,
    }
}

async fn seed_platform(state: &AppState) {
    let mut merchants = state.merchants.write().await;
    merchants.insert("mch_a".to_string(), seed_merchant("mch_a", "Alpha Shop"));
    merchants.insert("mch_b".to_string(), seed_merchant("mch_b", "Beta Store"));
    drop(merchants);
    let mut txs = state.transactions.write().await;
    txs.insert(
        "tx_old".to_string(),
        seed_tx("tx_old", "mch_a", "bkash", TxStatus::Completed, 5),
    );
    txs.insert(
        "tx_mid".to_string(),
        seed_tx("tx_mid", "mch_b", "nagad", TxStatus::Pending, 2),
    );
    txs.insert(
        "tx_new".to_string(),
        seed_tx("tx_new", "mch_a", "bkash", TxStatus::Processing, 0),
    );
    drop(txs);
    state.risk_assessments.write().await.insert(
        "tx_new".to_string(),
        RiskAssessment {
            score: 72,
            level: RiskLevel::High,
            signals: Vec::new(),
        },
    );
}

// ---------------------------------------------------------------------------
// 1. Admin transactions
// ---------------------------------------------------------------------------

#[tokio::test]
async fn admin_transactions_lists_all_merchants_newest_first() {
    let (app, state, admin) = app_with_admin().await;
    seed_platform(&state).await;

    let (status, body) = send(
        &app,
        request(
            Method::GET,
            "/api/v1/admin/transactions",
            Some(&admin),
            None,
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["total"], json!(3));
    let items = body["items"].as_array().expect("items");
    let ids: Vec<&str> = items.iter().filter_map(|i| i["id"].as_str()).collect();
    assert_eq!(ids, vec!["tx_new", "tx_mid", "tx_old"], "newest first");
    // Joined display fields: merchant name + fraud score.
    assert_eq!(items[0]["merchant_name"], json!("Alpha Shop"));
    assert_eq!(items[0]["fraud_score"], json!(72));
    assert_eq!(items[1]["merchant_name"], json!("Beta Store"));
    assert_eq!(items[1]["fraud_score"], Value::Null);
    assert_eq!(items[0]["status"], json!("processing"));
}

#[tokio::test]
async fn admin_transactions_filters_and_paginates() {
    let (app, state, admin) = app_with_admin().await;
    seed_platform(&state).await;
    let get = |uri: &str| {
        let app = app.clone();
        let admin = admin.clone();
        let uri = uri.to_string();
        async move { send(&app, request(Method::GET, &uri, Some(&admin), None, None)).await }
    };

    let (_, body) = get("/api/v1/admin/transactions?status=completed").await;
    assert_eq!(body["total"], json!(1));
    assert_eq!(body["items"][0]["id"], json!("tx_old"));

    let (_, body) = get("/api/v1/admin/transactions?gateway=nagad").await;
    assert_eq!(body["total"], json!(1));
    assert_eq!(body["items"][0]["id"], json!("tx_mid"));

    let (_, body) = get("/api/v1/admin/transactions?merchant_id=mch_a").await;
    assert_eq!(body["total"], json!(2));

    // q matches the provider transaction id and the customer email.
    let (_, body) = get("/api/v1/admin/transactions?q=TRX-tx_mid").await;
    assert_eq!(body["total"], json!(1));
    assert_eq!(body["items"][0]["id"], json!("tx_mid"));
    let (_, body) = get("/api/v1/admin/transactions?q=tx_old@customer").await;
    assert_eq!(body["total"], json!(1));

    // limit/offset windows the newest-first list; total is pre-page.
    let (_, body) = get("/api/v1/admin/transactions?limit=1&offset=1").await;
    assert_eq!(body["total"], json!(3));
    assert_eq!(body["items"].as_array().map(Vec::len), Some(1));
    assert_eq!(body["items"][0]["id"], json!("tx_mid"));
    assert_eq!(body["limit"], json!(1));
    assert_eq!(body["offset"], json!(1));
}

#[tokio::test]
async fn wave3_admin_endpoints_reject_non_admins() {
    let (app, state, _admin) = app_with_admin().await;
    seed_platform(&state).await;
    let user = merchant_user_token(&app, "plain@example.com").await;
    for uri in [
        "/api/v1/admin/transactions",
        "/api/v1/admin/sms",
        "/api/v1/admin/disputes",
        "/api/v1/admin/gateways/summary",
    ] {
        let (status, body) = send(&app, request(Method::GET, uri, Some(&user), None, None)).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{uri}: {body}");
        let (status, _) = send(&app, request(Method::GET, uri, None, None, None)).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{uri} without token");
    }
}

// ---------------------------------------------------------------------------
// 2. SMS log
// ---------------------------------------------------------------------------

/// Register an owner, create their merchant, and mint a device key
/// with the payments_write scope the SMS intake requires.
async fn merchant_with_device_key(app: &Router, email: &str) -> (String, String) {
    let token = merchant_user_token(app, email).await;
    let (status, body) = send(
        app,
        request(
            Method::POST,
            "/api/v1/merchants",
            Some(&token),
            None,
            Some(json!({
                "business_name": "SMS Shop",
                "email": "sms-shop@example.com",
                "phone": "01700000000",
                "country": "BD",
            })),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "create merchant: {body}");
    let merchant_id = body["id"].as_str().expect("merchant id").to_string();
    let (status, body) = send(
        app,
        request(
            Method::POST,
            "/api/v1/api-keys",
            Some(&token),
            None,
            Some(json!({
                "merchant_id": merchant_id,
                "name": "Android SMS forwarder",
                "scopes": ["payments_write"],
            })),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "create api key: {body}");
    let device_key = body["key"].as_str().expect("raw key").to_string();
    (merchant_id, device_key)
}

async fn post_sms(app: &Router, device_key: &str, sender: &str, body: &str) -> (StatusCode, Value) {
    send(
        app,
        request(
            Method::POST,
            "/api/v1/sms",
            None,
            Some(device_key),
            Some(json!({
                "device_id": "wave3-android-device",
                "sender": sender,
                "body": body,
                "received_at": "2026-11-29T10:00:00Z",
                "sim_slot": null,
            })),
        ),
    )
    .await
}

#[tokio::test]
async fn admin_sms_log_records_every_authenticated_ingest() {
    let (app, _state, admin) = app_with_admin().await;
    let (merchant_id, device_key) = merchant_with_device_key(&app, "sms-owner@example.com").await;

    // A non-payment message and a real bKash confirmation with no
    // pending transaction to settle: both are authenticated
    // ingests, so both must be logged.
    let (status, _) = post_sms(&app, &device_key, "Random", "Your OTP is 123456").await;
    assert_eq!(status, StatusCode::ACCEPTED);
    let (status, body) = post_sms(&app, &device_key, "bKash", BKASH_SMS_BODY).await;
    assert_eq!(status, StatusCode::ACCEPTED, "{body}");
    assert_eq!(body["outcome"], json!("unmatched"));

    let (status, body) = send(
        &app,
        request(Method::GET, "/api/v1/admin/sms", Some(&admin), None, None),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["total"], json!(2));
    let items = body["items"].as_array().expect("items");
    // Newest first: the bKash confirmation leads, fully parsed.
    assert_eq!(items[0]["merchant_id"], json!(merchant_id));
    assert_eq!(items[0]["sender"], json!("bKash"));
    assert_eq!(items[0]["gateway"], json!("bkash"));
    assert_eq!(items[0]["amount_minor"], json!(125_000));
    assert_eq!(items[0]["trx_id"], json!("9HX7K2LMNP"));
    assert_eq!(items[0]["balance_minor"], json!(543_050));
    assert_eq!(items[0]["outcome"], json!("unmatched"));
    // The OTP message is not a payment SMS.
    assert_eq!(items[1]["outcome"], json!("not_payment"));
    assert_eq!(items[1]["gateway"], Value::Null);

    // Filters: outcome and merchant.
    let (status, body) = send(
        &app,
        request(
            Method::GET,
            "/api/v1/admin/sms?outcome=not_payment",
            Some(&admin),
            None,
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["total"], json!(1));
    let (status, body) = send(
        &app,
        request(
            Method::GET,
            "/api/v1/admin/sms?merchant_id=mch_nobody",
            Some(&admin),
            None,
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["total"], json!(0));
}

#[tokio::test]
async fn admin_sms_log_cap_trims_oldest_on_ingest() {
    let (app, state, admin) = app_with_admin().await;
    let (_merchant_id, device_key) = merchant_with_device_key(&app, "cap-owner@example.com").await;

    // Fill the log to the cap with seeded entries.
    {
        let mut log = state.sms_log.write().await;
        for n in 0..miraclepay_api::state::SMS_LOG_CAP {
            log.push(SmsLogEntry {
                id: format!("seed_{n}"),
                merchant_id: "mch_seed".to_string(),
                sender: "Seed".to_string(),
                body: "seeded".to_string(),
                gateway: None,
                amount_minor: None,
                trx_id: None,
                balance_minor: None,
                outcome: "unmatched".to_string(),
                received_at: Utc::now(),
            });
        }
    }

    // One more authenticated ingest must push the oldest seed out.
    let (status, _) = post_sms(&app, &device_key, "Random", "Your OTP is 999999").await;
    assert_eq!(status, StatusCode::ACCEPTED);
    assert_eq!(
        state.sms_log.read().await.len(),
        miraclepay_api::state::SMS_LOG_CAP
    );

    let cap = miraclepay_api::state::SMS_LOG_CAP;
    let (status, body) = send(
        &app,
        request(
            Method::GET,
            &format!("/api/v1/admin/sms?limit=1&offset={}", cap - 1),
            Some(&admin),
            None,
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["total"], json!(cap));
    // The oldest remaining entry is seed_1: seed_0 was trimmed.
    assert_eq!(body["items"][0]["id"], json!("seed_1"));
}

// ---------------------------------------------------------------------------
// 3. Attention counters
// ---------------------------------------------------------------------------

#[tokio::test]
async fn admin_stats_includes_attention_counters() {
    let (app, state, admin) = app_with_admin().await;
    seed_platform(&state).await;
    state.kyc_profiles.write().await.insert(
        "mch_a".to_string(),
        KycProfile {
            merchant_id: "mch_a".to_string(),
            business_type: "online_seller".to_string(),
            trade_license_no: None,
            nid_no: "1234567890".to_string(),
            address: "Dhaka".to_string(),
            status: KycStatus::Pending,
            decision_note: None,
            submitted_at: Utc::now(),
            decided_at: None,
        },
    );
    state.disputes.write().await.insert(
        "dsp_1".to_string(),
        Dispute {
            id: "dsp_1".to_string(),
            merchant_id: "mch_a".to_string(),
            transaction_id: "tx_old".to_string(),
            amount: Money::new(125_000, Currency::BDT),
            reason: DisputeReason::Fraudulent,
            status: DisputeStatus::Opened,
            evidence_note: None,
            evidence_files: Vec::new(),
            outcome_note: None,
            opened_at: Utc::now(),
            decided_at: None,
        },
    );
    // A second assessment below the flag threshold must not count.
    state.risk_assessments.write().await.insert(
        "tx_old".to_string(),
        RiskAssessment {
            score: 10,
            level: RiskLevel::Low,
            signals: Vec::new(),
        },
    );
    let mut refunds = state.refunds.write().await;
    for (id, status) in [
        ("rfd_p", RefundStatus::Pending),
        ("rfd_s", RefundStatus::Succeeded),
    ] {
        refunds.insert(
            id.to_string(),
            Refund {
                id: id.to_string(),
                transaction_id: "tx_old".to_string(),
                merchant_id: "mch_a".to_string(),
                amount: Money::new(10_00, Currency::BDT),
                reason: None,
                status,
                provider_refund_id: None,
                created_at: Utc::now(),
            },
        );
    }
    drop(refunds);

    let (status, body) = send(
        &app,
        request(Method::GET, "/api/v1/admin/stats", Some(&admin), None, None),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["pending_kyc_count"], json!(1), "{body}");
    assert_eq!(body["open_disputes_count"], json!(1), "{body}");
    // tx_new scores 72 (flagged); tx_old scores 10 (not flagged).
    assert_eq!(body["fraud_flagged_count"], json!(1), "{body}");
    assert_eq!(body["pending_refunds_count"], json!(1), "{body}");
    // Pre-existing fields are untouched.
    assert_eq!(body["total_users"], json!(1));
    assert_eq!(body["total_merchants"], json!(2));
}

// ---------------------------------------------------------------------------
// 4. Admin disputes list + decide reachability
// ---------------------------------------------------------------------------

#[tokio::test]
async fn admin_disputes_list_filters_and_decide_closes_the_loop() {
    let (app, state, admin) = app_with_admin().await;
    seed_platform(&state).await;
    let mut disputes = state.disputes.write().await;
    for (id, status, hours_ago) in [
        ("dsp_open", DisputeStatus::Opened, 1),
        ("dsp_review", DisputeStatus::UnderReview, 0),
    ] {
        disputes.insert(
            id.to_string(),
            Dispute {
                id: id.to_string(),
                merchant_id: "mch_a".to_string(),
                transaction_id: "tx_old".to_string(),
                amount: Money::new(125_000, Currency::BDT),
                reason: DisputeReason::ProductNotReceived,
                status,
                evidence_note: None,
                evidence_files: Vec::new(),
                outcome_note: None,
                opened_at: Utc::now() - Duration::hours(hours_ago),
                decided_at: None,
            },
        );
    }
    drop(disputes);

    let (status, body) = send(
        &app,
        request(
            Method::GET,
            "/api/v1/admin/disputes",
            Some(&admin),
            None,
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["total"], json!(2));
    assert_eq!(body["items"][0]["id"], json!("dsp_review"), "newest first");
    // DisputeView join fields ride along for the admin table.
    assert_eq!(body["items"][0]["merchant_name"], json!("Alpha Shop"));
    assert_eq!(body["items"][0]["gateway"], json!("bkash"));

    let (status, body) = send(
        &app,
        request(
            Method::GET,
            "/api/v1/admin/disputes?status=opened",
            Some(&admin),
            None,
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["total"], json!(1));
    assert_eq!(body["items"][0]["id"], json!("dsp_open"));

    // The listed dispute is decidable through the existing endpoint.
    let (status, body) = send(
        &app,
        request(
            Method::POST,
            "/api/v1/admin/disputes/dsp_open/decide",
            Some(&admin),
            None,
            Some(json!({ "outcome": "won", "note": "evidence checks out" })),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["status"], json!("won"));

    let (status, body) = send(
        &app,
        request(
            Method::GET,
            "/api/v1/admin/disputes?status=won",
            Some(&admin),
            None,
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["total"], json!(1));
    assert_eq!(body["items"][0]["id"], json!("dsp_open"));
}

// ---------------------------------------------------------------------------
// 5. Gateway summary
// ---------------------------------------------------------------------------

#[tokio::test]
async fn admin_gateways_summary_aggregates_merchant_configs() {
    let (app, state, admin) = app_with_admin().await;
    seed_platform(&state).await;
    let config = |gateway: GatewayId, enabled: bool| GatewayConfig {
        gateway,
        merchant_number: Some("01700000000".to_string()),
        api_key: None,
        api_secret: None,
        extra: json!({}),
        sandbox: false,
        enabled,
        fee_fixed_minor: None,
        fee_percent_bps: None,
        min_amount_minor: None,
        max_amount_minor: None,
    };
    let mut configs = state.gateway_configs.write().await;
    configs.insert(
        "mch_a".to_string(),
        vec![
            config(GatewayId::Bkash, true),
            config(GatewayId::Nagad, false),
        ],
    );
    configs.insert("mch_b".to_string(), vec![config(GatewayId::Bkash, true)]);
    drop(configs);

    let (status, body) = send(
        &app,
        request(
            Method::GET,
            "/api/v1/admin/gateways/summary",
            Some(&admin),
            None,
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let gateways = body["gateways"].as_array().expect("gateways");
    assert_eq!(gateways.len(), 2, "{body}");
    // Sorted by gateway id: bkash before nagad.
    assert_eq!(gateways[0]["gateway"], json!("bkash"));
    assert_eq!(gateways[0]["merchants_configured"], json!(2));
    assert_eq!(gateways[0]["enabled_count"], json!(2));
    assert_eq!(gateways[1]["gateway"], json!("nagad"));
    assert_eq!(gateways[1]["merchants_configured"], json!(1));
    assert_eq!(gateways[1]["enabled_count"], json!(0));
}
