//! Provider webhook / callback receivers (Waves 80–82).
//!
//! These are the inbound endpoints providers call — distinct from
//! the merchant webhook *management* API in `handlers::webhooks`:
//!
//! - `POST /api/v1/webhooks/stripe` (W80) — Stripe events, verified
//!   with the `Stripe-Signature` HMAC scheme against
//!   `STRIPE_WEBHOOK_SECRET`. Without the secret the endpoint
//!   answers 503: an unverifiable webhook must never settle money.
//! - `POST /api/v1/webhooks/paypal` (W81) — PayPal events, verified
//!   through PayPal's `verify-webhook-signature` API (needs
//!   `PAYPAL_CLIENT_ID` / `PAYPAL_CLIENT_SECRET` /
//!   `PAYPAL_WEBHOOK_ID`); unconfigured → 503.
//! - `POST /api/v1/callbacks/bkash` (W82) — bKash tokenized
//!   callback. On a success callback with bKash credentials
//!   configured, the payment is *executed* against bKash and only
//!   an execute verdict of `Completed` settles the transaction.
//!   Without credentials the callback is recorded and answered
//!   `verified: false` — accepted, never settled on trust.
//! - `POST /api/v1/webhooks/razorpay` (Challenge Wave 5) —
//!   Razorpay events, verified with the `X-Razorpay-Signature`
//!   HMAC of the raw body against `RAZORPAY_WEBHOOK_SECRET`;
//!   unconfigured → 503, bad signature → 400, nothing settles.
//! - `POST /api/v1/webhooks/sslcommerz` (Challenge Wave 5) —
//!   SSLCommerz IPN. The IPN is re-validated server-to-server via
//!   the validation API and settles only on a `VALID` /
//!   `VALIDATED` verdict with matching `tran_id` + amount;
//!   anything else is recorded with `verified: false`.
//! - `POST /api/v1/webhooks/aamarpay` (v0.0.8 W1) — aamarPay IPN.
//!   Same rule as SSLCommerz: re-validated server-to-server via
//!   aamarPay's transaction-check API and settles only on a
//!   `Successful` verdict with matching transaction id + amount.
//! - `POST /api/v1/webhooks/paytm` (v0.0.8 W1) — Paytm callback,
//!   verified with Paytm's documented checksum (SHA-256 + salt,
//!   AES-128-CBC encrypted with the merchant key); unconfigured
//!   → 503, bad checksum → 400, nothing settles.
//! - `POST /api/v1/webhooks/phonepe` (v0.0.8 W1) — PhonePe
//!   callback, verified with the X-VERIFY style SHA-256 checksum
//!   (`sha256(payload + salt)` + `###` + salt index); same
//!   503 / 400 / settle / idempotent semantics.
//! - `POST /api/v1/webhooks/binancepay` (v0.0.9 Wave C) — Binance
//!   Pay webhook, verified with the `BinancePay-Signature`
//!   HMAC-SHA512 scheme AND re-validated server-to-server through
//!   the order-query API before settling; unconfigured → 503, bad
//!   signature → 400, nothing settles.
//!
//! Nagad has no receiver here on purpose: Nagad exposes no
//! provider-initiated push/IPN channel for this integration class
//! — completion proof is the merchant-side verify API
//! (`transport::nagad_verify_payment`) plus SMS verification,
//! both already implemented (see docs/piprapay-comparison.md §9).
//!
//! Settlement mirrors the SMS path: status → Completed,
//! `provider_trx_id` recorded, audit entry + `payment.completed`
//! merchant webhook emitted.

use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::IntoResponse;
use axum::Json;
use chrono::Utc;
use hmac::{Hmac, Mac};
use serde_json::{json, Value};
use sha2::Sha256;

use miraclepay_domain::transaction::TxStatus;

use crate::dto::{ApiError, ApiJson};
use crate::state::AppState;

type HmacSha256 = Hmac<Sha256>;

/// Verify a Stripe `Stripe-Signature` header:
/// `t=<unix>,v1=<hex hmac-sha256 of "{t}.{body}">`, with a
/// 300-second tolerance window (Stripe's own recommendation).
/// Pure function of (secret, header, body, now) — unit-tested.
pub fn verify_stripe_signature(
    secret: &str,
    header: &str,
    body: &str,
    now_unix: i64,
) -> Result<(), ApiError> {
    let mut timestamp: Option<i64> = None;
    let mut signatures: Vec<String> = Vec::new();
    for part in header.split(',') {
        let part = part.trim();
        if let Some(v) = part.strip_prefix("t=") {
            timestamp = v.parse().ok();
        } else if let Some(v) = part.strip_prefix("v1=") {
            signatures.push(v.to_string());
        }
    }
    let timestamp = timestamp
        .ok_or_else(|| ApiError::BadRequest("stripe signature: missing timestamp".to_string()))?;
    if (now_unix - timestamp).abs() > 300 {
        return Err(ApiError::BadRequest(
            "stripe signature: timestamp outside tolerance".to_string(),
        ));
    }
    let mut mac = HmacSha256::new_from_slice(secret.as_bytes())
        .map_err(|_| ApiError::Internal("stripe signature: bad secret".to_string()))?;
    mac.update(format!("{timestamp}.{body}").as_bytes());
    let expected = mac.finalize().into_bytes();
    let matched = signatures.iter().any(|sig| {
        let Ok(bytes) = hex_decode(sig) else {
            return false;
        };
        // Constant-time comparison via the MAC verifier on a
        // re-keyed instance is overkill; compare with a
        // length-checked XOR fold.
        bytes.len() == expected.len()
            && bytes
                .iter()
                .zip(expected.iter())
                .fold(0u8, |acc, (a, b)| acc | (a ^ b))
                == 0
    });
    if matched {
        Ok(())
    } else {
        Err(ApiError::Unauthorized)
    }
}

fn hex_decode(s: &str) -> Result<Vec<u8>, ()> {
    if !s.len().is_multiple_of(2) {
        return Err(());
    }
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).map_err(|_| ()))
        .collect()
}

/// Settle the open transaction identified by `reference` (matches
/// the transaction `reference`, its id, or an existing provider
/// trx id). Returns the settled transaction id, or `None` when no
/// open transaction matches (already settled counts as matched —
/// providers retry, and a duplicate completion is a no-op success).
pub async fn settle_by_reference(
    state: &AppState,
    reference: &str,
    provider_trx_id: Option<String>,
) -> Option<String> {
    let mut transactions = state.transactions.write().await;
    let tx = transactions.values_mut().find(|tx| {
        tx.reference.as_deref() == Some(reference)
            || tx.id == reference
            || tx.provider_trx_id.as_deref() == Some(reference)
    })?;
    if tx.status == TxStatus::Completed {
        return Some(tx.id.clone());
    }
    if tx.status != TxStatus::Pending && tx.status != TxStatus::Processing {
        return None;
    }
    tx.status = TxStatus::Completed;
    if provider_trx_id.is_some() {
        tx.provider_trx_id = provider_trx_id;
    }
    tx.updated_at = Utc::now();
    let settled = tx.clone();
    drop(transactions);
    state.audit(
        None,
        Some(settled.merchant_id.clone()),
        "payment.completed.provider_webhook",
        "transaction",
        Some(settled.id.clone()),
    );
    // v0.0.4 Stream D (site S3): the merchant's opted-in webhook
    // transformer runs over the payload before the event is
    // stored (bounded, original kept on any failure), and
    // notification plugins are told about the completion
    // (fire-and-forget). The already-Completed early return above
    // is the dedupe: a duplicate provider webhook fires neither.
    let payload = crate::plugins::apply_webhook_transformer(
        state,
        &settled.merchant_id,
        "payment.completed",
        crate::state::AppState::tx_webhook_payload(&settled, json!({})),
    )
    .await;
    let event_id = miraclepay_domain::ids::webhook_event_id();
    state
        .record_webhook_event(miraclepay_domain::webhook::WebhookEvent {
            id: event_id.clone(),
            merchant_id: settled.merchant_id.clone(),
            event_type: "payment.completed".to_string(),
            payload,
            created_at: Utc::now(),
        })
        .await;
    crate::plugins::dispatch_notification(
        state,
        crate::plugins::notification_arg("payment.completed", &event_id, &settled, None),
    )
    .await;
    // v0.0.9 Wave B: merchant email + inbox, honouring toggles.
    crate::notify::queue_payment_completed(state, &settled).await;
    Some(settled.id)
}

