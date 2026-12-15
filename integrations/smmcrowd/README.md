# MiraclePay for SMMCrowd (SMM panels)

Accept balance top-ups in an SMMCrowd-style SMM panel through a
MiraclePay instance. Adding funds creates a charge on the
MiraclePay **charges façade** (`POST /api/v1/charges`) server-side
and redirects the user to the hosted pay page; MiraclePay's
signed webhook (IPN) credits the user's panel balance.

> **Honesty label: stub-tested, not live-tested.** The decision
> logic (`miraclepay.php`) is covered by dependency-free tests
> with stubbed transport and host callables. It has **not** been
> run against a real SMMCrowd installation — panel internals
> differ per deployment, so the host seam below is yours to wire
> and verify on your panel before taking real money.

## Install

1. Copy `miraclepay.php` and `ipn.php` into your panel (e.g. a
   `miraclepay/` directory reachable over HTTPS for `ipn.php`).
2. Set the environment variables (never commit credentials):

   | Variable | Notes |
   |---|---|
   | `MIRACLEPAY_API_BASE_URL` | Base URL of your MiraclePay instance, e.g. `https://pay.example.com`. |
   | `MIRACLEPAY_API_KEY` | Merchant API key (`mp_live_…`, or `mp_test_…` on a sandbox instance) with the `payments_write` scope. |
   | `MIRACLEPAY_MERCHANT_ID` | The MiraclePay merchant top-ups are collected for. |
   | `MIRACLEPAY_GATEWAY` | Gateway identifier sent when creating the charge, e.g. `bkash`. |
   | `MIRACLEPAY_WEBHOOK_SECRET` | The `whsec_…` secret of the webhook endpoint below. |

3. Implement the three host functions documented in `ipn.php`
   against your panel's user/balance tables:
   `miraclepay_smm_host_find_user`,
   `miraclepay_smm_host_trans_seen` (durable record of credited
   transaction ids — required for idempotency), and
   `miraclepay_smm_host_credit_balance` (record the transaction
   id in the same write as the balance update).
4. In your add-funds flow, call
   `miraclepay_smm_start_topup($settings, ['user_id' => $id, 'amount' => '500.00'])`
   and redirect the user to the returned hosted pay URL. Without
   full configuration it throws — show "unavailable", never a
   fake success.

## Webhook (IPN) endpoint

In MiraclePay, register a webhook endpoint (subscribed to
`payment.completed`) pointing at:

```
https://your-panel.example/miraclepay/ipn.php
```

Deliveries are verified against the raw body with both signature
schemes from `docs/webhooks.md` — v1 (`x-miraclepay-signature`,
hex HMAC-SHA256) and v2 (`x-miraclepay-signature-v2`,
`t=<unix>,v2=<hex>` over `"{t}.{body}"`, 300 s replay window) —
the same rules as `sdk/php`'s validator. The charge reference
`smmcrowd-user-<id>` identifies whose balance to credit; the
credited amount is exactly the signed paid amount, and
redeliveries are idempotent via the transaction-id record.

## Tests

```
php integrations/smmcrowd/tests/SmmCrowdTest.php
```

Dependency-free: the MiraclePay API is stubbed at the transport
layer and the panel host functions are stubbed as callables.
SMMCrowd itself is not required (and was not used) to run them.
