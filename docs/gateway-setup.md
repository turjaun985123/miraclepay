# Gateway setup — all 29 gateways

Every gateway is configured in the same place —
**Dashboard → Gateways**, click the gateway's card — and every
configuration uses the same stored shape
(`GatewayConfig` in `crates/gateways/src/types.rs`). Only the
fields a gateway actually uses are read; the rest are ignored.

## The common fields

| Dashboard field | Stored as | Meaning |
|---|---|---|
| Merchant number | `merchant_number` | The receiving identity at the provider: wallet/account number, UPI VPA, or bank account number, depending on the gateway. For number-based gateways this is the number shown to payers at checkout. |
| API key | `api_key` | The provider's public credential. Its exact meaning is per-gateway (app key, store id, client id, key id — see each entry). |
| API secret | `api_secret` | The provider's private credential. Write-only in the dashboard: stored secrets are never shown back, only replaced. |
| Extra | `extra` (JSON) | Gateway-specific extras. Uses today: payer `instructions` text for the Manual gateway, `extra.username` / `extra.password` for the bKash tokenized connection test, and `extra.addresses` (per-asset receiving addresses) for the Crypto gateway. |
| Sandbox | `sandbox` | Route provider API calls to the provider's test environment / use test credentials. Meaningless for pure SMS/manual gateways. |
| Enabled | `enabled` | A disabled gateway is not offered at checkout and cannot take new payments. A gateway only counts as *configured* when it is enabled **and** carries the fields its adapter requires. |

**Verification modes** used below:

- **SMS** — the wallet's confirmation SMS, forwarded by the
  Android app, is parsed and matched (TrxID + amount + sender).
- **API** — the provider's own API / signed callback or IPN is the
  proof; SMS is not involved.
- **Manual** — the payer follows send instructions and submits a
  reference; a human (or a plugin) confirms receipt.

Sandbox notes apply to API gateways. For SMS/manual gateways the
honest sandbox is a small real payment between two of your own
wallets — the providers offer no test SMS.

---

## Bangladesh — wallets

### bKash (`bkash`)
- **Fields:** `merchant_number` (personal/agent number) for the
  SMS path. Tokenized checkout additionally uses `api_key` = app
  key, `api_secret` = app secret, and `extra.username` /
  `extra.password` (used by the dashboard's test-connection, which
  performs a token grant).
- **Verification:** SMS (personal) and API (tokenized checkout:
  grant → create → execute; the callback settles only when the
  execute call reports `Completed`).
- **Sandbox:** tokenized sandbox is the default base
  (`tokenized.sandbox.bka.sh`); the server-side live transport is
  env-gated — see [`gateways-live.md`](gateways-live.md).

### Nagad (`nagad`)
- **Fields:** `merchant_number` only.
- **Verification:** SMS / manual. (A server-side verify call exists
  in the live transport — `nagad_verify_payment` /
  `NagadApiConfig::verify_request` in
  `crates/gateways/src/transport.rs` — env-configured with a
  merchant-issued API base; it is not a dashboard field and has
  no default.) Nagad exposes no provider-initiated push/IPN
  channel for this integration class, so there is deliberately
  no Nagad webhook receiver: completion proof is that
  merchant-side verify API plus SMS, both already implemented
  (see `docs/piprapay-comparison.md` §9).
- **Sandbox:** none at the dashboard level.

### Rocket (`rocket`)
- **Fields:** `merchant_number` — the full Rocket number,
  typically 11 digits plus one extra digit; checkout instructions
  tell the payer to use all of it.
- **Verification:** SMS / manual.

### Upay (`upay`)
- **Fields:** `merchant_number`.
- **Verification:** SMS / manual.

### SureCash (`surecash`)
- **Fields:** `merchant_number`.
- **Verification:** SMS / manual.

### Cellfin (`cellfin`)
- **Fields:** `merchant_number`.
- **Verification:** SMS / manual. Native SMS sender/template
  attribution exists for Cellfin.

### TAP (`tap`)
- **Fields:** `merchant_number`.
- **Verification:** SMS / manual, with native SMS attribution.

### OK Wallet (`okwallet`)
- **Fields:** `merchant_number`.
- **Verification:** SMS / manual, with native SMS attribution.

## Bangladesh — banks & aggregator

Bank gateways are manual bank transfer: the payer transfers to
the account, then submits the reference at checkout. The
`merchant_number` field holds the **account number**; the
instruction template is bank-specific.

### IBBL (`ibbl`) — Islami Bank Bangladesh
- **Fields:** `merchant_number` = account number.
- **Verification:** Manual. A native SMS sender marker exists for
  IBBL, so a matching bank SMS can support verification.

### DBBL Bank (`dbblbank`) — Dutch-Bangla Bank
- **Fields:** `merchant_number` = account number.
- **Verification:** Manual only. Note the deliberate distinction:
  the `DBBL` SMS sender attributes to **Rocket** (DBBL's mobile
  wallet), so this bank gateway has no SMS marker of its own.

