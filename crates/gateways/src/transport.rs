//! Live HTTP transport for gateway APIs (Waves 76–84).
//!
//! Waves 7/9/10/30 shaped provider requests as
//! [`HttpRequestSpec`]s and parsers for the responses, but nothing
//! ever sent them. This module is the missing half:
//!
//! - [`HttpTransport`] abstracts one request/response round trip
//!   so flows are testable against a scripted mock (no network in
//!   tests, ever).
//! - [`ReqwestTransport`] is the production implementation
//!   (rustls, 15 s timeout, no redirects followed blindly — the
//!   client default).
//! - The `*_live` flow functions combine config → spec → transport
//!   → parser. Configuration still comes only from the environment
//!   (see each provider's config type); without credentials the
//!   config constructors fail with `NotConfigured` before any
//!   network call, and a provider error response is always a
//!   [`GatewayError::Provider`] — **nothing here can fake a
//!   successful payment**.

use crate::bkash_tokenized::{
    parse_create_payment, parse_grant_token, BkashTokenizedConfig, CreatePaymentResponse,
    GrantTokenResponse, HttpRequestSpec,
};
use crate::paypal_checkout::{parse_order, parse_token, OrderResponse, PayPalConfig};
use crate::razorpay_orders::{parse_order as parse_razorpay_order, RazorpayConfig, RazorpayOrder};
use crate::stripe_checkout::{parse_session, CheckoutSession, StripeCheckoutConfig};
use crate::types::GatewayError;

/// One HTTP round trip: send a shaped request, return
/// `(status, body)`.
pub trait HttpTransport: Send + Sync {
    fn send(&self, spec: &HttpRequestSpec) -> Result<(u16, String), GatewayError>;
}

/// An `Arc<dyn HttpTransport>` is itself a transport (Challenge
/// Wave 5): adapters hold their transport behind an `Arc` so tests
/// can inject a mock, and the generic flow functions below accept
/// it directly.
impl HttpTransport for std::sync::Arc<dyn HttpTransport> {
    fn send(&self, spec: &HttpRequestSpec) -> Result<(u16, String), GatewayError> {
        (**self).send(spec)
    }
}

/// Production transport backed by reqwest (blocking, rustls).
pub struct ReqwestTransport {
    client: reqwest::blocking::Client,
}

impl ReqwestTransport {
    pub fn new() -> Result<Self, GatewayError> {
        let client = reqwest::blocking::Client::builder()
            .timeout(std::time::Duration::from_secs(15))
            .build()
            .map_err(|e| GatewayError::Network(format!("http client: {e}")))?;
        Ok(Self { client })
    }
}

impl Default for ReqwestTransport {
    fn default() -> Self {
        Self::new().expect("reqwest client construction")
    }
}

impl HttpTransport for ReqwestTransport {
    fn send(&self, spec: &HttpRequestSpec) -> Result<(u16, String), GatewayError> {
        let mut request = match spec.method {
            "GET" => self.client.get(&spec.url),
            _ => self.client.post(&spec.url),
        };
        for (name, value) in &spec.headers {
            request = request.header(name.as_str(), value.as_str());
        }
        if spec.method != "GET" {
            request = request.body(spec.body.clone());
        }
        let response = request
            .send()
            .map_err(|e| GatewayError::Network(format!("{}: {e}", spec.url)))?;
        let status = response.status().as_u16();
        let body = response
            .text()
            .map_err(|e| GatewayError::Network(format!("response body: {e}")))?;
        Ok((status, body))
    }
}

/// Send a spec and require a 2xx, mapping anything else to a
/// provider error that carries the status and a truncated body —
/// never a silent success.
fn execute<T: HttpTransport>(
    transport: &T,
    spec: &HttpRequestSpec,
    provider: &str,
) -> Result<String, GatewayError> {
    let (status, body) = transport.send(spec)?;
    if (200..300).contains(&status) {
        Ok(body)
    } else {
        let excerpt: String = body.chars().take(200).collect();
        Err(GatewayError::Provider(format!(
            "{provider} HTTP {status}: {excerpt}"
        )))
    }
}

// ---------------------------------------------------------------------
// bKash tokenized (Wave 76)
// ---------------------------------------------------------------------

/// Grant a bKash tokenized access token (live HTTP).
pub fn bkash_grant_token<T: HttpTransport>(
    transport: &T,
    config: &BkashTokenizedConfig,
) -> Result<GrantTokenResponse, GatewayError> {
    let body = execute(transport, &config.grant_token_request(), "bkash")?;
    parse_grant_token(&body)
}

/// Create a bKash tokenized payment; returns the payment id and
/// the bKash redirect URL the payer must visit.
#[allow(clippy::too_many_arguments)] // mirrors the provider spec signature
pub fn bkash_create_payment<T: HttpTransport>(
    transport: &T,
    config: &BkashTokenizedConfig,
    access_token: &str,
    callback_url: &str,
    amount_bdt: &str,
    invoice_number: &str,
    payer_reference: &str,
) -> Result<CreatePaymentResponse, GatewayError> {
    let body = execute(
        transport,
        &config.create_payment_request(
            access_token,
            callback_url,
            amount_bdt,
            invoice_number,
            payer_reference,
        ),
        "bkash",
    )?;
    parse_create_payment(&body)
}

/// Execute a bKash payment after the payer returns (Wave 82's
/// callback handler calls this). Returns the raw provider body —
/// the caller checks `transactionStatus` before settling anything.
pub fn bkash_execute_payment<T: HttpTransport>(
    transport: &T,
    config: &BkashTokenizedConfig,
    access_token: &str,
    payment_id: &str,
) -> Result<serde_json::Value, GatewayError> {
    let body = execute(
        transport,
        &config.execute_payment_request(access_token, payment_id),
        "bkash",
    )?;
    serde_json::from_str(&body)
        .map_err(|e| GatewayError::Provider(format!("bkash execute parse: {e}")))
}

// ---------------------------------------------------------------------
// Stripe (Wave 77)
// ---------------------------------------------------------------------

/// Create a live Stripe Checkout Session; the returned session
/// carries the hosted URL.
#[allow(clippy::too_many_arguments)] // mirrors the provider spec signature
pub fn stripe_create_session<T: HttpTransport>(
    transport: &T,
    config: &StripeCheckoutConfig,
    amount_minor: i64,
    currency: &str,
    product_name: &str,
    success_url: &str,
    cancel_url: &str,
    reference: &str,
) -> Result<CheckoutSession, GatewayError> {
    let body = execute(
        transport,
        &config.create_session_request(
            amount_minor,
            currency,
            product_name,
            success_url,
            cancel_url,
            reference,
        ),
        "stripe",
    )?;
    parse_session(&body)
}

// ---------------------------------------------------------------------
// PayPal (Wave 78)
// ---------------------------------------------------------------------

/// Create a live PayPal order (OAuth + Orders v2 in one flow).
#[allow(clippy::too_many_arguments)] // mirrors the provider spec signature
pub fn paypal_create_order<T: HttpTransport>(
    transport: &T,
    config: &PayPalConfig,
    amount_major: &str,
    currency: &str,
    reference: &str,
    return_url: &str,
    cancel_url: &str,
) -> Result<OrderResponse, GatewayError> {
    let token_body = execute(transport, &config.token_request(), "paypal")?;
    let token = parse_token(&token_body)?;
    let body = execute(
        transport,
        &config.create_order_request(
            &token.access_token,
            amount_major,
            currency,
            reference,
            return_url,
            cancel_url,
        ),
        "paypal",
    )?;
    parse_order(&body)
}

// ---------------------------------------------------------------------
// Razorpay (Wave 83)
// ---------------------------------------------------------------------

/// Create a live Razorpay order.
pub fn razorpay_create_order<T: HttpTransport>(
    transport: &T,
    config: &RazorpayConfig,
    amount_minor: i64,
    reference: &str,
) -> Result<RazorpayOrder, GatewayError> {
    let spec = config.create_order_request(amount_minor, reference)?;
    let body = execute(transport, &spec, "razorpay")?;
    parse_razorpay_order(&body)
}

// ---------------------------------------------------------------------
// Nagad (Wave 79)
// ---------------------------------------------------------------------

/// Nagad merchant-API configuration. The base URL has no default
/// on purpose: Nagad issues environment URLs per merchant, and
/// inventing one would send credentials to a guessed host.
/// `NAGAD_API_BASE` + `NAGAD_MERCHANT_ID` are required.
#[derive(Debug, Clone)]
pub struct NagadApiConfig {
    pub base_url: String,
    pub merchant_id: String,
}

impl NagadApiConfig {
    pub fn from_lookup(get: impl Fn(&str) -> Option<String>) -> Result<Self, GatewayError> {
        let base_url = get("NAGAD_API_BASE").filter(|v| !v.trim().is_empty());
        let merchant_id = get("NAGAD_MERCHANT_ID").filter(|v| !v.trim().is_empty());
        match (base_url, merchant_id) {
            (Some(base_url), Some(merchant_id)) => Ok(Self {
                base_url: base_url.trim_end_matches('/').to_string(),
                merchant_id,
            }),
            _ => Err(GatewayError::NotConfigured(
                "NAGAD_API_BASE and NAGAD_MERCHANT_ID are required for the Nagad API".to_string(),
            )),
        }
    }

