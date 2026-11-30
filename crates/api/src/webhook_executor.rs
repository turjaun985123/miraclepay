//! Webhook delivery executor (v0.0.7) — runs IN THE API PROCESS.
//!
//! Before v0.0.7 webhook deliveries were recorded but never sent:
//! the worker binary was a heartbeat stub and no API code drained
//! the delivery queue (audit F2, CRITICAL). The delivery policy
//! itself (signing, retry backoff, dead-lettering) lives in
//! `miraclepay_worker::webhook_delivery` and is reused unchanged;
//! this module supplies the real HTTP transport and the draining
//! loop that feeds due deliveries to it.
//!
//! The loop wakes every two seconds, snapshots the deliveries that
//! are due (pending, or failed with a retry time that has arrived),
//! attempts each one, and writes the mutated delivery records back
//! into state. Signing secrets come from the endpoint that produced
//! the delivery (v0.0.7 endpoints carry a `secret`); legacy
//! `Merchant::webhook_url` deliveries — and endpoints persisted
//! before secrets existed — fall back to a deterministic
//! platform-derived secret (HMAC of the merchant id under the
//! process JWT secret), so the signing key is stable across
//! restarts without being stored.

use std::future::Future;
use std::pin::Pin;
use std::sync::OnceLock;

use chrono::Utc;
use miraclepay_domain::webhook::{DeliveryStatus, WebhookDelivery};
use miraclepay_worker::webhook_delivery::{process_due, DeliveryJob, HttpTransport};

use crate::state::AppState;

/// Real HTTP transport backed by reqwest (rustls), shared by every
/// drain pass.
pub struct ReqwestTransport {
    client: reqwest::Client,
}

impl ReqwestTransport {
    fn shared() -> &'static Self {
        static TRANSPORT: OnceLock<ReqwestTransport> = OnceLock::new();
        TRANSPORT.get_or_init(|| ReqwestTransport {
            client: reqwest::Client::new(),
        })
    }
}

impl HttpTransport for ReqwestTransport {
    fn post_json<'a>(
        &'a self,
        url: &'a str,
        body: &'a str,
        headers: &'a [(String, String)],
    ) -> Pin<Box<dyn Future<Output = Result<u16, String>> + Send + 'a>> {
        Box::pin(async move {
            let mut request = self.client.post(url);
            for (name, value) in headers {
                request = request.header(name.as_str(), value.as_str());
            }
            let response = request
                .body(body.to_string())
                .send()
                .await
                .map_err(|error| error.to_string())?;
            Ok(response.status().as_u16())
        })
    }
}

/// The signing secret for one delivery: the producing endpoint's
/// secret when one matches (same merchant + URL, non-empty),
/// otherwise the deterministic platform-derived fallback.
fn secret_for(
    state: &AppState,
    merchant_id: &str,
    url: &str,
    endpoints: &[miraclepay_domain::webhook::WebhookEndpoint],
) -> String {
    for endpoint in endpoints {
        if endpoint.merchant_id == merchant_id && endpoint.url == url && !endpoint.secret.is_empty()
        {
            return endpoint.secret.clone();
        }
    }
    format!(
        "whsec_{}",
        miraclepay_domain::webhook::sign_payload(&state.jwt_secret, merchant_id.as_bytes())
    )
}

/// Attempt every due delivery once. Returns how many deliveries
/// were attempted. Called by the background loop and directly by
/// tests / the redeliver path.
pub async fn drain_due_deliveries(state: &AppState) -> usize {
    let now = Utc::now();
    let events: std::collections::HashMap<String, miraclepay_domain::webhook::WebhookEvent> = {
        let events = state.webhook_events.read().await;
        events
            .iter()
            .map(|event| (event.id.clone(), event.clone()))
            .collect()
    };
    let endpoints: Vec<miraclepay_domain::webhook::WebhookEndpoint> = state
        .webhook_endpoints
        .read()
        .await
        .values()
        .cloned()
        .collect();

    let mut jobs: Vec<(DeliveryJob, WebhookDelivery)> = Vec::new();
    {
        let deliveries = state.deliveries.read().await;
        for delivery in deliveries.iter() {
            let due = matches!(
                delivery.status,
                DeliveryStatus::Pending | DeliveryStatus::Failed
            ) && delivery.next_retry_at.map(|at| at <= now).unwrap_or(true);
            if !due {
                continue;
            }
            let Some(event) = events.get(&delivery.event_id) else {
                continue;
            };
            jobs.push((
                DeliveryJob {
                    event: event.clone(),
                    url: delivery.url.clone(),
                    secret: secret_for(state, &event.merchant_id, &delivery.url, &endpoints),
                },
                delivery.clone(),
            ));
        }
    }
    if jobs.is_empty() {
        return 0;
    }
    let attempted = jobs.len();
    process_due(ReqwestTransport::shared(), &mut jobs, now).await;
    // Write the mutated delivery records back by id.
    let mut deliveries = state.deliveries.write().await;
    for (_, updated) in &jobs {
        if let Some(stored) = deliveries.iter_mut().find(|d| d.id == updated.id) {
            *stored = updated.clone();
        }
    }
    attempted
}

/// Spawn the background delivery loop for the API process.
pub fn spawn_webhook_executor(state: AppState) {
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(std::time::Duration::from_secs(2));
        loop {
            tick.tick().await;
            drain_due_deliveries(&state).await;
        }
    });
}
