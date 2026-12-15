//! Manual crypto gateway for MiraclePay (v0.0.8 W2).
//!
//! Original clean-room implementation.
//!
//! The crypto gateway is the manual-bank-transfer pattern applied
//! to cryptocurrency: there is no provider, no hosted redirect, and
//! — honestly — **no on-chain verification**. The merchant
//! configures one receiving address per asset in the gateway
//! config's `extra["addresses"]` object:
//!
//! ```json
//! { "addresses": { "btc": "bc1q…", "usdt": "T…" } }
//! ```
//!
//! Initiating a payment returns instructions telling the payer to
//! send the exact amount to the address of the asset they choose
//! (the hosted checkout page shows ONLY the chosen asset's address
//! — see the payer-safety predicate in the API crate) and to submit
//! the resulting transaction hash at checkout. The transaction then
//! sits in `Processing` until the **merchant confirms receipt
//! themselves** through the merchant confirm path
//! (`POST /transactions/:id/confirm`), exactly like the
//! manual-bank-transfer plugin gateway. [`CryptoGateway::verify`]
//! therefore always reports *unverified*: this module never claims
//! a confirmation it cannot back up, and nothing in the platform
//! settles a crypto payment automatically. Refunds are likewise
//! handled manually by the merchant, outside the gateway.

use async_trait::async_trait;

use crate::traits::PaymentGateway;
use crate::types::{
    GatewayConfig, GatewayError, GatewayId, InitiatedPayment, PaymentRequest, RefundRequest,
    RefundResult, VerifyResult,
};

/// The crypto assets this gateway supports, in canonical
/// (checkout display) order. Asset keys in configuration and API
/// payloads are these lowercase tickers.
pub const SUPPORTED_ASSETS: [&str; 2] = ["btc", "usdt"];

/// Human-readable name of a supported asset, e.g. `"Bitcoin"`.
pub fn asset_display_name(asset: &str) -> Option<&'static str> {
    match asset.trim().to_ascii_lowercase().as_str() {
        "btc" => Some("Bitcoin (BTC)"),
        "usdt" => Some("Tether (USDT)"),
        _ => None,
    }
}

/// Normalise an asset key supplied by a payer or merchant
/// (trim + lowercase) and return it when it names a supported
/// asset.
pub fn normalize_asset(asset: &str) -> Option<String> {
    let normalized = asset.trim().to_ascii_lowercase();
    SUPPORTED_ASSETS
        .contains(&normalized.as_str())
        .then_some(normalized)
}

/// The configured receiving addresses of a crypto gateway config,
/// as `(asset, address)` pairs in [`SUPPORTED_ASSETS`] order.
///
/// Reads `extra["addresses"]`: keys are normalised (so `"BTC"` and
/// `" btc "` both name the BTC address), unsupported assets are
/// ignored, and blank / non-string values are dropped. This is the
/// single parsing rule shared by the adapter and by the API's
/// payer-safe exposure predicate, so the address a payer is shown
/// is always one the adapter itself accepts as configured.
pub fn configured_addresses(config: &GatewayConfig) -> Vec<(String, String)> {
    let Some(addresses) = config
        .extra
        .get("addresses")
        .and_then(serde_json::Value::as_object)
    else {
        return Vec::new();
    };
    SUPPORTED_ASSETS
        .iter()
        .filter_map(|asset| {
            addresses
                .iter()
                .find(|(key, _)| key.trim().eq_ignore_ascii_case(asset))
                .and_then(|(_, value)| value.as_str())
                .map(str::trim)
                .filter(|address| !address.is_empty())
                .map(|address| (asset.to_string(), address.to_string()))
        })
        .collect()
}

/// The configured receiving address for one asset, when the config
/// carries a usable one (see [`configured_addresses`]).
pub fn address_for(config: &GatewayConfig, asset: &str) -> Option<String> {
    let asset = normalize_asset(asset)?;
    configured_addresses(config)
        .into_iter()
        .find(|(candidate, _)| candidate == &asset)
        .map(|(_, address)| address)
}

/// Payment gateway for manual crypto payments (BTC / USDT).
///
/// Holds an optional [`GatewayConfig`]; a gateway built with
/// [`CryptoGateway::new_unconfigured`] (or with a disabled config,
/// or with no usable receiving address) reports itself as not
/// configured and refuses to initiate or verify payments.
pub struct CryptoGateway {
    config: Option<GatewayConfig>,
}

impl CryptoGateway {
    /// A gateway with no configuration. Every operation that needs
    /// a configuration fails with [`GatewayError::NotConfigured`].
    pub fn new_unconfigured() -> Self {
        CryptoGateway { config: None }
    }

    /// A gateway using the given configuration.
    pub fn with_config(config: GatewayConfig) -> Self {
        CryptoGateway {
            config: Some(config),
        }
    }

    /// The enabled configuration, when one is present.
    fn enabled_config(&self) -> Option<&GatewayConfig> {
        self.config.as_ref().filter(|config| config.enabled)
    }

