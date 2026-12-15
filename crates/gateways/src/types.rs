//! Shared types for MiraclePay payment gateways.
//!
//! Original clean-room implementation for MiraclePay v0.0.1.
//!
//! This module defines the vocabulary every gateway adapter in this
//! crate speaks: which gateway a payment belongs to ([`GatewayId`]),
//! how a gateway is configured for a merchant ([`GatewayConfig`]),
//! what a caller asks for when starting a payment
//! ([`PaymentRequest`]) and what an adapter returns
//! ([`InitiatedPayment`], [`VerifyResult`], [`RefundResult`]), plus
//! the single error type ([`GatewayError`]) adapters report failures
//! with. Keeping these types in one place lets adapters stay small,
//! single-responsibility units that are interchangeable behind a
//! common interface.

use serde::{Deserialize, Serialize};

use miraclepay_domain::money::Money;

/// A payment gateway supported by MiraclePay.
///
/// The variants cover the mobile-money and card/wallet gateways of
/// the three launch markets — Bangladesh, India, and Pakistan — plus
/// the global card processors and a manual (offline / hand-verified)
/// channel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GatewayId {
    /// bKash mobile money (Bangladesh).
    Bkash,
    /// Nagad mobile money (Bangladesh).
    Nagad,
    /// Rocket mobile banking by Dutch-Bangla Bank (Bangladesh).
    Rocket,
    /// Upay mobile money (Bangladesh).
    Upay,
    /// SureCash mobile money (Bangladesh).
    Surecash,
    /// Cellfin mobile banking by Islami Bank (Bangladesh).
    Cellfin,
    /// TAP — Trust Axiata Pay mobile money (Bangladesh).
    Tap,
    /// OK Wallet mobile money by ONE Bank (Bangladesh).
    OkWallet,
    /// Islami Bank Bangladesh (IBBL) bank transfer (Bangladesh).
    Ibbl,
    /// Dutch-Bangla Bank (DBBL) bank transfer (Bangladesh).
    /// Distinct from [`GatewayId::Rocket`], DBBL's mobile banking.
    DbblBank,
    /// BRAC Bank bank transfer (Bangladesh).
    BracBank,
    /// Agrani Bank bank transfer (Bangladesh).
    Agrani,
    /// Bank Asia bank transfer (Bangladesh).
    BankAsia,
    /// Eastern Bank (EBL) bank transfer (Bangladesh).
    Ebl,
    /// Standard Chartered bank transfer (Bangladesh).
    StandardChartered,
    /// City Bank bank transfer (Bangladesh).
    CityBank,
    /// SSLCommerz hosted card/wallet aggregator (Bangladesh).
    Sslcommerz,
    /// aamarPay hosted card/wallet aggregator (Bangladesh).
    Aamarpay,
    /// Unified Payments Interface bank transfer (India).
    Upi,
    /// Paytm wallet / payments (India).
    Paytm,
    /// PhonePe wallet / UPI (India).
    Phonepe,
    /// Razorpay payment gateway (India).
    Razorpay,
    /// Easypaisa mobile money (Pakistan).
    Easypaisa,
    /// JazzCash mobile money (Pakistan).
    Jazzcash,
    /// Stripe card payments (global).
    Stripe,
    /// PayPal payments (global).
    Paypal,
    /// Binance Pay hosted crypto checkout (global): the payer is
    /// redirected to Binance's hosted page; completion is proven
    /// by the signed Binance Pay webhook / order query, never
    /// assumed. Distinct from [`GatewayId::Crypto`], the manual
    /// merchant-confirmed address rail.
    BinancePay,
    /// Manual crypto payment (global): the customer sends BTC /
    /// USDT to the merchant's per-asset receiving address and a
    /// human confirms receipt — no on-chain verification.
    Crypto,
    /// Manual payment: the customer pays out of band and a human
    /// verifies the transfer before the order is settled.
    Manual,
}

