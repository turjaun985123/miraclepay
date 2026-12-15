# Live gateway calls (v0.0.2, Waves 76–85)

Waves 7/9/10/30 shaped provider requests; v0.0.2 sends them.
`crates/gateways/src/transport.rs` holds the flows; all of them
share three rules:

1. **Credentials only from the environment.** Nothing is read from
   the database or request bodies.
2. **Sandbox by default.** Live/production endpoints require the
   provider's explicit opt-in variable (see matrix).
3. **Never fake success.** Missing credentials → `NotConfigured`
   before any network call; a non-2xx provider response →
   `Provider` error with status + body excerpt.

## Matrix

| Gateway | Flow | Required env | Sandbox default | Live opt-in |
|---|---|---|---|---|
| bKash tokenized | grant token → create → execute | `BKASH_USERNAME`, `BKASH_PASSWORD`, `BKASH_APP_KEY`, `BKASH_APP_SECRET` | `tokenized.sandbox.bka.sh` | `BKASH_SANDBOX=0` |
| Stripe | Checkout Session create | `STRIPE_SECRET_KEY` (`sk_test_…` or `sk_live_…`) | test keys hit the test API | use an `sk_live_` key |
| PayPal | OAuth → Orders create | `PAYPAL_CLIENT_ID`, `PAYPAL_CLIENT_SECRET` | `api-m.sandbox.paypal.com` | `PAYPAL_SANDBOX=0` |
| Razorpay | Orders create | `RAZORPAY_KEY_ID` (`rzp_test_…`/`rzp_live_…`), `RAZORPAY_KEY_SECRET` | `rzp_test_` keys | use an `rzp_live_` key |
| Nagad | Payment verify (GET) | `NAGAD_API_BASE`, `NAGAD_MERCHANT_ID` | none — base URL is merchant-issued, never guessed | set the live base |
| SSLCommerz | Session init → hosted `GatewayPageURL` redirect; IPN validation (GET) | per-merchant gateway config (`api_key` = store id, `api_secret` = store password) for initiation; `SSLCOMMERZ_STORE_ID`, `SSLCOMMERZ_STORE_PASSWORD` env for the IPN receiver | `sandbox.sslcommerz.com` (config `sandbox` flag / `SSLCOMMERZ_SANDBOX`) | config `sandbox = false` / `SSLCOMMERZ_SANDBOX=0` |
| aamarPay | Session init → hosted `payment_url` redirect; transaction-check validation (GET) | per-merchant gateway config (`api_key` = store id, `api_secret` = signature key, optional `extra.api_base` base override) for initiation; `AAMARPAY_STORE_ID`, `AAMARPAY_SIGNATURE_KEY` env for the IPN receiver (`AAMARPAY_API_BASE` overrides the base) | `sandbox.aamarpay.com` (config `sandbox` flag / `AAMARPAY_SANDBOX`) | config `sandbox = false` / `AAMARPAY_SANDBOX=0` |
| Crypto (manual, v0.0.8) | **None — no provider calls and no on-chain verification.** The payer sends BTC/USDT to the merchant's per-asset address and submits the transaction hash at checkout | per-merchant gateway config (`extra.addresses` = `{btc, usdt}` receiving addresses) | n/a | n/a — settlement is the merchant's own confirm (`POST /api/v1/transactions/:id/confirm`), recorded as `merchant_confirmed` |
| Stripe | Refund (`POST /v1/refunds`) | per-merchant gateway config secret key | test keys hit the test API | use an `sk_live_` key |
| PayPal | Capture refund (`POST /v2/payments/captures/{id}/refund`; capture read first for its currency) | per-merchant gateway config client id/secret | `api-m.sandbox.paypal.com` (config `sandbox` flag) | config `sandbox = false` |
| Razorpay | Payment refund (`POST /v1/payments/{id}/refund`) | per-merchant gateway config key id/secret | `rzp_test_` keys | use an `rzp_live_` key |

## Inbound receivers