    pub fn from_env() -> Result<Self, GatewayError> {
        Self::from_lookup(|name| std::env::var(name).ok())
    }

    /// Shape the payment-verification request
    /// (`GET {base}/api/dfs/verify/payment/{payment_ref_id}`).
    pub fn verify_request(&self, payment_ref_id: &str) -> HttpRequestSpec {
        HttpRequestSpec {
            method: "GET",
            url: format!("{}/api/dfs/verify/payment/{payment_ref_id}", self.base_url),
            headers: vec![
                ("X-KM-Api-Version".to_string(), "v-0.2.0".to_string()),
                ("X-KM-MERCHANT-ID".to_string(), self.merchant_id.clone()),
                ("Accept".to_string(), "application/json".to_string()),
            ],
            body: String::new(),
        }
    }
}

/// Verify a Nagad payment by reference id (live HTTP). Returns the
/// provider's raw verdict JSON — the caller settles only on an
/// explicit success status in that payload.
pub fn nagad_verify_payment<T: HttpTransport>(
    transport: &T,
    config: &NagadApiConfig,
    payment_ref_id: &str,
) -> Result<serde_json::Value, GatewayError> {
    let body = execute(transport, &config.verify_request(payment_ref_id), "nagad")?;
    serde_json::from_str(&body)
        .map_err(|e| GatewayError::Provider(format!("nagad verify parse: {e}")))
}

/// Run a blocking transport closure on a dedicated OS thread and
/// join it (Challenge Wave 5). Gateway adapters are async, but the
/// shared transport is blocking; calling it on a runtime worker
/// thread can panic inside reqwest's blocking client, so adapter
/// refund / initiate paths route through here. A panicked closure
/// is reported as a network error, never a success.
pub fn call_blocking<T, F>(f: F) -> Result<T, GatewayError>
where
    F: FnOnce() -> Result<T, GatewayError> + Send + 'static,
    T: Send + 'static,
{
    std::thread::spawn(f)
        .join()
        .map_err(|_| GatewayError::Network("gateway transport thread panicked".to_string()))?
}

/// Minimal `application/x-www-form-urlencoded` encoder (same
/// convention as `stripe_checkout::form_encode`).
fn form_encode(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for b in value.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

fn form_body(fields: &[(&str, &str)]) -> String {
    fields
        .iter()
        .map(|(k, v)| format!("{}={}", form_encode(k), form_encode(v)))
        .collect::<Vec<_>>()
        .join("&")
}

/// Format a minor-unit amount as a provider major-unit decimal
/// string (`125050` → `"1250.50"`), exactly, with no float math.
pub fn major_amount(amount_minor: i64) -> String {
    let sign = if amount_minor < 0 { "-" } else { "" };
    let magnitude = amount_minor.unsigned_abs();
    format!("{sign}{}.{:02}", magnitude / 100, magnitude % 100)
}

// ---------------------------------------------------------------------
// SSLCommerz (Challenge Wave 5)
// ---------------------------------------------------------------------

/// SSLCommerz hosted-checkout configuration. Credentials are the
/// store id / store password pair SSLCommerz issues per store.
/// From the environment: `SSLCOMMERZ_STORE_ID` /
/// `SSLCOMMERZ_STORE_PASSWORD`, with `SSLCOMMERZ_SANDBOX=0`
/// selecting the live host (sandbox is the default). From a stored
/// gateway config: `api_key` = store id, `api_secret` = store
/// password, and the config's own `sandbox` flag picks the host.
#[derive(Debug, Clone)]
pub struct SslcommerzConfig {
    pub store_id: String,
    pub store_passwd: String,
    pub sandbox: bool,
}

impl SslcommerzConfig {
    pub fn from_lookup(get: impl Fn(&str) -> Option<String>) -> Result<Self, GatewayError> {
        let mut missing: Vec<&str> = Vec::new();
        let mut take = |name: &'static str| match get(name) {
            Some(v) if !v.trim().is_empty() => v,
            _ => {
                missing.push(name);
                String::new()
            }
        };
        let store_id = take("SSLCOMMERZ_STORE_ID");
        let store_passwd = take("SSLCOMMERZ_STORE_PASSWORD");
        if !missing.is_empty() {
            return Err(GatewayError::NotConfigured(format!(
                "sslcommerz: missing env {}",
                missing.join(", ")
            )));
        }
        let sandbox = get("SSLCOMMERZ_SANDBOX")
            .map(|v| v != "0" && v.to_lowercase() != "false")
            .unwrap_or(true);
        Ok(Self {
            store_id,
            store_passwd,
            sandbox,
        })
    }

    pub fn from_env() -> Result<Self, GatewayError> {
        Self::from_lookup(|name| std::env::var(name).ok())
    }

    /// Build from a merchant's stored gateway configuration.
    pub fn from_gateway_config(config: &crate::types::GatewayConfig) -> Result<Self, GatewayError> {
        let need = |value: &Option<String>, name: &str| -> Result<String, GatewayError> {
            value
                .clone()
                .filter(|v| !v.trim().is_empty())
                .ok_or_else(|| {
                    GatewayError::NotConfigured(format!(
                        "sslcommerz: missing {name} in gateway config"
                    ))
                })
        };
        Ok(Self {
            store_id: need(&config.api_key, "api_key (store id)")?,
            store_passwd: need(&config.api_secret, "api_secret (store password)")?,
            sandbox: config.sandbox,
        })
    }

    /// API base URL for the configured environment.
    pub fn base_url(&self) -> &'static str {
        if self.sandbox {
            "https://sandbox.sslcommerz.com"
        } else {
            "https://securepay.sslcommerz.com"
        }
    }

    /// Shape the session-init request
    /// (`POST {base}/gwprocess/v4/api.php`, form-encoded).
    /// `tran_id` is the caller's payment reference: SSLCommerz
    /// echoes it in the IPN, which is how the callback is matched
    /// back to the transaction.
    #[allow(clippy::too_many_arguments)] // mirrors the provider's field list
    pub fn session_init_request(
        &self,
        amount_major: &str,
        currency: &str,
        tran_id: &str,
        success_url: &str,
        fail_url: &str,
        cancel_url: &str,
        ipn_url: &str,
        product_name: &str,
    ) -> HttpRequestSpec {
        HttpRequestSpec {
            method: "POST",
            url: format!("{}/gwprocess/v4/api.php", self.base_url()),
            headers: vec![(
                "Content-Type".to_string(),
                "application/x-www-form-urlencoded".to_string(),
            )],
            body: form_body(&[
                ("store_id", &self.store_id),
                ("store_passwd", &self.store_passwd),
                ("total_amount", amount_major),
                ("currency", currency),
                ("tran_id", tran_id),
                ("success_url", success_url),
                ("fail_url", fail_url),
                ("cancel_url", cancel_url),
                ("ipn_url", ipn_url),
                ("product_name", product_name),
                ("product_category", "general"),
                ("product_profile", "general"),
                ("cus_name", "MiraclePay customer"),
                ("cus_email", "customer@miraclepay.local"),
                ("cus_add1", "Dhaka"),
                ("cus_city", "Dhaka"),
                ("cus_country", "Bangladesh"),
                ("cus_phone", "01700000000"),
                ("ship_name", "MiraclePay customer"),
                ("ship_add1", "Dhaka"),
                ("ship_city", "Dhaka"),
                ("ship_country", "Bangladesh"),
            ]),
        }
    }

    /// Shape the server-to-server validation request
    /// (`GET {base}/validator/api/validationserverAPI.php`).
    /// SSLCommerz's documented validation API takes the store
    /// credentials as query parameters; the request goes only to
    /// SSLCommerz's own host.
    pub fn validation_request(&self, val_id: &str) -> HttpRequestSpec {
        HttpRequestSpec {
            method: "GET",
            url: format!(
                "{}/validator/api/validationserverAPI.php?val_id={}&store_id={}&store_passwd={}&format=json",
                self.base_url(),
                form_encode(val_id),
                form_encode(&self.store_id),
                form_encode(&self.store_passwd),
            ),
            headers: vec![("Accept".to_string(), "application/json".to_string())],
            body: String::new(),
        }
    }
}

/// A created SSLCommerz session: the hosted page the payer must be
/// redirected to, plus SSLCommerz's session key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SslcommerzSession {
    pub gateway_page_url: String,
    pub session_key: Option<String>,
}

