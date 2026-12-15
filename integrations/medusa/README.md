# MiraclePay payment provider for Medusa

Accept payments in a Medusa store through a MiraclePay instance.
Initiating payment creates a charge on the MiraclePay **charges
façade** (`POST /api/v1/charges`); the storefront redirects the
customer to the hosted checkout URL in the session data, and
MiraclePay's signed webhook settles the order.

> **Honesty label: stub-tested, not live-tested.** The provider
> logic is covered by dependency-free Node tests with a stubbed
> fetch layer. It has **not** been run against a real Medusa
> installation or a live provider account. The provider class has
> no Medusa framework imports (so it unit-tests with plain Node);
> wire it into your Medusa version's payment module as below and
> verify on a staging store before taking real money.

## Install / register

Copy this directory into your Medusa project (or publish it to
your private registry as `@miraclepay/medusa-provider`), then
register it with the payment module in `medusa-config`, with
options from the environment — never commit credentials:

```js
{
  resolve: "@miraclepay/medusa-provider",
  id: "miraclepay",
  options: {
    apiBaseUrl: process.env.MIRACLEPAY_API_BASE_URL,   // e.g. https://pay.example.com
    apiKey: process.env.MIRACLEPAY_API_KEY,           // mp_live_… (payments_write)
    merchantId: process.env.MIRACLEPAY_MERCHANT_ID,
    gateway: process.env.MIRACLEPAY_GATEWAY || "bkash",
    webhookSecret: process.env.MIRACLEPAY_WEBHOOK_SECRET, // whsec_…
  },
}
```

Without `apiBaseUrl` / `apiKey` / `merchantId` the provider
throws on use — it never pretends to take a payment.

## Amounts

`initiatePayment` takes `amount` in **minor units** (poisha /
cents) and `currency_code` as the ISO code, matching the charges
façade. If your Medusa version passes major units, convert in
your storefront/module glue before calling.

## Storefront flow

1. Create the payment session with provider `miraclepay`.
2. Redirect the customer to `session.data.checkout_url`
   (the MiraclePay hosted pay page).
3. The order is settled by the webhook below — **not** by the
   customer's return. `authorizePayment` re-reads the charge
   from MiraclePay and only authorizes a completed one.

## Webhook endpoint

In MiraclePay, register a webhook endpoint (subscribed to
`payment.completed`) pointing at your Medusa webhook route for
this provider. Deliveries are verified against the raw body with
both signature schemes from `docs/webhooks.md` — v1
(`x-miraclepay-signature`, hex HMAC-SHA256) and v2
(`x-miraclepay-signature-v2`, `t=<unix>,v2=<hex>` over
`"{t}.{body}"`, 300 s replay window) — the same rules as the JS
SDK's validator. `payment.completed` maps to the `captured`
action, `payment.failed` to `failed`, anything else is
acknowledged as `not_supported`. A bad signature throws.

## Tests

```
node --test integrations/medusa/test/
```

Dependency-free (Node 18+): the MiraclePay API is stubbed at the
fetch layer. Medusa itself is not required (and was not used)
to run them.
