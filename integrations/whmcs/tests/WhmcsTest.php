<?php

declare(strict_types=1);

/**
 * Dependency-free tests for the MiraclePay WHMCS gateway module.
 *
 * Run with:  php integrations/whmcs/tests/WhmcsTest.php
 *
 * WHMCS itself is stubbed: the module file only needs the WHMCS
 * constant to load, and the callback decision logic takes its
 * WHMCS functions (invoice lookup, transaction-id check, payment
 * application, logging) as injected deps. Covers config shape,
 * charge payload construction, signature validation (v1 + v2 +
 * tamper), amount-mismatch rejection and idempotent callbacks.
 */

if (!defined('WHMCS')) {
    define('WHMCS', true);
}
require __DIR__ . '/../modules/gateways/miraclepay.php';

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

// -- Config ----------------------------------------------------------------------

$config = miraclepay_config();
check('config exposes the WHMCS fields', isset($config['FriendlyName'], $config['api_base_url'], $config['api_key'], $config['merchant_id'], $config['gateway'], $config['webhook_secret'], $config['test_mode']));
check('config defaults the gateway to bkash', ($config['gateway']['Default'] ?? null) === 'bkash');

$params = [
    'api_base_url' => 'https://pay.test/',
    'api_key' => 'mp_live_x',
    'merchant_id' => 'mch_1',
    'gateway' => 'bkash',
    'webhook_secret' => 'whsec_test',
    'invoiceid' => 42,
    'amount' => '1250.50',
    'currency' => 'BDT',
    'systemurl' => 'https://billing.test/',
    'clientdetails' => ['email' => 'client@example.com', 'phonenumber' => '01712345678'],
];
check('configured params recognised', miraclepay_whmcs_configured($params) === true);
check('missing secret means unconfigured', miraclepay_whmcs_configured(['api_base_url' => 'x', 'api_key' => 'y', 'merchant_id' => 'z']) === false);

// -- Charge payload construction ----------------------------------------------------

$built = miraclepay_whmcs_build_charge_payload($params);
check('payload carries the invoice reference', ($built['reference'] ?? null) === 'whmcs-invoice-42');
check('payload converts the amount to minor units', ($built['amount_minor'] ?? null) === 125050);
check('payload carries merchant, gateway, currency, client', ($built['merchant_id'] ?? null) === 'mch_1'
    && ($built['gateway'] ?? null) === 'bkash'
    && ($built['currency'] ?? null) === 'BDT'
    && ($built['customer_email'] ?? null) === 'client@example.com');

// -- Charge creation over the (stubbed) transport -------------------------------------

$calls = [];
$transport = static function (string $method, string $url, array $headers, ?string $body) use (&$calls): array {
    $calls[] = ['method' => $method, 'url' => $url, 'headers' => $headers, 'body' => $body];
    return ['status' => 201, 'body' => (string) json_encode(['id' => 'txn_9', 'checkout_url' => '/checkout/txn_9'])];
};
$charge = miraclepay_whmcs_create_charge($params, $built, $transport);
check('create_charge posts to the charges façade', $calls[0]['method'] === 'POST'
    && $calls[0]['url'] === 'https://pay.test/api/v1/charges'
    && ($calls[0]['headers']['authorization'] ?? null) === 'Bearer mp_live_x');
check('start_payment returns the hosted pay URL', miraclepay_whmcs_start_payment($params, $transport) === 'https://pay.test/checkout/txn_9');

// -- Link rendering ----------------------------------------------------------------------

$link = miraclepay_link($params);
check('configured link renders a Pay form to the starter', str_contains($link, '?start=1&amp;invoiceid=42') && str_contains($link, '<form'));
$unconfiguredLink = miraclepay_link(['invoiceid' => 42, 'systemurl' => 'https://billing.test/']);
check('unconfigured link shows unavailable, never a form', !str_contains($unconfiguredLink, '<form') && str_contains($unconfiguredLink, 'unavailable'));

// -- Signature validation ------------------------------------------------------------------

