# MiraclePay API Reference

**Version:** 0.0.10 (API crate version; the in-app update check in
Challenge Wave 8 compares this version against the latest GitHub
release)
**Operations:** 166 OpenAPI operations, counted from
`operation_count()` in `crates/api/src/openapi.rs` (v0.0.9 Wave A
documented the six previously-undocumented routed operations and
added `POST /api/v1/checkout/{id}/cancel`; Wave B added thirteen
team/inbox/SMTP/scheduler/recovery operations; Wave C added the
Binance Pay receiver, the tokenised invoice pay link and
recurring-link instances).
The canonical, always-current catalogue is the OpenAPI document
itself, served at `GET /openapi.json`; this document describes the
conventions (auth, money, errors, versioning) around it.
**Status:** Clean-room implementation. Handler behaviour is taken
from `crates/api/src/handlers/`, `crates/domain/`,
`crates/sms_verify/`, and `crates/worker/`.

---

## 1. Overview

| Item | Value |
|---|---|
| Default base URL | `http://localhost:8080` |
| Bind address / port | `0.0.0.0:$PORT`, where `PORT` defaults to `8080` (see `crates/api/src/main.rs`) |
| Versioned prefix | `/api/v1` for almost every endpoint |
| Unversioned paths | `GET /health` and `GET|POST /pay/:slug` only |
| Content type | `application/json` for request and response bodies |
| Path parameters | Written below as `{id}`, `{slug}`, `{gateway}`; in the Axum 0.7 router they appear as `:id`, `:slug`, `:gateway` |

Example:

```http
GET /api/v1/payments HTTP/1.1
Host: localhost:8080
Authorization: Bearer <token>
```

There is deliberately no CORS layer in the router; CORS is a deployment concern for the fronting proxy / frontend host.

### Conventions

- **Timestamps** are RFC 3339 / ISO 8601 UTC strings (for example `received_at` in the SMS payload).
- **IDs** are opaque strings with a type prefix (for example merchant, payment, transaction, invoice, API-key and webhook-event IDs minted by `crates/domain/src/ids.rs`). Treat them as opaque: copy them from responses, do not construct them.
- **Ownership scoping:** for non-admin callers, merchant-scoped endpoints only ever expose merchants the caller owns, and list filters such as `?merchant_id=` can narrow that scope but never widen it. Admins (JWT role `admin`) see all merchants.
- **List endpoints** accept endpoint-specific filters (for example `merchant_id`, `status`, `event_id`, `limit`) as query parameters; check the handler for the exact set on each route. Webhook event lists are newest first and capped at 100 entries.

---

## 2. Authentication

MiraclePay has three distinct credentials. They are **not interchangeable**.

### 2.1 JWT Bearer — dashboard / user endpoints

Used by most endpoints in this reference (labelled **JWT** in the tables).

```http
Authorization: Bearer <jwt>
```

- Obtain a token from `POST /api/v1/auth/login`. `POST /api/v1/auth/register` creates the account and returns only `{id, email, role}` with `201` — it does **not** return a token; log in afterwards to get one (v0.0.7 doc correction).
- Tokens are HS256 JSON Web Tokens: `base64url(header).base64url(payload).base64url(signature)`, where the signature is HMAC-SHA256 keyed by the server's JWT secret.
- Claims are `sub` (user ID), `role` (for example `admin`, `merchant`, `staff`, `customer`), an optional `merchant_id` scope, and `exp`.
- Tokens expire **24 hours** after they are minted. A missing, malformed, wrongly signed, or expired token is rejected with `401`.
- Admin endpoints additionally require `role == "admin"`; an authenticated non-admin caller gets `403`.

### 2.2 API keys — server-to-server credentials (`mp_live_…`)

- A raw API key is `mp_live_` followed by **32 lowercase hex characters** (`KEY_PREFIX` / `KEY_HEX_LEN` in `crates/domain/src/api_key.rs`).
- Keys are created with `POST /api/v1/api-keys` (JWT required). The **raw key is returned exactly once**, in the create response; only its SHA-256 hash and its first-12-character display prefix (`mp_live_…`, safe to show) are stored afterwards, so a lost raw key cannot be recovered — revoke it and create a new one.
- Present a server key as a bearer credential or in the dedicated key header:

  ```http
  Authorization: Bearer mp_live_<32 hex characters>
  ```
  ```http
  X-Api-Key: mp_live_<32 hex characters>
  ```

- Key scopes (snake_case in JSON): `payments_read`, `payments_write`, `invoices_write`, `webhooks_manage`, `refunds_write`, `full_access`. `full_access` implies every other scope; every other scope allows only itself (a write scope does **not** implicitly grant the matching read scope — with one documented exception: invoice *reads* accept `payments_read` **or** `invoices_write`, so an invoice-integration key can read back what it created).
- Revoked keys must be rejected even if the key value otherwise matches.
- A key that is genuine but lacks the scope an endpoint requires gets **`403`** (it is authenticated, just not authorised); an unknown, revoked, or (outside sandbox mode) test key gets `401`.

> **Scope wiring (Challenge Wave 6):** the payments endpoints have accepted scoped keys since Wave 103; Wave 6 extended the same treatment — JWT when one is presented, otherwise a key carrying the named scope — to invoices (create/send/cancel: `invoices_write`; reads: `payments_read` or `invoices_write`), transactions (list/get: `payments_read`), refunds (create: `refunds_write`), webhook endpoint management (`webhooks_manage`), and the charges façade (§4.5.1). Endpoints whose **Auth** column says only "JWT" still require a JWT. The SMS ingest path reads the raw key via `x-device-key` instead (§2.3).

#### Test keys (`mp_test_…`)

