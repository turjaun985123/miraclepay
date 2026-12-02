# MiraclePay for WHMCS

Accept invoice payments in WHMCS through a MiraclePay instance.
The invoice's Pay Now form creates a charge on the MiraclePay
**charges façade** (`POST /api/v1/charges`) server-side and
redirects the client to the hosted pay page; MiraclePay's signed
webhooks apply the payment to the invoice.

## Install

Copy the module into your WHMCS installation, preserving paths:

```
modules/gateways/miraclepay.php
modules/gateways/callback/miraclepay.php
```

Then activate **MiraclePay** under Setup → Payments → Payment
Gateways and fill in the settings.

## Settings

| Setting | Notes |
|---|---|
| API Base URL | Base URL of your MiraclePay instance, e.g. `https://pay.example.com`. |
| API Key | Merchant API key (`mp_live_…`, or `mp_test_…` on a sandbox instance) with the `payments_write` scope. |
| Merchant ID | The MiraclePay merchant the charges are collected for. |
| Gateway | Gateway identifier sent when creating the charge, e.g. `bkash`. |
| Webhook Secret | The `whsec_…` secret of the webhook endpoint below. |
| Test Mode | Marks the setup as using test credentials. |

Without all of API base URL, API key, merchant ID and webhook
secret the invoice shows "MiraclePay is currently unavailable"
instead of a payment button — it never pretends to take a payment.

## Webhook endpoint

In MiraclePay, register a webhook endpoint (subscribed to
`payment.completed`) pointing at:

```
https://your-whmcs.example/modules/gateways/callback/miraclepay.php
```

The callback verifies the delivery against the raw body with both
signature schemes from `docs/webhooks.md` — v1
(`x-miraclepay-signature`, hex HMAC-SHA256) and v2
(`x-miraclepay-signature-v2`, `t=<unix>,v2=<hex>` over
`"{t}.{body}"`, 300 s replay window) — the same rules as
`sdk/php`'s validator. It then checks that the payload's
`whmcs-invoice-<id>` reference resolves to a real invoice and that
the paid amount matches the invoice total exactly, before applying
the payment with `addInvoicePayment()`. Transaction ids are
unique in WHMCS, so a redelivery is acknowledged without
double-applying.

## Tests

```
php integrations/whmcs/tests/WhmcsTest.php
```

Dependency-free: WHMCS is stubbed (the callback's decision logic
takes its WHMCS functions as injected dependencies). WHMCS itself
is not required (and was not used) to run the tests.