$secret = 'whsec_test';
$eventBody = '{"id":"evt_1","event_type":"payment.completed","payload":{"transaction_id":"txn_9","amount_minor":125050,"reference":"whmcs-invoice-42"}}';
$v1 = hash_hmac('sha256', $eventBody, $secret);
check('v1 valid signature verifies', miraclepay_whmcs_validate_webhook_signature($secret, $eventBody, $v1));
check('v1 tampered payload rejected', !miraclepay_whmcs_validate_webhook_signature($secret, $eventBody . ' ', $v1));
$now = 1_700_000_000;
$v2header = 't=' . $now . ',v2=' . hash_hmac('sha256', $now . '.' . $eventBody, $secret);
check('v2 valid header verifies', miraclepay_whmcs_validate_webhook_signature($secret, $eventBody, $v2header, 300, $now));
check('v2 tampered payload rejected', !miraclepay_whmcs_validate_webhook_signature($secret, $eventBody . 'x', $v2header, 300, $now));

// -- Callback handling -----------------------------------------------------------------------

$applied = [];
$seen = [];
$logs = [];
$deps = [
    'find_invoice' => static fn(int $id): ?array => $id === 42 ? ['id' => 42, 'total_minor' => 125050] : null,
    'trans_seen' => static function (string $txn) use (&$seen): bool {
        return in_array($txn, $seen, true);
    },
    'apply_payment' => static function (int $invoiceId, string $txn, string $amount) use (&$applied, &$seen): void {
        $applied[] = [$invoiceId, $txn, $amount];
        $seen[] = $txn;
    },
    'log' => static function (string $status, string $message) use (&$logs): void {
        $logs[] = [$status, $message];
    },
];

$r = miraclepay_whmcs_handle_callback($params, $eventBody, ['x-miraclepay-signature' => $v1], $deps);
check('valid callback applies the payment', $r['status'] === 200 && $r['result'] === 'paid'
    && $applied === [[42, 'txn_9', '1250.50']]);

$r = miraclepay_whmcs_handle_callback($params, $eventBody, ['x-miraclepay-signature' => $v1], $deps);
check('second identical callback is idempotent', $r['status'] === 200 && $r['result'] === 'already processed' && count($applied) === 1);

$mismatchBody = '{"id":"evt_2","event_type":"payment.completed","payload":{"transaction_id":"txn_10","amount_minor":100,"reference":"whmcs-invoice-42"}}';
$r = miraclepay_whmcs_handle_callback($params, $mismatchBody, ['x-miraclepay-signature' => hash_hmac('sha256', $mismatchBody, $secret)], $deps);
check('amount mismatch rejected, nothing applied', $r['status'] === 422 && count($applied) === 1);

$r = miraclepay_whmcs_handle_callback($params, $eventBody, ['x-miraclepay-signature' => str_repeat('0', 64)], $deps);
check('tampered signature rejected with 401', $r['status'] === 401 && count($applied) === 1);

$unknownBody = '{"id":"evt_3","event_type":"payment.completed","payload":{"transaction_id":"txn_11","amount_minor":500,"reference":"whmcs-invoice-99"}}';
$r = miraclepay_whmcs_handle_callback($params, $unknownBody, ['x-miraclepay-signature' => hash_hmac('sha256', $unknownBody, $secret)], $deps);
check('unknown invoice rejected with 404', $r['status'] === 404 && count($applied) === 1);

$v2now = time();
$v2live = 't=' . $v2now . ',v2=' . hash_hmac('sha256', $v2now . '.' . $eventBody, $secret);
$seen = []; // fresh transaction registry: prove the v2 path applies too
$r = miraclepay_whmcs_handle_callback($params, $eventBody, ['x-miraclepay-signature-v2' => $v2live], $deps);
check('valid v2 callback applies the payment', $r['status'] === 200 && $r['result'] === 'paid' && count($applied) === 2);

// -- Summary ------------------------------------------------------------------------------------

echo "\n{$checks} checks, {$failures} failures\n";
exit($failures === 0 ? 0 : 1);