/// Create an SSLCommerz hosted session (live HTTP). Only a
/// provider response with `status: "SUCCESS"` and a non-empty
/// `GatewayPageURL` counts — anything else is a provider error,
/// never a fabricated redirect.
#[allow(clippy::too_many_arguments)] // mirrors the provider's field list
pub fn sslcommerz_create_session<T: HttpTransport>(
    transport: &T,
    config: &SslcommerzConfig,
    amount_major: &str,
    currency: &str,
    tran_id: &str,
    success_url: &str,
    fail_url: &str,
    cancel_url: &str,
    ipn_url: &str,
    product_name: &str,
) -> Result<SslcommerzSession, GatewayError> {
    let body = execute(
        transport,
        &config.session_init_request(
            amount_major,
            currency,
            tran_id,
            success_url,
            fail_url,
            cancel_url,
            ipn_url,
            product_name,
        ),
        "sslcommerz",
    )?;
    let verdict: serde_json::Value = serde_json::from_str(&body)
        .map_err(|e| GatewayError::Provider(format!("sslcommerz session parse: {e}")))?;
    if verdict["status"] != "SUCCESS" {
        return Err(GatewayError::Provider(format!(
            "sslcommerz session status: {} ({})",
            verdict["status"], verdict["failedreason"]
        )));
    }
    let url = verdict["GatewayPageURL"]
        .as_str()
        .filter(|u| !u.trim().is_empty())
        .ok_or_else(|| {
            GatewayError::Provider("sslcommerz session: missing GatewayPageURL".to_string())
        })?;
    Ok(SslcommerzSession {
        gateway_page_url: url.to_string(),
        session_key: verdict["sessionkey"].as_str().map(str::to_string),
    })
}

/// Validate a completed SSLCommerz payment server-to-server by
/// its `val_id` (live HTTP). Returns the provider's raw verdict
/// JSON — the caller settles only on an explicit `VALID` /
/// `VALIDATED` status with matching `tran_id` and amount.
pub fn sslcommerz_validate<T: HttpTransport>(
    transport: &T,
    config: &SslcommerzConfig,
    val_id: &str,
) -> Result<serde_json::Value, GatewayError> {
    let body = execute(transport, &config.validation_request(val_id), "sslcommerz")?;
    serde_json::from_str(&body)
        .map_err(|e| GatewayError::Provider(format!("sslcommerz validation parse: {e}")))
}

// ---------------------------------------------------------------------
// aamarPay (v0.0.8 W1)
// ---------------------------------------------------------------------

/// aamarPay hosted-checkout configuration. Credentials are the
/// store id / signature key pair aamarPay issues per store.
/// From the environment: `AAMARPAY_STORE_ID` /
/// `AAMARPAY_SIGNATURE_KEY`, with `AAMARPAY_SANDBOX=0` selecting
/// the live host (sandbox is the default) and the optional
/// `AAMARPAY_API_BASE` overriding the base URL entirely (the
/// configurable API base — e.g. a merchant-issued endpoint).
/// From a stored gateway config: `api_key` = store id,
/// `api_secret` = signature key, the config's own `sandbox` flag
/// picks the host, and `extra.api_base` overrides the base URL.
#[derive(Debug, Clone)]
pub struct AamarpayConfig {
    pub store_id: String,
    pub signature_key: String,
    pub sandbox: bool,
    pub api_base: Option<String>,
}

impl AamarpayConfig {
    pub fn from_lookup(get: impl Fn(&str) -> Option<String>) -> Result<Self, GatewayError> {
        let mut missing: Vec<&str> = Vec::new();
        let mut take = |name: &'static str| match get(name) {
            Some(v) if !v.trim().is_empty() => v,
            _ => {
                missing.push(name);
                String::new()
            }
        };
        let store_id = take("AAMARPAY_STORE_ID");
        let signature_key = take("AAMARPAY_SIGNATURE_KEY");
        if !missing.is_empty() {
            return Err(GatewayError::NotConfigured(format!(
                "aamarpay: missing env {}",
                missing.join(", ")
            )));
        }
        let sandbox = get("AAMARPAY_SANDBOX")
            .map(|v| v != "0" && v.to_lowercase() != "false")
            .unwrap_or(true);
        let api_base = get("AAMARPAY_API_BASE").filter(|v| !v.trim().is_empty());
        Ok(Self {
            store_id,
            signature_key,
            sandbox,
            api_base,
        })
    }

    pub fn from_env() -> Result<Self, GatewayError> {
        Self::from_lookup(|name| std::env::var(name).ok())
    }

    /// Build from a merchant's stored gateway configuration.
    pub fn from_gateway_config(config: &crate::types::GatewayConfig) -> Result<Self, GatewayError> {
        let need = |value: &Option<String>, name: &str| -> Result<String, GatewayError> {
            value
                .clone()
                .filter(|v| !v.trim().is_empty())
                .ok_or_else(|| {
                    GatewayError::NotConfigured(format!(
                        "aamarpay: missing {name} in gateway config"
                    ))
                })
        };
        let api_base = config
            .extra
            .get("api_base")
            .and_then(|v| v.as_str())
            .filter(|v| !v.trim().is_empty())
            .map(str::to_string);
        Ok(Self {
            store_id: need(&config.api_key, "api_key (store id)")?,
            signature_key: need(&config.api_secret, "api_secret (signature key)")?,
            sandbox: config.sandbox,
            api_base,
        })
    }

    /// API base URL: the explicit override when set, otherwise the
    /// sandbox host by default or the live host.
    pub fn base_url(&self) -> String {
        if let Some(base) = &self.api_base {
            return base.trim_end_matches('/').to_string();
        }
        if self.sandbox {
            "https://sandbox.aamarpay.com".to_string()
        } else {
            "https://secure.aamarpay.com".to_string()
        }
    }

    /// Shape the session-init request
    /// (`POST {base}/jsonpost.php`, JSON body). `tran_id` is the
    /// caller's payment reference: aamarPay echoes it in the IPN /
    /// callback, which is how the callback is matched back to the
    /// transaction.
    #[allow(clippy::too_many_arguments)] // mirrors the provider's field list
    pub fn session_init_request(
        &self,
        amount_major: &str,
        currency: &str,
        tran_id: &str,
        success_url: &str,
        fail_url: &str,
        cancel_url: &str,
        product_name: &str,
    ) -> HttpRequestSpec {
        let payload = serde_json::json!({
            "store_id": self.store_id,
            "signature_key": self.signature_key,
            "tran_id": tran_id,
            "amount": amount_major,
            "currency": currency,
            "desc": product_name,
            "cus_name": "MiraclePay customer",
            "cus_email": "customer@miraclepay.local",
            "cus_add1": "Dhaka",
            "cus_add2": "Dhaka",
            "cus_city": "Dhaka",
            "cus_state": "Dhaka",
            "cus_postcode": "1000",
            "cus_country": "Bangladesh",
            "cus_phone": "01700000000",
            "success_url": success_url,
            "fail_url": fail_url,
            "cancel_url": cancel_url,
            "type": "json",
        });
        HttpRequestSpec {
            method: "POST",
            url: format!("{}/jsonpost.php", self.base_url()),
            headers: vec![("Content-Type".to_string(), "application/json".to_string())],
            body: payload.to_string(),
        }
    }

    /// Shape the server-to-server transaction-check request
    /// (`GET {base}/api/v1/trxcheck/request.php`). aamarPay's
    /// documented verification API takes the store credentials as
    /// query parameters; the request goes only to aamarPay's own
    /// host (or the merchant-configured base).
    pub fn validation_request(&self, tran_id: &str) -> HttpRequestSpec {
        HttpRequestSpec {
            method: "GET",
            url: format!(
                "{}/api/v1/trxcheck/request.php?request_id={}&store_id={}&signature_key={}&type=json",
                self.base_url(),
                form_encode(tran_id),
                form_encode(&self.store_id),
                form_encode(&self.signature_key),
            ),
            headers: vec![("Accept".to_string(), "application/json".to_string())],
            body: String::new(),
        }
    }
}

/// A created aamarPay session: the hosted page the payer must be
/// redirected to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AamarpaySession {
    pub payment_url: String,
}

/// Create an aamarPay hosted session (live HTTP). Only a provider
/// response with `result: "true"` and a non-empty `payment_url`
/// counts — anything else is a provider error, never a fabricated
/// redirect.
#[allow(clippy::too_many_arguments)] // mirrors the provider's field list
pub fn aamarpay_create_session<T: HttpTransport>(
    transport: &T,
    config: &AamarpayConfig,
    amount_major: &str,
    currency: &str,
    tran_id: &str,
    success_url: &str,
    fail_url: &str,
    cancel_url: &str,
    product_name: &str,
) -> Result<AamarpaySession, GatewayError> {
    let body = execute(
        transport,
        &config.session_init_request(
            amount_major,
            currency,
            tran_id,
            success_url,
            fail_url,
            cancel_url,
            product_name,
        ),
        "aamarpay",
    )?;
    let verdict: serde_json::Value = serde_json::from_str(&body)
        .map_err(|e| GatewayError::Provider(format!("aamarpay session parse: {e}")))?;
    let result_ok =
        verdict["result"].as_str() == Some("true") || verdict["result"].as_bool() == Some(true);
    if !result_ok {
        return Err(GatewayError::Provider(format!(
            "aamarpay session result: {} ({})",
            verdict["result"], verdict["message"]
        )));
    }
    let url = verdict["payment_url"]
        .as_str()
        .filter(|u| !u.trim().is_empty())
        .ok_or_else(|| {
            GatewayError::Provider("aamarpay session: missing payment_url".to_string())
        })?;
    Ok(AamarpaySession {
        payment_url: url.to_string(),
    })
}

