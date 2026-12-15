//! Binance Pay gateway for MiraclePay (v0.0.9 Wave C).
//!
//! Original clean-room implementation.
//!
//! Binance Pay is Binance's hosted crypto checkout: initiating a
//! payment creates an order server-to-server (API key + API
//! secret from the merchant's gateway config; `api_key` = Binance
//! Pay API key, `api_secret` = Binance Pay API secret, and
//! `extra.api_base` may override the API base URL) and returns
//! Binance's `checkoutUrl` as the redirect target. Requests are
//! signed with Binance Pay's documented HMAC-SHA512 scheme (see
//! [`crate::transport::binance_pay_signature`]); the secret never
//! leaves this process. Without credentials the adapter reports
//! [`GatewayError::NotConfigured`] — a redirect URL is never
//! fabricated.
//!
//! Completion is proven by the signed webhook receiver in the API
//! crate (`POST /api/v1/webhooks/binancepay`), which verifies the
//! `BinancePay-Signature` header and re-validates the order
//! server-to-server before settling; this adapter's `verify`
//! therefore stays unverified, exactly like the other hosted
//! adapters. Refunds go through Binance's merchant panel / API
//! outside this adapter and report as unsupported (manual) here.
//!
//! This is distinct from the manual `crypto` gateway
//! ([`crate::crypto`]): that rail collects BTC/USDT at the
//! merchant's own addresses with merchant confirmation and no
//! provider involved, while Binance Pay is a provider-hosted
//! checkout with provider-proven completion. Custody of funds
//! settled through Binance Pay sits with Binance until the
//! merchant withdraws — that is the merchant's provider-account
//! decision, recorded in `docs/gateway-setup.md`.

use async_trait::async_trait;

use crate::traits::PaymentGateway;
use crate::transport::{call_blocking, major_amount, BinancePayConfig, ReqwestTransport};
use crate::types::{
    GatewayConfig, GatewayError, GatewayId, InitiatedPayment, PaymentRequest, RefundRequest,
    RefundResult, VerifyResult,
};

/// Payment gateway for Binance Pay (hosted crypto checkout).
pub struct BinancePayGateway {
    config: Option<GatewayConfig>,
}

impl BinancePayGateway {
    /// A gateway with no configuration. Every operation that needs
    /// a configuration fails with [`GatewayError::NotConfigured`].
    pub fn new_unconfigured() -> Self {
        BinancePayGateway { config: None }
    }

    /// A gateway using the given configuration.
    pub fn with_config(config: GatewayConfig) -> Self {
        BinancePayGateway {
            config: Some(config),
        }
    }

    /// The provider configuration derived from the stored gateway
    /// config, when complete: config present, enabled, and both
    /// the API key (`api_key`) and API secret (`api_secret`)
    /// non-empty.
    fn provider_config(&self) -> Option<BinancePayConfig> {
        let config = self.config.as_ref()?;
        if !config.enabled {
            return None;
        }
        BinancePayConfig::from_gateway_config(config).ok()
    }
}

impl Default for BinancePayGateway {
    fn default() -> Self {
        Self::new_unconfigured()
    }
}

/// A fresh Binance Pay nonce: 32 hex characters derived from the
/// current time and process id. Binance requires the nonce to be
/// unique per request; it is not a secret.
fn fresh_nonce() -> String {
    let now = chrono::Utc::now();
    format!(
        "{:016x}{:08x}{:08x}",
        now.timestamp_nanos_opt().unwrap_or_default() as u64,
        std::process::id(),
        now.timestamp_subsec_nanos()
    )
}

#[async_trait]
impl PaymentGateway for BinancePayGateway {
    fn id(&self) -> GatewayId {
        GatewayId::BinancePay
    }

    fn display_name(&self) -> &str {
        "Binance Pay"
    }

    fn is_configured(&self) -> bool {
        self.provider_config().is_some()
    }

    async fn initiate(&self, req: &PaymentRequest) -> Result<InitiatedPayment, GatewayError> {
        let provider = self
            .provider_config()
            .ok_or_else(|| GatewayError::NotConfigured("binancepay".into()))?;

        // The return URLs ride on the caller's callback_url (the
        // checkout origin). Without a callback origin there is
        // nowhere honest to send the payer back to, so initiation
        // refuses — same rule as the aamarPay adapter.
        let callback = req
            .callback_url
            .as_deref()
            .filter(|u| !u.trim().is_empty())
            .ok_or_else(|| {
                GatewayError::InvalidConfig(
                    "binancepay initiation requires a callback_url (checkout origin)".into(),
                )
            })?
            .trim_end_matches('/')
            .to_string();
        let amount_major = major_amount(req.amount.amount_minor);
        let currency = req.amount.currency.code().to_string();
        let merchant_trade_no = req.reference.clone();
        let timestamp_ms = chrono::Utc::now().timestamp_millis();
        let nonce = fresh_nonce();

        // The shared transport is blocking; run it off the async
        // runtime (see transport::call_blocking).
        let order = call_blocking(move || {
            let transport = ReqwestTransport::new()?;
            crate::transport::binance_pay_create_order(
                &transport,
                &provider,
                &merchant_trade_no,
                &amount_major,
                &currency,
                "MiraclePay payment",
                &callback,
                &callback,
                timestamp_ms,
                &nonce,
            )
        })?;

        Ok(InitiatedPayment {
            provider_ref: req.reference.clone(),
            redirect_url: Some(order.checkout_url),
            instructions: None,
            expires_at: None,
        })
    }