impl GatewayId {
    /// The stable machine-readable identifier of this gateway, e.g.
    /// `"bkash"`.
    ///
    /// This is the value stored in databases, used in API payloads
    /// and configuration files, and accepted by
    /// [`GatewayId::from_str`].
    pub fn as_str(&self) -> &'static str {
        match self {
            GatewayId::Bkash => "bkash",
            GatewayId::Nagad => "nagad",
            GatewayId::Rocket => "rocket",
            GatewayId::Upay => "upay",
            GatewayId::Surecash => "surecash",
            GatewayId::Cellfin => "cellfin",
            GatewayId::Tap => "tap",
            GatewayId::OkWallet => "okwallet",
            GatewayId::Ibbl => "ibbl",
            GatewayId::DbblBank => "dbblbank",
            GatewayId::BracBank => "bracbank",
            GatewayId::Agrani => "agrani",
            GatewayId::BankAsia => "bankasia",
            GatewayId::Ebl => "ebl",
            GatewayId::StandardChartered => "standardchartered",
            GatewayId::CityBank => "citybank",
            GatewayId::Sslcommerz => "sslcommerz",
            GatewayId::Aamarpay => "aamarpay",
            GatewayId::Upi => "upi",
            GatewayId::Paytm => "paytm",
            GatewayId::Phonepe => "phonepe",
            GatewayId::Razorpay => "razorpay",
            GatewayId::Easypaisa => "easypaisa",
            GatewayId::Jazzcash => "jazzcash",
            GatewayId::Stripe => "stripe",
            GatewayId::Paypal => "paypal",
            GatewayId::BinancePay => "binancepay",
            GatewayId::Crypto => "crypto",
            GatewayId::Manual => "manual",
        }
    }

    /// The human-readable brand name of this gateway, e.g. `"bKash"`,
    /// suitable for checkout pages and admin screens.
    pub fn display_name(&self) -> &'static str {
        match self {
            GatewayId::Bkash => "bKash",
            GatewayId::Nagad => "Nagad",
            GatewayId::Rocket => "Rocket",
            GatewayId::Upay => "Upay",
            GatewayId::Surecash => "SureCash",
            GatewayId::Cellfin => "Cellfin",
            GatewayId::Tap => "TAP",
            GatewayId::OkWallet => "OK Wallet",
            GatewayId::Ibbl => "IBBL",
            GatewayId::DbblBank => "DBBL Bank",
            GatewayId::BracBank => "BRAC Bank",
            GatewayId::Agrani => "Agrani Bank",
            GatewayId::BankAsia => "Bank Asia",
            GatewayId::Ebl => "EBL",
            GatewayId::StandardChartered => "Standard Chartered",
            GatewayId::CityBank => "City Bank",
            GatewayId::Sslcommerz => "SSLCommerz",
            GatewayId::Aamarpay => "aamarPay",
            GatewayId::Upi => "UPI",
            GatewayId::Paytm => "Paytm",
            GatewayId::Phonepe => "PhonePe",
            GatewayId::Razorpay => "Razorpay",
            GatewayId::Easypaisa => "Easypaisa",
            GatewayId::Jazzcash => "JazzCash",
            GatewayId::Stripe => "Stripe",
            GatewayId::Paypal => "PayPal",
            GatewayId::BinancePay => "Binance Pay",
            GatewayId::Crypto => "Crypto",
            GatewayId::Manual => "Manual",
        }
    }

    /// The primary country this gateway operates in, as an ISO 3166-1
    /// alpha-2 code: `"BD"` for Bangladesh, `"IN"` for India, `"PK"`
    /// for Pakistan, or `"GLOBAL"` for gateways that are not tied to
    /// a single country.
    pub fn country(&self) -> &'static str {
        match self {
            GatewayId::Bkash
            | GatewayId::Nagad
            | GatewayId::Rocket
            | GatewayId::Upay
            | GatewayId::Surecash
            | GatewayId::Cellfin
            | GatewayId::Tap
            | GatewayId::OkWallet
            | GatewayId::Ibbl
            | GatewayId::DbblBank
            | GatewayId::BracBank
            | GatewayId::Agrani
            | GatewayId::BankAsia
            | GatewayId::Ebl
            | GatewayId::StandardChartered
            | GatewayId::CityBank
            | GatewayId::Sslcommerz
            | GatewayId::Aamarpay => "BD",
            GatewayId::Upi | GatewayId::Paytm | GatewayId::Phonepe | GatewayId::Razorpay => "IN",
            GatewayId::Easypaisa | GatewayId::Jazzcash => "PK",
            GatewayId::Stripe
            | GatewayId::Paypal
            | GatewayId::BinancePay
            | GatewayId::Crypto
            | GatewayId::Manual => "GLOBAL",
        }
    }

    /// Look up a gateway by its identifier.
    ///
    /// Matching is case-insensitive (so `"bkash"`, `"bKash"`, and
    /// `"BKASH"` all resolve to [`GatewayId::Bkash`]) and surrounding
    /// whitespace is ignored. Returns `None` for an identifier the
    /// platform does not support.
    // Option-returning parse, matching Currency::from_code's
    // convention; the FromStr trait (Result-based) is deliberately
    // not implemented for this infallible-shape lookup.
    #[allow(clippy::should_implement_trait)]
    pub fn from_str(s: &str) -> Option<GatewayId> {
        match s.trim().to_ascii_lowercase().as_str() {
            "bkash" => Some(GatewayId::Bkash),
            "nagad" => Some(GatewayId::Nagad),
            "rocket" => Some(GatewayId::Rocket),
            "upay" => Some(GatewayId::Upay),
            "surecash" => Some(GatewayId::Surecash),
            "cellfin" => Some(GatewayId::Cellfin),
            "tap" => Some(GatewayId::Tap),
            "okwallet" | "ok_wallet" | "ok-wallet" => Some(GatewayId::OkWallet),
            "ibbl" => Some(GatewayId::Ibbl),
            // NB: bare "dbbl" is NOT accepted here — it stays the
            // Rocket SMS sender alias in the sms_verify crate. The
            // DBBL *bank transfer* gateway is "dbblbank".
            "dbblbank" | "dbbl_bank" | "dbbl-bank" => Some(GatewayId::DbblBank),
            "bracbank" | "brac_bank" | "brac-bank" => Some(GatewayId::BracBank),
            "agrani" => Some(GatewayId::Agrani),
            "bankasia" | "bank_asia" | "bank-asia" => Some(GatewayId::BankAsia),
            "ebl" | "easternbank" | "eastern_bank" | "eastern-bank" => Some(GatewayId::Ebl),
            "standardchartered" | "standard_chartered" | "standard-chartered" | "scb" => {
                Some(GatewayId::StandardChartered)
            }
            "citybank" | "city_bank" | "city-bank" => Some(GatewayId::CityBank),
            "sslcommerz" => Some(GatewayId::Sslcommerz),
            "aamarpay" | "aamar_pay" | "aamar-pay" => Some(GatewayId::Aamarpay),
            "upi" => Some(GatewayId::Upi),
            "paytm" => Some(GatewayId::Paytm),
            "phonepe" => Some(GatewayId::Phonepe),
            "razorpay" => Some(GatewayId::Razorpay),
            "easypaisa" => Some(GatewayId::Easypaisa),
            "jazzcash" => Some(GatewayId::Jazzcash),
            "stripe" => Some(GatewayId::Stripe),
            "paypal" => Some(GatewayId::Paypal),
            "binancepay" | "binance_pay" | "binance-pay" | "binance" => Some(GatewayId::BinancePay),
            "crypto" | "cryptocurrency" => Some(GatewayId::Crypto),
            "manual" => Some(GatewayId::Manual),
            _ => None,
        }
    }

    /// All gateways supported by the platform, in declaration order.
    pub fn all() -> &'static [GatewayId] {
        &[
            GatewayId::Bkash,
            GatewayId::Nagad,
            GatewayId::Rocket,
            GatewayId::Upay,
            GatewayId::Surecash,
            GatewayId::Cellfin,
            GatewayId::Tap,
            GatewayId::OkWallet,
            GatewayId::Ibbl,
            GatewayId::DbblBank,
            GatewayId::BracBank,
            GatewayId::Agrani,
            GatewayId::BankAsia,
            GatewayId::Ebl,
            GatewayId::StandardChartered,
            GatewayId::CityBank,
            GatewayId::Sslcommerz,
            GatewayId::Aamarpay,
            GatewayId::Upi,
            GatewayId::Paytm,
            GatewayId::Phonepe,
            GatewayId::Razorpay,
            GatewayId::Easypaisa,
            GatewayId::Jazzcash,
            GatewayId::Stripe,
            GatewayId::Paypal,
            GatewayId::BinancePay,
            GatewayId::Crypto,
            GatewayId::Manual,
        ]
    }
}