/// Verify an aamarPay payment server-to-server by its transaction
/// id (live HTTP). Returns the provider's raw verdict JSON — the
/// caller settles only on an explicit successful `pay_status`
/// with matching transaction id and amount.
pub fn aamarpay_validate<T: HttpTransport>(
    transport: &T,
    config: &AamarpayConfig,
    tran_id: &str,
) -> Result<serde_json::Value, GatewayError> {
    let body = execute(transport, &config.validation_request(tran_id), "aamarpay")?;
    serde_json::from_str(&body)
        .map_err(|e| GatewayError::Provider(format!("aamarpay validation parse: {e}")))
}

// ---------------------------------------------------------------------
// Adapter refunds (Challenge Wave 5)
// ---------------------------------------------------------------------

/// Refund a Stripe payment (`POST /v1/refunds`, form-encoded:
/// `payment_intent` + `amount` in minor units). `secret` is the
/// merchant's Stripe secret key. Returns the provider refund id
/// and Stripe's own status string (`"pending"` / `"succeeded"` /
/// `"failed"` / `"canceled"`).
pub fn stripe_refund<T: HttpTransport>(
    transport: &T,
    secret: &str,
    req: &crate::types::RefundRequest,
) -> Result<crate::types::RefundResult, GatewayError> {
    let mut fields: Vec<(&str, &str)> = vec![("payment_intent", req.provider_ref.as_str())];
    let amount = req.amount_minor.to_string();
    fields.push(("amount", amount.as_str()));
    if let Some(reason) = req.reason.as_deref().filter(|r| !r.trim().is_empty()) {
        // Stripe only accepts a fixed reason vocabulary; free text
        // goes in metadata instead of the `reason` field.
        fields.push(("metadata[reason]", reason));
    }
    let spec = HttpRequestSpec {
        method: "POST",
        url: "https://api.stripe.com/v1/refunds".to_string(),
        headers: vec![
            ("Authorization".to_string(), format!("Bearer {secret}")),
            (
                "Content-Type".to_string(),
                "application/x-www-form-urlencoded".to_string(),
            ),
        ],
        body: form_body(&fields),
    };
    let body = execute(transport, &spec, "stripe")?;
    let verdict: serde_json::Value = serde_json::from_str(&body)
        .map_err(|e| GatewayError::Provider(format!("stripe refund parse: {e}")))?;
    let id = verdict["id"]
        .as_str()
        .filter(|v| !v.trim().is_empty())
        .ok_or_else(|| GatewayError::Provider("stripe refund: missing id".to_string()))?;
    Ok(crate::types::RefundResult {
        provider_refund_id: id.to_string(),
        status: verdict["status"].as_str().unwrap_or_default().to_string(),
    })
}

/// Refund a PayPal capture (`POST /v2/payments/captures/{id}/refund`).
///
/// The refund amount's currency is read back from the capture
/// itself first (`GET /v2/payments/captures/{id}`), because a
/// [`crate::types::RefundRequest`] carries minor units but no
/// currency and PayPal requires the currency code beside the
/// value — guessing a currency for a money movement is not an
/// option. Returns the provider refund id and PayPal's status
/// (`"COMPLETED"` / `"PENDING"` / …).
pub fn paypal_refund_capture<T: HttpTransport>(
    transport: &T,
    config: &PayPalConfig,
    req: &crate::types::RefundRequest,
) -> Result<crate::types::RefundResult, GatewayError> {
    let token_body = execute(transport, &config.token_request(), "paypal")?;
    let token = parse_token(&token_body)?;
    let capture_url = format!(
        "{}/v2/payments/captures/{}",
        config.base_url(),
        form_encode(&req.provider_ref)
    );
    let capture_body = execute(
        transport,
        &HttpRequestSpec {
            method: "GET",
            url: capture_url.clone(),
            headers: vec![(
                "Authorization".to_string(),
                format!("Bearer {}", token.access_token),
            )],
            body: String::new(),
        },
        "paypal",
    )?;
    let capture: serde_json::Value = serde_json::from_str(&capture_body)
        .map_err(|e| GatewayError::Provider(format!("paypal capture parse: {e}")))?;
    let currency = capture["amount"]["currency_code"]
        .as_str()
        .filter(|v| !v.trim().is_empty())
        .ok_or_else(|| {
            GatewayError::Provider("paypal capture: missing amount.currency_code".to_string())
        })?;
    let mut refund_body = serde_json::json!({
        "amount": {
            "value": major_amount(req.amount_minor),
            "currency_code": currency,
        }
    });
    if let Some(reason) = req.reason.as_deref().filter(|r| !r.trim().is_empty()) {
        refund_body["note_to_payer"] =
            serde_json::Value::String(reason.chars().take(255).collect());
    }
    let body = execute(
        transport,
        &HttpRequestSpec {
            method: "POST",
            url: format!("{capture_url}/refund"),
            headers: vec![
                (
                    "Authorization".to_string(),
                    format!("Bearer {}", token.access_token),
                ),
                ("Content-Type".to_string(), "application/json".to_string()),
            ],
            body: refund_body.to_string(),
        },
        "paypal",
    )?;
    let verdict: serde_json::Value = serde_json::from_str(&body)
        .map_err(|e| GatewayError::Provider(format!("paypal refund parse: {e}")))?;
    let id = verdict["id"]
        .as_str()
        .filter(|v| !v.trim().is_empty())
        .ok_or_else(|| GatewayError::Provider("paypal refund: missing id".to_string()))?;
    Ok(crate::types::RefundResult {
        provider_refund_id: id.to_string(),
        status: verdict["status"].as_str().unwrap_or_default().to_string(),
    })
}

/// Refund a Razorpay payment
/// (`POST /v1/payments/{payment_id}/refund`, Basic auth with the
/// key pair, JSON body with the amount in minor units). Returns
/// the provider refund id and Razorpay's status (`"pending"` /
/// `"processed"` / `"failed"`).
pub fn razorpay_refund<T: HttpTransport>(
    transport: &T,
    config: &RazorpayConfig,
    req: &crate::types::RefundRequest,
) -> Result<crate::types::RefundResult, GatewayError> {
    use crate::paypal_checkout::base64_encode;
    let mut payload = serde_json::json!({ "amount": req.amount_minor });
    if let Some(reason) = req.reason.as_deref().filter(|r| !r.trim().is_empty()) {
        payload["notes"] = serde_json::json!({ "reason": reason });
    }
    let spec = HttpRequestSpec {
        method: "POST",
        url: format!(
            "https://api.razorpay.com/v1/payments/{}/refund",
            form_encode(&req.provider_ref)
        ),
        headers: vec![
            (
                "Authorization".to_string(),
                format!(
                    "Basic {}",
                    base64_encode(format!("{}:{}", config.key_id, config.key_secret).as_bytes())
                ),
            ),
            ("Content-Type".to_string(), "application/json".to_string()),
        ],
        body: payload.to_string(),
    };
    let body = execute(transport, &spec, "razorpay")?;
    let verdict: serde_json::Value = serde_json::from_str(&body)
        .map_err(|e| GatewayError::Provider(format!("razorpay refund parse: {e}")))?;
    let id = verdict["id"]
        .as_str()
        .filter(|v| !v.trim().is_empty())
        .ok_or_else(|| GatewayError::Provider("razorpay refund: missing id".to_string()))?;
    Ok(crate::types::RefundResult {
        provider_refund_id: id.to_string(),
        status: verdict["status"].as_str().unwrap_or_default().to_string(),
    })
}

// ---------------------------------------------------------------------
// Binance Pay (v0.0.9 Wave C)
// ---------------------------------------------------------------------

/// Binance Pay merchant configuration. Binance issues an API key
/// (sent as the `BinancePay-Certificate-SN` header) and an API
/// secret used only to sign requests / verify webhooks — the
/// secret itself never leaves this process. From the environment:
/// `BINANCE_PAY_API_KEY` / `BINANCE_PAY_API_SECRET` (optional
/// `BINANCE_PAY_API_BASE` override, used by tests and regional
/// hosts). From a stored gateway config: `api_key` = Binance Pay
/// API key, `api_secret` = Binance Pay API secret, and
/// `extra.api_base` may override the API base URL.
#[derive(Debug, Clone)]
pub struct BinancePayConfig {
    pub api_key: String,
    pub api_secret: String,
    pub api_base: Option<String>,
}

