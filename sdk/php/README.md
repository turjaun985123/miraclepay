# MiraclePay PHP SDK

A thin, zero-dependency client for the [MiraclePay](../../docs/API.md)
REST API — PipraPay's home ecosystem, first-class. PHP 8.1+, no
Composer packages required (cURL is used for the default transport;
inject your own callable to use anything else).

## Quickstart

```php
<?php

require 'vendor/autoload.php'; // or require the src/ files directly

use MiraclePay\Client;

$client = new Client([
    'baseUrl' => 'https://pay.example.com',
    // A merchant API key (dashboard → API keys). Scopes decide what
    // the key may do: charges need payments_write, reads need
    // payments_read, refunds need refunds_write.
    'apiKey' => 'mp_live_…',
    // …or a JWT from POST /api/v1/auth/login:
    // 'token' => $jwt,
]);

// 1. Create a charge and send the payer to its checkout URL.
$charge = $client->createCharge([
    'merchant_id'  => 'mch_…',
    'gateway'      => 'bkash',
    'amount_minor' => 2500,          // 25.00 BDT
    'currency'     => 'BDT',         // optional, defaults to BDT
    'reference'    => 'order-1001',
]);
header('Location: https://pay.example.com' . $charge['checkout_url']);

// 2. Read the charge back (e.g. on the return page / in a cron).
$charge = $client->getCharge($charge['id']);
if ($charge['status'] === 'completed') {
    // fulfil the order
}

// 3. Refund when needed.
$refund = $client->refundCharge($charge['id'], ['amount_minor' => 2500]);
```

## Verifying webhooks

Always verify against the **raw** request body, and prefer the v2
signature (it carries a timestamp, so captured deliveries cannot
be replayed):

```php
<?php

$rawBody = file_get_contents('php://input');
$ok = Client::validateWebhookSignature(
    $webhookSecret,
    $rawBody,
    $_SERVER['HTTP_X_MIRACLEPAY_SIGNATURE_V2'] ?? '',  // v2: t=…,v2=…
    // …or the v1 header value (hex HMAC) for legacy senders:
    // $_SERVER['HTTP_X_MIRACLEPAY_SIGNATURE'] ?? '',
);
if (!$ok) {
    http_response_code(400);
    exit;
}
$event = json_decode($rawBody, true);
```

Both schemes are supported by the one call — the header value's
shape selects the scheme. See [docs/webhooks.md](../../docs/webhooks.md).

## Custom transport

Pass any callable as `transport` (the test suite uses this to stub
the network):

```php
$client = new Client([
    'baseUrl' => 'https://pay.example.com',
    'apiKey' => 'mp_test_…',   // test keys work on sandbox deployments
    'transport' => fn (string $method, string $url, array $headers, ?string $body) =>
        ['status' => 200, 'body' => '{}'],
]);
```

## Errors

Non-2xx responses throw `MiraclePay\Exception\ApiException` with
`$status`, `$errorCode` (the API's stable error code) and `$body`.
Transport-level failures throw `MiraclePayException`.

## Tests

```sh
php tests/ClientTest.php   # dependency-free runner, stub transport
```