    async fn verify(&self, provider_ref: &str) -> Result<VerifyResult, GatewayError> {
        if !self.is_configured() {
            return Err(GatewayError::NotConfigured("binancepay".into()));
        }

        // Nothing is verified here: completion is proven by the
        // signed webhook receiver, which re-validates the order
        // with Binance's order-query API before settling. This
        // always returns an unverified result rather than claiming
        // a confirmation it cannot back up.
        Ok(VerifyResult {
            provider_trx_id: provider_ref.to_string(),
            amount_minor: 0,
            sender: None,
            verified: false,
        })
    }

    async fn refund(&self, _req: &RefundRequest) -> Result<RefundResult, GatewayError> {
        Err(GatewayError::Unsupported(
            "binancepay refunds are manual".into(),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use miraclepay_domain::{Currency, Money};

    fn config(enabled: bool, api_key: Option<&str>, api_secret: Option<&str>) -> GatewayConfig {
        GatewayConfig {
            gateway: GatewayId::BinancePay,
            merchant_number: None,
            api_key: api_key.map(str::to_string),
            api_secret: api_secret.map(str::to_string),
            extra: serde_json::Value::Null,
            sandbox: false,
            enabled,
            fee_fixed_minor: None,
            fee_percent_bps: None,
            min_amount_minor: None,
            max_amount_minor: None,
        }
    }

    fn sample_request() -> PaymentRequest {
        PaymentRequest {
            merchant_id: "merchant-1".to_string(),
            amount: Money::new(2_500, Currency::USD),
            reference: "MP-TEST-009".to_string(),
            customer_name: None,
            customer_email: None,
            customer_phone: None,
            callback_url: Some("https://shop.example".to_string()),
            metadata: serde_json::Value::Null,
        }
    }

    #[test]
    fn unconfigured_gateway_reports_not_configured() {
        let gateway = BinancePayGateway::new_unconfigured();
        assert_eq!(gateway.id(), GatewayId::BinancePay);
        assert_eq!(gateway.display_name(), "Binance Pay");
        assert!(!gateway.is_configured());
    }

    #[test]
    fn both_credentials_required_for_configuration() {
        let key_only = BinancePayGateway::with_config(config(true, Some("key123"), None));
        assert!(!key_only.is_configured());
        let secret_only = BinancePayGateway::with_config(config(true, None, Some("secret123")));
        assert!(!secret_only.is_configured());
        let disabled =
            BinancePayGateway::with_config(config(false, Some("key123"), Some("secret123")));
        assert!(!disabled.is_configured());
        let blank = BinancePayGateway::with_config(config(true, Some("  "), Some("secret123")));
        assert!(!blank.is_configured());
        let full = BinancePayGateway::with_config(config(true, Some("key123"), Some("secret123")));
        assert!(full.is_configured());
    }

    #[tokio::test]
    async fn unconfigured_initiate_is_not_configured_error() {
        let gateway = BinancePayGateway::new_unconfigured();
        let err = gateway
            .initiate(&sample_request())
            .await
            .expect_err("unconfigured gateway must not initiate a payment");
        assert!(
            matches!(&err, GatewayError::NotConfigured(name) if name == "binancepay"),
            "expected NotConfigured(\"binancepay\"), got: {err:?}"
        );
    }

    #[tokio::test]
    async fn configured_without_callback_url_refuses() {
        let gateway =
            BinancePayGateway::with_config(config(true, Some("key123"), Some("secret123")));
        let mut req = sample_request();
        req.callback_url = None;
        let err = gateway
            .initiate(&req)
            .await
            .expect_err("no callback origin, no initiation");
        assert!(
            matches!(&err, GatewayError::InvalidConfig(msg) if msg.contains("callback_url")),
            "got: {err:?}"
        );
    }

    #[tokio::test]
    async fn configured_verify_is_unverified_until_webhook_validates() {
        let gateway =
            BinancePayGateway::with_config(config(true, Some("key123"), Some("secret123")));
        let result = gateway
            .verify("MP-TEST-009")
            .await
            .expect("configured gateway should answer a verify call");
        assert!(!result.verified);
        assert_eq!(result.amount_minor, 0);
    }

    #[tokio::test]
    async fn refund_is_unsupported() {
        let gateway =
            BinancePayGateway::with_config(config(true, Some("key123"), Some("secret123")));
        let err = gateway
            .refund(&RefundRequest {
                provider_ref: "MP-TEST-009".to_string(),
                amount_minor: 2_500,
                reason: None,
            })
            .await
            .expect_err("binancepay refunds are manual in this adapter");
        assert!(
            matches!(&err, GatewayError::Unsupported(msg) if msg == "binancepay refunds are manual"),
            "got: {err:?}"
        );
    }

    #[test]
    fn nonce_is_32_hex_chars() {
        let nonce = fresh_nonce();
        assert_eq!(nonce.len(), 32);
        assert!(nonce.chars().all(|c| c.is_ascii_hexdigit()));
    }
}