    /// The payer-facing instructions for a payment: send the exact
    /// amount in the chosen asset to the merchant's address for
    /// that asset (shown on the checkout page — only the chosen
    /// asset's address is ever shown), then submit the transaction
    /// hash. The merchant confirms receipt manually; nothing is
    /// verified on-chain by this platform.
    fn instructions(&self, config: &GatewayConfig, req: &PaymentRequest) -> String {
        let assets = configured_addresses(config)
            .iter()
            .map(|(asset, _)| {
                asset_display_name(asset)
                    .unwrap_or(asset.as_str())
                    .to_string()
            })
            .collect::<Vec<_>>()
            .join(" or ");
        format!(
            "Pay with crypto ({assets}):\n\
             1. On the checkout page, choose the asset you want to pay with.\n\
             2. Send exactly {amount} worth of that asset to the merchant address \
                shown for the chosen asset — send to that address only.\n\
             3. Keep the transaction hash (txid) from your wallet or exchange.\n\
             4. Enter your sending wallet address and the transaction hash in the \
                form below, with reference {reference}.\n\
             5. The merchant checks their wallet and confirms receipt manually — \
                your payment is complete once the merchant has confirmed it. \
                This platform does not verify the payment on-chain.",
            amount = req.amount.format_display(),
            reference = req.reference,
        )
    }
}

impl Default for CryptoGateway {
    fn default() -> Self {
        Self::new_unconfigured()
    }
}

#[async_trait]
impl PaymentGateway for CryptoGateway {
    fn id(&self) -> GatewayId {
        GatewayId::Crypto
    }

    fn display_name(&self) -> &str {
        "Crypto"
    }

    fn is_configured(&self) -> bool {
        self.enabled_config()
            .map(|config| !configured_addresses(config).is_empty())
            .unwrap_or(false)
    }

    async fn initiate(&self, req: &PaymentRequest) -> Result<InitiatedPayment, GatewayError> {
        let config = self
            .enabled_config()
            .filter(|config| !configured_addresses(config).is_empty())
            .ok_or_else(|| GatewayError::NotConfigured("crypto".into()))?;

        Ok(InitiatedPayment {
            provider_ref: req.reference.clone(),
            redirect_url: None,
            instructions: Some(self.instructions(config, req)),
            expires_at: None,
        })
    }

    async fn verify(&self, provider_ref: &str) -> Result<VerifyResult, GatewayError> {
        if !self.is_configured() {
            return Err(GatewayError::NotConfigured("crypto".into()));
        }

        // Crypto payments have no provider to ask and this platform
        // performs NO on-chain lookup: verification is the
        // merchant's own check of their wallet against the
        // transaction hash the payer submitted, settled through the
        // merchant confirm path. Until the merchant confirms,
        // nothing is verified, so this always returns an unverified
        // result rather than claiming a confirmation it cannot
        // back up.
        Ok(VerifyResult {
            provider_trx_id: provider_ref.to_string(),
            amount_minor: 0,
            sender: None,
            verified: false,
        })
    }