impl std::fmt::Display for GatewayId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Configuration for one gateway, as stored for a merchant.
///
/// Only the fields a given gateway actually needs are populated; the
/// rest stay `None`. Gateway-specific settings that have no dedicated
/// field here belong in [`GatewayConfig::extra`] so this struct does
/// not grow a new field for every provider quirk.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GatewayConfig {
    /// Which gateway this configuration belongs to.
    pub gateway: GatewayId,
    /// Merchant / agent account number at the provider, when the
    /// gateway identifies merchants by a phone-style number (typical
    /// for mobile-money gateways).
    pub merchant_number: Option<String>,
    /// API key / public credential issued by the provider.
    pub api_key: Option<String>,
    /// API secret / private credential issued by the provider.
    pub api_secret: Option<String>,
    /// Gateway-specific extra settings, as free-form JSON.
    #[serde(default)]
    pub extra: serde_json::Value,
    /// Whether calls should go to the provider's sandbox environment
    /// instead of production.
    pub sandbox: bool,
    /// Whether this gateway is enabled for the merchant. A disabled
    /// gateway must not be offered at checkout or used for new
    /// payments.
    pub enabled: bool,
    /// v0.0.9 Wave A: fixed per-gateway charge added to the payer's
    /// payable amount, in minor units. `None`/absent = no fixed fee.
    #[serde(default)]
    pub fee_fixed_minor: Option<i64>,
    /// v0.0.9 Wave A: percentage per-gateway charge in basis points
    /// of the base amount (100 bps = 1%), added to the payable.
    /// `None`/absent = no percentage fee.
    #[serde(default)]
    pub fee_percent_bps: Option<u32>,
    /// v0.0.9 Wave A: minimum base amount (minor units) this
    /// gateway accepts; `None` = no minimum.
    #[serde(default)]
    pub min_amount_minor: Option<i64>,
    /// v0.0.9 Wave A: maximum base amount (minor units) this
    /// gateway accepts; `None` = no maximum.
    #[serde(default)]
    pub max_amount_minor: Option<i64>,
}

