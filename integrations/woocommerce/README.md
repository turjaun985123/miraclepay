# MiraclePay for WooCommerce

Accept payments in WooCommerce through a MiraclePay instance.
Checkout creates a charge on the MiraclePay **charges façade**
(`POST /api/v1/charges`) and redirects the customer to the hosted
pay page; MiraclePay's signed webhooks settle the order.

## Install

1. Copy this directory's `miraclepay-woocommerce.php` **and**
   `assets/` into `wp-content/plugins/miraclepay-woocommerce/`
   (keep the folder name) and activate **MiraclePay for
   WooCommerce** in wp-admin.
2. WooCommerce → Settings → Payments → **MiraclePay** → Manage.

## Settings

| Setting | Notes |
|---|---|
| API base URL | Base URL of your MiraclePay instance, e.g. `https://pay.example.com`. |
| API key | Merchant API key (`mp_live_…`, or `mp_test_…` on a sandbox instance) with the `payments_write` scope. |
| Merchant ID | The MiraclePay merchant the charges are collected for. |
| Gateway | Gateway identifier sent when creating the charge, e.g. `bkash`. |
| Webhook secret | The `whsec_…` secret of the webhook endpoint below. |
| Test mode | Marks the setup as using test credentials. |

Without all of API base URL, API key, merchant ID and webhook
secret the gateway is **unavailable at checkout** and wp-admin
shows a configuration notice — it never pretends to take a payment.

## Webhook endpoint

In MiraclePay, register a webhook endpoint (subscribed to
`payment.completed`) pointing at:

```
https://your-store.example/wc-api/miraclepay_webhook/
```

Deliveries are verified against the raw body with both signature
schemes from `docs/webhooks.md` — v1 (`x-miraclepay-signature`,
hex HMAC-SHA256) and v2 (`x-miraclepay-signature-v2`,
`t=<unix>,v2=<hex>` over `"{t}.{body}"`, 300 s replay window) —
the same rules as `sdk/php`'s validator. A delivery only settles
an order when the paid amount matches the order total exactly,
and redeliveries are idempotent (an already-paid order is
acknowledged without being paid twice).

The customer returns from the hosted pay page via
`/wc-api/miraclepay_return/?order_id=<id>`, which redirects to the
order-received page; the order is marked paid by the webhook, not
by the return.

## HPOS + Checkout Blocks (v0.0.9 Wave C)

Compatibility with HPOS custom order tables and the
Cart/Checkout Blocks is declared on `before_woocommerce_init`
(`FeaturesUtil::declare_compatibility`); the gateway only touches
orders through the WooCommerce CRUD API, never post meta
directly. The block checkout gets a registered payment method
(`assets/js/blocks.js`) driving the same hosted-redirect flow as
the classic checkout — no fields are collected in the block, and
the block data exposed to the browser is title/description/
supports only (no credentials). The block method is active only
when the gateway is enabled **and** fully configured, same rule
as classic checkout.

> Honesty label: stub-tested (WordPress/WooCommerce/Blocks
> functions stubbed in `tests/stubs.php` +
> `tests/stubs-blocks.php`), **not** live-tested in a real
> WordPress/WooCommerce install.

## Tests

```
php integrations/woocommerce/tests/WooCommerceTest.php
```

Dependency-free: WordPress/WooCommerce functions and classes are
stubbed in `tests/stubs.php`, and the MiraclePay API is stubbed at
the transport layer. WordPress/WooCommerce themselves are not
required (and were not used) to run the tests.
