# Webhooks

MiraclePay v0.0.1 — how webhook delivery, signing, and events work
(Wave 32).

## Delivery

When something happens to a merchant's resources, the API records a
`WebhookEvent`; delivery is performed by a background executor **in
the API process** (v0.0.7 — before v0.0.7 deliveries were recorded
but never sent; the standalone worker binary hosts the delivery
job engine but does not itself deliver). The executor drains due
deliveries every ~2 seconds and delivers each by HTTP(S) POST to
the merchant's configured webhook URL with a JSON body (the full
event object, including `payload`), signed with the endpoint's
`secret` (generated at endpoint creation and returned on the
owner-authenticated endpoint surfaces; legacy `webhook_url`
deliveries use a platform-derived secret).

Headers sent with every delivery:

| Header | Value |
|---|---|
| `content-type` | `application/json` |
| `x-miraclepay-event` | the event type, e.g. `payment.completed` |
| `x-miraclepay-delivery` | the delivery attempt's id |
| `x-miraclepay-signature` | **v1** signature: hex HMAC-SHA256 of the raw body |
| `x-miraclepay-signature-v2` | **v2** signature: `t=<unix>,v2=<hex>` (see below) |

Retries: up to 8 attempts with exponential backoff starting at
60 s; after the last failure the delivery is dead-lettered (visible
in the dashboard's webhook view and via `GET /api/v1/webhooks/deliveries`).
Any 2xx response counts as delivered.

## Endpoints and per-event subscriptions (Challenge Wave 6)

A merchant can register **multiple webhook endpoints**, each with
its own event filter, instead of relying on the single legacy
`webhook_url`:

| Method | Path | What |
|---|---|---|
| `GET` | `/api/v1/webhooks/endpoints` | List the merchant's endpoints |
| `POST` | `/api/v1/webhooks/endpoints` | Create: `{merchant_id, url, events?, active?}` |
| `PUT` | `/api/v1/webhooks/endpoints/{id}` | Update `url` / `events` / `active` |
| `DELETE` | `/api/v1/webhooks/endpoints/{id}` | Delete an endpoint |

Management takes a JWT or an API key with the `webhooks_manage`
scope, and is owner-scoped (other merchants' endpoints are
invisible). The URL must start with `http://` or `https://`, and
every entry of `events` must be one of the 17 catalogue types
below — anything else is a `400`.

**Fan-out rule:** when an event occurs, one delivery is created
per *active* endpoint whose filter matches the event type. An
endpoint with an **empty `events` list receives every event**.

**Legacy interaction:** the merchant's single `webhook_url` acts
as an implicit all-events endpoint **only while the merchant has
zero registered endpoints**. The moment one endpoint exists, the
legacy URL receives nothing; deleting the last endpoint restores
it. The dashboard's Webhooks page manages both and explains this
next to the legacy form.

## Verifying signatures

Always verify against the **raw request body bytes**, never a
re-serialised parse.

### v2 (recommended — replay-resistant)

The signed content is `"{t}.{raw body}"`. Verify:

1. Parse `t` and `v2` from the `x-miraclepay-signature-v2` header.
2. Reject when `t` is more than **300 seconds** from your clock
   (either direction) — this is what stops replayed deliveries.
3. Compute HMAC-SHA256 with your merchant webhook secret over
   `"{t}.{raw body}"` and compare with `v2` in constant time.

Reference implementation: `miraclepay_domain::webhook::verify_signature_v2`.

### v1 (legacy)

`x-miraclepay-signature` is the hex HMAC-SHA256 of the raw body
(`webhook::verify_signature`). It has no timestamp, so a captured
delivery can be replayed indefinitely — prefer v2. Both headers
are sent during the v0.0.1 transition period.

## Event catalogue

The canonical list lives in code
(`miraclepay_domain::webhook::EVENT_TYPES`); payloads carry the
ids and headline fields of the affected resource.

| Event | When | Payload highlights |
|---|---|---|
| `payment.created` | A payment is initiated | transaction_id, gateway, amount_minor (base), fee_minor, discount_minor, total_minor, currency, status, customer_name/email/phone, metadata, reference |
| `payment.processing` | A payment enters processing (created via API/invoice, or payer submitted at checkout) | same payment payload |
| `payment.completed` | A payment settles (SMS/provider/verify/confirm) | same payment payload |
| `payment.failed` | A provider reports the payment failed (e.g. Stripe `payment_intent.payment_failed`, Razorpay `payment.failed`) | same payment payload + `reason` |
| `payment.expired` | Checkout expiry sweep expires a stale payment, or provider reports expiry (Stripe `checkout.session.expired`) | same payment payload + `reason` |
| `payment.cancelled` | Payer cancels at checkout (`POST /api/v1/checkout/{id}/cancel`) | same payment payload + `reason` |
| `invoice.paid` | An invoice is paid via `POST /api/v1/invoices/{id}/pay` | payment payload + invoice_id, invoice_number |
| `payment.refunded` | A transaction's refund coverage changes its status | transaction_id, refunds_cover_full_amount |
| `payment.expired` | The scheduler's expiry sweep expires a stale pending payment (v0.0.9 Wave B) | transaction_id, merchant_id, gateway, amount_minor, currency, status, reference |
| `refund.succeeded` | A refund is settled as succeeded | refund_id, transaction_id, amount_minor |
| `refund.failed` | A refund is settled as failed | refund_id, transaction_id |
| `subscription.created` | A subscription starts | subscription_id, plan_id, status, customer_email |
| `subscription.cancelled` | A subscription is cancelled | subscription_id, status |
| `subscription.paused` | A subscription is set to end at period end | subscription_id, status |
| `subscription.resumed` | A paused subscription resumes | subscription_id, status |
| `settlement.paid` | A settlement payout is recorded | settlement_id, gross_minor, fee_minor, net_minor, currency, payout_reference |
| `dispute.opened` | A dispute is opened against a payment | dispute_id, transaction_id, amount_minor, currency, reason |
| `dispute.closed` | A dispute is decided / closed | dispute_id, transaction_id, status, amount_minor, currency |

Events added in Wave 32: the four `subscription.*` events and
`settlement.paid` — before this wave those actions were only
audit-logged and never reached merchants' endpoints.

**Per-payment webhook URL (v0.0.9 Wave A):** a charge/payment may
carry `webhook_url`; that URL receives the payment's events **in
addition to** subscribed endpoints (deduped by URL), signed the
same way (platform-derived secret, like legacy deliveries).

**Payment payload money fields (v0.0.9 Wave A):** `amount_minor`
and `base_amount_minor` are the base amount, `fee_minor` the
per-gateway fee added to the payable, `discount_minor` any
discount (0 unless an invoice recorded one), and `total_minor`
the payable total the payer actually sends
(`total = base + fee - discount`).

## Testing

`POST /api/v1/webhooks/test-signature` verifies a signature against
a payload with your secret, so an integration can be checked
without a live delivery.