impl GatewayConfig {
    /// Per-gateway fee for a base amount: fixed + percentage of
    /// base. Integer math only; the percentage part rounds half-up
    /// to the nearest minor unit: `(base * bps + 5000) / 10000`
    /// computed in i128 so large amounts cannot overflow.
    pub fn fee_for(&self, base_minor: i64) -> i64 {
        let fixed = self.fee_fixed_minor.unwrap_or(0).max(0);
        let bps = i128::from(self.fee_percent_bps.unwrap_or(0));
        let percent = ((i128::from(base_minor.max(0)) * bps) + 5_000) / 10_000;
        fixed.saturating_add(i64::try_from(percent).unwrap_or(i64::MAX))
    }

    /// Validate fee/limit fields. Returns a human message on error.
    pub fn validate_fee_limits(&self) -> Result<(), String> {
        if self.fee_fixed_minor.is_some_and(|v| v < 0) {
            return Err("fee_fixed_minor must not be negative".to_string());
        }
        if self.fee_percent_bps.is_some_and(|v| v > 10_000) {
            return Err("fee_percent_bps must be at most 10000 (100%)".to_string());
        }
        if self.min_amount_minor.is_some_and(|v| v < 0) {
            return Err("min_amount_minor must not be negative".to_string());
        }
        if self.max_amount_minor.is_some_and(|v| v <= 0) {
            return Err("max_amount_minor must be greater than zero".to_string());
        }
        if let (Some(min), Some(max)) = (self.min_amount_minor, self.max_amount_minor) {
            if min > max {
                return Err("min_amount_minor must not exceed max_amount_minor".to_string());
            }
        }
        Ok(())
    }
}

