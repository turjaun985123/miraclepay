//! MiraclePay worker binary. The job engines live in the library
//! (webhook_delivery, settlement_job, notification_job). Webhook
//! delivery itself runs in the API process (v0.0.7 — see
//! `miraclepay_api::webhook_executor` and docs/webhooks.md); this
//! binary remains as a standalone shell for the job engines and
//! prints its real crate version.
#[tokio::main]
async fn main() {
    println!(
        "MiraclePay worker v{} started (job engines: webhook delivery, settlements, notifications; webhook delivery executor runs in the API process)",
        env!("CARGO_PKG_VERSION")
    );
    let mut tick = tokio::time::interval(std::time::Duration::from_secs(60));
    loop {
        tick.tick().await;
        // The delivery/settlement/notification engines are driven
        // by the API process and by admin endpoints; this shell
        // only keeps the worker deployable as its own process.
    }
}