/// `POST /api/v1/webhooks/stripe` (Wave 80).
pub async fn stripe_webhook(
    State(state): State<AppState>,
    headers: HeaderMap,
    body: String,
) -> Result<impl IntoResponse, ApiError> {
    let secret = std::env::var("STRIPE_WEBHOOK_SECRET").unwrap_or_default();
    if secret.trim().is_empty() {
        return Ok((
            StatusCode::SERVICE_UNAVAILABLE,
            Json(json!({"error": "stripe webhook not configured (STRIPE_WEBHOOK_SECRET)"})),
        ));
    }
    let signature = headers
        .get("stripe-signature")
        .and_then(|v| v.to_str().ok())
        .ok_or(ApiError::Unauthorized)?;
    verify_stripe_signature(&secret, signature, &body, Utc::now().timestamp())?;
    let event: Value = serde_json::from_str(&body)
        .map_err(|_| ApiError::BadRequest("stripe webhook: invalid JSON".to_string()))?;
    let mut settled = None;
    // v0.0.9 Wave A: provider failure/expiry signals transition
    // the payment and emit payment.failed / payment.expired.
    match event["type"].as_str() {
        Some("payment_intent.payment_failed") | Some("checkout.session.expired") => {
            let object = &event["data"]["object"];
            let reference = object["client_reference_id"]
                .as_str()
                .or_else(|| object["metadata"]["reference"].as_str())
                .or_else(|| object["id"].as_str());
            if let Some(reference) = reference {
                let to = if event["type"] == "checkout.session.expired" {
                    TxStatus::Expired
                } else {
                    TxStatus::Failed
                };
                if let Some(tx_id) = find_open_by_reference(&state, reference).await {
                    state
                        .transition_payment_terminal(&tx_id, to, "provider_reported")
                        .await;
                }
            }
        }
        _ => {}
    }
    if event["type"] == "checkout.session.completed" {
        let object = &event["data"]["object"];
        let reference = object["client_reference_id"]
            .as_str()
            .or_else(|| object["metadata"]["reference"].as_str());
        if let Some(reference) = reference {
            settled = settle_by_reference(
                &state,
                reference,
                object["payment_intent"].as_str().map(str::to_string),
            )
            .await;
        }
    }
    Ok((
        StatusCode::OK,
        Json(json!({"received": true, "settled": settled})),
    ))
}

/// Verify a Razorpay `X-Razorpay-Signature` header: the hex
/// HMAC-SHA256 of the *raw* request body, keyed with the webhook
/// secret. Pure function — unit-tested.
pub fn verify_razorpay_signature(secret: &str, body: &str, signature_hex: &str) -> bool {
    let Ok(mut mac) = HmacSha256::new_from_slice(secret.as_bytes()) else {
        return false;
    };
    mac.update(body.as_bytes());
    let expected = mac.finalize().into_bytes();
    let Ok(bytes) = hex_decode(signature_hex.trim()) else {
        return false;
    };
    bytes.len() == expected.len()
        && bytes
            .iter()
            .zip(expected.iter())
            .fold(0u8, |acc, (a, b)| acc | (a ^ b))
            == 0
}

/// `POST /api/v1/webhooks/razorpay` (Challenge Wave 5).
///
/// Razorpay signs the raw body with `RAZORPAY_WEBHOOK_SECRET`;
/// without the secret the endpoint answers 503 (mirror of the
/// Stripe receiver: an unverifiable webhook must never settle
/// money), and a bad signature answers 400 and settles nothing.
/// On `payment.captured` / `payment_link.paid` events the open
/// transaction is settled by provider reference through the same
/// idempotent path as every other receiver.
pub async fn razorpay_webhook(
    State(state): State<AppState>,
    headers: HeaderMap,
    body: String,
) -> Result<impl IntoResponse, ApiError> {
    let secret = std::env::var("RAZORPAY_WEBHOOK_SECRET").unwrap_or_default();
    if secret.trim().is_empty() {
        return Ok((
            StatusCode::SERVICE_UNAVAILABLE,
            Json(json!({"error": "razorpay webhook not configured (RAZORPAY_WEBHOOK_SECRET)"})),
        ));
    }
    let signature = headers
        .get("x-razorpay-signature")
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default();
    if !verify_razorpay_signature(&secret, &body, signature) {
        return Ok((
            StatusCode::BAD_REQUEST,
            Json(json!({"error": "razorpay webhook: invalid signature"})),
        ));
    }
    let event: Value = serde_json::from_str(&body)
        .map_err(|_| ApiError::BadRequest("razorpay webhook: invalid JSON".to_string()))?;
    let mut settled = None;
    match event["event"].as_str() {
        Some("payment.captured") => {
            let entity = &event["payload"]["payment"]["entity"];
            let reference = entity["notes"]["reference"]
                .as_str()
                .or_else(|| entity["order_id"].as_str())
                .or_else(|| entity["id"].as_str());
            if let Some(reference) = reference {
                settled = settle_by_reference(
                    &state,
                    reference,
                    entity["id"].as_str().map(str::to_string),
                )
                .await;
            }
        }
        Some("payment_link.paid") => {
            let link = &event["payload"]["payment_link"]["entity"];
            let payment = &event["payload"]["payment"]["entity"];
            let reference = link["reference_id"]
                .as_str()
                .or_else(|| payment["order_id"].as_str())
                .or_else(|| payment["id"].as_str());
            if let Some(reference) = reference {
                settled = settle_by_reference(
                    &state,
                    reference,
                    payment["id"].as_str().map(str::to_string),
                )
                .await;
            }
        }
        Some("payment.failed") => {
            // v0.0.9 Wave A: provider-reported failure.
            let entity = &event["payload"]["payment"]["entity"];
            let reference = entity["notes"]["reference"]
                .as_str()
                .or_else(|| entity["order_id"].as_str())
                .or_else(|| entity["id"].as_str());
            if let Some(reference) = reference {
                if let Some(tx_id) = find_open_by_reference(&state, reference).await {
                    state
                        .transition_payment_terminal(&tx_id, TxStatus::Failed, "provider_reported")
                        .await;
                }
            }
        }
        _ => {}
    }
    Ok((
        StatusCode::OK,
        Json(json!({"received": true, "settled": settled})),
    ))
}

/// Find an open (Pending/Processing) transaction id by reference /
/// id / provider trx id — the lookup half of `settle_by_reference`
/// for failure-class transitions (v0.0.9 Wave A).
pub async fn find_open_by_reference(state: &AppState, reference: &str) -> Option<String> {
    state
        .transactions
        .read()
        .await
        .values()
        .find(|tx| {
            (tx.reference.as_deref() == Some(reference)
                || tx.id == reference
                || tx.provider_trx_id.as_deref() == Some(reference))
                && matches!(tx.status, TxStatus::Pending | TxStatus::Processing)
        })
        .map(|tx| tx.id.clone())
}