- Create one with `POST /api/v1/api-keys` and `"mode": "test"` in the body (the default, `"live"`, mints an `mp_live_…` key). The raw test key is `mp_test_` followed by 32 lowercase hex characters; the stored record and the key list view carry `test_mode: true`.
- A test key authenticates **only while the platform runs in sandbox mode** (`SANDBOX_MODE` on; `GET /health` reports `"sandbox": true`). On a live deployment a test key is rejected with `401` everywhere, including SMS ingest — test integrations can never touch production data by accident.

### 2.3 Device key — SMS ingest (`x-device-key`)

Used only by `POST /api/v1/sms` and `POST /api/v1/sms/parse` (labelled **Device key**). There is no JWT on these endpoints.

```http
x-device-key: mp_live_<32 hex characters>
```

- The server hashes the presented raw key (`hash_key`, SHA-256 hex) and matches it against stored API keys. The raw key is never stored, logged, or echoed back.
- **REQUIRED SCOPE:** the key must exist, must not be revoked, and must carry the `payments_write` scope (or `full_access`). A key with any other scope (for example `payments_read`) is rejected with `401` on both SMS endpoints — this is the most common forwarder setup mistake.
- The key's `merchant_id` is the only merchant the device can act for: an SMS forwarded by one merchant's device can never settle another merchant's payment.
- Any failure — missing/empty header, unknown key, revoked key, insufficient scope — is `401`.

### 2.5 Rate limits

Requests are rate-limited per client in fixed one-minute windows; exceeding a budget answers `429 {"error":"rate_limited","code":"rate_limited","status":429,"class":…}`:

| Class | Paths | Budget |
|---|---|---|
| `auth` | `/api/v1/auth/*` | **10 requests/minute** — deliberately aggressive: credential guessing and repeated failed logins trip it quickly (an unauthenticated probe can therefore see `429` where it would otherwise see `401`) |
| `sms` | `/api/v1/sms` ingest | 120 requests/minute |
| general | other `/api/v1/*` | 600 requests/minute |

### 2.4 Public endpoints

Labelled **Public** in the tables: `GET /health`, `POST /api/v1/auth/register`, `POST /api/v1/auth/login`, `GET /api/v1/gateways`, the checkout pair (`GET /api/v1/checkout/{id}`, `POST /api/v1/checkout/{id}/submit`), the public payment-link pair (`GET /api/v1/payment-links/public/{slug}`, `POST /api/v1/payment-links/public/{slug}/pay`), and invoice payment (`POST /api/v1/invoices/{id}/pay`). These take no `AuthUser` argument in their handlers; the resource ID / slug in the path is the capability.

---

## 3. Money and errors

### 3.1 Money format

- All amounts are **integers in the currency's minor unit** — never floats. Fields are named accordingly, for example `amount_minor`.
- A money object serialises as:

  ```json
  { "amount_minor": 150000, "currency": "BDT" }
  ```

  `150000` with `BDT` is 1,500.00 taka (display form: `BDT 1,500.00`).
- Supported currency codes (ISO 4217, from `Currency` in `crates/domain/src/money.rs`): `BDT`, `INR`, `PKR`, `USD`, `EUR`. Matching on input is case-insensitive and surrounding whitespace is ignored; unsupported codes are rejected.
- Every supported currency subdivides into **100 minor units per major unit** (poisha, paise, cents, …).
- Amounts in different currencies are never implicitly converted or combined; mixing currencies is an error (`400`).

### 3.2 Error format

Every error uses the Wave-45 envelope (full catalogue:
`docs/errors.md`):

```json
{ "error": "<human-readable message>", "code": "<stable_code>", "status": 400 }
```

`error` is for humans and may be reworded; `code` is the stable
machine-readable field clients should branch on.

| HTTP status | Meaning |
|---|---|
| `400` | Malformed request or validation failure, including invalid amounts and currency mismatches |
| `401` | Not authenticated — missing/invalid/expired JWT, or missing/invalid/insufficient device key (`"error": "unauthorized"`) |
| `403` | Authenticated but not allowed (for example a non-admin calling an admin endpoint) |
| `404` | The requested resource does not exist |
| `409` | The request conflicts with current state (for example acting on an already-settled resource) |
| `500` | Internal failure. The body is always `{"error": "internal error"}`; real detail is logged server-side only and never leaked. Gateway provider/network failures also surface this way |

---

## 4. Endpoints

> **Canonical catalogue:** the OpenAPI document served at
> `GET /openapi.json` (89 operations, generated from the route
> table with drift-guard tests) is the source of truth for the
> endpoint list. The tables below cover the core surface and the
> conventions; newer additions (FX, disputes, KYC, merchant
> settings/analytics, fraud flags, metrics) are documented in the
> OpenAPI document and the wave log (`WAVES.md`).

Auth key: **JWT** = §2.1 · **API key / JWT** = see §2.2 note · **Device key** = §2.3 · **Admin** = JWT with role `admin` · **Public** = §2.4.

### 4.1 Health

| Method | Path | Auth | Description |
|---|---|---|---|
| GET | `/health` | Public | Liveness probe. Returns `{"status": "ok", "version": "0.0.1", "name": "MiraclePay"}`. |

### 4.2 Auth

| Method | Path | Auth | Description |
|---|---|---|---|
| POST | `/api/v1/auth/register` | Public | Register a user account. Body: `{name, email, password}`. |
| POST | `/api/v1/auth/login` | Public | Log in. Body: `{email, password, totp_code?, recovery_code?}`; returns a JWT (24 h, see §2.1). With 2FA enabled, either a current TOTP code or a one-time recovery code is required (v0.0.9 Wave B). |
| POST | `/api/v1/auth/2fa/recovery-codes/regenerate` | JWT | Replace all TOTP recovery codes (body `{code}` = current TOTP code). Returns the new codes once. Enabling 2FA also returns 10 recovery codes once; only hashes are stored and each code works once at login. |
| GET | `/api/v1/auth/me` | JWT | Return the authenticated caller's own profile. |

### 4.3 Merchants

