//! v0.0.8 W5 integration tests: custom domains (tenancy-lite).
//!
//! Two merchants, A and B. A registers `pay-a.example.com`.
//! Under that Host, A's payment-link slug resolves and B's slug
//! 404s — for the public link view, the pay POST, and checkout
//! details. On the default host both resolve exactly as before.
//! Duplicate registration conflicts (409) and invalid hostnames
//! are rejected (400).

use axum::body::{to_bytes, Body};
use axum::http::{header, Method, Request, StatusCode};
use axum::Router;
use serde_json::{json, Value};
use tower::ServiceExt;

use miraclepay_api::{build_router, AppState};

const TEST_SECRET: &str = "custom-domains-test-secret";
const A_DOMAIN: &str = "pay-a.example.com";

fn app() -> Router {
    build_router(AppState::new(TEST_SECRET.to_string()))
}

/// Build one request; `host` becomes the `Host` header when given.
fn request(
    method: Method,
    uri: &str,
    token: Option<&str>,
    host: Option<&str>,
    body: Option<Value>,
) -> Request<Body> {
    let mut builder = Request::builder().method(method).uri(uri);
    if let Some(token) = token {
        builder = builder.header(header::AUTHORIZATION, format!("Bearer {token}"));
    }
    if let Some(host) = host {
        builder = builder.header(header::HOST, host);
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
            Some(json!({"name":"Merchant","email":email,"password":"password123"})),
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

async fn create_merchant(app: &Router, token: &str, name: &str) -> String {
    let (status, body) = send(
        app,
        request(
            Method::POST,
            "/api/v1/merchants",
            Some(token),
            None,
            Some(json!({"business_name":name,"email":"shop@example.com","country":"BD","webhook_url":null})),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "merchant: {body}");
    assert_eq!(body["custom_domain"], Value::Null, "no domain yet: {body}");
    body["id"].as_str().expect("merchant id").to_string()
}

async fn create_link(app: &Router, token: &str, merchant_id: &str, title: &str) -> String {
    let (status, body) = send(
        app,
        request(
            Method::POST,
            "/api/v1/payment-links",
            Some(token),
            None,
            Some(json!({"merchant_id":merchant_id,"title":title,"amount_minor":50_000,"currency":"BDT","collect_phone":false,"collect_email":false})),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "link: {body}");
    body["slug"].as_str().expect("slug").to_string()
}

async fn set_domain(
    app: &Router,
    token: &str,
    merchant_id: &str,
    domain: Value,
) -> (StatusCode, Value) {
    send(
        app,
        request(
            Method::PUT,
            &format!("/api/v1/merchants/{merchant_id}/custom-domain"),
            Some(token),
            None,
            Some(json!({"custom_domain": domain})),
        ),
    )
    .await
}

async fn public_get(app: &Router, slug: &str, host: Option<&str>) -> (StatusCode, Value) {
    send(
        app,
        request(
            Method::GET,
            &format!("/api/v1/payment-links/public/{slug}"),
            None,
            host,
            None,
        ),
    )
    .await
}

async fn public_pay(app: &Router, slug: &str, host: Option<&str>) -> (StatusCode, Value) {
    send(
        app,
        request(
            Method::POST,
            &format!("/api/v1/payment-links/public/{slug}/pay"),
            None,
            host,
            Some(json!({"gateway":"bkash"})),
        ),
    )
    .await
}

/// (token_a, merchant_a, slug_a, token_b, merchant_b, slug_b)
async fn setup_two_merchants(app: &Router) -> (String, String, String, String, String, String) {
    let token_a = register_and_login(app, "a@example.com").await;
    let merchant_a = create_merchant(app, &token_a, "Shop A").await;
    let slug_a = create_link(app, &token_a, &merchant_a, "Widget A").await;
    let token_b = register_and_login(app, "b@example.com").await;
    let merchant_b = create_merchant(app, &token_b, "Shop B").await;
    let slug_b = create_link(app, &token_b, &merchant_b, "Widget B").await;
    (token_a, merchant_a, slug_a, token_b, merchant_b, slug_b)
}

#[tokio::test]
async fn custom_domain_scopes_public_link_resolution() {
    let app = app();
    let (token_a, merchant_a, slug_a, _token_b, _merchant_b, slug_b) =
        setup_two_merchants(&app).await;

    // A registers the domain (mixed case + port-free input is
    // normalised to lower-case).
    let (status, body) = set_domain(&app, &token_a, &merchant_a, json!("Pay-A.Example.COM")).await;
    assert_eq!(status, StatusCode::OK, "register domain: {body}");
    assert_eq!(body["custom_domain"], json!(A_DOMAIN));

    // Under A's domain: A's slug resolves, B's slug 404s.
    let (status, body) = public_get(&app, &slug_a, Some(A_DOMAIN)).await;
    assert_eq!(status, StatusCode::OK, "A slug under A domain: {body}");
    assert_eq!(body["merchant_name"], json!("Shop A"));
    let (status, _) = public_get(&app, &slug_b, Some(A_DOMAIN)).await;
    assert_eq!(
        status,
        StatusCode::NOT_FOUND,
        "B slug under A domain must 404"
    );

    // Paying through B's slug under A's domain also 404s, and
    // paying through A's slug works.
    let (status, _) = public_pay(&app, &slug_b, Some(A_DOMAIN)).await;
    assert_eq!(
        status,
        StatusCode::NOT_FOUND,
        "B pay under A domain must 404"
    );
    let (status, body) = public_pay(&app, &slug_a, Some(A_DOMAIN)).await;
    assert_eq!(status, StatusCode::CREATED, "A pay under A domain: {body}");

    // On the default host both slugs resolve exactly as before.
    for slug in [&slug_a, &slug_b] {
        let (status, _) = public_get(&app, slug, None).await;
        assert_eq!(status, StatusCode::OK, "{slug} on default host");
        let (status, _) = public_get(&app, slug, Some("localhost:8080")).await;
        assert_eq!(status, StatusCode::OK, "{slug} on localhost host");
    }
}

#[tokio::test]
async fn custom_domain_scopes_checkout_details() {
    let app = app();
    let (token_a, merchant_a, slug_a, _token_b, _merchant_b, slug_b) =
        setup_two_merchants(&app).await;
    let (status, _) = set_domain(&app, &token_a, &merchant_a, json!(A_DOMAIN)).await;
    assert_eq!(status, StatusCode::OK);

    // One transaction per merchant, created on the default host.
    let (_, body) = public_pay(&app, &slug_a, None).await;
    let tx_a = body["transaction_id"].as_str().expect("tx a").to_string();
    let (_, body) = public_pay(&app, &slug_b, None).await;
    let tx_b = body["transaction_id"].as_str().expect("tx b").to_string();

    let checkout = |tx: String, host: Option<&'static str>| {
        let app = app.clone();
        async move {
            send(
                &app,
                request(
                    Method::GET,
                    &format!("/api/v1/checkout/{tx}"),
                    None,
                    host,
                    None,
                ),
            )
            .await
        }
    };

    // Under A's domain: A's checkout resolves, B's 404s.
    assert_eq!(
        checkout(tx_a.clone(), Some(A_DOMAIN)).await.0,
        StatusCode::OK
    );
    assert_eq!(
        checkout(tx_b.clone(), Some(A_DOMAIN)).await.0,
        StatusCode::NOT_FOUND,
        "B checkout under A domain must 404"
    );
    // Default host: both resolve.
    assert_eq!(checkout(tx_a, None).await.0, StatusCode::OK);
    assert_eq!(checkout(tx_b, None).await.0, StatusCode::OK);
}

#[tokio::test]
async fn duplicate_and_invalid_domains_are_rejected() {
    let app = app();
    let (token_a, merchant_a, _slug_a, token_b, merchant_b, _slug_b) =
        setup_two_merchants(&app).await;

    let (status, _) = set_domain(&app, &token_a, &merchant_a, json!(A_DOMAIN)).await;
    assert_eq!(status, StatusCode::OK);

    // Duplicate registration by another merchant → 409.
    let (status, body) = set_domain(&app, &token_b, &merchant_b, json!(A_DOMAIN)).await;
    assert_eq!(status, StatusCode::CONFLICT, "duplicate domain: {body}");

    // Re-registering your own domain is idempotent.
    let (status, _) = set_domain(&app, &token_a, &merchant_a, json!(A_DOMAIN)).await;
    assert_eq!(status, StatusCode::OK);

    // A non-owner cannot touch A's domain → 404.
    let (status, _) = set_domain(&app, &token_b, &merchant_a, json!("other.example.com")).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // Invalid hostnames → 400.
    for bad in [
        "not a hostname",
        "https://pay.example.com",
        "pay.example.com:8443",
        "*.example.com",
        "localhost",
        "pay_shop.example.com",
        "192.168.0.1",
    ] {
        let (status, body) = set_domain(&app, &token_b, &merchant_b, json!(bad)).await;
        assert_eq!(
            status,
            StatusCode::BAD_REQUEST,
            "{bad:?} must be 400: {body}"
        );
    }

    // Clearing A's domain un-scopes the host again.
    let (status, body) = set_domain(&app, &token_a, &merchant_a, Value::Null).await;
    assert_eq!(status, StatusCode::OK, "clear domain: {body}");
    assert_eq!(body["custom_domain"], Value::Null);
}
