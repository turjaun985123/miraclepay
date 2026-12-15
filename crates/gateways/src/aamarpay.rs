//! aamarPay gateway for MiraclePay (v0.0.8 W1).
//!
//! Original clean-room implementation.
//!
//! aamarPay is Bangladesh's second hosted card/wallet aggregator.
//! Like SSLCommerz it uses a *hosted* checkout: initiating a
//! payment creates a session server-to-server (store id +
//! signature key from the merchant's gateway config; `api_key` =
//! store id, `api_secret` = signature key, the config's `sandbox`
//! flag picks the sandbox vs live host, and `extra.api_base` may
//! override the API base URL) and returns aamarPay's
//! `payment_url` as the redirect target. Without credentials the
//! adapter reports [`GatewayError::NotConfigured`] — a redirect
//! URL is never fabricated.
//!
//! Completion is proven by the IPN receiver in the API crate,
//! which re-validates the payment with aamarPay's transaction
//! check API before settling; this adapter's `verify` therefore
//! stays unverified, exactly like the other hosted adapters.
//! Refunds go through aamarPay's merchant panel / API outside
//! this adapter and report as unsupported (manual) here.

use async_trait::async_trait;

use crate::traits::PaymentGateway;
use crate::transport::{call_blocking, major_amount, AamarpayConfig, ReqwestTransport};
use crate::types::{
    GatewayConfig, GatewayError, GatewayId, InitiatedPayment, PaymentRequest, RefundRequest,
    RefundResult, VerifyResult,
};

/// Payment gateway for aamarPay (hosted aggregator flow).
pub struct AamarpayGateway {
    config: Option<GatewayConfig>,
}

impl AamarpayGateway {
    /// A gateway with no configuration. Every operation that needs
    /// a configuration fails with [`GatewayError::NotConfigured`].
    pub fn new_unconfigured() -> Self {
        AamarpayGateway { config: None }
    }

    /// A gateway using the given configuration.
    pub fn with_config(config: GatewayConfig) -> Self {
        AamarpayGateway {
            config: Some(config),
        }
    }

    /// The provider configuration derived from the stored gateway
    /// config, when complete: config present, enabled, and both
    /// the store id (`api_key`) and signature key (`api_secret`)
    /// non-empty.
    fn provider_config(&self) -> Option<AamarpayConfig> {
        let config = self.config.as_ref()?;
        if !config.enabled {
            return None;
        }
        AamarpayConfig::from_gateway_config(config).ok()
    }
}

impl Default for AamarpayGateway {
    fn default() -> Self {
        Self::new_unconfigured()
    }
}

#[async_trait]
impl PaymentGateway for AamarpayGateway {
    fn id(&self) -> GatewayId {
        GatewayId::Aamarpay
    }

    fn display_name(&self) -> &str {
        "aamarPay"
    }

    fn is_configured(&self) -> bool {
        self.provider_config().is_some()
    }

    async fn initiate(&self, req: &PaymentRequest) -> Result<InitiatedPayment, GatewayError> {
        let provider = self
            .provider_config()
            .ok_or_else(|| GatewayError::NotConfigured("aamarpay".into()))?;

        // The return URLs ride on the caller's callback_url (the
        // checkout origin); the success URL points at the IPN
        // receiver registered in the API crate so the provider can
        // reach it. Without a callback origin there is nowhere
        // honest to send the payer back to, so initiation refuses.
        let callback = req
            .callback_url
            .as_deref()
            .filter(|u| !u.trim().is_empty())
            .ok_or_else(|| {
                GatewayError::InvalidConfig(
                    "aamarpay initiation requires a callback_url (checkout origin)".into(),
                )
            })?
            .trim_end_matches('/')
            .to_string();
        let success_url = format!("{callback}/api/v1/webhooks/aamarpay");
        let fail_url = callback.clone();
        let cancel_url = callback.clone();
        let amount_major = major_amount(req.amount.amount_minor);
        let currency = req.amount.currency.code().to_string();
        let tran_id = req.reference.clone();

        // The shared transport is blocking; run it off the async
        // runtime (see transport::call_blocking).
        let session = call_blocking(move || {
            let transport = ReqwestTransport::new()?;
            crate::transport::aamarpay_create_session(
                &transport,
                &provider,
                &amount_major,
                &currency,
                &tran_id,
                &success_url,
                &fail_url,
                &cancel_url,
                "MiraclePay payment",
            )
        })?;

        Ok(InitiatedPayment {
            provider_ref: req.reference.clone(),
            redirect_url: Some(session.payment_url),
            instructions: None,
            expires_at: None,
        })
    }

