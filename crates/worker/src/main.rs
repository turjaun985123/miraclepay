//! MiraclePay worker binary.
//!
//! The job engines live in the library (webhook_delivery,
//! settlement_job, subscription_job, notification_job,
//! smtp_transport). Since v0.0.9 Wave B the periodic scheduler
//! runs in the API process, where the state lives
//! (`miraclepay_api::scheduler`); this binary is the standalone
//! driver for operators who prefer an external process / cron
//! shape:
//!
//! - With `MIRACLEPAY_API_URL` (e.g. `http://127.0.0.1:8080`) and
//!   `MIRACLEPAY_ADMIN_TOKEN` (an admin JWT) set, it POSTs
//!   `/api/v1/admin/scheduler/run` every
//!   `WORKER_INTERVAL_SECS` (default 60) and logs the tick report
//!   — real work: subscription billing, settlement auto-run,
//!   payment expiry and notification dispatch all execute in the
//!   API process under that trigger. In that mode set
//!   `SCHEDULER_DISABLED=1` on the API so ticks are not doubled.
//! - Without them it prints exactly that and idles (the API's
//!   in-process scheduler is then the driver); it never pretends
//!   to have run jobs it did not run.
//!
//! Only plain `http://` API URLs are supported by this tiny
//! client; put the worker on the same host/network as the API or
//! drive the endpoint from cron with a full HTTP client.

use tokio::io::{AsyncReadExt, AsyncWriteExt};

/// Parse `http://host[:port][/...]` into (host, port).
fn parse_http_url(url: &str) -> Option<(String, u16)> {
    let rest = url.trim().strip_prefix("http://")?;
    let authority = rest.split('/').next()?;
    if authority.is_empty() {
        return None;
    }
    match authority.rsplit_once(':') {
        Some((host, port)) if !host.is_empty() => {
            Some((host.to_string(), port.parse().ok()?))
        }
        _ => Some((authority.to_string(), 80)),
    }
}

/// POST the scheduler trigger once; returns the response body.
async fn trigger_scheduler(host: &str, port: u16, token: &str) -> Result<String, String> {
    let mut stream = tokio::net::TcpStream::connect((host, port))
        .await
        .map_err(|e| format!("connect {host}:{port}: {e}"))?;
    let request = format!(
        "POST /api/v1/admin/scheduler/run HTTP/1.1\r\n\
         Host: {host}:{port}\r\n\
         Authorization: Bearer {token}\r\n\
         Content-Type: application/json\r\n\
         Content-Length: 2\r\n\
         Connection: close\r\n\r\n{{}}"
    );
    stream
        .write_all(request.as_bytes())
        .await
        .map_err(|e| format!("write: {e}"))?;
    let mut response = String::new();
    stream
        .read_to_string(&mut response)
        .await
        .map_err(|e| format!("read: {e}"))?;
    let status_ok = response
        .lines()
        .next()
        .is_some_and(|line| line.contains(" 200 "));
    let body = response
        .split_once("\r\n\r\n")
        .map(|(_, body)| body.trim().to_string())
        .unwrap_or_default();
    if status_ok {
        Ok(body)
    } else {
        Err(format!(
            "scheduler trigger failed: {}",
            response.lines().next().unwrap_or("no response")
        ))
    }
}

#[tokio::main]
async fn main() {
    println!(
        "MiraclePay worker v{} started (job engines: webhook delivery, settlements, subscriptions, notifications; scheduler runs in the API process)",
        env!("CARGO_PKG_VERSION")
    );
    let api_url = std::env::var("MIRACLEPAY_API_URL").ok();
    let token = std::env::var("MIRACLEPAY_ADMIN_TOKEN").ok();
    let (host, port, token) = match (api_url.as_deref(), token) {
        (Some(url), Some(token)) if !token.trim().is_empty() => match parse_http_url(url) {
            Some((host, port)) => (host, port, token),
            None => {
                eprintln!(
                    "[miraclepay-worker] MIRACLEPAY_API_URL must be http://host[:port] (got {url:?}); idling"
                );
                idle().await;
                return;
            }
        },
        _ => {
            eprintln!(
                "[miraclepay-worker] MIRACLEPAY_API_URL / MIRACLEPAY_ADMIN_TOKEN not set: \
                 not driving the scheduler (the API in-process scheduler is the driver); idling"
            );
            idle().await;
            return;
        }
    };
    let secs: u64 = std::env::var("WORKER_INTERVAL_SECS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(60)
        .max(5);
    println!(
        "[miraclepay-worker] driving POST /api/v1/admin/scheduler/run on {host}:{port} every {secs}s"
    );
    let mut tick = tokio::time::interval(std::time::Duration::from_secs(secs));
    loop {
        tick.tick().await;
        match trigger_scheduler(&host, port, &token).await {
            Ok(body) => println!("[miraclepay-worker] scheduler tick: {body}"),
            Err(err) => eprintln!("[miraclepay-worker] {err}"),
        }
    }
}

async fn idle() {
    let mut tick = tokio::time::interval(std::time::Duration::from_secs(60));
    loop {
        tick.tick().await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_http_urls() {
        assert_eq!(
            parse_http_url("http://127.0.0.1:8080"),
            Some(("127.0.0.1".to_string(), 8080))
        );
        assert_eq!(
            parse_http_url("http://api.internal"),
            Some(("api.internal".to_string(), 80))
        );
        assert_eq!(parse_http_url("https://example.com"), None);
        assert_eq!(parse_http_url("http://"), None);
    }
}
