//! Custom-domain host resolution (v0.0.8 W5, tenancy-lite).
//!
//! A merchant may register ONE custom domain on their merchant
//! record (`Merchant::custom_domain`). When a request arrives whose
//! `Host` header matches a registered domain, the payer-facing
//! hosted surfaces — the public payment-link API, the hosted
//! checkout API, and the `/pay/<slug>` / `/checkout/<id>` page
//! shells — resolve ONLY within that merchant: a slug or
//! transaction belonging to a different merchant answers 404, as
//! if it did not exist.
//!
//! When the `Host` header matches NO registered custom domain (the
//! platform's default host, in practice), resolution is completely
//! unscoped and behaviour is exactly what it was before this wave.
//!
//! Scope boundary: this is payer-facing only. Dashboard, admin and
//! authenticated merchant APIs are NOT served differently under a
//! custom host; they keep working (or not) exactly as on the
//! default host.

use axum::http::{header, HeaderMap};

use crate::state::AppState;

/// The request's host, canonicalised for comparison against stored
/// custom domains: lower-case, one trailing dot removed, and any
/// `:port` suffix stripped. `None` when no usable Host header is
/// present.
pub fn request_host(headers: &HeaderMap) -> Option<String> {
    let raw = headers.get(header::HOST)?.to_str().ok()?.trim();
    if raw.is_empty() {
        return None;
    }
    // Bracketed IPv6 literal: never a custom domain.
    if raw.starts_with('[') {
        return None;
    }
    let host = raw.split(':').next().unwrap_or(raw);
    let host = host.trim().trim_end_matches('.').to_ascii_lowercase();
    if host.is_empty() {
        None
    } else {
        Some(host)
    }
}

/// The merchant id whose registered custom domain matches the
/// request's `Host` header, or `None` when the request is on the
/// default (unscoped) host.
pub async fn host_merchant(state: &AppState, headers: &HeaderMap) -> Option<String> {
    let host = request_host(headers)?;
    let merchants = state.merchants.read().await;
    merchants
        .values()
        .find(|merchant| merchant.custom_domain.as_deref() == Some(host.as_str()))
        .map(|merchant| merchant.id.clone())
}

/// Whether `merchant_id` is visible under the request's host: true
/// on the default host, and under a custom host only for the
/// merchant that owns that domain. Handlers turn a `false` into
/// their usual 404, so cross-merchant existence is never leaked.
pub async fn visible_under_host(state: &AppState, headers: &HeaderMap, merchant_id: &str) -> bool {
    match host_merchant(state, headers).await {
        Some(owner) => owner == merchant_id,
        None => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn headers_with_host(host: &str) -> HeaderMap {
        let mut headers = HeaderMap::new();
        headers.insert(header::HOST, host.parse().unwrap());
        headers
    }

    #[test]
    fn request_host_strips_port_case_and_trailing_dot() {
        assert_eq!(
            request_host(&headers_with_host("Pay.Shop.Example:8443")).as_deref(),
            Some("pay.shop.example")
        );
        assert_eq!(
            request_host(&headers_with_host("pay.shop.example.")).as_deref(),
            Some("pay.shop.example")
        );
        assert_eq!(request_host(&HeaderMap::new()), None);
        assert_eq!(request_host(&headers_with_host("[::1]:8080")), None);
    }
}