| Method | Path | Auth | Description |
|---|---|---|---|
| POST | `/api/v1/merchants` | JWT | Create a merchant owned by the caller. |
| GET | `/api/v1/merchants` | JWT | List merchants the caller owns or is an active team member of (v0.0.9 Wave B). |
| GET | `/api/v1/merchants/{id}` | JWT | Get one merchant (owner or admin). |
| PATCH | `/api/v1/merchants/{id}` | JWT | Update a merchant; all fields optional: `{business_name, phone, webhook_url}`. |
| GET | `/api/v1/merchants/{id}/balance` | JWT | Get the merchant's balance. |
| GET/PUT | `/api/v1/merchants/{id}/settings` | JWT | Merchant settings (branding, notifications, payout schedule). **v0.0.9 Wave A:** `allowed_domains` (array of plain domains, normalised on save, max 50) — when non-empty, charge/payment `return_url`/`cancel_url`/`webhook_url` hosts must match an entry or its subdomain. Empty = allow any. |
| PUT | `/api/v1/merchants/{id}/custom-domain` | JWT | Register or clear the merchant's ONE custom domain (v0.0.8 W5, §4.3.1). Body: `{custom_domain: "pay.shop.example"}`; `null` or `""` clears it. Owner-only. Invalid hostname → `400`; a domain held by another merchant → `409`. |

#### 4.3.1 Custom domains — hosted pay/checkout on your own hostname (v0.0.8 W5)

A merchant can serve the hosted pay and checkout pages under ONE
hostname of their own (for example `pay.shop.example`) instead of
the platform's default host:

1. **Register the domain** (owner only):
   `PUT /api/v1/merchants/{id}/custom-domain` with
   `{"custom_domain": "pay.shop.example"}`. The value must be a
   plain DNS hostname — no scheme, port, path or wildcard — and is
   stored lower-case on the merchant record (the merchant JSON
   carries it as `custom_domain`). One domain per merchant; a
   domain already registered to another merchant is refused with
   `409 Conflict`.
2. **Point DNS at MiraclePay:** create a `CNAME` record for that
   hostname pointing at the platform's public host (the hostname
   of your MiraclePay deployment), and make sure your reverse
   proxy / TLS terminator forwards the original `Host` header to
   the API — host resolution reads `Host` (a `:port` suffix is
   ignored). TLS for the custom hostname is terminated at your
   proxy, exactly as for the default host.
3. **What resolves there:** under the custom host, `/pay/{slug}`,
   `GET|POST /api/v1/payment-links/public/{slug}[/pay]`,
   `/checkout/{id}` and `GET|POST /api/v1/checkout/{id}[/submit|/proof]`
   resolve ONLY for that merchant — a slug or transaction of a
   different merchant answers `404`, exactly like an unknown one.
   On the default host nothing changes: every merchant's slugs and
   checkouts resolve as before.

**Scope boundary:** a custom host is *payer-facing only*. The
dashboard, admin and authenticated merchant APIs are NOT served
differently under a custom host — do not point merchants or staff
at it for management tasks; use the default host for those.

### 4.4 Gateways

Gateway IDs are lowercase strings: `bkash`, `nagad`, `rocket`, `upay`, `surecash`, `cellfin`, `tap`, `okwallet` (BD wallets); `ibbl`, `dbblbank`, `bracbank`, `agrani`, `bankasia`, `ebl`, `standardchartered`, `citybank` (BD banks, manual transfer); `sslcommerz`, `aamarpay` (BD aggregators); `upi`, `paytm`, `phonepe`, `razorpay` (IN); `easypaisa`, `jazzcash` (PK); `stripe`, `paypal`, `binancepay`, `crypto`, `manual` (GLOBAL) — 29 gateways in total. Note: bare `dbbl` is **not** a gateway ID — it is the Rocket SMS sender alias; the DBBL bank-transfer gateway is `dbblbank`.

| Method | Path | Auth | Description |
|---|---|---|---|
| GET | `/api/v1/gateways` | Public | List all gateways with ID, display name, and primary country / `GLOBAL`. |
| GET | `/api/v1/merchants/{id}/gateways` | JWT | List the merchant's gateway configurations (secrets are masked in the view). |
| PUT | `/api/v1/merchants/{id}/gateways` | JWT | Create or replace (upsert) one gateway configuration for the merchant; the body is a gateway config naming the gateway. **Required body fields:** `gateway`, `sandbox` (boolean — `true` for sandbox/test credentials, `false` for live), `enabled`; `merchant_number` is the receiving wallet/account number payers send to, `api_key`/`api_secret`/`extra` carry credentials where the gateway needs them. **v0.0.9 Wave A:** optional `fee_fixed_minor`, `fee_percent_bps` (bps of base, 100 = 1%), `min_amount_minor`, `max_amount_minor`. Payable total = base + fixed + percent-of-base (integer math, percent rounds half-up). Min/max apply to the base amount and are enforced at payment/charge creation, payment-link/invoice pay, and checkout gateway switching with structured `400` codes `amount_below_gateway_minimum` / `amount_above_gateway_maximum`. |
| DELETE | `/api/v1/merchants/{id}/gateways/{gateway}` | JWT | Delete the merchant's configuration for that gateway. |
| GET | `/api/v1/merchants/{id}/gateways/status` | JWT | Configured vs. unconfigured gateway IDs for the merchant, in canonical gateway order. |

### 4.5 Payments & Checkout

| Method | Path | Auth | Description |
|---|---|---|---|
| POST | `/api/v1/payments` | JWT or API key (`payments_write`) | Create a payment for a merchant the caller owns (admins: any merchant). Body includes `merchant_id` and a `gateway` ID such as `bkash` or `stripe`. Queues a `payment.created` webhook event. |
| GET | `/api/v1/payments` | JWT or API key (`payments_read`) | List payments; filters include `merchant_id` and `status` (for example `pending`, `completed`). |
| GET | `/api/v1/payments/{id}` | JWT or API key (`payments_read`) | Get one payment. |