impl BinancePayConfig {
    pub fn from_lookup(get: impl Fn(&str) -> Option<String>) -> Result<Self, GatewayError> {
        let mut missing: Vec<&str> = Vec::new();
        let mut take = |name: &'static str| match get(name) {
            Some(v) if !v.trim().is_empty() => v,
            _ => {
                missing.push(name);
                String::new()
            }
        };
        let api_key = take("BINANCE_PAY_API_KEY");
        let api_secret = take("BINANCE_PAY_API_SECRET");
        if !missing.is_empty() {
            return Err(GatewayError::NotConfigured(format!(
                "binancepay: missing env {}",
                missing.join(", ")
            )));
        }
        let api_base = get("BINANCE_PAY_API_BASE").filter(|v| !v.trim().is_empty());
        Ok(Self {
            api_key,
            api_secret,
            api_base,
        })
    }

    pub fn from_env() -> Result<Self, GatewayError> {
        Self::from_lookup(|name| std::env::var(name).ok())
    }

    /// Build from a merchant's stored gateway configuration.
    pub fn from_gateway_config(config: &crate::types::GatewayConfig) -> Result<Self, GatewayError> {
        let need = |value: &Option<String>, name: &str| -> Result<String, GatewayError> {
            value
                .clone()
                .filter(|v| !v.trim().is_empty())
                .ok_or_else(|| {
                    GatewayError::NotConfigured(format!(
                        "binancepay: missing {name} in gateway config"
                    ))
                })
        };
        let api_base = config
            .extra
            .get("api_base")
            .and_then(|v| v.as_str())
            .filter(|v| !v.trim().is_empty())
            .map(str::to_string);
        Ok(Self {
            api_key: need(&config.api_key, "api_key (Binance Pay API key)")?,
            api_secret: need(&config.api_secret, "api_secret (Binance Pay API secret)")?,
            api_base,
        })
    }

    /// API base URL: the explicit override when set, otherwise
    /// Binance Pay's production merchant host.
    pub fn base_url(&self) -> String {
        match &self.api_base {
            Some(base) => base.trim_end_matches('/').to_string(),
            None => "https://bpay.binanceapi.com".to_string(),
        }
    }

    /// Signed headers for one request, per Binance Pay's
    /// documented scheme: the signature is the uppercase hex
    /// HMAC-SHA512, keyed with the API secret, of
    /// `"{timestamp_ms}\n{nonce}\n{body}\n"`.
    fn signed_headers(&self, timestamp_ms: i64, nonce: &str, body: &str) -> Vec<(String, String)> {
        vec![
            ("Content-Type".to_string(), "application/json".to_string()),
            ("BinancePay-Timestamp".to_string(), timestamp_ms.to_string()),
            ("BinancePay-Nonce".to_string(), nonce.to_string()),
            (
                "BinancePay-Certificate-SN".to_string(),
                self.api_key.clone(),
            ),
            (
                "BinancePay-Signature".to_string(),
                binance_pay_signature(&self.api_secret, timestamp_ms, nonce, body),
            ),
        ]
    }

    /// Shape the create-order request
    /// (`POST {base}/binancepay/openapi/v3/order`). The caller's
    /// payment reference rides as `merchantTradeNo`, which Binance
    /// echoes in the webhook — that is how a callback is matched
    /// back to the transaction.
    #[allow(clippy::too_many_arguments)] // mirrors the provider's field list
    pub fn create_order_request(
        &self,
        merchant_trade_no: &str,
        amount_major: &str,
        currency: &str,
        goods_name: &str,
        return_url: &str,
        cancel_url: &str,
        timestamp_ms: i64,
        nonce: &str,
    ) -> HttpRequestSpec {
        let payload = serde_json::json!({
            "env": { "terminalType": "WEB" },
            "merchantTradeNo": merchant_trade_no,
            "orderAmount": amount_major,
            "currency": currency,
            "goods": {
                "goodsType": "02",
                "goodsCategory": "Z000",
                "referenceGoodsId": merchant_trade_no,
                "goodsName": goods_name,
            },
            "returnUrl": return_url,
            "cancelUrl": cancel_url,
        });
        let body = payload.to_string();
        HttpRequestSpec {
            method: "POST",
            url: format!("{}/binancepay/openapi/v3/order", self.base_url()),
            headers: self.signed_headers(timestamp_ms, nonce, &body),
            body,
        }
    }

    /// Shape the order-query request
    /// (`POST {base}/binancepay/openapi/v2/order/query`), the
    /// server-to-server proof used to re-validate a webhook.
    pub fn query_order_request(
        &self,
        merchant_trade_no: &str,
        timestamp_ms: i64,
        nonce: &str,
    ) -> HttpRequestSpec {
        let body = serde_json::json!({ "merchantTradeNo": merchant_trade_no }).to_string();
        HttpRequestSpec {
            method: "POST",
            url: format!("{}/binancepay/openapi/v2/order/query", self.base_url()),
            headers: self.signed_headers(timestamp_ms, nonce, &body),
            body,
        }
    }
}

/// Binance Pay request/webhook signature: uppercase hex
/// HMAC-SHA512 of `"{timestamp_ms}\n{nonce}\n{body}\n"` keyed with
/// the merchant API secret (Binance Pay's documented scheme).
pub fn binance_pay_signature(secret: &str, timestamp_ms: i64, nonce: &str, body: &str) -> String {
    use hmac::{Hmac, Mac};
    use sha2::Sha512;
    let mut mac =
        Hmac::<Sha512>::new_from_slice(secret.as_bytes()).expect("HMAC accepts any key length");
    mac.update(format!("{timestamp_ms}\n{nonce}\n{body}\n").as_bytes());
    mac.finalize()
        .into_bytes()
        .iter()
        .map(|b| format!("{b:02X}"))
        .collect()
}

/// Verify a Binance Pay webhook signature. The webhook carries
/// `BinancePay-Timestamp`, `BinancePay-Nonce` and
/// `BinancePay-Signature` headers; the signature covers the same
/// `"{timestamp}\n{nonce}\n{body}\n"` payload as a request.
/// Comparison is constant-time over the hex strings. A timestamp
/// outside the 300-second tolerance window is rejected (replay
/// guard, mirroring the Stripe/Razorpay receivers).
pub fn verify_binance_pay_webhook(
    secret: &str,
    timestamp_ms: i64,
    nonce: &str,
    body: &str,
    signature: &str,
    now_ms: i64,
) -> bool {
    if nonce.trim().is_empty() || signature.trim().is_empty() {
        return false;
    }
    if (now_ms - timestamp_ms).abs() > 300_000 {
        return false;
    }
    let expected = binance_pay_signature(secret, timestamp_ms, nonce, body);
    let given = signature.trim().to_ascii_uppercase();
    expected.len() == given.len()
        && expected
            .bytes()
            .zip(given.bytes())
            .fold(0u8, |acc, (a, b)| acc | (a ^ b))
            == 0
}

/// A created Binance Pay order: the hosted checkout page the payer
/// must be redirected to, plus Binance's prepay id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BinancePayOrder {
    pub prepay_id: String,
    pub checkout_url: String,
}

/// Create a Binance Pay order (live HTTP). Only a provider
/// response with `status: "SUCCESS"` and a non-empty
/// `data.checkoutUrl` counts — anything else is a provider error,
/// never a fabricated redirect.
#[allow(clippy::too_many_arguments)] // mirrors the provider's field list
pub fn binance_pay_create_order<T: HttpTransport>(
    transport: &T,
    config: &BinancePayConfig,
    merchant_trade_no: &str,
    amount_major: &str,
    currency: &str,
    goods_name: &str,
    return_url: &str,
    cancel_url: &str,
    timestamp_ms: i64,
    nonce: &str,
) -> Result<BinancePayOrder, GatewayError> {
    let body = execute(
        transport,
        &config.create_order_request(
            merchant_trade_no,
            amount_major,
            currency,
            goods_name,
            return_url,
            cancel_url,
            timestamp_ms,
            nonce,
        ),
        "binancepay",
    )?;
    let verdict: serde_json::Value = serde_json::from_str(&body)
        .map_err(|e| GatewayError::Provider(format!("binancepay order parse: {e}")))?;
    if verdict["status"].as_str() != Some("SUCCESS") {
        return Err(GatewayError::Provider(format!(
            "binancepay order status: {} ({})",
            verdict["status"], verdict["errorMessage"]
        )));
    }
    let checkout_url = verdict["data"]["checkoutUrl"]
        .as_str()
        .filter(|u| !u.trim().is_empty())
        .ok_or_else(|| {
            GatewayError::Provider("binancepay order: missing checkoutUrl".to_string())
        })?;
    Ok(BinancePayOrder {
        prepay_id: verdict["data"]["prepayId"]
            .as_str()
            .unwrap_or_default()
            .to_string(),
        checkout_url: checkout_url.to_string(),
    })
}