/// A request to start a payment through a gateway.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PaymentRequest {
    /// The merchant the payment is collected for.
    pub merchant_id: String,
    /// The amount to collect, in an explicit currency.
    pub amount: Money,
    /// The caller's own reference for this payment (for example an
    /// order or invoice identifier). Adapters pass it through to the
    /// provider where supported so payments can be reconciled.
    pub reference: String,
    /// Customer's name, when known.
    pub customer_name: Option<String>,
    /// Customer's email address, when known.
    pub customer_email: Option<String>,
    /// Customer's phone number, when known. Required by most
    /// mobile-money gateways.
    pub customer_phone: Option<String>,
    /// URL the customer or the provider should return to after the
    /// payment attempt, when the gateway supports one.
    pub callback_url: Option<String>,
    /// Free-form JSON metadata carried with the payment.
    #[serde(default)]
    pub metadata: serde_json::Value,
}

/// The result of successfully initiating a payment.
///
/// Depending on the gateway, the customer continues either by being
/// sent to [`InitiatedPayment::redirect_url`] or by following
/// [`InitiatedPayment::instructions`] (for example dialling a USSD
/// code or sending money to a merchant number).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InitiatedPayment {
    /// The provider's reference for this payment attempt. Keep it:
    /// verification and refunds are addressed by this value.
    pub provider_ref: String,
    /// URL to redirect the customer to in order to pay, when the
    /// gateway is redirect-based.
    pub redirect_url: Option<String>,
    /// Human-readable instructions for completing the payment, when
    /// the gateway is instruction-based rather than redirect-based.
    pub instructions: Option<String>,
    /// When this payment attempt expires, if the provider enforces a
    /// deadline.
    pub expires_at: Option<chrono::DateTime<chrono::Utc>>,
}

/// The result of verifying a payment with a gateway.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VerifyResult {
    /// The transaction identifier assigned by the provider.
    pub provider_trx_id: String,
    /// The amount the provider confirms was paid, in the currency's
    /// minor unit. Callers must compare this against the expected
    /// amount rather than trusting the request alone.
    pub amount_minor: i64,
    /// Who sent the payment (account number, wallet, or similar
    /// provider identifier), when the provider reports it.
    pub sender: Option<String>,
    /// Whether the provider confirms the payment as genuine and
    /// completed.
    pub verified: bool,
}

/// A request to refund a previously verified payment.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RefundRequest {
    /// The provider reference of the original payment, as returned in
    /// [`InitiatedPayment::provider_ref`].
    pub provider_ref: String,
    /// The amount to refund, in the currency's minor unit. May be
    /// less than the original payment for a partial refund, where the
    /// gateway supports one.
    pub amount_minor: i64,
    /// Optional human-readable reason for the refund.
    pub reason: Option<String>,
}

/// The result of a refund request accepted by a gateway.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RefundResult {
    /// The provider's identifier for the refund itself.
    pub provider_refund_id: String,
    /// The provider-reported refund status (for example `"pending"`,
    /// `"processing"`, or `"completed"`), kept as the provider's own
    /// string so no status value is silently dropped.
    pub status: String,
}

/// Errors a gateway adapter can return.
#[derive(Debug, thiserror::Error)]
pub enum GatewayError {
    /// The gateway is not configured (or not enabled) for this
    /// merchant, so the operation cannot even be attempted.
    #[error("gateway not configured: {0}")]
    NotConfigured(String),

    /// The stored gateway configuration is present but invalid.
    #[error("invalid gateway configuration: {0}")]
    InvalidConfig(String),

    /// The provider was reached but rejected the operation or
    /// returned an error.
    #[error("provider error: {0}")]
    Provider(String),

    /// This gateway does not support the requested operation.
    #[error("unsupported operation: {0}")]
    Unsupported(String),

    /// A network-level failure while talking to the provider.
    #[error("network error: {0}")]
    Network(String),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gateway_id_as_str_roundtrips_through_from_str() {
        for gateway in GatewayId::all() {
            assert_eq!(GatewayId::from_str(gateway.as_str()), Some(*gateway));
        }
    }

    #[test]
    fn gateway_id_from_str_is_case_insensitive() {
        assert_eq!(GatewayId::from_str("BKASH"), Some(GatewayId::Bkash));
        assert_eq!(GatewayId::from_str("bKaSh"), Some(GatewayId::Bkash));
        assert_eq!(GatewayId::from_str("Stripe"), Some(GatewayId::Stripe));
        assert_eq!(GatewayId::from_str("PAYPAL"), Some(GatewayId::Paypal));
        assert_eq!(GatewayId::from_str(" jazzcash "), Some(GatewayId::Jazzcash));
    }