### BRAC Bank (`bracbank`)
- **Fields:** `merchant_number` = account number.
- **Verification:** Manual, with a native SMS sender marker. (A
  pilot `sms_parser` plugin for BRAC credit alerts also ships in
  `plugins/brac-bank-sms/`.)

### Agrani Bank (`agrani`)
- **Fields:** `merchant_number` = account number.
- **Verification:** Manual only; no distinct native SMS marker.

### Bank Asia (`bankasia`)
- **Fields:** `merchant_number` = account number.
- **Verification:** Manual only (v0.0.9 Wave C); no distinct
  native SMS marker — the payer submits the transfer reference /
  proof at checkout and the merchant confirms.

### EBL (`ebl`) — Eastern Bank
- **Fields:** `merchant_number` = account number.
- **Verification:** Manual only (v0.0.9 Wave C), same pattern
  as Bank Asia.

### Standard Chartered (`standardchartered`)
- **Fields:** `merchant_number` = account number.
- **Verification:** Manual only (v0.0.9 Wave C), same pattern
  as Bank Asia.

### City Bank (`citybank`)
- **Fields:** `merchant_number` = account number.
- **Verification:** Manual only (v0.0.9 Wave C), same pattern
  as Bank Asia.

### SSLCommerz (`sslcommerz`)
- **Fields:** `api_key` = store id, `api_secret` = store password,
  `sandbox` picks the sandbox vs live host.
- **Verification:** API — hosted session init redirects the payer
  to the provider page; the IPN is re-validated server-to-server
  and settles only on `VALID`/`VALIDATED` with matching
  transaction id and amount.
- **Sandbox:** tick Sandbox and use the store credentials
  SSLCommerz issues for its sandbox; untick for live.

### aamarPay (`aamarpay`)
- **Fields:** `api_key` = store id, `api_secret` = signature key,
  `sandbox` picks the sandbox vs live host. Optional
  `extra.api_base` overrides the API base URL (otherwise
  `sandbox.aamarpay.com` / `secure.aamarpay.com`).
- **Verification:** API — hosted session init redirects the payer
  to the provider page; the IPN (`POST /api/v1/webhooks/aamarpay`)
  is re-validated server-to-server via aamarPay's
  transaction-check API and settles only on a `Successful`
  verdict with matching transaction id and amount. The IPN
  receiver reads its credentials from `AAMARPAY_STORE_ID` /
  `AAMARPAY_SIGNATURE_KEY` (with `AAMARPAY_SANDBOX` /
  `AAMARPAY_API_BASE` for the host).
- **Sandbox:** tick Sandbox and use the store credentials
  aamarPay issues for its sandbox; untick for live.

## India

Indian manual gateways accept **INR only**; other currencies are
rejected by the adapter.

### UPI (`upi`)
- **Fields:** `merchant_number` = UPI VPA (required shape:
  `local@handle`, e.g. `shop@okhdfcbank`).
- **Verification:** SMS / manual.

### Paytm (`paytm`)
- **Fields:** `merchant_number` = Indian mobile (10 digits starting
  6–9, optionally `+91`-prefixed) or a UPI VPA. For the inbound
  callback, `api_secret` = the Paytm merchant key (16 characters)
  used to verify `CHECKSUMHASH` (`PAYTM_MERCHANT_KEY` env is the
  deployment-level fallback).
- **Verification:** SMS / manual, plus the inbound callback
  receiver (`POST /api/v1/webhooks/paytm`, v0.0.8 W1):
  checksum-verified, settles on `TXN_SUCCESS` with matching
  order id + amount, idempotently; unconfigured → 503, bad
  checksum → 400.

### PhonePe (`phonepe`)
- **Fields:** `merchant_number` = Indian mobile or UPI VPA (same
  validation as Paytm). For the inbound callback, `api_secret` =
  the PhonePe salt key and `extra.salt_index` the salt index
  (default `1`) used to verify `X-VERIFY` (`PHONEPE_SALT_KEY` /
  `PHONEPE_SALT_INDEX` env are the deployment-level fallbacks).
- **Verification:** SMS / manual, plus the inbound callback
  receiver (`POST /api/v1/webhooks/phonepe`, v0.0.8 W1):
  `X-VERIFY` checksum-verified, settles on a success code with
  matching merchant transaction id + amount (paise),
  idempotently; unconfigured → 503, bad checksum → 400.

### Razorpay (`razorpay`)
- **Fields:** `api_key` = key id, `api_secret` = key secret. Both
  are required.
- **Verification:** API — Orders are created server-side; the
  signed inbound webhook (`payment.captured` /
  `payment_link.paid`) settles by provider reference. Refunds run
  through the adapter.