    async fn verify(&self, provider_ref: &str) -> Result<VerifyResult, GatewayError> {
        if !self.is_configured() {
            return Err(GatewayError::NotConfigured("aamarpay".into()));
        }

        // Nothing is verified here: completion is proven by the
        // IPN receiver, which re-validates with aamarPay's
        // transaction check API before settling. This always
        // returns an unverified result rather than claiming a
        // confirmation it cannot back up.
        Ok(VerifyResult {
            provider_trx_id: provider_ref.to_string(),
            amount_minor: 0,
            sender: None,
            verified: false,
        })
    }

    async fn refund(&self, _req: &RefundRequest) -> Result<RefundResult, GatewayError> {
        Err(GatewayError::Unsupported(
            "aamarpay refunds are manual".into(),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use miraclepay_domain::{Currency, Money};

    fn config(enabled: bool, api_key: Option<&str>, api_secret: Option<&str>) -> GatewayConfig {
        GatewayConfig {
            gateway: GatewayId::Aamarpay,
            merchant_number: None,
            api_key: api_key.map(str::to_string),
            api_secret: api_secret.map(str::to_string),
            extra: serde_json::Value::Null,
            sandbox: true,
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
            amount: Money::new(50_000, Currency::BDT),
            reference: "MP-TEST-001".to_string(),
            customer_name: None,
            customer_email: None,
            customer_phone: None,
            callback_url: Some("https://shop.example".to_string()),
            metadata: serde_json::Value::Null,
        }
    }

    #[test]
    fn unconfigured_gateway_reports_not_configured() {
        let gateway = AamarpayGateway::new_unconfigured();
        assert_eq!(gateway.id(), GatewayId::Aamarpay);
        assert_eq!(gateway.display_name(), "aamarPay");
        assert!(!gateway.is_configured());
    }

    #[test]
    fn store_credentials_required_for_configuration() {
        let key_only = AamarpayGateway::with_config(config(true, Some("store123"), None));
        assert!(!key_only.is_configured());
        let disabled =
            AamarpayGateway::with_config(config(false, Some("store123"), Some("sig123")));
        assert!(!disabled.is_configured());
        let full = AamarpayGateway::with_config(config(true, Some("store123"), Some("sig123")));
        assert!(full.is_configured());
    }

    #[tokio::test]
    async fn unconfigured_initiate_is_not_configured_error() {
        let gateway = AamarpayGateway::new_unconfigured();
        let err = gateway
            .initiate(&sample_request())
            .await
            .expect_err("unconfigured gateway must not initiate a payment");
        assert!(
            matches!(&err, GatewayError::NotConfigured(name) if name == "aamarpay"),
            "expected NotConfigured(\"aamarpay\"), got: {err:?}"
        );
    }

    #[tokio::test]
    async fn configured_verify_is_unverified_until_ipn_validates() {
        let gateway = AamarpayGateway::with_config(config(true, Some("store123"), Some("sig123")));
        let result = gateway
            .verify("MP-TEST-001")
            .await
            .expect("configured gateway should answer a verify call");
        assert!(!result.verified);
        assert_eq!(result.amount_minor, 0);
    }

    #[tokio::test]
    async fn refund_is_unsupported() {
        let gateway = AamarpayGateway::with_config(config(true, Some("store123"), Some("sig123")));
        let err = gateway
            .refund(&RefundRequest {
                provider_ref: "MP-TEST-001".to_string(),
                amount_minor: 50_000,
                reason: None,
            })
            .await
            .expect_err("aamarpay refunds are manual in this adapter");
        assert!(
            matches!(&err, GatewayError::Unsupported(msg) if msg == "aamarpay refunds are manual"),
            "got: {err:?}"
        );
    }
}