    #[test]
    fn gateway_id_from_str_rejects_unknown_identifiers() {
        assert_eq!(GatewayId::from_str(""), None);
        assert_eq!(GatewayId::from_str("unknown"), None);
        assert_eq!(GatewayId::from_str("bkash2"), None);
    }

    #[test]
    fn gateway_id_all_covers_every_variant_once() {
        let all = GatewayId::all();
        assert_eq!(all.len(), 29);
        assert_eq!(all.first(), Some(&GatewayId::Bkash));
        assert_eq!(all.last(), Some(&GatewayId::Manual));
        // No duplicates: every entry roundtrips to a distinct as_str.
        for (i, a) in all.iter().enumerate() {
            for b in &all[i + 1..] {
                assert_ne!(a.as_str(), b.as_str());
            }
        }
    }

    #[test]
    fn gateway_id_wave5_bd_additions() {
        // Challenge Wave 5: BD wallets, banks and the aggregator.
        assert_eq!(GatewayId::Cellfin.as_str(), "cellfin");
        assert_eq!(GatewayId::Tap.as_str(), "tap");
        assert_eq!(GatewayId::OkWallet.as_str(), "okwallet");
        assert_eq!(GatewayId::OkWallet.display_name(), "OK Wallet");
        assert_eq!(GatewayId::from_str("OK Wallet"), None);
        assert_eq!(GatewayId::from_str("ok_wallet"), Some(GatewayId::OkWallet));
        assert_eq!(GatewayId::Ibbl.as_str(), "ibbl");
        assert_eq!(GatewayId::DbblBank.as_str(), "dbblbank");
        assert_eq!(GatewayId::DbblBank.display_name(), "DBBL Bank");
        assert_eq!(GatewayId::BracBank.as_str(), "bracbank");
        assert_eq!(GatewayId::Agrani.as_str(), "agrani");
        assert_eq!(GatewayId::Sslcommerz.as_str(), "sslcommerz");
        assert_eq!(GatewayId::Sslcommerz.display_name(), "SSLCommerz");
        assert_eq!(GatewayId::Aamarpay.as_str(), "aamarpay");
        assert_eq!(GatewayId::Aamarpay.display_name(), "aamarPay");
        assert_eq!(GatewayId::from_str("aamar_pay"), Some(GatewayId::Aamarpay));
        // Bare "dbbl" must NOT resolve to the bank gateway: it is
        // the Rocket SMS sender alias (see sms_verify).
        assert_eq!(GatewayId::from_str("dbbl"), None);
    }

    #[test]
    fn gateway_id_wave_c_additions() {
        // v0.0.9 Wave C: four manual BD banks + Binance Pay.
        assert_eq!(GatewayId::BankAsia.as_str(), "bankasia");
        assert_eq!(GatewayId::BankAsia.display_name(), "Bank Asia");
        assert_eq!(GatewayId::from_str("bank-asia"), Some(GatewayId::BankAsia));
        assert_eq!(GatewayId::Ebl.as_str(), "ebl");
        assert_eq!(GatewayId::Ebl.display_name(), "EBL");
        assert_eq!(GatewayId::from_str("eastern-bank"), Some(GatewayId::Ebl));
        assert_eq!(GatewayId::StandardChartered.as_str(), "standardchartered");
        assert_eq!(
            GatewayId::StandardChartered.display_name(),
            "Standard Chartered"
        );
        assert_eq!(
            GatewayId::from_str("scb"),
            Some(GatewayId::StandardChartered)
        );
        assert_eq!(GatewayId::CityBank.as_str(), "citybank");
        assert_eq!(GatewayId::CityBank.display_name(), "City Bank");
        assert_eq!(GatewayId::from_str("city_bank"), Some(GatewayId::CityBank));
        assert_eq!(GatewayId::BinancePay.as_str(), "binancepay");
        assert_eq!(GatewayId::BinancePay.display_name(), "Binance Pay");
        assert_eq!(GatewayId::from_str("binance"), Some(GatewayId::BinancePay));
        // Binance Pay is not the manual crypto rail.
        assert_ne!(GatewayId::BinancePay, GatewayId::Crypto);
    }