- **Sandbox:** use `rzp_test_…` keys for test mode and `rzp_live_…`
  for live — the key prefix, not the Sandbox toggle, selects the
  environment.

## Pakistan

### Easypaisa (`easypaisa`)
- **Fields:** `merchant_number` (the receiving Easypaisa number).
- **Verification:** SMS / manual.

### JazzCash (`jazzcash`)
- **Fields:** `merchant_number` (the receiving JazzCash number).
- **Verification:** SMS / manual.

## Global

### Stripe (`stripe`)
- **Fields:** `api_key` and `api_secret` — **both** are required
  for the adapter to count as configured: the key identifies the
  account to Checkout and the secret authenticates server-side
  calls (in practice, put the secret key where your integration
  expects it; the connection test reads the secret from
  `api_secret`, falling back to `api_key`).
- **Verification:** API — Checkout Session create; the signed
  Stripe webhook settles. Adapter refunds are supported.
- **Sandbox:** `sk_test_…` keys hit the test API; `sk_live_…` keys
  are live. The key prefix selects the environment.

### PayPal (`paypal`)
- **Fields:** `api_key` = client id, `api_secret` = client secret.
  Both required. `sandbox` selects the host.
- **Verification:** API — OAuth → Orders create/capture; webhook
  signatures are verified through PayPal's own verification API.
  Adapter refunds are supported.
- **Sandbox:** tick Sandbox (default host
  `api-m.sandbox.paypal.com`) with sandbox-app credentials;
  untick for live.

### Binance Pay (`binancepay`) — hosted crypto checkout
- **Fields:** `api_key` = Binance Pay API key, `api_secret` =
  Binance Pay API secret. Both required; optional
  `extra.api_base` overrides the API base URL (otherwise
  `bpay.binanceapi.com`). The secret only signs requests /
  verifies webhooks — it is never sent to Binance or shown to
  payers.
- **Verification:** API — order creation redirects the payer to
  Binance's hosted checkout; the webhook
  (`POST /api/v1/webhooks/binancepay`) must carry a valid
  `BinancePay-Signature` (HMAC-SHA512) AND the order is
  re-queried server-to-server, settling only on `PAID` with
  matching trade number and amount. Without credentials the
  gateway is honestly not configured and the webhook answers
  503 — nothing ever fakes success. Refunds are manual
  (Binance merchant panel).
- **Custody note:** funds settled through Binance Pay sit with
  Binance until you withdraw them — unlike the manual `crypto`
  rail below, where payers send directly to your own addresses.
  Choosing Binance Pay is a provider-account/custody decision.
- **Sandbox:** Binance Pay has no public sandbox host in this
  integration; test with a small live amount or point
  `extra.api_base` at a mock.

### Crypto (`crypto`) — manual BTC / USDT
- **Fields:** per-asset receiving addresses, stored as
  `extra.addresses` — the dashboard's **Bitcoin (BTC) receiving
  address** and **Tether (USDT) receiving address** fields. At
  least one non-blank address is required for the gateway to count
  as configured. No API credentials are used.
- **Verification:** Manual — honestly labelled
  *merchant-confirmed*. There is **no on-chain verification**:
  the payer picks an asset at checkout, is shown ONLY that asset's
  address, sends to it, and submits the transaction hash; the
  payment then sits in `Processing` until the merchant checks
  their own wallet and confirms via
  `POST /api/v1/transactions/:id/confirm` (the same merchant
  confirm path as the manual-bank-transfer plugin). The verify
  endpoint reports crypto payments *unverified* and never settles
  them. Refunds are handled by the merchant, off-platform.
- **Sandbox:** meaningless — there is no provider. Test with a
  small real transfer between your own wallets, or with testnet
  addresses.

## Manual

### Manual transfer (`manual`)
- **Fields:** `merchant_number` (whatever identifier payers should
  send to — a number, account, or address), plus the dashboard's
  **Instructions for payers** field, stored as
  `extra["instructions"]` and shown to payers verbatim. Without
  custom instructions a generic send-money text is used.
- **Verification:** Manual — the payer submits their reference at
  checkout and a human confirms. This is also the generic answer
  for rails without a native adapter: the address/number goes in
  the number/instructions and confirmation stays manual. (Crypto
  has its own native adapter since v0.0.8 — see **Crypto
  (`crypto`)** under Global above.)

---

## After configuring

1. Leave the gateway **Enabled**, or checkout will not offer it.
2. Use **Test connection** where the dashboard offers it — for
   credential gateways it makes the cheapest authenticated call
   the provider supports and reports `NotConfigured` honestly when
   a field is missing, before any network call.
3. Make one small real payment and watch it settle (see
   [`getting-started.md`](getting-started.md) §6). A gateway is
   only proven when a payment has completed through it.
4. If verification stalls, [`troubleshooting.md`](troubleshooting.md)
   maps each symptom to the check that resolves it.
