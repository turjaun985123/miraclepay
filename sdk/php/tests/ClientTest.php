<?php

declare(strict_types=1);

/**
 * Dependency-free test runner for the MiraclePay PHP SDK.
 *
 * Run with:  php tests/ClientTest.php
 *
 * Uses a stub transport (no network, no cURL) to assert the
 * request shapes the client produces, and exercises webhook
 * signature validation (v1 hex HMAC + v2 timestamped) with
 * known-answer vectors computed inline via hash_hmac.
 */

spl_autoload_register(static function (string $class): void {
    $prefix = 'MiraclePay\\';
    if (str_starts_with($class, $prefix)) {
        $path = __DIR__ . '/../src/' . str_replace('\\', '/', substr($class, strlen($prefix))) . '.php';
        if (is_file($path)) {
            require $path;
        }
    }
});

use MiraclePay\Client;
use MiraclePay\Exception\ApiException;

$failures = 0;
$checks = 0;

function check(string $name, bool $condition): void
{
    global $failures, $checks;
    $checks++;
    if ($condition) {
        echo "ok   - {$name}\n";
    } else {
        $failures++;
        echo "FAIL - {$name}\n";
    }
}

/** A stub transport that records calls and replays a canned response. */
function stubTransport(int $status, ?array $jsonBody, array &$calls): callable
{
    return static function (string $method, string $url, array $headers, ?string $body) use ($status, $jsonBody, &$calls): array {
        $calls[] = ['method' => $method, 'url' => $url, 'headers' => $headers, 'body' => $body];
        return [
            'status' => $status,
            'body' => $jsonBody === null ? '' : (string) json_encode($jsonBody),
        ];
    };
}

// -- createCharge posts the documented shape ----------------------------

$calls = [];
$client = new Client([
    'baseUrl' => 'https://pay.test/',
    'apiKey' => 'mp_live_test',
    'transport' => stubTransport(201, ['id' => 'txn_1', 'checkout_url' => '/checkout/txn_1'], $calls),
]);
$charge = $client->createCharge([
    'merchant_id' => 'mch_1',
    'gateway' => 'bkash',
    'amount_minor' => 2500,
]);
check('createCharge returns the charge', ($charge['id'] ?? null) === 'txn_1');
check('createCharge hits POST /api/v1/charges', $calls[0]['method'] === 'POST'
    && $calls[0]['url'] === 'https://pay.test/api/v1/charges');
check('createCharge sends the api key as bearer', ($calls[0]['headers']['authorization'] ?? null) === 'Bearer ' . 'mp_live_test');
check('createCharge body carries the fields', json_decode((string) $calls[0]['body'], true) === [
    'merchant_id' => 'mch_1',
    'gateway' => 'bkash',
    'amount_minor' => 2500,
]);

// -- getCharge / refundCharge paths --------------------------------------

$calls = [];
$client = new Client([
    'baseUrl' => 'https://pay.test',
    'token' => 'jwt-1',
    'transport' => stubTransport(200, ['id' => 'txn 1', 'status' => 'completed'], $calls),
]);
$client->getCharge('txn 1');
check('getCharge url-encodes the id', $calls[0]['method'] === 'GET'
    && $calls[0]['url'] === 'https://pay.test/api/v1/charges/txn%201');
check('token wins over api key', ($calls[0]['headers']['authorization'] ?? null) === 'Bearer ' . 'jwt-1');

$calls = [];
$client = new Client([
    'baseUrl' => 'https://pay.test',
    'apiKey' => 'mp_live_refund',
    'transport' => stubTransport(201, ['id' => 'rfd_1', 'transaction_id' => 'txn_1'], $calls),
]);
$refund = $client->refundCharge('txn_1', ['amount_minor' => 1000, 'reason' => 'duplicate']);
check('refundCharge posts to the refund path', $calls[0]['method'] === 'POST'
    && $calls[0]['url'] === 'https://pay.test/api/v1/charges/txn_1/refund');
check('refundCharge returns the refund', ($refund['id'] ?? null) === 'rfd_1');

// -- createPayment / getPayment ------------------------------------------

$calls = [];
$client = new Client([
    'baseUrl' => 'https://pay.test',
    'apiKey' => 'k',
    'transport' => stubTransport(201, ['transaction' => ['id' => 'txn_9']], $calls),
]);
$client->createPayment(['merchant_id' => 'mch_1', 'gateway' => 'bkash', 'amount_minor' => 100, 'currency' => 'BDT']);
$client->getPayment('txn_9');
check('createPayment path', $calls[0]['url'] === 'https://pay.test/api/v1/payments');
check('getPayment path', $calls[1]['url'] === 'https://pay.test/api/v1/payments/txn_9');

// -- Non-2xx raises ApiException with status + code ------------------------

$calls = [];
$client = new Client([
    'baseUrl' => 'https://pay.test',
    'apiKey' => 'k',
    'transport' => stubTransport(403, ['error' => ['code' => 'forbidden', 'message' => 'api key lacks the required scope']], $calls),
]);
try {
    $client->createCharge(['merchant_id' => 'm', 'gateway' => 'bkash', 'amount_minor' => 1]);
    check('non-2xx throws', false);
} catch (ApiException $e) {
    check('non-2xx throws ApiException with status', $e->status === 403);
    check('ApiException carries the server message', $e->getMessage() === 'api key lacks the required scope');
    check('ApiException carries the error code', $e->errorCode === 'forbidden');
}

// -- Constructor validation -------------------------------------------------

try {
    new Client([]);
    check('constructor requires baseUrl', false);
} catch (InvalidArgumentException) {
    check('constructor requires baseUrl', true);
}

// -- Webhook signature validation -------------------------------------------
// v1: plain hex HMAC-SHA256 of the raw body.

$secret = 'whsec_test';
$payload = '{"id":"evt_1","type":"payment.completed"}';
$v1 = hash_hmac('sha256', $payload, $secret);
check('v1 valid signature verifies', Client::validateWebhookSignature($secret, $payload, $v1));
check('v1 wrong signature fails', !Client::validateWebhookSignature($secret, $payload, str_repeat('0', 64)));
check('v1 tampered payload fails', !Client::validateWebhookSignature($secret, $payload . ' ', $v1));
check('v1 wrong secret fails', !Client::validateWebhookSignature('whsec_other', $payload, $v1));

// v2: t=<unix>,v2=<hex HMAC of "{t}.{body}">, replay window enforced.

$now = 1_700_000_000;
$v2sig = hash_hmac('sha256', $now . '.' . $payload, $secret);
$v2header = 't=' . $now . ',v2=' . $v2sig;
check('v2 valid header verifies', Client::validateWebhookSignature($secret, $payload, $v2header, 300, $now));
check('v2 in-window (299 s later) verifies', Client::validateWebhookSignature($secret, $payload, $v2header, 300, $now + 299));
check('v2 replayed after the window fails', !Client::validateWebhookSignature($secret, $payload, $v2header, 300, $now + 301));
check('v2 tampered payload fails', !Client::validateWebhookSignature($secret, $payload . 'x', $v2header, 300, $now));
check(
    'v2 malformed header fails',
    !Client::validateWebhookSignature($secret, $payload, 't=abc,v2=zz', 300, $now)
    && !Client::validateWebhookSignature($secret, $payload, 'v2=' . $v2sig, 300, $now)
);

// -- Summary ------------------------------------------------------------------

echo "\n{$checks} checks, {$failures} failures\n";
exit($failures === 0 ? 0 : 1);