    async fn refund(&self, _req: &RefundRequest) -> Result<RefundResult, GatewayError> {
        Err(GatewayError::Unsupported(
            "crypto refunds are handled by the merchant".into(),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use miraclepay_domain::{Currency, Money};

    const BTC_ADDRESS: &str = "bc1qxy2kgdygjrsqtzq2n0yrf2493p83kkfjhx0wlh";
    const USDT_ADDRESS: &str = "TJk3FakeUsdtAddressForTestsOnly123456";

    fn config(enabled: bool, extra: serde_json::Value) -> GatewayConfig {
        GatewayConfig {
            gateway: GatewayId::Crypto,
            merchant_number: None,
            api_key: None,
            api_secret: None,
            extra,
            sandbox: false,
            enabled,
            fee_fixed_minor: None,
            fee_percent_bps: None,
            min_amount_minor: None,
            max_amount_minor: None,
        }
    }

    fn full_config(enabled: bool) -> GatewayConfig {
        config(
            enabled,
            serde_json::json!({
                "addresses": { "btc": BTC_ADDRESS, "usdt": USDT_ADDRESS }
            }),
        )
    }

    fn configured_gateway() -> CryptoGateway {
        CryptoGateway::with_config(full_config(true))
    }

    fn sample_request() -> PaymentRequest {
        PaymentRequest {
            merchant_id: "merchant-1".to_string(),
            amount: Money::new(50_000, Currency::BDT),
            reference: "MP-TEST-001".to_string(),
            customer_name: None,
            customer_email: None,
            customer_phone: None,
            callback_url: None,
            metadata: serde_json::Value::Null,
        }
    }

    #[test]
    fn unconfigured_gateway_reports_not_configured() {
        let gateway = CryptoGateway::new_unconfigured();
        assert_eq!(gateway.id(), GatewayId::Crypto);
        assert_eq!(gateway.display_name(), "Crypto");
        assert!(!gateway.is_configured());
        assert!(!CryptoGateway::default().is_configured());
    }

    #[test]
    fn configured_requires_enabled_and_at_least_one_address() {
        assert!(configured_gateway().is_configured());
        // Disabled config: not configured even with addresses.
        assert!(!CryptoGateway::with_config(full_config(false)).is_configured());
        // Enabled but no addresses object at all.
        assert!(!CryptoGateway::with_config(config(true, serde_json::json!({}))).is_configured());
        // Enabled but every address blank.
        assert!(!CryptoGateway::with_config(config(
            true,
            serde_json::json!({ "addresses": { "btc": "  ", "usdt": "" } }),
        ))
        .is_configured());
        // One usable address is enough.
        assert!(CryptoGateway::with_config(config(
            true,
            serde_json::json!({ "addresses": { "usdt": USDT_ADDRESS } }),
        ))
        .is_configured());
    }

    #[test]
    fn configured_addresses_normalises_and_filters() {
        let cfg = config(
            true,
            serde_json::json!({
                "addresses": {
                    " BTC ": format!("  {BTC_ADDRESS}  "),
                    "usdt": USDT_ADDRESS,
                    "eth": "0xFakeEthAddressMustBeIgnored",
                    "doge": 42,
                }
            }),
        );
        assert_eq!(
            configured_addresses(&cfg),
            vec![
                ("btc".to_string(), BTC_ADDRESS.to_string()),
                ("usdt".to_string(), USDT_ADDRESS.to_string()),
            ],
            "keys normalise, values trim, unsupported/non-string assets drop, order is canonical"
        );
        assert_eq!(address_for(&cfg, "BTC"), Some(BTC_ADDRESS.to_string()));
        assert_eq!(address_for(&cfg, "usdt"), Some(USDT_ADDRESS.to_string()));
        assert_eq!(address_for(&cfg, "eth"), None);
        assert_eq!(address_for(&cfg, ""), None);
        // No addresses object → nothing configured.
        assert!(configured_addresses(&config(true, serde_json::Value::Null)).is_empty());
    }

    #[tokio::test]
    async fn unconfigured_operations_are_not_configured_errors() {
        let gateway = CryptoGateway::new_unconfigured();
        let err = gateway
            .initiate(&sample_request())
            .await
            .expect_err("unconfigured gateway must not initiate a payment");
        assert!(
            matches!(&err, GatewayError::NotConfigured(name) if name == "crypto"),
            "expected NotConfigured(\"crypto\"), got: {err:?}"
        );
        let err = gateway
            .verify("MP-TEST-001")
            .await
            .expect_err("unconfigured gateway must not verify a payment");
        assert!(
            matches!(&err, GatewayError::NotConfigured(name) if name == "crypto"),
            "expected NotConfigured(\"crypto\"), got: {err:?}"
        );
    }

    #[tokio::test]
    async fn initiate_instructions_name_assets_but_no_addresses() {
        let gateway = configured_gateway();
        let initiated = gateway
            .initiate(&sample_request())
            .await
            .expect("configured gateway should initiate a payment");
        assert_eq!(initiated.provider_ref, "MP-TEST-001");
        assert_eq!(initiated.redirect_url, None);
        assert!(initiated.expires_at.is_none());
        let instructions = initiated
            .instructions
            .expect("crypto gateway must return payment instructions");
        assert!(instructions.contains("Bitcoin (BTC)"), "{instructions}");
        assert!(instructions.contains("Tether (USDT)"), "{instructions}");
        assert!(instructions.contains("BDT 500.00"), "{instructions}");
        assert!(instructions.contains("MP-TEST-001"), "{instructions}");
        assert!(
            instructions.contains("does not verify the payment on-chain"),
            "instructions must be honest about merchant confirmation: {instructions}"
        );
        // The adapter's instructions never embed a receiving
        // address: the payer sees exactly one address — the chosen
        // asset's — on the hosted checkout surface only.
        assert!(!instructions.contains(BTC_ADDRESS), "{instructions}");
        assert!(!instructions.contains(USDT_ADDRESS), "{instructions}");
    }

    #[tokio::test]
    async fn configured_verify_is_unverified_pending_merchant_confirm() {
        let gateway = configured_gateway();
        let result = gateway
            .verify("MP-TEST-001")
            .await
            .expect("configured gateway should answer a verify call");
        assert_eq!(result.provider_trx_id, "MP-TEST-001");
        assert_eq!(result.amount_minor, 0);
        assert_eq!(result.sender, None);
        assert!(
            !result.verified,
            "crypto verify must never claim on-chain verification"
        );
    }

    #[tokio::test]
    async fn refund_is_unsupported() {
        let gateway = configured_gateway();
        let err = gateway
            .refund(&RefundRequest {
                provider_ref: "MP-TEST-001".to_string(),
                amount_minor: 50_000,
                reason: None,
            })
            .await
            .expect_err("crypto refunds are handled by the merchant, never automatic");
        assert!(
            matches!(&err, GatewayError::Unsupported(msg) if msg == "crypto refunds are handled by the merchant"),
            "expected Unsupported(\"crypto refunds are handled by the merchant\"), got: {err:?}"
        );
    }
}