#### 4.5.1 Charges — the simple façade (Challenge Wave 6)

The PipraPay-style flow: create a charge, redirect the payer to its `checkout_url`, read the charge back to learn the outcome. A charge is a payment transaction under the hood — creation runs the exact payment path, refunds run the exact refund path — only the conversation shape is simpler.

| Method | Path | Auth | Description |
|---|---|---|---|
| POST | `/api/v1/charges` | JWT or API key (`payments_write`) | Create a charge. Body: `{merchant_id, gateway, amount_minor, currency?, customer_name?, customer_email?, customer_phone?, reference?, metadata?, return_url?, cancel_url?, webhook_url?}` (`currency` defaults to `BDT`). `metadata` must be a JSON object serialising to ≤ 4096 bytes; URLs must be http/https and, when the merchant's `allowed_domains` setting is non-empty, on an allowed domain/subdomain (`400` code `domain_not_allowed`). Returns `201` with the flat charge incl. `amount_minor`/`base_amount_minor`, `fee_minor`, `discount_minor`, `total_minor` (payable), `customer_name`, `metadata` and the URLs. `checkout_url` is absolute (`{PUBLIC_BASE_URL}/checkout/{id}`) when the `PUBLIC_BASE_URL` env var is configured, otherwise the relative `"/checkout/{id}"`. **V2 compat aliases:** `amount` as a decimal string/number in major units (`"100.00"` → 10000 minor; `amount_minor` wins when both are sent), `email_mobile` (mapped to email if it contains `@`, else phone; explicit fields win), `full_name` → `customer_name`, `redirect_url` → `return_url`. The same new fields are accepted by `POST /api/v1/payments`. On completion the checkout page auto-redirects to `return_url` with signed `payment_id`, `status`, `signature` query params (hex HMAC-SHA256 of `"{payment_id}.{status}"` under the merchant's webhook signing secret); the cancel path (`POST /api/v1/checkout/{id}/cancel`, public) redirects to `cancel_url` the same way. Always re-verify status server-side before fulfilling. |
| GET | `/api/v1/charges/{id}` | JWT or API key (`payments_read`) | Read one of the caller's charges back, including its current `status`. Another merchant's charge is `403`. |
| POST | `/api/v1/charges/{id}/refund` | JWT or API key (`refunds_write`) | Refund a charge through the refund flow. Body: optional `amount_minor` (omit for the full remaining refundable amount) and optional `reason`. Returns the created refund record with `201`. |
| GET | `/api/v1/checkout/{id}` | Public | Checkout details for a payment, for rendering the checkout page. Includes `receiving_number` (`string \| null`, payer-safe — see §4.6.1): the merchant's receiving wallet number for the transaction's gateway, or `null` when none is configured for that gateway. |
| POST | `/api/v1/checkout/{id}/submit` | Public | Submit a checkout payment. Body: `{sender_number, provider_trx_id}` — the number the customer sent from and the provider transaction ID from their confirmation. |

### 4.6 Payment Links

| Method | Path | Auth | Description |
|---|---|---|---|
| POST | `/api/v1/payment-links` | JWT | Create a payment link for a merchant the caller owns. **Required body fields:** `merchant_id`, `title`, `currency`, `collect_phone` (boolean), `collect_email` (boolean); `amount_minor` fixes the amount (omit for an open-amount link), `description`, `max_uses`, `expires_at`/`expires_in_hours` are optional. The title is slugified into the public slug. **Recurring links (v0.0.9 Wave C):** `recurrence_interval_days` (1–366) + optional `recurrence_max_cycles` make the link recurring — requires a fixed `amount_minor`; each payment settles one cycle and the next payable instance falls due one interval later (paying early keeps the schedule, paying late re-anchors); the link exhausts at the cycle cap. The public view carries `recurring`, `recurrence_interval_days`, `next_due_at`. |
| GET | `/api/v1/payment-links/{id}/instances` | JWT | Derived payable instances of a recurring link (v0.0.9 Wave C): `[{cycle, due_at, status}]` with status `paid` / `due` / `upcoming`; empty for a one-off link. Owner-scoped. |
| GET | `/api/v1/payment-links` | JWT | List payment links; optional `merchant_id` filter. |
| GET | `/api/v1/payment-links/{id}` | JWT | Get one payment link. |
| POST | `/api/v1/payment-links/{id}/deactivate` | JWT | Deactivate a payment link so its public page no longer accepts payment. |
| GET | `/api/v1/payment-links/public/{slug}` | Public | Public pay page data for a link: title, description, fixed amount (or `null` for open-amount), the merchant's trading name, branding, the gateway ids offered, and `receiving_numbers` (payer-safe — see §4.6.1). Payer-safe fields only — no merchant id, credentials, or config. (The browser page itself is `/pay/{slug}`, served by the embedded frontend.) |
| POST | `/api/v1/payment-links/public/{slug}/pay` | Public | Pay a link. Body: `gateway` (required), `amount_minor` (required for open-amount links, ignored when the link has a fixed amount), optional `customer_phone` / `customer_email`. Returns `{transaction_id, status}` with `status` starting as `pending`. |

#### 4.6.1 Receiving numbers on public responses (v0.0.4)

So a payer knows where to send the money, the two public read endpoints above expose the merchant's **receiving wallet number** — the number configured as `merchant_number` on the merchant's gateway config (`GatewayConfig.merchant_number`). This is payer-safe by design: it is the number the merchant publicly asks payers to send money to.

| Field | Endpoint | Type | Semantics |
|---|---|---|---|
| `receiving_number` | `GET /api/v1/checkout/{id}` | `string \| null` | The receiving number for **the transaction's (selected) gateway**. `null` when the merchant has not configured an exposable receiving number for that gateway. |
| `receiving_numbers` | `GET /api/v1/payment-links/public/{slug}` **and** `GET /api/v1/checkout/{id}` | array of `{gateway, number}` | One entry per **offered** gateway that has an exposable receiving number (on checkout this list powers the gateway picker), for example `{"gateway": "bkash", "number": "01…"}`. Offered gateways **without** a configured number are omitted entirely (never listed with a `null` number); the array is empty when no offered gateway has one. |