    #[test]
    fn gateway_id_known_as_str_and_display_name_values() {
        assert_eq!(GatewayId::Bkash.as_str(), "bkash");
        assert_eq!(GatewayId::Bkash.display_name(), "bKash");
        assert_eq!(GatewayId::Surecash.as_str(), "surecash");
        assert_eq!(GatewayId::Surecash.display_name(), "SureCash");
        assert_eq!(GatewayId::Upi.as_str(), "upi");
        assert_eq!(GatewayId::Upi.display_name(), "UPI");
        assert_eq!(GatewayId::Phonepe.as_str(), "phonepe");
        assert_eq!(GatewayId::Phonepe.display_name(), "PhonePe");
        assert_eq!(GatewayId::Paypal.as_str(), "paypal");
        assert_eq!(GatewayId::Paypal.display_name(), "PayPal");
        assert_eq!(GatewayId::Crypto.as_str(), "crypto");
        assert_eq!(GatewayId::Crypto.display_name(), "Crypto");
        assert_eq!(
            GatewayId::from_str("cryptocurrency"),
            Some(GatewayId::Crypto)
        );
        assert_eq!(GatewayId::Manual.as_str(), "manual");
    }

    #[test]
    fn gateway_id_country_groupings() {
        for gateway in [
            GatewayId::Bkash,
            GatewayId::Nagad,
            GatewayId::Rocket,
            GatewayId::Upay,
            GatewayId::Surecash,
            GatewayId::Cellfin,
            GatewayId::Tap,
            GatewayId::OkWallet,
            GatewayId::Ibbl,
            GatewayId::DbblBank,
            GatewayId::BracBank,
            GatewayId::Agrani,
            GatewayId::BankAsia,
            GatewayId::Ebl,
            GatewayId::StandardChartered,
            GatewayId::CityBank,
            GatewayId::Sslcommerz,
            GatewayId::Aamarpay,
        ] {
            assert_eq!(gateway.country(), "BD", "{gateway:?}");
        }
        for gateway in [
            GatewayId::Upi,
            GatewayId::Paytm,
            GatewayId::Phonepe,
            GatewayId::Razorpay,
        ] {
            assert_eq!(gateway.country(), "IN", "{gateway:?}");
        }
        for gateway in [GatewayId::Easypaisa, GatewayId::Jazzcash] {
            assert_eq!(gateway.country(), "PK", "{gateway:?}");
        }
        for gateway in [
            GatewayId::Stripe,
            GatewayId::Paypal,
            GatewayId::BinancePay,
            GatewayId::Crypto,
            GatewayId::Manual,
        ] {
            assert_eq!(gateway.country(), "GLOBAL", "{gateway:?}");
        }
    }

    #[test]
    fn gateway_id_every_gateway_has_a_known_country() {
        for gateway in GatewayId::all() {
            assert!(
                matches!(gateway.country(), "BD" | "IN" | "PK" | "GLOBAL"),
                "{gateway:?} has unexpected country {:?}",
                gateway.country()
            );
        }
    }
    #[test]
    fn gateway_fee_fixed_plus_percent_half_up() {
        let mut config = GatewayConfig {
            gateway: GatewayId::Bkash,
            merchant_number: None,
            api_key: None,
            api_secret: None,
            extra: serde_json::Value::Null,
            sandbox: false,
            enabled: true,
            fee_fixed_minor: Some(500),
            fee_percent_bps: Some(150),
            min_amount_minor: None,
            max_amount_minor: None,
        };
        assert_eq!(config.fee_for(10_000), 650);
        // 1.5% of 333 = 4.995 -> 5 (half-up).
        config.fee_fixed_minor = None;
        assert_eq!(config.fee_for(333), 5);
        config.fee_percent_bps = None;
        assert_eq!(config.fee_for(10_000), 0);
        config.min_amount_minor = Some(200);
        config.max_amount_minor = Some(100);
        assert!(config.validate_fee_limits().is_err());
    }
}