/// Parse an `application/x-www-form-urlencoded` body into
/// (name, value) pairs, percent-decoding values and treating `+`
/// as a space, per the form-encoding rules. Pairs without an `=`
/// get an empty value.
pub fn parse_form_body(body: &str) -> Vec<(String, String)> {
    body.split('&')
        .filter(|pair| !pair.is_empty())
        .map(|pair| {
            let (name, value) = pair.split_once('=').unwrap_or((pair, ""));
            (percent_decode(name), percent_decode(value))
        })
        .collect()
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'%' if i + 2 < bytes.len() => {
                let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or("");
                match u8::from_str_radix(hex, 16) {
                    Ok(byte) => {
                        out.push(byte);
                        i += 3;
                    }
                    Err(_) => {
                        out.push(bytes[i]);
                        i += 1;
                    }
                }
            }
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            byte => {
                out.push(byte);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The SSLCommerz settle decision (Challenge Wave 5): the
/// server-to-server validation verdict must carry an explicit
/// `VALID` / `VALIDATED` status, the same `tran_id` as the IPN,
/// and an amount equal to the transaction's expected amount.
/// Anything else settles nothing.
pub fn sslcommerz_settle_decision(
    verdict: &Value,
    expected_tran_id: &str,
    expected_amount_minor: i64,
) -> bool {
    let status = verdict["status"].as_str().unwrap_or_default();
    if status != "VALID" && status != "VALIDATED" {
        return false;
    }
    if verdict["tran_id"].as_str() != Some(expected_tran_id) {
        return false;
    }
    let amount = verdict["amount"].as_str().unwrap_or_default();
    miraclepay_sms_verify::parser::parse_amount_str(amount) == Some(expected_amount_minor)
}

/// `POST /api/v1/webhooks/sslcommerz` (Challenge Wave 5) — the
/// SSLCommerz IPN receiver.
///
/// The IPN itself is never trusted: the payment is re-validated
/// server-to-server through SSLCommerz's validation API
/// (`val_id` + store credentials from `SSLCOMMERZ_STORE_ID` /
/// `SSLCOMMERZ_STORE_PASSWORD`, sandbox host unless
/// `SSLCOMMERZ_SANDBOX=0`), and settlement happens only when
/// [`sslcommerz_settle_decision`] approves the verdict against
/// the open transaction's reference and amount. Without
/// credentials the IPN is recorded and answered
/// `verified: false` — accepted, never settled on trust (the
/// bKash callback's honesty rule).
pub async fn sslcommerz_ipn(
    State(state): State<AppState>,
    body: String,
) -> Result<impl IntoResponse, ApiError> {
    use miraclepay_gateways::transport as gateway_transport;

    let fields = parse_form_body(&body);
    let field = |name: &str| {
        fields
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
            .unwrap_or_default()
    };
    let tran_id = field("tran_id").to_string();
    let val_id = field("val_id").to_string();
    let ipn_status = field("status").to_string();

    let not_settled = |reason: String| {
        Ok((
            StatusCode::ACCEPTED,
            Json(json!({"accepted": true, "verified": false, "reason": reason})),
        ))
    };

    if ipn_status != "VALID" && ipn_status != "VALIDATED" {
        return not_settled(format!("ipn status: {ipn_status}"));
    }
    if tran_id.is_empty() || val_id.is_empty() {
        return not_settled("ipn missing tran_id or val_id".to_string());
    }

    // The open transaction this IPN claims to pay, and the amount
    // it must match. No open transaction → nothing to settle.
    let expected = {
        let transactions = state.transactions.read().await;
        transactions
            .values()
            .find(|tx| {
                tx.reference.as_deref() == Some(tran_id.as_str())
                    || tx.id == tran_id
                    || tx.provider_trx_id.as_deref() == Some(tran_id.as_str())
            })
            .filter(|tx| tx.status == TxStatus::Pending || tx.status == TxStatus::Processing)
            .map(|tx| tx.amount.amount_minor)
    };
    let Some(expected_amount_minor) = expected else {
        return not_settled("no open transaction matches tran_id".to_string());
    };

    let config = gateway_transport::SslcommerzConfig::from_env();
    let Ok(config) = config else {
        state.audit(
            None,
            None,
            "payment.sslcommerz_ipn_unverified",
            "transaction",
            Some(tran_id.clone()),
        );
        return not_settled("sslcommerz credentials not configured; not settled".to_string());
    };
    let verdict = tokio::task::spawn_blocking(move || {
        let transport = gateway_transport::ReqwestTransport::new()?;
        gateway_transport::sslcommerz_validate(&transport, &config, &val_id)
    })
    .await
    .map_err(|_| ApiError::Internal("sslcommerz validate task failed".to_string()))?
    .map_err(|e| ApiError::BadRequest(format!("sslcommerz validate: {e}")))?;

    if sslcommerz_settle_decision(&verdict, &tran_id, expected_amount_minor) {
        let settled = settle_by_reference(
            &state,
            &tran_id,
            verdict["bank_tran_id"]
                .as_str()
                .or_else(|| verdict["val_id"].as_str())
                .map(str::to_string),
        )
        .await;
        return Ok((
            StatusCode::OK,
            Json(json!({"accepted": true, "verified": true, "settled": settled})),
        ));
    }
    not_settled(format!(
        "validation verdict: status {} / tran_id {} / amount {}",
        verdict["status"], verdict["tran_id"], verdict["amount"]
    ))
}

/// Settle by reference only when the provider-reported amount
/// (minor units) equals the transaction's expected amount
/// (v0.0.8 W1). An already-Completed transaction reports its id
/// again (idempotent provider retries); a mismatched amount or a
/// non-open transaction settles nothing.
pub async fn settle_by_reference_amount_checked(
    state: &AppState,
    reference: &str,
    provider_amount_minor: i64,
    provider_trx_id: Option<String>,
) -> Option<String> {
    {
        let transactions = state.transactions.read().await;
        let tx = transactions.values().find(|tx| {
            tx.reference.as_deref() == Some(reference)
                || tx.id == reference
                || tx.provider_trx_id.as_deref() == Some(reference)
        })?;
        if tx.status == TxStatus::Completed {
            return Some(tx.id.clone());
        }
        if tx.amount.amount_minor != provider_amount_minor {
            return None;
        }
    }
    settle_by_reference(state, reference, provider_trx_id).await
}

/// The expected amount + merchant for the transaction a provider
/// callback claims to pay, when an open (or already Completed)
/// transaction matches `reference`.
async fn lookup_callback_transaction(
    state: &AppState,
    reference: &str,
) -> Option<(String, i64, bool)> {
    let transactions = state.transactions.read().await;
    transactions
        .values()
        .find(|tx| {
            tx.reference.as_deref() == Some(reference)
                || tx.id == reference
                || tx.provider_trx_id.as_deref() == Some(reference)
        })
        .map(|tx| {
            (
                tx.merchant_id.clone(),
                tx.amount.amount_minor,
                tx.status == TxStatus::Completed,
            )
        })
}

/// Resolve a gateway secret for a callback: the merchant's stored
/// gateway config for the transaction's merchant wins (`api_secret`
/// field, plus an optional `extra` string field); the environment
/// variable is the deployment-level fallback (the Razorpay /
/// SSLCommerz receiver pattern).
async fn gateway_secret_for(
    state: &AppState,
    merchant_id: &str,
    gateway: miraclepay_gateways::types::GatewayId,
    extra_field: Option<&str>,
    env_name: &str,
) -> Option<String> {
    {
        let configs = state.gateway_configs.read().await;
        if let Some(list) = configs.get(merchant_id) {
            if let Some(config) = list
                .iter()
                .rev()
                .find(|c| c.gateway == gateway && c.enabled)
            {
                let value = match extra_field {
                    Some(field) => config
                        .extra
                        .get(field)
                        .and_then(|v| v.as_str())
                        .map(str::to_string)
                        .or_else(|| config.api_secret.clone()),
                    None => config.api_secret.clone(),
                };
                if let Some(value) = value.filter(|v| !v.trim().is_empty()) {
                    return Some(value);
                }
            }
        }
    }
    std::env::var(env_name)
        .ok()
        .filter(|v| !v.trim().is_empty())
}

// ---------------------------------------------------------------------
// aamarPay IPN (v0.0.8 W1)
// ---------------------------------------------------------------------

/// The aamarPay settle decision: the server-to-server
/// transaction-check verdict must carry an explicit `Successful`
/// pay status, the same transaction id as the IPN, and an amount
/// equal to the transaction's expected amount. Anything else
/// settles nothing. Pure function — unit-tested.
pub fn aamarpay_settle_decision(
    verdict: &Value,
    expected_tran_id: &str,
    expected_amount_minor: i64,
) -> bool {
    if verdict["pay_status"].as_str() != Some("Successful") {
        return false;
    }
    let verdict_tran = verdict["mer_txnid"]
        .as_str()
        .or_else(|| verdict["tran_id"].as_str());
    if verdict_tran != Some(expected_tran_id) {
        return false;
    }
    let amount = verdict["amount"].as_str().unwrap_or_default();
    miraclepay_sms_verify::parser::parse_amount_str(amount) == Some(expected_amount_minor)
}

/// Validate an aamarPay payment through the (mockable) transport
/// and apply [`aamarpay_settle_decision`]. Split out of the HTTP
/// handler so tests can drive every branch with a scripted
/// transport — no network, ever.
pub fn aamarpay_validate_and_decide<T: miraclepay_gateways::transport::HttpTransport>(
    transport: &T,
    config: &miraclepay_gateways::transport::AamarpayConfig,
    tran_id: &str,
    expected_amount_minor: i64,
) -> Result<bool, miraclepay_gateways::types::GatewayError> {
    let verdict = miraclepay_gateways::transport::aamarpay_validate(transport, config, tran_id)?;
    Ok(aamarpay_settle_decision(
        &verdict,
        tran_id,
        expected_amount_minor,
    ))
}

/// `POST /api/v1/webhooks/aamarpay` (v0.0.8 W1) — the aamarPay
/// IPN receiver.
///
/// The IPN itself is never trusted: the payment is re-validated
/// server-to-server through aamarPay's transaction-check API
/// (`AAMARPAY_STORE_ID` / `AAMARPAY_SIGNATURE_KEY`, sandbox host
/// unless `AAMARPAY_SANDBOX=0`, `AAMARPAY_API_BASE` override),
/// and settlement happens only when
/// [`aamarpay_settle_decision`] approves the verdict against the
/// open transaction's reference and amount. Without credentials
/// the IPN is recorded and answered `verified: false` — accepted,
/// never settled on trust (the SSLCommerz / bKash honesty rule).
/// A duplicate IPN for an already-Completed transaction is a
/// no-op success.
pub async fn aamarpay_ipn(
    State(state): State<AppState>,
    body: String,
) -> Result<impl IntoResponse, ApiError> {
    use miraclepay_gateways::transport as gateway_transport;

    // aamarPay posts form-encoded; accept a JSON body too so the
    // receiver is testable with the same tooling as the others.
    let fields: Vec<(String, String)> = if body.trim_start().starts_with('{') {
        let value: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
        value
            .as_object()
            .map(|map| {
                map.iter()
                    .map(|(k, v)| {
                        (
                            k.clone(),
                            v.as_str()
                                .map(str::to_string)
                                .unwrap_or_else(|| v.to_string()),
                        )
                    })
                    .collect()
            })
            .unwrap_or_default()
    } else {
        parse_form_body(&body)
    };
    let field = |name: &str| {
        fields
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
            .unwrap_or_default()
    };
    let tran_id = {
        let mer = field("mer_txnid");
        if mer.is_empty() {
            field("tran_id").to_string()
        } else {
            mer.to_string()
        }
    };
    let pay_status = field("pay_status").to_string();

    let not_settled = |reason: String| {
        Ok((
            StatusCode::ACCEPTED,
            Json(json!({"accepted": true, "verified": false, "reason": reason})),
        ))
    };

    if pay_status != "Successful" {
        return not_settled(format!("ipn pay_status: {pay_status}"));
    }
    if tran_id.is_empty() {
        return not_settled("ipn missing mer_txnid/tran_id".to_string());
    }

    let Some((_, expected_amount_minor, already_completed)) =
        lookup_callback_transaction(&state, &tran_id).await
    else {
        return not_settled("no transaction matches tran_id".to_string());
    };
    if already_completed {
        // Idempotent duplicate: already settled, nothing re-fires.
        let settled = settle_by_reference(&state, &tran_id, None).await;
        return Ok((
            StatusCode::OK,
            Json(json!({"accepted": true, "verified": true, "settled": settled})),
        ));
    }

    let config = gateway_transport::AamarpayConfig::from_env();
    let Ok(config) = config else {
        state.audit(
            None,
            None,
            "payment.aamarpay_ipn_unverified",
            "transaction",
            Some(tran_id.clone()),
        );
        return not_settled("aamarpay credentials not configured; not settled".to_string());
    };
    let validate_tran_id = tran_id.clone();
    let verdict = tokio::task::spawn_blocking(move || {
        let transport = gateway_transport::ReqwestTransport::new()?;
        gateway_transport::aamarpay_validate(&transport, &config, &validate_tran_id)
    })
    .await
    .map_err(|_| ApiError::Internal("aamarpay validate task failed".to_string()))?
    .map_err(|e| ApiError::BadRequest(format!("aamarpay validate: {e}")))?;

    if aamarpay_settle_decision(&verdict, &tran_id, expected_amount_minor) {
        let settled = settle_by_reference(
            &state,
            &tran_id,
            verdict["pg_txnid"]
                .as_str()
                .or_else(|| verdict["aamarpay_tran_id"].as_str())
                .map(str::to_string),
        )
        .await;
        return Ok((
            StatusCode::OK,
            Json(json!({"accepted": true, "verified": true, "settled": settled})),
        ));
    }
    not_settled(format!(
        "validation verdict: pay_status {} / tran {} / amount {}",
        verdict["pay_status"], verdict["mer_txnid"], verdict["amount"]
    ))
}

// ---------------------------------------------------------------------
// Paytm callback (v0.0.8 W1)
// ---------------------------------------------------------------------

/// Paytm's fixed AES IV for the checksum scheme (documented by
/// Paytm; it is a protocol constant, not a secret).
const PAYTM_IV: &[u8; 16] = b"@@@@&&&&####$$$$";

/// The string Paytm signs: parameter values in key-sorted order
/// joined with `|`, excluding `CHECKSUMHASH` itself. Pure
/// function — unit-tested.
pub fn paytm_param_string(params: &[(String, String)]) -> String {
    let mut sorted: Vec<&(String, String)> =
        params.iter().filter(|(k, _)| k != "CHECKSUMHASH").collect();
    sorted.sort_by(|a, b| a.0.cmp(&b.0));
    sorted
        .iter()
        .map(|(_, v)| {
            if v.eq_ignore_ascii_case("null") {
                ""
            } else {
                v.as_str()
            }
        })
        .collect::<Vec<_>>()
        .join("|")
}

fn paytm_checksum_hash(param_string: &str, salt: &str) -> String {
    use sha2::Digest;
    let digest = sha2::Sha256::digest(format!("{param_string}|{salt}").as_bytes());
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

/// Generate a Paytm checksum for `params` with an explicit salt
/// (Paytm uses a random 4-character salt; tests pass a fixed one
/// for determinism). Returns `None` when the merchant key is not
/// exactly 16 bytes — Paytm merchant keys are AES-128 keys.
pub fn generate_paytm_checksum(
    params: &[(String, String)],
    merchant_key: &str,
    salt: &str,
) -> Option<String> {
    use aes::cipher::{block_padding::Pkcs7, BlockEncryptMut, KeyIvInit};
    use base64::Engine;
    type Aes128CbcEnc = cbc::Encryptor<aes::Aes128>;
    if merchant_key.len() != 16 || salt.len() != 4 {
        return None;
    }
    let hash = paytm_checksum_hash(&paytm_param_string(params), salt);
    let plain = format!("{hash}{salt}");
    let encrypted = Aes128CbcEnc::new(merchant_key.as_bytes().into(), PAYTM_IV.into())
        .encrypt_padded_vec_mut::<Pkcs7>(plain.as_bytes());
    Some(base64::engine::general_purpose::STANDARD.encode(encrypted))
}

/// Verify a Paytm `CHECKSUMHASH`: base64-decode, AES-128-CBC
/// decrypt with the merchant key, take the trailing 4 characters
/// as the salt, recompute the SHA-256 over the parameter string
/// plus salt, and compare in constant time. Pure function —
/// unit-tested.
pub fn verify_paytm_checksum(
    params: &[(String, String)],
    merchant_key: &str,
    checksum: &str,
) -> bool {
    use aes::cipher::{block_padding::Pkcs7, BlockDecryptMut, KeyIvInit};
    use base64::Engine;
    type Aes128CbcDec = cbc::Decryptor<aes::Aes128>;
    if merchant_key.len() != 16 {
        return false;
    }
    let Ok(ciphertext) = base64::engine::general_purpose::STANDARD.decode(checksum.trim()) else {
        return false;
    };
    let Ok(plain) = Aes128CbcDec::new(merchant_key.as_bytes().into(), PAYTM_IV.into())
        .decrypt_padded_vec_mut::<Pkcs7>(&ciphertext)
    else {
        return false;
    };
    let Ok(plain) = String::from_utf8(plain) else {
        return false;
    };
    // Layout: 64 hex chars of SHA-256 + 4 chars of salt.
    if plain.len() != 68 {
        return false;
    }
    let (hash, salt) = plain.split_at(64);
    let expected = paytm_checksum_hash(&paytm_param_string(params), salt);
    hash.len() == expected.len()
        && hash
            .bytes()
            .zip(expected.bytes())
            .fold(0u8, |acc, (a, b)| acc | (a ^ b))
            == 0
}

/// `POST /api/v1/webhooks/paytm` (v0.0.8 W1) — the Paytm
/// callback receiver.
///
/// The merchant key comes from the transaction merchant's stored
/// Paytm gateway config (`api_secret`), falling back to
/// `PAYTM_MERCHANT_KEY`. Unconfigured → 503; a missing or invalid
/// `CHECKSUMHASH` → 400 and nothing settles. On `TXN_SUCCESS`
/// with a matching order id + amount the open transaction settles
/// through the idempotent path.
pub async fn paytm_webhook(
    State(state): State<AppState>,
    body: String,
) -> Result<impl IntoResponse, ApiError> {
    use miraclepay_gateways::types::GatewayId;

    let params: Vec<(String, String)> = if body.trim_start().starts_with('{') {
        let value: Value = serde_json::from_str(&body)
            .map_err(|_| ApiError::BadRequest("paytm webhook: invalid JSON".to_string()))?;
        value
            .as_object()
            .map(|map| {
                map.iter()
                    .map(|(k, v)| {
                        (
                            k.clone(),
                            v.as_str()
                                .map(str::to_string)
                                .unwrap_or_else(|| v.to_string()),
                        )
                    })
                    .collect()
            })
            .unwrap_or_default()
    } else {
        parse_form_body(&body)
    };
    let field = |name: &str| {
        params
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
            .unwrap_or_default()
    };
    let order_id = field("ORDERID").to_string();
    let checksum = field("CHECKSUMHASH").to_string();

    let Some((merchant_id, _, _)) = lookup_callback_transaction(&state, &order_id).await else {
        // No transaction to resolve a merchant key against; only
        // the env-level key can verify this callback.
        let key = std::env::var("PAYTM_MERCHANT_KEY")
            .unwrap_or_default()
            .trim()
            .to_string();
        if key.is_empty() {
            return Ok((
                StatusCode::SERVICE_UNAVAILABLE,
                Json(json!({"error": "paytm webhook not configured (PAYTM_MERCHANT_KEY)"})),
            ));
        }
        if checksum.is_empty() || !verify_paytm_checksum(&params, &key, &checksum) {
            return Ok((
                StatusCode::BAD_REQUEST,
                Json(json!({"error": "paytm webhook: invalid checksum"})),
            ));
        }
        return Ok((
            StatusCode::OK,
            Json(json!({"received": true, "settled": null})),
        ));
    };

    let Some(key) = gateway_secret_for(
        &state,
        &merchant_id,
        GatewayId::Paytm,
        None,
        "PAYTM_MERCHANT_KEY",
    )
    .await
    else {
        return Ok((
            StatusCode::SERVICE_UNAVAILABLE,
            Json(
                json!({"error": "paytm webhook not configured (gateway config api_secret / PAYTM_MERCHANT_KEY)"}),
            ),
        ));
    };
    if checksum.is_empty() || !verify_paytm_checksum(&params, &key, &checksum) {
        return Ok((
            StatusCode::BAD_REQUEST,
            Json(json!({"error": "paytm webhook: invalid checksum"})),
        ));
    }
    if field("STATUS") != "TXN_SUCCESS" {
        return Ok((
            StatusCode::OK,
            Json(
                json!({"received": true, "settled": null, "reason": format!("status: {}", field("STATUS"))}),
            ),
        ));
    }
    let Some(amount_minor) = miraclepay_sms_verify::parser::parse_amount_str(field("TXNAMOUNT"))
    else {
        return Ok((
            StatusCode::BAD_REQUEST,
            Json(json!({"error": "paytm webhook: unparseable TXNAMOUNT"})),
        ));
    };
    let settled = settle_by_reference_amount_checked(&state, &order_id, amount_minor, {
        let txnid = field("TXNID");
        if txnid.is_empty() {
            None
        } else {
            Some(txnid.to_string())
        }
    })
    .await;
    if settled.is_none() {
        return Ok((
            StatusCode::BAD_REQUEST,
            Json(
                json!({"error": "paytm webhook: amount does not match the open transaction", "settled": null}),
            ),
        ));
    }
    Ok((
        StatusCode::OK,
        Json(json!({"received": true, "settled": settled})),
    ))
}

// ---------------------------------------------------------------------
// PhonePe callback (v0.0.8 W1)
// ---------------------------------------------------------------------

/// Compute the PhonePe X-VERIFY style checksum for a payload:
/// hex SHA-256 of `payload + salt`, suffixed with `###` and the
/// salt index. Pure function — unit-tested.
pub fn phonepe_checksum(payload: &str, salt: &str, salt_index: &str) -> String {
    use sha2::Digest;
    let digest = sha2::Sha256::digest(format!("{payload}{salt}").as_bytes());
    let hex: String = digest.iter().map(|b| format!("{b:02x}")).collect();
    format!("{hex}###{salt_index}")
}

/// Verify a PhonePe `X-VERIFY` header against the payload, salt
/// and salt index, in constant time.
pub fn verify_phonepe_checksum(
    payload: &str,
    salt: &str,
    salt_index: &str,
    provided: &str,
) -> bool {
    let expected = phonepe_checksum(payload, salt, salt_index);
    let provided = provided.trim();
    provided.len() == expected.len()
        && provided
            .bytes()
            .zip(expected.bytes())
            .fold(0u8, |acc, (a, b)| acc | (a ^ b))
            == 0
}

/// `POST /api/v1/webhooks/phonepe` (v0.0.8 W1) — the PhonePe
/// callback receiver.
///
/// The salt comes from the transaction merchant's stored PhonePe
/// gateway config (`api_secret`; salt index from
/// `extra.salt_index`), falling back to `PHONEPE_SALT_KEY` /
/// `PHONEPE_SALT_INDEX`. Unconfigured → 503; a missing or invalid
/// `X-VERIFY` header → 400 and nothing settles. The checksum is
/// computed over the callback's `response` payload when present
/// (PhonePe's S2S shape), otherwise over the raw body. On a
/// success code with a matching merchant transaction id + amount
/// (PhonePe reports amounts in paise = minor units) the open
/// transaction settles through the idempotent path.
pub async fn phonepe_webhook(
    State(state): State<AppState>,
    headers: HeaderMap,
    body: String,
) -> Result<impl IntoResponse, ApiError> {
    use miraclepay_gateways::types::GatewayId;

    let event: Value = serde_json::from_str(&body)
        .map_err(|_| ApiError::BadRequest("phonepe webhook: invalid JSON".to_string()))?;
    let data = &event["data"];
    let reference = data["merchantTransactionId"]
        .as_str()
        .or_else(|| event["merchantTransactionId"].as_str())
        .or_else(|| data["transactionId"].as_str())
        .unwrap_or_default()
        .to_string();

    let Some((merchant_id, _, _)) = lookup_callback_transaction(&state, &reference).await else {
        let salt = std::env::var("PHONEPE_SALT_KEY")
            .unwrap_or_default()
            .trim()
            .to_string();
        if salt.is_empty() {
            return Ok((
                StatusCode::SERVICE_UNAVAILABLE,
                Json(json!({"error": "phonepe webhook not configured (PHONEPE_SALT_KEY)"})),
            ));
        }
        let index = std::env::var("PHONEPE_SALT_INDEX").unwrap_or_else(|_| "1".to_string());
        let payload = event["response"].as_str().unwrap_or(&body);
        let provided = headers
            .get("x-verify")
            .and_then(|v| v.to_str().ok())
            .unwrap_or_default();
        if !verify_phonepe_checksum(payload, &salt, &index, provided) {
            return Ok((
                StatusCode::BAD_REQUEST,
                Json(json!({"error": "phonepe webhook: invalid checksum"})),
            ));
        }
        return Ok((
            StatusCode::OK,
            Json(json!({"received": true, "settled": null})),
        ));
    };

    let Some(salt) = gateway_secret_for(
        &state,
        &merchant_id,
        GatewayId::Phonepe,
        None,
        "PHONEPE_SALT_KEY",
    )
    .await
    else {
        return Ok((
            StatusCode::SERVICE_UNAVAILABLE,
            Json(
                json!({"error": "phonepe webhook not configured (gateway config api_secret / PHONEPE_SALT_KEY)"}),
            ),
        ));
    };
    let salt_index = gateway_secret_for(
        &state,
        &merchant_id,
        GatewayId::Phonepe,
        Some("salt_index"),
        "PHONEPE_SALT_INDEX",
    )
    .await
    .unwrap_or_else(|| "1".to_string());
    let payload = event["response"].as_str().unwrap_or(&body).to_string();
    let provided = headers
        .get("x-verify")
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default();
    if !verify_phonepe_checksum(&payload, &salt, &salt_index, provided) {
        return Ok((
            StatusCode::BAD_REQUEST,
            Json(json!({"error": "phonepe webhook: invalid checksum"})),
        ));
    }
    let success = event["code"].as_str() == Some("PAYMENT_SUCCESS")
        || data["state"].as_str() == Some("COMPLETED")
        || event["success"].as_bool() == Some(true);
    if !success {
        return Ok((
            StatusCode::OK,
            Json(
                json!({"received": true, "settled": null, "reason": format!("code: {}", event["code"])}),
            ),
        ));
    }
    // PhonePe amounts are in paise — already minor units.
    let Some(amount_minor) = data["amount"].as_i64().or_else(|| event["amount"].as_i64()) else {
        return Ok((
            StatusCode::BAD_REQUEST,
            Json(json!({"error": "phonepe webhook: missing amount"})),
        ));
    };
    let settled = settle_by_reference_amount_checked(
        &state,
        &reference,
        amount_minor,
        data["transactionId"].as_str().map(str::to_string),
    )
    .await;
    if settled.is_none() {
        return Ok((
            StatusCode::BAD_REQUEST,
            Json(
                json!({"error": "phonepe webhook: amount does not match the open transaction", "settled": null}),
            ),
        ));
    }
    Ok((
        StatusCode::OK,
        Json(json!({"received": true, "settled": settled})),
    ))
}

/// `POST /api/v1/webhooks/paypal` (Wave 81).
pub async fn paypal_webhook(
    State(state): State<AppState>,
    headers: HeaderMap,
    body: String,
) -> Result<impl IntoResponse, ApiError> {
    use miraclepay_gateways::paypal_checkout::PayPalConfig;
    use miraclepay_gateways::transport::{HttpTransport, ReqwestTransport};

    let webhook_id = std::env::var("PAYPAL_WEBHOOK_ID").unwrap_or_default();
    let config = PayPalConfig::from_env();
    if webhook_id.trim().is_empty() || config.is_err() {
        return Ok((
            StatusCode::SERVICE_UNAVAILABLE,
            Json(
                json!({"error": "paypal webhook not configured (PAYPAL_CLIENT_ID/PAYPAL_CLIENT_SECRET/PAYPAL_WEBHOOK_ID)"}),
            ),
        ));
    }
    let config = config.expect("checked above");
    let event: Value = serde_json::from_str(&body)
        .map_err(|_| ApiError::BadRequest("paypal webhook: invalid JSON".to_string()))?;
    let header_value = |name: &str| {
        headers
            .get(name)
            .and_then(|v| v.to_str().ok())
            .unwrap_or_default()
            .to_string()
    };
    let verify_payload = json!({
        "auth_algo": header_value("paypal-auth-algo"),
        "cert_url": header_value("paypal-cert-url"),
        "transmission_id": header_value("paypal-transmission-id"),
        "transmission_sig": header_value("paypal-transmission-sig"),
        "transmission_time": header_value("paypal-transmission-time"),
        "webhook_id": webhook_id,
        "webhook_event": event,
    });
    // Verification is a blocking HTTP round trip (token + verify);
    // keep it off the async runtime's worker threads.
    let verified = tokio::task::spawn_blocking(move || -> Result<bool, ApiError> {
        let transport = ReqwestTransport::new()
            .map_err(|e| ApiError::Internal(format!("paypal transport: {e}")))?;
        let token_body = {
            let spec = config.token_request();
            let (status, body) = transport
                .send(&spec)
                .map_err(|e| ApiError::Internal(format!("paypal token: {e}")))?;
            if !(200..300).contains(&status) {
                return Err(ApiError::Internal(format!("paypal token HTTP {status}")));
            }
            body
        };
        let token = miraclepay_gateways::paypal_checkout::parse_token(&token_body)
            .map_err(|e| ApiError::Internal(format!("paypal token parse: {e}")))?;
        let spec = miraclepay_gateways::bkash_tokenized::HttpRequestSpec {
            method: "POST",
            url: format!(
                "{}/v1/notifications/verify-webhook-signature",
                config.base_url()
            ),
            headers: vec![
                (
                    "Authorization".to_string(),
                    format!("Bearer {}", token.access_token),
                ),
                ("Content-Type".to_string(), "application/json".to_string()),
            ],
            body: verify_payload.to_string(),
        };
        let (status, body) = transport
            .send(&spec)
            .map_err(|e| ApiError::Internal(format!("paypal verify: {e}")))?;
        if !(200..300).contains(&status) {
            return Ok(false);
        }
        let verdict: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
        Ok(verdict["verification_status"] == "SUCCESS")
    })
    .await
    .map_err(|_| ApiError::Internal("paypal verify task failed".to_string()))??;
    if !verified {
        return Err(ApiError::Unauthorized);
    }
    let mut settled = None;
    if event["event_type"] == "PAYMENT.CAPTURE.COMPLETED" {
        let resource = &event["resource"];
        if let Some(custom_id) = resource["custom_id"].as_str() {
            settled = settle_by_reference(
                &state,
                custom_id,
                resource["id"].as_str().map(str::to_string),
            )
            .await;
        }
    }
    Ok((
        StatusCode::OK,
        Json(json!({"received": true, "settled": settled})),
    ))
}

/// `POST /api/v1/callbacks/bkash` (Wave 82).
pub async fn bkash_callback(
    State(state): State<AppState>,
    ApiJson(body): ApiJson<Value>,
) -> Result<impl IntoResponse, ApiError> {
    use miraclepay_gateways::bkash_tokenized::BkashTokenizedConfig;
    use miraclepay_gateways::transport as gateway_transport;

    let payment_id = body["paymentID"].as_str().unwrap_or_default().to_string();
    let status = body["status"].as_str().unwrap_or_default().to_string();
    let invoice = body["merchantInvoiceNumber"]
        .as_str()
        .or_else(|| body["reference"].as_str())
        .unwrap_or_default()
        .to_string();
    if status != "success" {
        return Ok((
            StatusCode::OK,
            Json(
                json!({"accepted": true, "verified": false, "reason": format!("callback status: {status}")}),
            ),
        ));
    }
    let reference = if !invoice.is_empty() {
        invoice.clone()
    } else {
        payment_id.clone()
    };
    // With credentials, confirm with bKash itself (grant + execute)
    // before settling; without them, record and report honestly.
    let config = BkashTokenizedConfig::from_env();
    let Ok(config) = config else {
        state.audit(
            None,
            None,
            "payment.bkash_callback_unverified",
            "transaction",
            Some(reference.clone()),
        );
        return Ok((
            StatusCode::ACCEPTED,
            Json(
                json!({"accepted": true, "verified": false, "reason": "bkash credentials not configured; not settled"}),
            ),
        ));
    };
    let executed = tokio::task::spawn_blocking(move || {
        let transport = gateway_transport::ReqwestTransport::new()?;
        let token = gateway_transport::bkash_grant_token(&transport, &config)?;
        gateway_transport::bkash_execute_payment(&transport, &config, &token.id_token, &payment_id)
    })
    .await
    .map_err(|_| ApiError::Internal("bkash execute task failed".to_string()))?
    .map_err(|e| ApiError::BadRequest(format!("bkash execute: {e}")))?;
    if executed["transactionStatus"] == "Completed" {
        let settled = settle_by_reference(
            &state,
            &reference,
            executed["trxID"].as_str().map(str::to_string),
        )
        .await;
        return Ok((
            StatusCode::OK,
            Json(json!({"accepted": true, "verified": true, "settled": settled})),
        ));
    }
    Ok((
        StatusCode::OK,
        Json(
            json!({"accepted": true, "verified": false, "reason": format!("execute transactionStatus: {}", executed["transactionStatus"])}),
        ),
    ))
}

// ---------------------------------------------------------------------
// Binance Pay webhook (v0.0.9 Wave C)
// ---------------------------------------------------------------------

/// The Binance Pay settle decision: the server-to-server order
/// query verdict must carry `status: "SUCCESS"` with
/// `data.status == "PAID"`, the same `merchantTradeNo` as the
/// webhook, and an `orderAmount` equal to the transaction's
/// expected amount. Anything else settles nothing. Pure
/// function — unit-tested.
pub fn binance_pay_settle_decision(
    verdict: &Value,
    expected_trade_no: &str,
    expected_amount_minor: i64,
) -> bool {
    if verdict["status"].as_str() != Some("SUCCESS") {
        return false;
    }
    let data = &verdict["data"];
    if data["status"].as_str() != Some("PAID") {
        return false;
    }
    if data["merchantTradeNo"].as_str() != Some(expected_trade_no) {
        return false;
    }
    let amount = data["orderAmount"].as_str().unwrap_or_default();
    miraclepay_sms_verify::parser::parse_amount_str(amount) == Some(expected_amount_minor)
}

/// Query a Binance Pay order through the (mockable) transport and
/// apply [`binance_pay_settle_decision`]. Split out of the HTTP
/// handler so tests can drive every branch with a scripted
/// transport — no network, ever.
pub fn binance_pay_query_and_decide<T: miraclepay_gateways::transport::HttpTransport>(
    transport: &T,
    config: &miraclepay_gateways::transport::BinancePayConfig,
    merchant_trade_no: &str,
    expected_amount_minor: i64,
    timestamp_ms: i64,
    nonce: &str,
) -> Result<bool, miraclepay_gateways::types::GatewayError> {
    let verdict = miraclepay_gateways::transport::binance_pay_query_order(
        transport,
        config,
        merchant_trade_no,
        timestamp_ms,
        nonce,
    )?;
    Ok(binance_pay_settle_decision(
        &verdict,
        merchant_trade_no,
        expected_amount_minor,
    ))
}

/// Extract `merchantTradeNo` from a Binance Pay webhook body:
/// `{bizType, bizStatus, data}` where `data` is a JSON *string*
/// carrying the order fields. Returns the trade number and the
/// `bizStatus`. Pure function — unit-tested.
pub fn binance_pay_webhook_fields(body: &str) -> Option<(String, String)> {
    let value: Value = serde_json::from_str(body).ok()?;
    let biz_status = value["bizStatus"].as_str().unwrap_or_default().to_string();
    let data: Value = match &value["data"] {
        Value::String(raw) => serde_json::from_str(raw).ok()?,
        other => other.clone(),
    };
    let trade_no = data["merchantTradeNo"].as_str()?.trim().to_string();
    if trade_no.is_empty() {
        return None;
    }
    Some((trade_no, biz_status))
}

/// `POST /api/v1/webhooks/binancepay` (v0.0.9 Wave C) — the
/// Binance Pay webhook receiver.
///
/// Two proofs are required before anything settles: (1) the
/// `BinancePay-Signature` header must verify against the
/// merchant's Binance Pay API secret (stored gateway config wins,
/// `BINANCE_PAY_API_SECRET` is the deployment fallback) over the
/// raw body, inside the replay window; (2) the order is
/// re-queried server-to-server and
/// [`binance_pay_settle_decision`] must approve the verdict
/// against the open transaction's reference and amount. Without a
/// secret the endpoint answers 503 — an unverifiable webhook must
/// never settle money (the Stripe/Razorpay rule). A bad signature
/// is 400. A duplicate webhook for an already-Completed
/// transaction is a no-op success. Success answers carry
/// Binance's expected `{"returnCode":"SUCCESS",…}` shape alongside
/// the platform's `accepted`/`verified` fields.
pub async fn binance_pay_webhook(
    State(state): State<AppState>,
    headers: HeaderMap,
    body: String,
) -> Result<impl IntoResponse, ApiError> {
    use miraclepay_gateways::transport as gateway_transport;

    let header = |name: &str| {
        headers
            .get(name)
            .and_then(|v| v.to_str().ok())
            .unwrap_or_default()
            .to_string()
    };
    let timestamp_ms: i64 = header("binancepay-timestamp").trim().parse().unwrap_or(0);
    let nonce = header("binancepay-nonce");
    let signature = header("binancepay-signature");

    let Some((trade_no, biz_status)) = binance_pay_webhook_fields(&body) else {
        return Err(ApiError::BadRequest(
            "binancepay webhook: missing merchantTradeNo".to_string(),
        ));
    };

    let Some((merchant_id, expected_amount_minor, already_completed)) =
        lookup_callback_transaction(&state, &trade_no).await
    else {
        return Ok((
            StatusCode::ACCEPTED,
            Json(json!({
                "accepted": true, "verified": false,
                "reason": "no transaction matches merchantTradeNo",
            })),
        ));
    };

    let secret = gateway_secret_for(
        &state,
        &merchant_id,
        miraclepay_gateways::types::GatewayId::BinancePay,
        None,
        "BINANCE_PAY_API_SECRET",
    )
    .await;
    let Some(secret) = secret else {
        return Ok((
            StatusCode::SERVICE_UNAVAILABLE,
            Json(json!({
                "accepted": false, "verified": false,
                "error": "binancepay webhook not configured (gateway config api_secret / BINANCE_PAY_API_SECRET)",
            })),
        ));
    };

    let now_ms = Utc::now().timestamp_millis();
    if !gateway_transport::verify_binance_pay_webhook(
        &secret,
        timestamp_ms,
        &nonce,
        &body,
        &signature,
        now_ms,
    ) {
        return Err(ApiError::BadRequest(
            "binancepay webhook: invalid signature".to_string(),
        ));
    }

    if biz_status != "PAY_SUCCESS" {
        return Ok((
            StatusCode::OK,
            Json(json!({
                "returnCode": "SUCCESS", "returnMessage": null,
                "accepted": true, "verified": false,
                "reason": format!("bizStatus: {biz_status}"),
            })),
        ));
    }

    if already_completed {
        // Idempotent duplicate: already settled, nothing re-fires.
        let settled = settle_by_reference(&state, &trade_no, None).await;
        return Ok((
            StatusCode::OK,
            Json(json!({
                "returnCode": "SUCCESS", "returnMessage": null,
                "accepted": true, "verified": true, "settled": settled,
            })),
        ));
    }

    // Re-validate server-to-server. The merchant's stored config
    // (api_key + api_secret + optional extra.api_base) wins; the
    // environment pair is the fallback.
    let config = {
        let configs = state.gateway_configs.read().await;
        configs
            .get(&merchant_id)
            .and_then(|list| {
                list.iter().rev().find(|c| {
                    c.gateway == miraclepay_gateways::types::GatewayId::BinancePay && c.enabled
                })
            })
            .and_then(|c| gateway_transport::BinancePayConfig::from_gateway_config(c).ok())
    }
    .or_else(|| gateway_transport::BinancePayConfig::from_env().ok());
    let Some(config) = config else {
        state.audit(
            None,
            None,
            "payment.binancepay_webhook_unverified",
            "transaction",
            Some(trade_no.clone()),
        );
        return Ok((
            StatusCode::ACCEPTED,
            Json(json!({
                "accepted": true, "verified": false,
                "reason": "binancepay credentials not configured; not settled",
            })),
        ));
    };

    let query_trade_no = trade_no.clone();
    let query_nonce = format!("{:016x}", now_ms as u64);
    let verdict = tokio::task::spawn_blocking(move || {
        let transport = gateway_transport::ReqwestTransport::new()?;
        gateway_transport::binance_pay_query_order(
            &transport,
            &config,
            &query_trade_no,
            now_ms,
            &query_nonce,
        )
    })
    .await
    .map_err(|_| ApiError::Internal("binancepay query task failed".to_string()))?
    .map_err(|e| ApiError::BadRequest(format!("binancepay query: {e}")))?;

    if binance_pay_settle_decision(&verdict, &trade_no, expected_amount_minor) {
        let settled = settle_by_reference(
            &state,
            &trade_no,
            verdict["data"]["transactionId"]
                .as_str()
                .map(str::to_string),
        )
        .await;
        return Ok((
            StatusCode::OK,
            Json(json!({
                "returnCode": "SUCCESS", "returnMessage": null,
                "accepted": true, "verified": true, "settled": settled,
            })),
        ));
    }
    Ok((
        StatusCode::ACCEPTED,
        Json(json!({
            "accepted": true, "verified": false,
            "reason": format!(
                "query verdict: status {} / data.status {} / amount {}",
                verdict["status"], verdict["data"]["status"], verdict["data"]["orderAmount"]
            ),
        })),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use hmac::Mac;

    fn sign(secret: &str, timestamp: i64, body: &str) -> String {
        let mut mac = HmacSha256::new_from_slice(secret.as_bytes()).unwrap();
        mac.update(format!("{timestamp}.{body}").as_bytes());
        let sig = mac
            .finalize()
            .into_bytes()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>();
        format!("t={timestamp},v1={sig}")
    }

    fn razorpay_sign(secret: &str, body: &str) -> String {
        let mut mac = HmacSha256::new_from_slice(secret.as_bytes()).unwrap();
        mac.update(body.as_bytes());
        mac.finalize()
            .into_bytes()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    }

    #[test]
    fn razorpay_signature_round_trip_and_tamper() {
        let body = r#"{"event":"payment.captured"}"#;
        let sig = razorpay_sign("rzp_secret", body);
        assert!(verify_razorpay_signature("rzp_secret", body, &sig));
        // Tampered body fails.
        assert!(!verify_razorpay_signature("rzp_secret", "{}", &sig));
        // Wrong secret fails.
        assert!(!verify_razorpay_signature("other_secret", body, &sig));
        // Garbage signature fails.
        assert!(!verify_razorpay_signature("rzp_secret", body, "zzzz"));
        assert!(!verify_razorpay_signature("rzp_secret", body, ""));
    }

    #[test]
    fn form_body_parsing_decodes_pairs() {
        let fields =
            parse_form_body("status=VALID&tran_id=MP-1&val_id=VAL%2042&name=John+Doe&empty=");
        let get = |name: &str| {
            fields
                .iter()
                .find(|(k, _)| k == name)
                .map(|(_, v)| v.as_str())
        };
        assert_eq!(get("status"), Some("VALID"));
        assert_eq!(get("tran_id"), Some("MP-1"));
        assert_eq!(get("val_id"), Some("VAL 42"));
        assert_eq!(get("name"), Some("John Doe"));
        assert_eq!(get("empty"), Some(""));
        assert_eq!(get("missing"), None);
    }

    #[test]
    fn sslcommerz_decision_requires_valid_status_tran_and_amount() {
        let verdict = json!({"status": "VALID", "tran_id": "MP-1", "amount": "500.00"});
        assert!(sslcommerz_settle_decision(&verdict, "MP-1", 50_000));
        let validated = json!({"status": "VALIDATED", "tran_id": "MP-1", "amount": "500"});
        assert!(sslcommerz_settle_decision(&validated, "MP-1", 50_000));
        // Wrong status settles nothing.
        let failed = json!({"status": "INVALID", "tran_id": "MP-1", "amount": "500.00"});
        assert!(!sslcommerz_settle_decision(&failed, "MP-1", 50_000));
        // Mismatched tran_id settles nothing.
        let other = json!({"status": "VALID", "tran_id": "MP-2", "amount": "500.00"});
        assert!(!sslcommerz_settle_decision(&other, "MP-1", 50_000));
        // Mismatched amount settles nothing.
        let cheap = json!({"status": "VALID", "tran_id": "MP-1", "amount": "5.00"});
        assert!(!sslcommerz_settle_decision(&cheap, "MP-1", 50_000));
    }

    #[test]
    fn aamarpay_decision_requires_successful_status_tran_and_amount() {
        let verdict = json!({"pay_status": "Successful", "mer_txnid": "MP-1", "amount": "500.00"});
        assert!(aamarpay_settle_decision(&verdict, "MP-1", 50_000));
        // Invalid status settles nothing.
        let failed = json!({"pay_status": "Failed", "mer_txnid": "MP-1", "amount": "500.00"});
        assert!(!aamarpay_settle_decision(&failed, "MP-1", 50_000));
        // Mismatched tran settles nothing.
        let other = json!({"pay_status": "Successful", "mer_txnid": "MP-2", "amount": "500.00"});
        assert!(!aamarpay_settle_decision(&other, "MP-1", 50_000));
        // Mismatched amount settles nothing.
        let cheap = json!({"pay_status": "Successful", "mer_txnid": "MP-1", "amount": "5.00"});
        assert!(!aamarpay_settle_decision(&cheap, "MP-1", 50_000));
    }

    struct ScriptedTransport {
        responses: std::sync::Mutex<Vec<(u16, String)>>,
    }

    impl miraclepay_gateways::transport::HttpTransport for ScriptedTransport {
        fn send(
            &self,
            _spec: &miraclepay_gateways::bkash_tokenized::HttpRequestSpec,
        ) -> Result<(u16, String), miraclepay_gateways::types::GatewayError> {
            Ok(self.responses.lock().unwrap().remove(0))
        }
    }

    fn aamarpay_test_config() -> miraclepay_gateways::transport::AamarpayConfig {
        miraclepay_gateways::transport::AamarpayConfig::from_lookup(|name| match name {
            "AAMARPAY_STORE_ID" => Some("aamarpaytest".to_string()),
            "AAMARPAY_SIGNATURE_KEY" => Some("sigkey123".to_string()),
            _ => None,
        })
        .expect("config")
    }

    #[test]
    fn aamarpay_mock_transport_valid_settle_and_rejections() {
        // Valid verdict → settle decision true.
        let transport = ScriptedTransport {
            responses: std::sync::Mutex::new(vec![(
                200,
                r#"{"pay_status":"Successful","mer_txnid":"MP-1","amount":"500.00"}"#.to_string(),
            )]),
        };
        assert!(
            aamarpay_validate_and_decide(&transport, &aamarpay_test_config(), "MP-1", 50_000)
                .expect("validate")
        );
        // Amount mismatch → rejected.
        let transport = ScriptedTransport {
            responses: std::sync::Mutex::new(vec![(
                200,
                r#"{"pay_status":"Successful","mer_txnid":"MP-1","amount":"5.00"}"#.to_string(),
            )]),
        };
        assert!(
            !aamarpay_validate_and_decide(&transport, &aamarpay_test_config(), "MP-1", 50_000)
                .expect("validate")
        );
        // Invalid status → rejected.
        let transport = ScriptedTransport {
            responses: std::sync::Mutex::new(vec![(
                200,
                r#"{"pay_status":"Failed","mer_txnid":"MP-1","amount":"500.00"}"#.to_string(),
            )]),
        };
        assert!(
            !aamarpay_validate_and_decide(&transport, &aamarpay_test_config(), "MP-1", 50_000)
                .expect("validate")
        );
    }

    #[test]
    fn paytm_checksum_round_trip_and_tamper() {
        let key = "1234567890abcdef";
        let params: Vec<(String, String)> = vec![
            ("MID".to_string(), "M123".to_string()),
            ("ORDERID".to_string(), "MP-1".to_string()),
            ("STATUS".to_string(), "TXN_SUCCESS".to_string()),
            ("TXNAMOUNT".to_string(), "500.00".to_string()),
        ];
        let checksum = generate_paytm_checksum(&params, key, "Ab1#").expect("checksum");
        let mut with_checksum = params.clone();
        with_checksum.push(("CHECKSUMHASH".to_string(), checksum.clone()));
        assert!(verify_paytm_checksum(&with_checksum, key, &checksum));
        // Tampered amount fails.
        let mut tampered = params.clone();
        tampered[3].1 = "5.00".to_string();
        assert!(!verify_paytm_checksum(&tampered, key, &checksum));
        // Wrong key fails.
        assert!(!verify_paytm_checksum(
            &with_checksum,
            "abcdef1234567890",
            &checksum
        ));
        // Garbage checksum fails.
        assert!(!verify_paytm_checksum(&params, key, "not-base64!!"));
        assert!(!verify_paytm_checksum(&params, key, ""));
        // Short key can neither generate nor verify.
        assert!(generate_paytm_checksum(&params, "short", "Ab1#").is_none());
        assert!(!verify_paytm_checksum(&params, "short", &checksum));
    }

    #[test]
    fn phonepe_checksum_round_trip_and_tamper() {
        let payload = r#"{"code":"PAYMENT_SUCCESS","data":{"amount":50000}}"#;
        let checksum = phonepe_checksum(payload, "salt-xyz", "1");
        assert!(checksum.ends_with("###1"));
        assert!(verify_phonepe_checksum(payload, "salt-xyz", "1", &checksum));
        // Tampered payload fails.
        assert!(!verify_phonepe_checksum("{}", "salt-xyz", "1", &checksum));
        // Wrong salt / index fails.
        assert!(!verify_phonepe_checksum(payload, "other", "1", &checksum));
        assert!(!verify_phonepe_checksum(
            payload, "salt-xyz", "2", &checksum
        ));
        assert!(!verify_phonepe_checksum(payload, "salt-xyz", "1", ""));
    }

    #[test]
    fn stripe_signature_round_trip_and_tamper() {
        let body = r#"{"type":"checkout.session.completed"}"#;
        let now = 1_700_000_000;
        let header = sign("whsec_test", now, body);
        assert!(verify_stripe_signature("whsec_test", &header, body, now).is_ok());
        // Tampered body fails.
        assert!(verify_stripe_signature("whsec_test", &header, "{}", now).is_err());
        // Wrong secret fails.
        assert!(verify_stripe_signature("whsec_other", &header, body, now).is_err());
        // Stale timestamp fails (replay window).
        let stale = sign("whsec_test", now - 3600, body);
        assert!(verify_stripe_signature("whsec_test", &stale, body, now).is_err());
    }

    #[tokio::test]
    async fn settle_by_reference_completes_open_transaction() {
        let state = AppState::new("s".to_string());
        let tx = miraclepay_domain::transaction::Transaction {
            id: "txn_1".to_string(),
            merchant_id: "mrc_1".to_string(),
            gateway: "stripe".to_string(),
            amount: miraclepay_domain::money::Money::new(
                5000,
                miraclepay_domain::money::Currency::USD,
            ),
            status: TxStatus::Processing,
            customer_name: None,
            customer_email: None,
            customer_phone: None,
            sender_number: None,
            provider_trx_id: None,
            reference: Some("ref-42".to_string()),
            metadata: serde_json::Value::Null,
            base_amount_minor: 0,
            fee_minor: 0,
            discount_minor: 0,
            total_minor: 0,
            return_url: None,
            cancel_url: None,
            webhook_url: None,
            proof_files: Vec::new(),
            proof_submitted_at: None,
            created_at: Utc::now(),
            updated_at: Utc::now(),
        };
        state
            .transactions
            .write()
            .await
            .insert("txn_1".to_string(), tx);
        let settled = settle_by_reference(&state, "ref-42", Some("pi_123".to_string())).await;
        assert_eq!(settled.as_deref(), Some("txn_1"));
        let transactions = state.transactions.read().await;
        assert_eq!(transactions["txn_1"].status, TxStatus::Completed);
        assert_eq!(
            transactions["txn_1"].provider_trx_id.as_deref(),
            Some("pi_123")
        );
        // Idempotent: a provider retry reports the same settlement.
        drop(transactions);
        let again = settle_by_reference(&state, "ref-42", None).await;
        assert_eq!(again.as_deref(), Some("txn_1"));
    }

    #[test]
    fn binance_pay_settle_decision_requires_paid_matching_order() {
        let verdict = json!({
            "status": "SUCCESS",
            "data": {
                "merchantTradeNo": "MP-TEST-009",
                "status": "PAID",
                "orderAmount": "25.00",
                "currency": "USDT",
            }
        });
        assert!(binance_pay_settle_decision(&verdict, "MP-TEST-009", 2_500));
        // Wrong trade number, wrong amount, unpaid status and a
        // failed envelope all settle nothing.
        assert!(!binance_pay_settle_decision(&verdict, "MP-OTHER", 2_500));
        assert!(!binance_pay_settle_decision(&verdict, "MP-TEST-009", 2_501));
        let unpaid = json!({
            "status": "SUCCESS",
            "data": {"merchantTradeNo": "MP-TEST-009", "status": "INITIAL", "orderAmount": "25.00"}
        });
        assert!(!binance_pay_settle_decision(&unpaid, "MP-TEST-009", 2_500));
        let failed = json!({
            "status": "FAIL",
            "data": {"merchantTradeNo": "MP-TEST-009", "status": "PAID", "orderAmount": "25.00"}
        });
        assert!(!binance_pay_settle_decision(&failed, "MP-TEST-009", 2_500));
    }

    #[test]
    fn binance_pay_webhook_fields_parse_string_data() {
        let body = r#"{"bizType":"PAY","bizStatus":"PAY_SUCCESS","data":"{\"merchantTradeNo\":\"MP-TEST-009\",\"totalFee\":\"25.00\"}"}"#;
        assert_eq!(
            binance_pay_webhook_fields(body),
            Some(("MP-TEST-009".to_string(), "PAY_SUCCESS".to_string()))
        );
        assert_eq!(binance_pay_webhook_fields("{}"), None);
        assert_eq!(binance_pay_webhook_fields("not json"), None);
        assert_eq!(
            binance_pay_webhook_fields(r#"{"bizStatus":"PAY_SUCCESS","data":"{}"}"#),
            None
        );
    }
}
