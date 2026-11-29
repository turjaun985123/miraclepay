//! Challenge Wave 8 integration tests: `GET /api/v1/admin/update-check`.
//!
//! The update URL is threaded through `AppState` (like sandbox
//! mode), so these tests point it at an unroutable local address
//! (`127.0.0.1:9`, the discard port — nothing listens there) and
//! assert the graceful 200 shape instead of touching the network
//! or mutating the process environment.

use axum::body::{to_bytes, Body};
use axum::http::{header, Method, Request, StatusCode};
use axum::Router;
use serde_json::{json, Value};
use tower::ServiceExt;

use miraclepay_api::{build_router, AppState};
use miraclepay_domain::password::hash_password;

const TEST_SECRET: &str = "update-check-wave8-test-secret";
const UNROUTABLE_URL: &str = "http://127.0.0.1:9/releases/latest";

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

async fn login(app: &Router, email: &str, password: &str) -> String {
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
    assert_eq!(status, StatusCode::OK, "login {email}: {body}");
    body["token"].as_str().expect("token").to_string()
}

fn app_with_unroutable_update_url() -> AppState {
    AppState::new(TEST_SECRET.to_string()).with_update_url(UNROUTABLE_URL.to_string())
}

#[tokio::test]
async fn update_check_forbids_non_admin() {
    let state = app_with_unroutable_update_url();
    let app = build_router(state);
    // Register + log in a plain merchant user.
    let (status, body) = send(
        &app,
        request(
            Method::POST,
            "/api/v1/auth/register",
            None,
            Some(json!({ "name": "Wave Eight", "email": "merchant8@example.com", "password": "merchantpass123" })),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "register: {body}");
    let token = login(&app, "merchant8@example.com", "merchantpass123").await;

    let (status, _) = send(
        &app,
        request(
            Method::GET,
            "/api/v1/admin/update-check",
            Some(&token),
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn update_check_without_token_is_unauthorized() {
    let app = build_router(app_with_unroutable_update_url());
    let (status, _) = send(
        &app,
        request(Method::GET, "/api/v1/admin/update-check", None, None),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn update_check_fails_gracefully_when_upstream_is_unroutable() {
    let state = app_with_unroutable_update_url();
    state
        .seed_admin("admin8@example.com", hash_password("adminpass123"))
        .await;
    let app = build_router(state);
    let token = login(&app, "admin8@example.com", "adminpass123").await;

    let (status, body) = send(
        &app,
        request(
            Method::GET,
            "/api/v1/admin/update-check",
            Some(&token),
            None,
        ),
    )
    .await;
    // A network problem is a 200 with the documented shape, never a 5xx.
    assert_eq!(status, StatusCode::OK, "update-check: {body}");
    assert_eq!(body["current"], env!("CARGO_PKG_VERSION"));
    assert_eq!(body["latest"], Value::Null);
    assert_eq!(body["update_available"], false);
    assert_eq!(body["error"], "check_failed");

    // Second call is served from the 6h cache with the same shape.
    let (status, cached) = send(
        &app,
        request(
            Method::GET,
            "/api/v1/admin/update-check",
            Some(&token),
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(cached, body);
}