> **Exposure rule (all surfaces):** a number is exposable only when the gateway is a number-based manual/SMS gateway (bkash, nagad, rocket, upay, surecash, cellfin, tap, okwallet, ibbl, dbblbank, bracbank, agrani, upi, paytm, phonepe, easypaisa, jazzcash, manual — v0.0.7: cellfin/tap/okwallet and the four bank adapters were added; their configured numbers are the payer's destination by design), its config is **enabled**, the stored number is non-blank, and it passes the gateway adapter's own identifier validation. Credential gateways (stripe, paypal, razorpay) never expose a number, even if one is stored. These are published pay-to addresses, so listing every offered gateway's number is payer-safe.

> **Security note:** only the receiving number is public. Gateway credentials — `api_key`, `api_secret`, and the rest of the gateway config (`extra`) — are **never** part of any public response, including the two endpoints above. The masked gateway views returned to authenticated merchant endpoints are unchanged.

#### 4.6.2 Crypto addresses on public responses (v0.0.8)

The `crypto` gateway (manual BTC/USDT, merchant-confirmed — no on-chain verification) follows the same payer-safety rule, per asset. Its receiving addresses live in the gateway config's `extra.addresses` (`{btc, usdt}`) and are **not** `merchant_number`s, so they never appear in `receiving_number(s)`. Instead:

| Field | Endpoint | Type | Semantics |
|---|---|---|---|
| `crypto_assets` | `GET /api/v1/payment-links/public/{slug}` **and** `GET /api/v1/checkout/{id}` | array of tickers | The assets the merchant accepts (`["btc", "usdt"]`) — NAMES ONLY, so the payer can pick. Empty when crypto is not offered/configured. |
| `crypto_asset` | `GET /api/v1/checkout/{id}` | `string \| null` | The asset selected for this view: the `?asset=` query parameter, else the asset recorded at checkout submit, else the merchant's only asset when exactly one is configured. |
| `crypto_address` | `GET /api/v1/checkout/{id}` | `string \| null` | The receiving address of the **selected asset only**. `null` when no asset is selected. The unselected assets' addresses never appear in the response. |

At checkout submit (`POST /api/v1/checkout/{id}/submit`) a crypto payer sends `sender_number` = their sending wallet address, `provider_trx_id` = the on-chain transaction hash, and optionally `asset` (validated against the merchant's configured assets and recorded on the transaction). The payment moves to `processing` and settles **only** when the merchant confirms via `POST /api/v1/transactions/{id}/confirm` (see §4.8); `POST /api/v1/transactions/{id}/verify` reports crypto payments `unverified` and settles nothing.

### 4.7 Invoices

Invoice statuses: `draft`, `sent`, `paid`, `overdue`, `cancelled`, `void`.

| Method | Path | Auth | Description |
|---|---|---|---|
| POST | `/api/v1/invoices` | JWT or API key (`invoices_write`) | Create an invoice. Body includes `merchant_id`, `customer_name`, `customer_email`, and line items. |
| GET | `/api/v1/invoices` | JWT or API key (`payments_read` or `invoices_write`) | List invoices; optional `merchant_id` and `status` filters. Responses include `subtotal_minor`, `tax_minor`, and the grand total derived from the line items. |
| GET | `/api/v1/invoices/{id}` | JWT or API key (`payments_read` or `invoices_write`) | Get one invoice. |
| POST | `/api/v1/invoices/{id}/send` | JWT or API key (`invoices_write`) | Mark an invoice as sent to the customer. |
| POST | `/api/v1/invoices/{id}/pay` | Public (or API key `invoices_write` / JWT when a credential is presented) | Pay an invoice. Body: `{gateway, sender_number?}` — for example `gateway: "bkash"`. Returns `{transaction_id, invoice_id}`. Stays public with no credential because the payer is the merchant's customer; a presented credential must be valid and carry `invoices_write`. |
| POST | `/api/v1/invoices/{id}/cancel` | JWT or API key (`invoices_write`) | Cancel an invoice (rejected with `409` if it is already paid). |
| GET | `/api/v1/invoices/public/{token}` | Public | Tokenised invoice pay link (v0.0.9 Wave C): payer-safe view (number, merchant name, line items, totals, `payable`, offered gateway ids — no invoice/merchant id, customer email, or token). Every invoice mints an unguessable `pay_token` at creation (responses carry `pay_url_path`); the send email and the PDF embed the absolute pay URL. Draft invoices and unknown tokens are the same `404`. |
| POST | `/api/v1/invoices/public/{token}/pay` | Public | Pay through the tokenised pay link; body and semantics exactly as `POST /api/v1/invoices/{id}/pay`. |

### 4.8 Transactions & Refunds

| Method | Path | Auth | Description |
|---|---|---|---|
| GET | `/api/v1/transactions` | JWT or API key (`payments_read`) | List transactions; optional `merchant_id` and status filters, owner-scoped for non-admins. |
| GET | `/api/v1/transactions/{id}` | JWT or API key (`payments_read`) | Get one transaction. |
| POST | `/api/v1/transactions/{id}/refunds` | JWT or API key (`refunds_write`) | Create a refund against a transaction. Body: optional `amount_minor` (omit for the full remaining refundable amount) and optional `reason`. Queues a `payment.refunded` webhook event. |
| GET | `/api/v1/refunds` | JWT | List refunds; optional `merchant_id` filter, owner-scoped for non-admins. |
| POST | `/api/v1/transactions/{id}/confirm` | JWT | **v0.0.7:** merchant-facing confirm for plugin-lane gateways (e.g. `manual_bank_transfer`): invokes the plugin gateway's `confirm_payment` for the caller's own transaction, then settles through the verify path. (Admins can still confirm via `POST /api/v1/admin/plugins/{id}/invoke`.) **v0.0.8:** the same endpoint is the settlement path for the native `crypto` gateway — the merchant attests they received the submitted transaction hash (recorded on the transaction as `metadata.settlement = "merchant_confirmed"`); only a submitted (`processing`) crypto payment can be confirmed. |
| POST | `/api/v1/transactions/{id}/verify` | JWT | Ask the transaction's gateway (native or plugin lane) to verify its provider reference; settles on a confirmed, amount-matching result. |

> **Over-refund rule (v0.0.7):** the sum of a payment's refunds in `pending`, `processing` or `succeeded` states plus a new refund may not exceed the payment amount; an excess refund is rejected with `422` in the error envelope, on both refund entry points (this table and the charges façade).

### 4.8.1 Disputes & Settlements

| Method | Path | Auth | Description |
|---|---|---|---|
| POST | `/api/v1/disputes` | JWT | Open a dispute on a completed transaction. **Required body fields:** `transaction_id`, `reason` — one of the enum values `fraudulent`, `product_not_received`, `duplicate`, `credit_not_processed`, `other` (free text is rejected with `422`) — and `amount_minor` (the disputed amount in minor units). |
| GET | `/api/v1/disputes` | JWT | List the caller's disputes. |
| GET | `/api/v1/disputes/{id}` | JWT | Get one dispute. |
| POST | `/api/v1/settlements/run` | JWT | Run settlements for a period. Required: `merchant_id`, `period_start`, `period_end`. |
| POST | `/api/v1/settlements/{id}/pay` | **Admin** | Record a settlement payout. **Admin-only** (the owning merchant gets `403`). |

### 4.9 Webhooks

Management endpoints plus delivery status. Actual delivery is performed by the **API process itself** (v0.0.7: a background executor in the API drains pending deliveries every ~2 s, signs with the endpoint's `secret`, retries with backoff, and dead-letters after the configured max attempts; the standalone worker binary hosts the job engines but does not deliver). See §5.

| Method | Path | Auth | Description |
|---|---|---|---|
| GET | `/api/v1/webhooks/events` | JWT | List webhook events for merchants the caller owns (admins: all). Newest first, capped at 100; optional `merchant_id` filter. |
| GET | `/api/v1/webhooks/deliveries` | JWT | List webhook deliveries visible to the caller; optional `event_id` filter. |
| POST | `/api/v1/webhooks/events/{id}/redeliver` | JWT | Queue a fresh delivery for an existing event (the merchant must have a webhook URL configured). Returns `202`; the API-process executor picks the queued delivery up within ~2 s and POSTs it. |
| POST | `/api/v1/webhooks/test-signature` | JWT | Check a signature without delivering anything. Body: `{secret, payload, signature}`; returns `{"valid": true|false}` — `false` also for malformed signatures. |
| GET | `/api/v1/webhooks/endpoints` | JWT or API key (`webhooks_manage`) | List the caller's merchants' webhook endpoints (Challenge Wave 6); optional `merchant_id` filter. An endpoint is `{id, merchant_id, url, events, active, secret, created_at}` — `secret` (`whsec_…`) is generated at creation and returned on these owner-authenticated surfaces so receivers can verify delivery signatures (v0.0.7); an empty `events` list means *all* events. |
| POST | `/api/v1/webhooks/endpoints` | JWT or API key (`webhooks_manage`) | Create an endpoint. Body: `{merchant_id, url, events?, active?}`. The URL must start with `http://` or `https://`; every entry of `events` must be one of the 17 catalogue types (§5.3) — anything else is `400`. Returns `201`. |
| PUT | `/api/v1/webhooks/endpoints/{id}` | JWT or API key (`webhooks_manage`) | Update an endpoint's `url`, `events`, and/or `active`; omitted fields keep their stored values. Other merchants' endpoints are `404`. |
| DELETE | `/api/v1/webhooks/endpoints/{id}` | JWT or API key (`webhooks_manage`) | Delete an endpoint. When a merchant's last endpoint is deleted, its legacy `webhook_url` (below) becomes the delivery destination again. |

**Delivery fan-out (Challenge Wave 6):** an event creates one delivery per *active* endpoint of the merchant whose filter matches the event type. The merchant's single legacy `webhook_url` acts as an implicit all-events endpoint **only while the merchant has zero endpoints** — once any endpoint exists, the legacy URL receives nothing. See `docs/webhooks.md` for the full subscription model.

### 4.10 SMS

Both endpoints take the `IncomingSms` JSON body shown in §6 and are authenticated with the device key (§2.3).

| Method | Path | Auth | Description |
|---|---|---|---|
| POST | `/api/v1/sms` | Device key | Ingest one forwarded SMS and verify it against the key's merchant's pending/processing transactions. See the outcome table in §6. Only a `verified` outcome mutates state: the transaction is completed, its provider transaction ID is reserved against reuse, and a `payment.completed` webhook event is queued. |
| POST | `/api/v1/sms/parse` | Device key | Dry run: return the structured parse of one SMS without matching or mutating anything. A message that does not parse is **not** an API error here — the body is `{"error": "<parser message>"}` so a device can debug what the server extracted. |
| GET | `/api/v1/sms/recent` | JWT | The caller's own SMS log entries (latest 50, newest first) plus `last_balance_by_gateway`: per gateway, the latest parsed `balance_minor` and its `received_at`. Owner-scoped exactly like the dashboard lists. |

Provider receivers (public by necessity; each verifies the provider's own proof before settling — see `docs/gateways-live.md`): `POST /api/v1/webhooks/stripe`, `POST /api/v1/webhooks/paypal`, `POST /api/v1/webhooks/razorpay` (HMAC vs `RAZORPAY_WEBHOOK_SECRET`; unconfigured → 503, bad signature → 400), `POST /api/v1/webhooks/sslcommerz` (IPN re-validated server-to-server; settles only on a `VALID`/`VALIDATED` verdict with matching `tran_id` + amount), `POST /api/v1/webhooks/aamarpay` (v0.0.8 W1; IPN re-validated server-to-server via the transaction-check API; settles only on a `Successful` verdict with matching transaction id + amount; without credentials the IPN is recorded, answered `verified: false`, and nothing settles), `POST /api/v1/webhooks/paytm` (v0.0.8 W1; Paytm checksum — SHA-256 + salt, AES-128-CBC under the merchant key from the gateway config's `api_secret` / `PAYTM_MERCHANT_KEY`; unconfigured → 503, bad checksum → 400, settles on `TXN_SUCCESS` with matching order id + amount, idempotently), `POST /api/v1/webhooks/phonepe` (v0.0.8 W1; `X-VERIFY` = `sha256(payload + salt)` + `###` + salt index, salt from the gateway config's `api_secret` / `PHONEPE_SALT_KEY`; unconfigured → 503, bad checksum → 400, settles on a success code with matching merchant transaction id + amount in paise, idempotently), `POST /api/v1/callbacks/bkash`. Nagad has no provider receiver: it exposes no provider-initiated push channel for this integration class — completion proof is the merchant-side verify API plus SMS (see `docs/piprapay-comparison.md` §9).

### 4.11 API Keys

| Method | Path | Auth | Description |
|---|---|---|---|
| POST | `/api/v1/api-keys` | JWT | Create a key. Body: `{merchant_id, name, scopes, mode?}` — the merchant must be owned by the caller (or the caller is an admin). `mode` is `"live"` (default) or `"test"` (Challenge Wave 6; see *Test keys* in §2.2). The response is the only place the raw key ever appears; it also carries the key `id`, `name`, public prefix, and `test_mode`. |
| GET | `/api/v1/api-keys` | JWT | List keys for a merchant (`?merchant_id=` required). Views never include the raw key or its hash — only `id`, `name`, `key_prefix`, `scopes`, `test_mode`, and revocation/usage metadata. |
| POST | `/api/v1/api-keys/{id}/revoke` | JWT | Revoke a key. Revoked keys are rejected everywhere, including SMS ingest. Note: this is a `POST`, not a `DELETE`, in the v0.0.1 router. |

### 4.12 Admin

Every endpoint in this group requires a JWT with role `admin`; any other authenticated role gets `403` before any state is read.

| Method | Path | Auth | Description |
|---|---|---|---|
| GET | `/api/v1/admin/stats` | Admin | Platform statistics: transaction/refund aggregates plus total user and merchant counts. |
| GET | `/api/v1/admin/users` | Admin | List registered user accounts; optional `limit` query parameter. |
| GET | `/api/v1/admin/merchants` | Admin | List all merchants on the platform. |
| POST | `/api/v1/admin/merchants/{id}/status` | Admin | Set a merchant's status. Body: `{status}`. |
| GET | `/api/v1/admin/audit` | Admin | List audit-log entries; optional `limit` query parameter. |
| GET | `/api/v1/admin/settings` | Admin | Get the platform settings. |
| PUT | `/api/v1/admin/settings` | Admin | Replace the platform settings with the JSON body. |
| POST | `/api/v1/admin/plugins/install` | Admin | Install a plugin from a zip archive (Challenge Wave 6). Body: `{filename, content_base64}` — the platform's JSON-file pattern, no multipart. Entries with absolute paths, `..` components, or symlinks are rejected (`400`) before anything is written; the archive's `plugin.toml` is parsed with the plugin SPI's own parser and must be API-compatible. The plugin is extracted under `PLUGINS_DIR/<id>/` and hot-loaded **disabled by default**; the response is `{installed, id, name, version, kind, enabled, hot_loaded, restart_required, load_error}`. |

### 4.13 Scheduler, notifications, SMTP, team (v0.0.9 Wave B)

**Scheduler.** The API process runs a periodic scheduler
(`SCHEDULER_INTERVAL_SECS`, default 60, minimum 5, `0` or
`SCHEDULER_DISABLED=1` disables): subscription billing (due
subscriptions get a `Sent` invoice by email and their period
advances; cancel-at-period-end subscriptions expire instead),
settlement auto-run (honouring merchant `auto_settle` +
`settle_threshold_minor` and `payout_schedule`/`payout_day`),
payment expiry sweep (pending payments older than the platform
`checkout_session_minutes` become `expired` and emit
`payment.expired`), and notification dispatch. The worker binary
can drive the same jobs externally via
`POST /api/v1/admin/scheduler/run` (admin; returns per-job counts).
Manual trigger endpoints remain available.

**Notifications.** When merchant settings `notify_on_payment` /
`notify_on_refund` are on (default), a completed payment / succeeded
refund queues an email to the merchant owner plus an in-app inbox
entry. `GET /api/v1/notifications` lists the caller's inbox
(`{notifications, unread}`), `POST /api/v1/notifications/{id}/read`
marks one read, `POST /api/v1/notifications/read-all` marks all.
Email dispatch uses stored SMTP (below) or the `SMTP_*` env
fallback; with neither configured, email stays `queued` with
`delivery_note: "smtp_not_configured"` — never faked as sent.
The `sms` notification channel has no sender in MiraclePay: such
notifications are marked `undeliverable` with an explanatory
`delivery_note`. Invoice send (`POST /api/v1/invoices/{id}/send`)
dispatches immediately when SMTP is configured.

**SMTP settings.** `GET|PUT /api/v1/admin/smtp` (platform) and
`GET|PUT /api/v1/merchants/{id}/smtp` (merchant admin/owner) store
`{host, port, from, user, password, tls}`. The password is
write-only: responses carry `password_set` only, and a blank
password on PUT keeps the stored one. Resolution order: merchant
override → platform config → `SMTP_*` env. `POST …/smtp/test`
sends a test email (body `{to?}`, default the caller's email).

**Team / RBAC.** `POST /api/v1/merchants/{id}/team` (admin+) invites
`{email, role}` and returns a one-time `invite_token` (also emailed;
only its hash is stored, 7-day expiry). The invited account accepts
with `POST /api/v1/team/invites/accept` `{token}` — the account
email must match the invite; new accounts register first, then
accept. Roles on merchant-scoped routes: `viewer` read-only,
`staff` operate (payments, links, invoices, refunds, disputes),
`admin` manage (settings, gateways, API keys, team, SMTP, KYC),
owner/platform-admin always full access. Unaccepted invites grant
nothing. `PATCH /api/v1/merchants/{id}/team/{member_id}` changes a
role; `DELETE` removes the member.

---

## 5. Webhooks — receiving and verifying deliveries

When something happens, MiraclePay records a `WebhookEvent`:

```json
{
  "id": "evt_…",
  "merchant_id": "…",
  "event_type": "payment.completed",
  "payload": { "payment_id": "…", "amount": 5000, "currency": "BDT" },
  "created_at": "2026-11-26T00:00:00Z"
}
```

The background worker POSTs the JSON serialisation of the whole event object to the merchant's configured webhook URL (`webhook_url` on the merchant). That exact serialised body is what is signed — verify against the raw request body bytes, never against a re-serialised parse of it.

### 5.1 Delivery headers

Header names are case-insensitive on the wire; the worker sends them lowercase.

| Header | Value |
|---|---|
| `Content-Type` | `application/json` |
| `X-MiraclePay-Signature` | Hex-encoded HMAC-SHA256 of the raw body bytes, keyed by the merchant's webhook signing secret (sent as `x-miraclepay-signature`). 64 lowercase hex characters. |
| `X-MiraclePay-Event` | The event type, for example `payment.completed` (sent as `x-miraclepay-event`). |
| `X-MiraclePay-Delivery` | The delivery ID for this delivery series (sent as `x-miraclepay-delivery`). |

### 5.2 Verifying a signature

1. Read the request body as raw bytes.
2. Compute `HMAC-SHA256(secret, raw_body)` and hex-encode it (lowercase).
3. Compare it with the `X-MiraclePay-Signature` value in constant time.

The domain verifier (`verify_signature` in `crates/domain/src/webhook.rs`) accepts upper- or lowercase hex and returns `false` — never an error — for malformed signatures. You can also test a signature without receiving a delivery via `POST /api/v1/webhooks/test-signature` (§4.9).

Respond with any `2xx` status to acknowledge a delivery. Any other status, or no response, counts as a failed attempt.

### 5.3 Event types

Event types are dotted, lowercase names. The 17-type catalogue
and every emission point are documented in
[webhooks.md](webhooks.md); since v0.0.9 Wave A that includes
`payment.processing`, `payment.failed`, `payment.expired`,
`payment.cancelled`, and `invoice.paid`.

### 5.4 Retries and dead letters

- A delivery is attempted at most **8 times** in total (initial attempt plus retries).
- The delay before each retry doubles from **60 seconds** — 60, 120, 240, 480, 960, 1,920, 3,840, 7,680, … — capped at **86,400 seconds (24 hours)**.
- Delivery statuses: `pending`, `delivered` (endpoint answered 2xx), `failed` (last attempt failed, retries may follow), `dead_letter` (attempts exhausted; no further automatic retries — inspect it via `GET /api/v1/webhooks/deliveries` and redeliver manually with `POST /api/v1/webhooks/events/{id}/redeliver`).

---

## 6. SMS ingest payload

Both SMS endpoints accept exactly the `IncomingSms` JSON shape from `crates/sms_verify/src/types.rs`. All fields except `sim_slot` are required; `sim_slot` is a zero-based SIM index or explicit `null` when unknown / single-SIM.

| Field | Type | Description |
|---|---|---|
| `device_id` | string | Identifier of the Android device that forwarded the message. |
| `sender` | string | Message sender as reported by the phone: a phone number or an alphanumeric sender ID (for example `bKash`), exactly as received. |
| `body` | string | Full message body, exactly as received. |
| `received_at` | string (RFC 3339 UTC) | When the message was received on the device. |
| `sim_slot` | integer \| `null` | Zero-based SIM slot the message arrived on, when the device reports it. |

Example — matching the `IncomingSms` values used in the `sms_verify` test suite:

```http
POST /api/v1/sms HTTP/1.1
Host: localhost:8080
Content-Type: application/json
x-device-key: mp_live_<32 hex characters>

{
  "device_id": "device-42",
  "sender": "bKash",
  "body": "You have received Tk 1,500.00. TrxID 9HX7K2LM1P",
  "received_at": "2023-11-14T22:13:20Z",
  "sim_slot": 1
}
```

`received_at` above is the RFC 3339 rendering of Unix timestamp `1700000000`, the value used for that test message.

### `POST /api/v1/sms` outcomes

Verification outcomes are reported in the body, not as API errors:

| Outcome | HTTP status | Body | Meaning |
|---|---|---|---|
| `verified` | 200 | `{"outcome": "verified", "transaction_id": "…"}` | Exact match. The transaction is completed, its provider transaction ID is reserved, and a `payment.completed` webhook event is queued. |
| `probable` | 200 | `{"outcome": "probable", "transaction_id": "…"}` | Likely match, reported for a human / follow-up step. Nothing is settled and the provider transaction ID is not reserved. |
| `duplicate` | 200 | `{"outcome": "duplicate"}` | This confirmation was already used; it settles nothing a second time. |
| `unmatched` | 202 | `{"outcome": "unmatched"}` | Accepted, but it matched no pending payment for this merchant. |
| `not_payment` | 202 | `{"outcome": "not_payment"}` | Accepted, but the message is not a payment SMS. |

In short: `200` means "accepted and fully dealt with"; `202` means "accepted, but this message settles nothing".