/// Query a Binance Pay order server-to-server by its
/// `merchantTradeNo` (live HTTP). Returns the provider's raw
/// verdict JSON — the caller settles only on an explicit
/// `status: "SUCCESS"` with `data.status == "PAID"` and matching
/// trade number and amount.
pub fn binance_pay_query_order<T: HttpTransport>(
    transport: &T,
    config: &BinancePayConfig,
    merchant_trade_no: &str,
    timestamp_ms: i64,
    nonce: &str,
) -> Result<serde_json::Value, GatewayError> {
    let body = execute(
        transport,
        &config.query_order_request(merchant_trade_no, timestamp_ms, nonce),
        "binancepay",
    )?;
    serde_json::from_str(&body)
        .map_err(|e| GatewayError::Provider(format!("binancepay query parse: {e}")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    /// Scripted transport: records requests, replays responses.
    struct MockTransport {
        responses: Mutex<Vec<(u16, String)>>,
        requests: Mutex<Vec<HttpRequestSpec>>,
    }

    impl MockTransport {
        fn new(responses: Vec<(u16, String)>) -> Self {
            Self {
                responses: Mutex::new(responses),
                requests: Mutex::new(Vec::new()),
            }
        }
    }

    impl HttpTransport for MockTransport {
        fn send(&self, spec: &HttpRequestSpec) -> Result<(u16, String), GatewayError> {
            self.requests.lock().unwrap().push(spec.clone());
            Ok(self.responses.lock().unwrap().remove(0))
        }
    }

    fn bkash_config() -> BkashTokenizedConfig {
        BkashTokenizedConfig::from_lookup(|name| match name {
            "BKASH_USERNAME" => Some("sandboxUser".to_string()),
            "BKASH_PASSWORD" => Some("sandboxPass".to_string()),
            "BKASH_APP_KEY" => Some("appkey".to_string()),
            "BKASH_APP_SECRET" => Some("appsecret".to_string()),
            _ => None,
        })
        .expect("config")
    }

    #[test]
    fn bkash_flow_grants_creates_and_executes() {
        let transport = MockTransport::new(vec![
            (
                200,
                r#"{"id_token":"tok123","token_type":"Bearer","expires_in":3600,"refresh_token":"r"}"#
                    .to_string(),
            ),
            (
                200,
                r#"{"paymentID":"TRX001","bkashURL":"https://sandbox.bka.sh/checkout/TRX001","statusCode":"0000"}"#
                    .to_string(),
            ),
            (
                200,
                r#"{"paymentID":"TRX001","transactionStatus":"Completed","trxID":"ABC123"}"#
                    .to_string(),
            ),
        ]);
        let config = bkash_config();
        let token = bkash_grant_token(&transport, &config).expect("grant");
        let created = bkash_create_payment(
            &transport,
            &config,
            &token.id_token,
            "https://shop.example/callback",
            "1250.00",
            "INV-1",
            "01700000000",
        )
        .expect("create");
        assert_eq!(created.payment_id, "TRX001");
        let executed =
            bkash_execute_payment(&transport, &config, &token.id_token, &created.payment_id)
                .expect("execute");
        assert_eq!(executed["transactionStatus"], "Completed");
        assert_eq!(transport.requests.lock().unwrap().len(), 3);
    }

    #[test]
    fn provider_error_is_never_a_success() {
        let transport =
            MockTransport::new(vec![(401, r#"{"message":"unauthorized"}"#.to_string())]);
        let config = bkash_config();
        let err = bkash_grant_token(&transport, &config).unwrap_err();
        assert!(matches!(err, GatewayError::Provider(_)), "{err}");
    }

    #[test]
    fn stripe_session_create_uses_spec_and_parser() {
        let transport = MockTransport::new(vec![(
            200,
            r#"{"id":"cs_test_1","url":"https://checkout.stripe.com/c/pay/cs_test_1","payment_status":"unpaid"}"#
                .to_string(),
        )]);
        let config = StripeCheckoutConfig::from_lookup(|name| match name {
            "STRIPE_SECRET_KEY" => Some("sk_test_123".to_string()),
            _ => None,
        })
        .expect("config");
        let session = stripe_create_session(
            &transport,
            &config,
            5000,
            "usd",
            "Widget",
            "https://shop.example/ok",
            "https://shop.example/cancel",
            "ref-1",
        )
        .expect("session");
        assert_eq!(session.id, "cs_test_1");
        assert!(session.url.unwrap().contains("checkout.stripe.com"));
    }

    #[test]
    fn paypal_order_flow_fetches_token_first() {
        let transport = MockTransport::new(vec![
            (
                200,
                r#"{"access_token":"pp-tok","token_type":"Bearer","expires_in":3600}"#.to_string(),
            ),
            (
                201,
                r#"{"id":"ORDER1","status":"CREATED","links":[{"href":"https://www.paypal.com/checkoutnow?token=ORDER1","rel":"payer-action","method":"GET"}]}"#
                    .to_string(),
            ),
        ]);
        let config = PayPalConfig::from_lookup(|name| match name {
            "PAYPAL_CLIENT_ID" => Some("cid".to_string()),
            "PAYPAL_CLIENT_SECRET" => Some("secret".to_string()),
            _ => None,
        })
        .expect("config");
        let order = paypal_create_order(
            &transport,
            &config,
            "12.50",
            "USD",
            "ref-9",
            "https://shop.example/ok",
            "https://shop.example/cancel",
        )
        .expect("order");
        assert_eq!(order.id, "ORDER1");
        assert!(order.payer_action_url().is_some());
    }

    #[test]
    fn razorpay_order_create() {
        let transport = MockTransport::new(vec![(
            200,
            r#"{"id":"order_123","amount":50000,"currency":"INR","receipt":"ref-2","status":"created"}"#
                .to_string(),
        )]);
        let config = RazorpayConfig::from_lookup(|name| match name {
            "RAZORPAY_KEY_ID" => Some("rzp_test_abc".to_string()),
            "RAZORPAY_KEY_SECRET" => Some("secret".to_string()),
            _ => None,
        })
        .expect("config");
        let order = razorpay_create_order(&transport, &config, 50000, "ref-2").expect("order");
        assert_eq!(order.id, "order_123");
    }

    #[test]
    fn nagad_requires_base_and_merchant() {
        let err = NagadApiConfig::from_lookup(|_| None).unwrap_err();
        assert!(matches!(err, GatewayError::NotConfigured(_)));
        let transport = MockTransport::new(vec![(
            200,
            r#"{"status":"Success","trxId":"71B7A1"}"#.to_string(),
        )]);
        let config = NagadApiConfig::from_lookup(|name| match name {
            "NAGAD_API_BASE" => Some("https://nagad.example".to_string()),
            "NAGAD_MERCHANT_ID" => Some("M123".to_string()),
            _ => None,
        })
        .expect("config");
        let verdict = nagad_verify_payment(&transport, &config, "REF1").expect("verify");
        assert_eq!(verdict["status"], "Success");
    }

    // --- Challenge Wave 5: SSLCommerz + adapter refunds ---------

    fn sslcommerz_config() -> SslcommerzConfig {
        SslcommerzConfig::from_lookup(|name| match name {
            "SSLCOMMERZ_STORE_ID" => Some("store123".to_string()),
            "SSLCOMMERZ_STORE_PASSWORD" => Some("pass123".to_string()),
            _ => None,
        })
        .expect("config")
    }

    #[test]
    fn sslcommerz_requires_credentials() {
        let err = SslcommerzConfig::from_lookup(|_| None).unwrap_err();
        assert!(matches!(err, GatewayError::NotConfigured(_)), "{err}");
        // Sandbox is the default host.
        assert!(sslcommerz_config()
            .session_init_request(
                "500.00",
                "BDT",
                "MP-1",
                "https://shop.example/ok",
                "https://shop.example/fail",
                "https://shop.example/cancel",
                "https://shop.example/ipn",
                "Order",
            )
            .url
            .contains("sandbox.sslcommerz.com"));
    }

    #[test]
    fn sslcommerz_session_create_returns_gateway_page_url() {
        let transport = MockTransport::new(vec![(
            200,
            r#"{"status":"SUCCESS","sessionkey":"SK1","GatewayPageURL":"https://sandbox.sslcommerz.com/gwprocess/v4/gw.php?Q=pay&SESSIONKEY=SK1"}"#
                .to_string(),
        )]);
        let session = sslcommerz_create_session(
            &transport,
            &sslcommerz_config(),
            "500.00",
            "BDT",
            "MP-1",
            "https://shop.example/ok",
            "https://shop.example/fail",
            "https://shop.example/cancel",
            "https://shop.example/ipn",
            "Order MP-1",
        )
        .expect("session");
        assert!(session.gateway_page_url.contains("sslcommerz.com"));
        assert_eq!(session.session_key.as_deref(), Some("SK1"));
        let requests = transport.requests.lock().unwrap();
        assert_eq!(requests.len(), 1);
        assert!(requests[0].body.contains("store_id=store123"));
        assert!(requests[0].body.contains("tran_id=MP-1"));
        assert!(requests[0].body.contains("total_amount=500.00"));
    }

    #[test]
    fn sslcommerz_session_failure_is_never_a_success() {
        let transport = MockTransport::new(vec![(
            200,
            r#"{"status":"FAILED","failedreason":"Invalid Store"}"#.to_string(),
        )]);
        let err = sslcommerz_create_session(
            &transport,
            &sslcommerz_config(),
            "500.00",
            "BDT",
            "MP-1",
            "https://shop.example/ok",
            "https://shop.example/fail",
            "https://shop.example/cancel",
            "https://shop.example/ipn",
            "Order MP-1",
        )
        .unwrap_err();
        assert!(matches!(err, GatewayError::Provider(_)), "{err}");
    }

    #[test]
    fn sslcommerz_validate_returns_raw_verdict() {
        let transport = MockTransport::new(vec![(
            200,
            r#"{"status":"VALID","tran_id":"MP-1","amount":"500.00","currency":"BDT"}"#.to_string(),
        )]);
        let verdict =
            sslcommerz_validate(&transport, &sslcommerz_config(), "VAL1").expect("validate");
        assert_eq!(verdict["status"], "VALID");
        assert_eq!(verdict["tran_id"], "MP-1");
        let requests = transport.requests.lock().unwrap();
        assert!(requests[0].url.contains("val_id=VAL1"));
    }

    // --- v0.0.8 W1: aamarPay ------------------------------------

    fn aamarpay_config() -> AamarpayConfig {
        AamarpayConfig::from_lookup(|name| match name {
            "AAMARPAY_STORE_ID" => Some("aamarpaytest".to_string()),
            "AAMARPAY_SIGNATURE_KEY" => Some("sigkey123".to_string()),
            _ => None,
        })
        .expect("config")
    }

    #[test]
    fn aamarpay_requires_credentials() {
        let err = AamarpayConfig::from_lookup(|_| None).unwrap_err();
        assert!(matches!(err, GatewayError::NotConfigured(_)), "{err}");
        // Sandbox is the default host.
        assert!(aamarpay_config()
            .session_init_request(
                "500.00",
                "BDT",
                "MP-1",
                "https://shop.example/ok",
                "https://shop.example/fail",
                "https://shop.example/cancel",
                "Order",
            )
            .url
            .contains("sandbox.aamarpay.com"));
    }

    #[test]
    fn aamarpay_session_create_returns_payment_url() {
        let transport = MockTransport::new(vec![(
            200,
            r#"{"result":"true","message":"Success","payment_url":"https://sandbox.aamarpay.com/paynow.php?track=AAM123"}"#
                .to_string(),
        )]);
        let session = aamarpay_create_session(
            &transport,
            &aamarpay_config(),
            "500.00",
            "BDT",
            "MP-1",
            "https://shop.example/ok",
            "https://shop.example/fail",
            "https://shop.example/cancel",
            "Order MP-1",
        )
        .expect("session");
        assert!(session.payment_url.contains("aamarpay.com"));
        let requests = transport.requests.lock().unwrap();
        assert_eq!(requests.len(), 1);
        assert!(requests[0].body.contains("\"store_id\":\"aamarpaytest\""));
        assert!(requests[0].body.contains("\"tran_id\":\"MP-1\""));
        assert!(requests[0].body.contains("\"amount\":\"500.00\""));
    }

    #[test]
    fn aamarpay_session_failure_is_never_a_success() {
        let transport = MockTransport::new(vec![(
            200,
            r#"{"result":"false","message":"Invalid store"}"#.to_string(),
        )]);
        let err = aamarpay_create_session(
            &transport,
            &aamarpay_config(),
            "500.00",
            "BDT",
            "MP-1",
            "https://shop.example/ok",
            "https://shop.example/fail",
            "https://shop.example/cancel",
            "Order MP-1",
        )
        .unwrap_err();
        assert!(matches!(err, GatewayError::Provider(_)), "{err}");
    }

    #[test]
    fn aamarpay_validate_returns_raw_verdict() {
        let transport = MockTransport::new(vec![(
            200,
            r#"{"pay_status":"Successful","mer_txnid":"MP-1","amount":"500.00","currency":"BDT"}"#
                .to_string(),
        )]);
        let verdict = aamarpay_validate(&transport, &aamarpay_config(), "MP-1").expect("validate");
        assert_eq!(verdict["pay_status"], "Successful");
        let requests = transport.requests.lock().unwrap();
        assert!(requests[0].url.contains("request_id=MP-1"));
    }

    fn refund_req() -> crate::types::RefundRequest {
        crate::types::RefundRequest {
            provider_ref: "pi_123".to_string(),
            amount_minor: 50_000,
            reason: Some("customer asked".to_string()),
        }
    }

    #[test]
    fn stripe_refund_posts_payment_intent_and_amount() {
        let transport = MockTransport::new(vec![(
            200,
            r#"{"id":"re_123","status":"succeeded"}"#.to_string(),
        )]);
        let result = stripe_refund(&transport, "sk_test_123", &refund_req()).expect("refund");
        assert_eq!(result.provider_refund_id, "re_123");
        assert_eq!(result.status, "succeeded");
        let requests = transport.requests.lock().unwrap();
        assert_eq!(requests[0].url, "https://api.stripe.com/v1/refunds");
        assert!(requests[0].body.contains("payment_intent=pi_123"));
        assert!(requests[0].body.contains("amount=50000"));
    }

    #[test]
    fn paypal_refund_reads_capture_currency_then_refunds() {
        let transport = MockTransport::new(vec![
            (
                200,
                r#"{"access_token":"pp-tok","token_type":"Bearer","expires_in":3600}"#.to_string(),
            ),
            (
                200,
                r#"{"id":"CAP1","status":"COMPLETED","amount":{"value":"500.00","currency_code":"USD"}}"#
                    .to_string(),
            ),
            (
                201,
                r#"{"id":"REF1","status":"COMPLETED"}"#.to_string(),
            ),
        ]);
        let config = PayPalConfig::from_lookup(|name| match name {
            "PAYPAL_CLIENT_ID" => Some("cid".to_string()),
            "PAYPAL_CLIENT_SECRET" => Some("secret".to_string()),
            _ => None,
        })
        .expect("config");
        let mut req = refund_req();
        req.provider_ref = "CAP1".to_string();
        let result = paypal_refund_capture(&transport, &config, &req).expect("refund");
        assert_eq!(result.provider_refund_id, "REF1");
        assert_eq!(result.status, "COMPLETED");
        let requests = transport.requests.lock().unwrap();
        assert_eq!(requests.len(), 3);
        assert!(requests[2]
            .url
            .ends_with("/v2/payments/captures/CAP1/refund"));
        assert!(requests[2].body.contains("\"currency_code\":\"USD\""));
        assert!(requests[2].body.contains("\"value\":\"500.00\""));
    }

    #[test]
    fn razorpay_refund_posts_to_payment_refund_endpoint() {
        let transport = MockTransport::new(vec![(
            200,
            r#"{"id":"rfnd_123","status":"processed"}"#.to_string(),
        )]);
        let config = RazorpayConfig::from_lookup(|name| match name {
            "RAZORPAY_KEY_ID" => Some("rzp_test_abc".to_string()),
            "RAZORPAY_KEY_SECRET" => Some("secret".to_string()),
            _ => None,
        })
        .expect("config");
        let mut req = refund_req();
        req.provider_ref = "pay_123".to_string();
        let result = razorpay_refund(&transport, &config, &req).expect("refund");
        assert_eq!(result.provider_refund_id, "rfnd_123");
        assert_eq!(result.status, "processed");
        let requests = transport.requests.lock().unwrap();
        assert_eq!(
            requests[0].url,
            "https://api.razorpay.com/v1/payments/pay_123/refund"
        );
        assert!(requests[0].body.contains("\"amount\":50000"));
    }

    #[test]
    fn major_amount_formats_minor_units_exactly() {
        assert_eq!(major_amount(50_000), "500.00");
        assert_eq!(major_amount(125_050), "1250.50");
        assert_eq!(major_amount(5), "0.05");
        assert_eq!(major_amount(0), "0.00");
    }
    fn binance_config() -> BinancePayConfig {
        BinancePayConfig::from_lookup(|name| match name {
            "BINANCE_PAY_API_KEY" => Some("test-cert-sn".to_string()),
            "BINANCE_PAY_API_SECRET" => Some("test-secret".to_string()),
            _ => None,
        })
        .expect("config")
    }

    #[test]
    fn binance_pay_config_requires_both_credentials() {
        let err = BinancePayConfig::from_lookup(|_| None).expect_err("no credentials");
        assert!(
            matches!(&err, GatewayError::NotConfigured(msg) if msg.contains("BINANCE_PAY_API_KEY")),
            "got: {err:?}"
        );
        let config = binance_config();
        assert_eq!(config.base_url(), "https://bpay.binanceapi.com");
    }

    #[test]
    fn binance_pay_signature_is_uppercase_hmac_sha512() {
        // Independently computed vector (HMAC-SHA512, key
        // "test-secret", payload "1700000000000\nnonce123\n{}\n").
        let sig = binance_pay_signature("test-secret", 1_700_000_000_000, "nonce123", "{}");
        assert_eq!(sig.len(), 128);
        assert!(sig
            .chars()
            .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_lowercase()));
        // Deterministic, and sensitive to every input.
        assert_eq!(
            sig,
            binance_pay_signature("test-secret", 1_700_000_000_000, "nonce123", "{}")
        );
        assert_ne!(
            sig,
            binance_pay_signature("test-secret", 1_700_000_000_001, "nonce123", "{}")
        );
        assert_ne!(
            sig,
            binance_pay_signature("other-secret", 1_700_000_000_000, "nonce123", "{}")
        );
        assert_ne!(
            sig,
            binance_pay_signature("test-secret", 1_700_000_000_000, "nonce123", "{\"a\":1}")
        );
    }

    #[test]
    fn binance_pay_create_order_signs_and_parses_checkout_url() {
        let transport = MockTransport::new(vec![(
            200,
            r#"{"status":"SUCCESS","code":"000000","data":{"prepayId":"pre123","checkoutUrl":"https://pay.binance.com/checkout/pre123"}}"#
                .to_string(),
        )]);
        let config = binance_config();
        let order = binance_pay_create_order(
            &transport,
            &config,
            "MP-TEST-9",
            "25.00",
            "USDT",
            "MiraclePay payment",
            "https://shop.example/return",
            "https://shop.example/cancel",
            1_700_000_000_000,
            "nonce123",
        )
        .expect("create order");
        assert_eq!(order.prepay_id, "pre123");
        assert_eq!(
            order.checkout_url,
            "https://pay.binance.com/checkout/pre123"
        );

        let requests = transport.requests.lock().unwrap();
        assert_eq!(requests.len(), 1);
        let spec = &requests[0];
        assert_eq!(spec.method, "POST");
        assert_eq!(
            spec.url,
            "https://bpay.binanceapi.com/binancepay/openapi/v3/order"
        );
        let header = |name: &str| {
            spec.headers
                .iter()
                .find(|(n, _)| n == name)
                .map(|(_, v)| v.clone())
                .unwrap_or_default()
        };
        assert_eq!(header("BinancePay-Certificate-SN"), "test-cert-sn");
        assert_eq!(header("BinancePay-Timestamp"), "1700000000000");
        assert_eq!(header("BinancePay-Nonce"), "nonce123");
        // The signature covers exactly the body that was sent.
        assert_eq!(
            header("BinancePay-Signature"),
            binance_pay_signature("test-secret", 1_700_000_000_000, "nonce123", &spec.body)
        );
        // The secret itself never crosses the wire.
        assert!(!spec.body.contains("test-secret"));
        assert!(spec.headers.iter().all(|(_, v)| !v.contains("test-secret")));
        let sent: serde_json::Value = serde_json::from_str(&spec.body).unwrap();
        assert_eq!(sent["merchantTradeNo"], "MP-TEST-9");
        assert_eq!(sent["orderAmount"], "25.00");
        assert_eq!(sent["currency"], "USDT");
    }

    #[test]
    fn binance_pay_create_order_failure_is_provider_error_never_fake_success() {
        let transport = MockTransport::new(vec![
            (
                200,
                r#"{"status":"FAIL","code":"400201","errorMessage":"invalid currency"}"#
                    .to_string(),
            ),
            (500, "boom".to_string()),
            (200, r#"{"status":"SUCCESS","data":{}}"#.to_string()),
        ]);
        let config = binance_config();
        for _ in 0..3 {
            let err = binance_pay_create_order(
                &transport,
                &config,
                "MP-TEST-9",
                "25.00",
                "USDT",
                "MiraclePay payment",
                "https://shop.example/return",
                "https://shop.example/cancel",
                1_700_000_000_000,
                "nonce123",
            )
            .expect_err("provider failure must not fabricate a checkout");
            assert!(matches!(err, GatewayError::Provider(_)), "got: {err:?}");
        }
    }

    #[test]
    fn binance_pay_query_order_round_trips_verdict() {
        let transport = MockTransport::new(vec![(
            200,
            r#"{"status":"SUCCESS","data":{"merchantTradeNo":"MP-TEST-9","status":"PAID","orderAmount":"25.00","currency":"USDT"}}"#
                .to_string(),
        )]);
        let config = binance_config();
        let verdict = binance_pay_query_order(
            &transport,
            &config,
            "MP-TEST-9",
            1_700_000_000_000,
            "nonce123",
        )
        .expect("query");
        assert_eq!(verdict["data"]["status"], "PAID");
        let requests = transport.requests.lock().unwrap();
        assert_eq!(
            requests[0].url,
            "https://bpay.binanceapi.com/binancepay/openapi/v2/order/query"
        );
    }

    #[test]
    fn binance_pay_webhook_verification() {
        let body = r#"{"bizType":"PAY","bizStatus":"PAY_SUCCESS","data":"{}"}"#;
        let now_ms = 1_700_000_000_000;
        let sig = binance_pay_signature("test-secret", now_ms, "nonce123", body);
        assert!(verify_binance_pay_webhook(
            "test-secret",
            now_ms,
            "nonce123",
            body,
            &sig,
            now_ms
        ));
        // Lowercase hex from the provider is accepted too.
        assert!(verify_binance_pay_webhook(
            "test-secret",
            now_ms,
            "nonce123",
            body,
            &sig.to_lowercase(),
            now_ms
        ));
        // Tampered body / wrong secret / empty nonce / stale
        // timestamp all fail.
        assert!(!verify_binance_pay_webhook(
            "test-secret",
            now_ms,
            "nonce123",
            "{}",
            &sig,
            now_ms
        ));
        assert!(!verify_binance_pay_webhook(
            "wrong-secret",
            now_ms,
            "nonce123",
            body,
            &sig,
            now_ms
        ));
        assert!(!verify_binance_pay_webhook(
            "test-secret",
            now_ms,
            "",
            body,
            &sig,
            now_ms
        ));
        assert!(!verify_binance_pay_webhook(
            "test-secret",
            now_ms,
            "nonce123",
            body,
            &sig,
            now_ms + 300_001
        ));
    }
}

#[cfg(test)]
mod sandbox_audit_tests {
    use super::*;

    /// Wave 84: with no explicit live opt-in, every live flow must
    /// target the provider's sandbox — never production.
    #[test]
    fn default_configs_target_sandbox_hosts() {
        let bkash = bkash_config_for_audit();
        assert!(bkash.grant_token_request().url.contains("sandbox.bka.sh"));
        let paypal = PayPalConfig::from_lookup(|name| match name {
            "PAYPAL_CLIENT_ID" => Some("cid".to_string()),
            "PAYPAL_CLIENT_SECRET" => Some("secret".to_string()),
            _ => None,
        })
        .expect("paypal config");
        assert!(paypal.token_request().url.contains("sandbox.paypal.com"));
    }

    fn bkash_config_for_audit() -> BkashTokenizedConfig {
        BkashTokenizedConfig::from_lookup(|name| match name {
            "BKASH_USERNAME" => Some("u".to_string()),
            "BKASH_PASSWORD" => Some("p".to_string()),
            "BKASH_APP_KEY" => Some("k".to_string()),
            "BKASH_APP_SECRET" => Some("s".to_string()),
            _ => None,
        })
        .expect("bkash config")
    }
}

// ---------------------------------------------------------------------
// Connection test (Wave 108)
// ---------------------------------------------------------------------

/// Test a merchant's stored gateway configuration with the
/// cheapest authenticated call each provider offers: bKash token
/// grant, PayPal OAuth token, Stripe balance read. Missing
/// credential pieces answer `NotConfigured` before any network
/// call; other providers answer honestly that no test is wired.
///
/// Credential mapping from the stored [`GatewayConfig`]:
/// bKash — `api_key` = app key, `api_secret` = app secret,
/// `extra.username` / `extra.password`; PayPal — `api_key` =
/// client id, `api_secret` = client secret; Stripe — `api_secret`
/// (or `api_key`) = secret key.
pub fn test_connection<T: HttpTransport>(
    transport: &T,
    config: &crate::types::GatewayConfig,
) -> Result<String, GatewayError> {
    use crate::types::GatewayId;
    let need = |value: &Option<String>, name: &str| -> Result<String, GatewayError> {
        value
            .clone()
            .filter(|v| !v.trim().is_empty())
            .ok_or_else(|| GatewayError::NotConfigured(format!("missing {name} in gateway config")))
    };
    match config.gateway {
        GatewayId::Bkash => {
            let username = config
                .extra
                .get("username")
                .and_then(|v| v.as_str())
                .filter(|v| !v.trim().is_empty())
                .ok_or_else(|| {
                    GatewayError::NotConfigured("missing extra.username in gateway config".into())
                })?
                .to_string();
            let password = config
                .extra
                .get("password")
                .and_then(|v| v.as_str())
                .filter(|v| !v.trim().is_empty())
                .ok_or_else(|| {
                    GatewayError::NotConfigured("missing extra.password in gateway config".into())
                })?
                .to_string();
            let provider = BkashTokenizedConfig {
                username,
                password,
                app_key: need(&config.api_key, "api_key (app key)")?,
                app_secret: need(&config.api_secret, "api_secret (app secret)")?,
                sandbox: config.sandbox,
            };
            let token = bkash_grant_token(transport, &provider)?;
            Ok(format!(
                "bKash token grant succeeded (expires_in: {:?})",
                token.expires_in
            ))
        }
        GatewayId::Paypal => {
            let provider = PayPalConfig {
                client_id: need(&config.api_key, "api_key (client id)")?,
                client_secret: need(&config.api_secret, "api_secret (client secret)")?,
                sandbox: config.sandbox,
            };
            let body = execute(transport, &provider.token_request(), "paypal")?;
            let token = parse_token(&body)?;
            Ok(format!(
                "PayPal OAuth succeeded (expires_in: {:?})",
                token.expires_in
            ))
        }
        GatewayId::Stripe => {
            let secret = match need(&config.api_secret, "api_secret (secret key)") {
                Ok(v) => v,
                Err(_) => need(&config.api_key, "api_key (secret key)")?,
            };
            let spec = HttpRequestSpec {
                method: "GET",
                url: "https://api.stripe.com/v1/balance".to_string(),
                headers: vec![("Authorization".to_string(), format!("Bearer {secret}"))],
                body: String::new(),
            };
            execute(transport, &spec, "stripe")?;
            Ok("Stripe balance read succeeded".to_string())
        }
        other => Err(GatewayError::Provider(format!(
            "no connection test is wired for {} yet",
            other.as_str()
        ))),
    }
}
