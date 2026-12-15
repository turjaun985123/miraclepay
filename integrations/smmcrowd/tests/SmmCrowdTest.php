<?php

declare(strict_types=1);

/**
 * Dependency-free tests for the MiraclePay SMMCrowd module.
 *
 * Run with:  php integrations/smmcrowd/tests/SmmCrowdTest.php
 *
 * The MiraclePay API is stubbed at the transport layer and the
 * panel host functions are stubbed as callables. Covers charge
 * payload construction, top-up start, webhook signature
 * validation (v1 + v2 + tamper) and idempotent balance credit.
 */

require __DIR__ . '/../miraclepay.php';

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

$settings = [
    'api_base_url' => 'https://pay.example.com',
    'api_key' => 'mp_live_testkey',
    'merchant_id' => 'mch_1',
    'gateway' => 'bkash',
    'webhook_secret' => 'whsec_test',
];

// -- Configuration + payload ---------------------------------------------------

check('configured with all credentials', miraclepay_smm_configured($settings));
check(
    'unconfigured without webhook secret',
    !miraclepay_smm_configured(array_merge($settings, ['webhook_secret' => '']))
);
check('amount to minor', miraclepay_smm_amount_to_minor('1250.50') === 125050);
check('minor to amount', miraclepay_smm_minor_to_amount(125050) === '1250.50');

$payload = miraclepay_smm_build_charge_payload($settings, [
    'user_id' => 42,
    'amount' => '500.00',
    'email' => 'user@example.com',
]);
check('payload reference encodes user id', $payload['reference'] === 'smmcrowd-user-42');
check('payload amount in minor units', $payload['amount_minor'] === 50000);
check('payload merchant + gateway', $payload['merchant_id'] === 'mch_1' && $payload['gateway'] === 'bkash');

// -- Top-up start (stub transport) ----------------------------------------------

$calls = [];
$transport = static function (string $method, string $url, array $headers, ?string $body) use (&$calls): array {
    $calls[] = [$method, $url, $headers, $body];
    return [
        'status' => 201,
        'body' => (string) json_encode(['id' => 'txn_1', 'checkout_url' => '/checkout/txn_1']),
    ];
};
$url = miraclepay_smm_start_topup($settings, ['user_id' => 42, 'amount' => '500.00'], $transport);
check('top-up returns absolute hosted pay URL', $url === 'https://pay.example.com/checkout/txn_1');
check(
    'charge created on the façade with bearer key',
    $calls[0][1] === 'https://pay.example.com/api/v1/charges'
        && ($calls[0][2]['authorization'] ?? '') === 'Bearer mp_live_testkey'
);

$threw = false;
try {
    miraclepay_smm_start_topup(
        array_merge($settings, ['api_key' => '']),
        ['user_id' => 42, 'amount' => '500.00'],
        $transport
    );
} catch (RuntimeException) {
    $threw = true;
}
check('unconfigured top-up refuses', $threw);

$failTransport = static fn (): array => ['status' => 400, 'body' => '{"error":{"message":"bad gateway"}}'];
$threw = false;
try {
    miraclepay_smm_start_topup($settings, ['user_id' => 42, 'amount' => '500.00'], $failTransport);
} catch (RuntimeException) {
    $threw = true;
}
check('provider failure is an error, never a fake redirect', $threw);

// -- IPN handling -----------------------------------------------------------------

$secret = 'whsec_test';
$event = '{"id":"evt_1","event_type":"payment.completed","payload":{"transaction_id":"txn_1","amount_minor":50000,"reference":"smmcrowd-user-42"}}';

$credited = [];
$seen = [];
$deps = [
    'find_user' => static fn (int $userId): bool => $userId === 42,
    'trans_seen' => static function (string $txn) use (&$seen): bool {
        return in_array($txn, $seen, true);
    },
    'credit_balance' => static function (int $userId, string $amount, string $txn) use (&$credited, &$seen): void {
        $credited[] = [$userId, $amount, $txn];
        $seen[] = $txn;
    },
    'log' => static function (string $status, string $message): void {
    },
];

$v1 = hash_hmac('sha256', $event, $secret);
$r = miraclepay_smm_handle_ipn($settings, $event, ['x-miraclepay-signature' => $v1], $deps);
check('valid v1 IPN credits balance', $r['status'] === 200 && $r['result'] === 'credited');
check('credited exact paid amount to the right user', $credited === [[42, '500.00', 'txn_1']]);

$r = miraclepay_smm_handle_ipn($settings, $event, ['x-miraclepay-signature' => $v1], $deps);
check('redelivered IPN is idempotent', $r['result'] === 'already processed' && count($credited) === 1);

$r = miraclepay_smm_handle_ipn($settings, $event, ['x-miraclepay-signature' => str_repeat('0', 64)], $deps);
check('tampered signature rejected, no credit', $r['status'] === 401 && count($credited) === 1);

$now = time();
$v2 = 't=' . $now . ',v2=' . hash_hmac('sha256', $now . '.' . $event, $secret);
$seen = [];
$r = miraclepay_smm_handle_ipn($settings, $event, ['x-miraclepay-signature-v2' => $v2], $deps);
check('valid v2 IPN credits', $r['result'] === 'credited' && count($credited) === 2);

$unknown = str_replace('smmcrowd-user-42', 'smmcrowd-user-99', $event);
$r = miraclepay_smm_handle_ipn(
    $settings,
    $unknown,
    ['x-miraclepay-signature' => hash_hmac('sha256', $unknown, $secret)],
    $deps
);
check('unknown user not credited', $r['status'] === 404 && count($credited) === 2);

$failed = str_replace('payment.completed', 'payment.failed', $event);
$r = miraclepay_smm_handle_ipn(
    $settings,
    $failed,
    ['x-miraclepay-signature' => hash_hmac('sha256', $failed, $secret)],
    $deps
);
check('failed event acknowledged, no credit', $r['result'] === 'ignored' && count($credited) === 2);

$r = miraclepay_smm_handle_ipn(
    array_merge($settings, ['webhook_secret' => '']),
    $event,
    ['x-miraclepay-signature' => $v1],
    $deps
);
check('missing webhook secret is a loud 500', $r['status'] === 500 && count($credited) === 2);

// -- Summary ----------------------------------------------------------------------

echo "\n{$checks} checks, {$failures} failures\n";
exit($failures === 0 ? 0 : 1);