| Endpoint | Proof required before settling |
|---|---|
| `POST /api/v1/webhooks/stripe` | `Stripe-Signature` HMAC vs `STRIPE_WEBHOOK_SECRET`, 300 s window; unconfigured → 503 |
| `POST /api/v1/webhooks/paypal` | PayPal `verify-webhook-signature` API verdict `SUCCESS`; needs `PAYPAL_WEBHOOK_ID` + credentials; unconfigured → 503 |
| `POST /api/v1/callbacks/bkash` | bKash execute call returns `transactionStatus: Completed`; without credentials the callback is recorded, answered `verified: false`, and **nothing settles** |
| `POST /api/v1/webhooks/razorpay` | `X-Razorpay-Signature` = HMAC-SHA256 of the raw body vs `RAZORPAY_WEBHOOK_SECRET`; unconfigured → 503, bad signature → 400 and **nothing settles**; `payment.captured` / `payment_link.paid` settle by provider reference |
| `POST /api/v1/webhooks/sslcommerz` | IPN re-validated server-to-server via the validation API (`val_id` + `SSLCOMMERZ_STORE_ID` / `SSLCOMMERZ_STORE_PASSWORD`); settles only on status `VALID`/`VALIDATED` with matching `tran_id` + amount; without credentials the IPN is recorded, answered `verified: false`, and **nothing settles** |
| `POST /api/v1/webhooks/aamarpay` | IPN re-validated server-to-server via the transaction-check API (`AAMARPAY_STORE_ID` / `AAMARPAY_SIGNATURE_KEY`); settles only on `pay_status: Successful` with matching transaction id + amount; without credentials the IPN is recorded, answered `verified: false`, and **nothing settles**; duplicate IPNs are no-op successes |
| `POST /api/v1/webhooks/paytm` | `CHECKSUMHASH` verified with Paytm's documented checksum scheme (SHA-256 of the key-sorted parameter values + salt, AES-128-CBC encrypted under the merchant key from the gateway config's `api_secret` / `PAYTM_MERCHANT_KEY`); unconfigured → 503, bad checksum → 400 and **nothing settles**; `TXN_SUCCESS` settles by order id + amount, idempotently |
| `POST /api/v1/webhooks/binancepay` | `BinancePay-Signature` HMAC-SHA512 verified (secret from the gateway config's `api_secret` / `BINANCE_PAY_API_SECRET`, 300 s replay window) AND the order re-queried server-to-server; settles only on `PAID` with matching `merchantTradeNo` + amount; unconfigured → 503, bad signature → 400 and **nothing settles**; duplicates are no-op successes (v0.0.9 Wave C) |
| `POST /api/v1/webhooks/phonepe` | `X-VERIFY` = `sha256(payload + salt)` + `###` + salt index (salt from the gateway config's `api_secret` / `PHONEPE_SALT_KEY`, index from `extra.salt_index` / `PHONEPE_SALT_INDEX`); unconfigured → 503, bad checksum → 400 and **nothing settles**; a success code settles by merchant transaction id + amount (paise), idempotently |

## Manual / SMS gateways (Challenge Wave 5)

Cellfin, TAP and OK Wallet are SMS/manual wallets (send-money
instructions; verification by the SMS engine — native sender /
template attribution exists for all three). IBBL, DBBL Bank,
BRAC Bank and Agrani Bank are manual bank-transfer gateways
(bank-specific instruction templates; the merchant's account
number is the config's merchant number). Native SMS sender
markers exist for IBBL and BRAC Bank; DBBL Bank and Agrani Bank
have no distinct native SMS marker (the `DBBL` sender attributes
to Rocket, DBBL's mobile wallet) and stay manual-verify.
Bank Asia, EBL, Standard Chartered and City Bank joined them in
v0.0.9 Wave C on the identical manual pattern (receiving account
shown to the payer, proof/reference submission, merchant
confirm settles; no native SMS markers).

## Adapter refunds (Challenge Wave 5)

Stripe, PayPal and Razorpay adapters execute refunds through the
shared transport using the stored provider reference. When the
provider reports a terminal status the platform refund completes
(`Succeeded`) in the same request; an in-flight status stays
`Processing` until settled; gateways whose adapters return
`Unsupported` keep today's behaviour — the refund stays `Pending`
for manual processing.

Settling is by the payment `reference` (Stripe
`client_reference_id` / PayPal `custom_id` / bKash
`merchantInvoiceNumber`), is idempotent against provider retries,
and emits the merchant `payment.completed` webhook + audit entry,
exactly like the SMS verification path.

## Timeouts / retries

The production transport uses a 15 s timeout. Create-order flows
carry the payment reference as the provider idempotency key
(PayPal `PayPal-Request-Id`, Razorpay `receipt`, Stripe metadata),
so a caller-side retry cannot double-charge.
