<?php

declare(strict_types=1);

/**
 * Dependency-free tests for the MiraclePay WooCommerce gateway.
 *
 * Run with:  php integrations/woocommerce/tests/WooCommerceTest.php
 *
 * WordPress/WooCommerce are stubbed (tests/stubs.php); the API is
 * stubbed at the transport / wp_remote_post layer. Covers webhook
 * signature validation (v1 + v2 + tamper), charge-request payload
 * construction, checkout redirect flow, amount-mismatch rejection
 * and idempotent webhook handling.
 */

require __DIR__ . '/stubs.php';
require __DIR__ . '/stubs-blocks.php';
require __DIR__ . '/../miraclepay-woocommerce.php';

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

$secret = 'whsec_test';
$payload = '{"id":"evt_1","event_type":"payment.completed","payload":{"transaction_id":"txn_1","amount_minor":125050,"reference":"wc-order-7"}}';

// -- Signature validation (mirrors sdk/php) --------------------------------

$v1 = hash_hmac('sha256', $payload, $secret);
check('v1 valid signature verifies', miraclepay_wc_validate_webhook_signature($secret, $payload, $v1));
check('v1 tampered payload rejected', !miraclepay_wc_validate_webhook_signature($secret, $payload . ' ', $v1));
check('v1 wrong secret rejected', !miraclepay_wc_validate_webhook_signature('whsec_other', $payload, $v1));

$now = 1_700_000_000;
$v2header = 't=' . $now . ',v2=' . hash_hmac('sha256', $now . '.' . $payload, $secret);
check('v2 valid header verifies', miraclepay_wc_validate_webhook_signature($secret, $payload, $v2header, 300, $now));
check('v2 tampered payload rejected', !miraclepay_wc_validate_webhook_signature($secret, $payload . 'x', $v2header, 300, $now));
check('v2 replayed outside window rejected', !miraclepay_wc_validate_webhook_signature($secret, $payload, $v2header, 300, $now + 301));
check(
    'signature header picker prefers v2',
    miraclepay_wc_signature_header(['X-Miraclepay-Signature' => $v1, 'x-miraclepay-signature-v2' => $v2header]) === $v2header
);

// -- Charge payload construction ---------------------------------------------

$built = miraclepay_wc_build_charge_payload([
    'merchant_id' => 'mch_1',
    'gateway' => 'bkash',
    'amount_minor' => miraclepay_wc_amount_to_minor('1250.50'),
    'currency' => 'BDT',
    'customer_email' => 'buyer@example.com',
    'customer_phone' => '',
    'reference' => 'wc-order-7',
]);
check('amount converts to minor units', $built['amount_minor'] === 125050);
check('charge payload shape', $built === [
    'merchant_id' => 'mch_1',
    'gateway' => 'bkash',
    'amount_minor' => 125050,
    'currency' => 'BDT',
    'reference' => 'wc-order-7',
    'customer_email' => 'buyer@example.com',
]);

// -- Charge creation over the (stubbed) transport -----------------------------

$calls = [];
$transport = static function (string $method, string $url, array $headers, ?string $body) use (&$calls): array {
    $calls[] = ['method' => $method, 'url' => $url, 'headers' => $headers, 'body' => $body];
    return ['status' => 201, 'body' => (string) json_encode(['id' => 'txn_1', 'checkout_url' => '/checkout/txn_1'])];
};
$settings = ['api_base_url' => 'https://pay.test/', 'api_key' => 'mp_live_x'];
$charge = miraclepay_wc_create_charge($settings, $built, $transport);
check('create_charge returns the charge', ($charge['id'] ?? null) === 'txn_1');
check('create_charge posts to the charges façade', $calls[0]['method'] === 'POST'
    && $calls[0]['url'] === 'https://pay.test/api/v1/charges');
check('create_charge sends the api key as bearer', ($calls[0]['headers']['authorization'] ?? null) === 'Bearer mp_live_x');
check('checkout URL resolved against the API base', miraclepay_wc_checkout_url($settings, $charge) === 'https://pay.test/checkout/txn_1');

try {
    miraclepay_wc_create_charge(['api_base_url' => '', 'api_key' => ''], $built, $transport);
    check('unconfigured create_charge throws', false);
} catch (RuntimeException) {
    check('unconfigured create_charge throws', true);
}

// -- Gateway registration + availability ---------------------------------------

check('gateway registered via the standard filter', miraclepay_wc_register_gateway([]) === ['WC_Gateway_MiraclePay']);

$GLOBALS['wc_test_settings'] = ['enabled' => 'yes'];
$gateway = new WC_Gateway_MiraclePay();
check('gateway unavailable without credentials', $gateway->is_available() === false);

$GLOBALS['wc_test_settings'] = [
    'enabled' => 'yes',
    'api_base_url' => 'https://pay.test',
    'api_key' => 'mp_live_x',
    'merchant_id' => 'mch_1',
    'webhook_secret' => 'whsec_test',
    'gateway' => 'bkash',
];
$gateway = new WC_Gateway_MiraclePay();
check('gateway available when configured', $gateway->is_available() === true);
check('webhook action registered', isset($GLOBALS['wp_actions']['woocommerce_api_miraclepay_webhook']));

// -- process_payment: charge + redirect -----------------------------------------

$order = new WC_Order(7, '1250.50');
$GLOBALS['wc_orders'][7] = $order;
$GLOBALS['wp_remote_canned'] = ['status' => 201, 'body' => (string) json_encode(['id' => 'txn_1', 'checkout_url' => '/checkout/txn_1'])];
$result = $gateway->process_payment(7);
check('process_payment succeeds', ($result['result'] ?? null) === 'success');
check('process_payment redirects to the hosted pay URL', ($result['redirect'] ?? null) === 'https://pay.test/checkout/txn_1');
check('process_payment stores the charge id on the order', ($order->meta['_miraclepay_charge_id'] ?? null) === 'txn_1');
$sentBody = json_decode((string) ($GLOBALS['wp_remote_calls'][0]['args']['body'] ?? ''), true);
check('process_payment charge body carries order reference + amount', ($sentBody['reference'] ?? null) === 'wc-order-7'
    && ($sentBody['amount_minor'] ?? null) === 125050);

// -- Webhook handling: paid, idempotent, amount mismatch, bad signature ---------

$ordersByCharge = ['txn_1' => ['id' => 7, 'total_minor' => 125050, 'paid_txn' => null]];
$paidCalls = [];
$failedCalls = [];
$find = static function (string $chargeId) use (&$ordersByCharge): ?array {
    return $ordersByCharge[$chargeId] ?? null;
};
$markPaid = static function ($orderId, string $txn) use (&$paidCalls, &$ordersByCharge): void {
    $paidCalls[] = [$orderId, $txn];
    $ordersByCharge['txn_1']['paid_txn'] = $txn;
};
$markFailed = static function ($orderId, string $reason) use (&$failedCalls): void {
    $failedCalls[] = [$orderId, $reason];
};
$hookSettings = ['webhook_secret' => $secret];

$r = miraclepay_wc_handle_webhook($hookSettings, $payload, ['x-miraclepay-signature' => $v1], $find, $markPaid, $markFailed);
check('valid v1 webhook marks the order paid', $r['status'] === 200 && $r['result'] === 'paid' && count($paidCalls) === 1);

$r = miraclepay_wc_handle_webhook($hookSettings, $payload, ['x-miraclepay-signature' => $v1], $find, $markPaid, $markFailed);
check('second identical webhook is idempotent', $r['status'] === 200 && $r['result'] === 'already processed' && count($paidCalls) === 1);

$mismatchPayload = '{"id":"evt_2","event_type":"payment.completed","payload":{"transaction_id":"txn_1","amount_minor":100,"reference":"wc-order-7"}}';
$ordersByCharge['txn_1']['paid_txn'] = null;
$r = miraclepay_wc_handle_webhook(
    $hookSettings,
    $mismatchPayload,
    ['x-miraclepay-signature' => hash_hmac('sha256', $mismatchPayload, $secret)],
    $find,
    $markPaid,
    $markFailed
);
check('amount mismatch rejected, order not paid', $r['status'] === 422 && count($paidCalls) === 1);

$r = miraclepay_wc_handle_webhook($hookSettings, $payload, ['x-miraclepay-signature' => str_repeat('0', 64)], $find, $markPaid, $markFailed);
check('tampered signature rejected with 401', $r['status'] === 401 && count($paidCalls) === 1);

$v2now = time();
$v2live = 't=' . $v2now . ',v2=' . hash_hmac('sha256', $v2now . '.' . $payload, $secret);
$ordersByCharge['txn_1']['paid_txn'] = null;
$r = miraclepay_wc_handle_webhook($hookSettings, $payload, ['x-miraclepay-signature-v2' => $v2live], $find, $markPaid, $markFailed);
check('valid v2 webhook marks the order paid', $r['status'] === 200 && $r['result'] === 'paid' && count($paidCalls) === 2);

// -- HPOS + Checkout Blocks (v0.0.9 Wave C) ----------------------------------------

check(
    'before_woocommerce_init hook registered',
    !empty($GLOBALS['wp_actions']['before_woocommerce_init'])
);
foreach ($GLOBALS['wp_actions']['before_woocommerce_init'] ?? [] as $callback) {
    $callback();
}
$declared = array_map(static fn ($d) => $d[0], $GLOBALS['wc_compatibility_declarations']);
check('HPOS custom_order_tables declared compatible', in_array('custom_order_tables', $declared, true));
check('cart_checkout_blocks declared compatible', in_array('cart_checkout_blocks', $declared, true));
check(
    'compatibility declarations are affirmative',
    array_reduce(
        $GLOBALS['wc_compatibility_declarations'],
        static fn ($carry, $d) => $carry && $d[2] === true,
        true
    )
);

check(
    'blocks registration hook registered',
    !empty($GLOBALS['wp_actions']['woocommerce_blocks_payment_method_type_registration'])
);
$registry = new class {
    /** @var object[] */
    public array $methods = [];

    public function register($method): void
    {
        $this->methods[] = $method;
    }
};
foreach ($GLOBALS['wp_actions']['woocommerce_blocks_payment_method_type_registration'] ?? [] as $callback) {
    $callback($registry);
}
check('blocks payment method registered', count($registry->methods) === 1);
$blocksMethod = $registry->methods[0] ?? null;

// Unconfigured settings: inactive in the block checkout too.
$GLOBALS['wp_options']['woocommerce_miraclepay_settings'] = ['enabled' => 'yes'];
$blocksMethod->initialize();
check('blocks method inactive when unconfigured', $blocksMethod->is_active() === false);

// Fully configured: active, script handle registered, data is
// title/description/supports only (no credentials to browser).
$GLOBALS['wp_options']['woocommerce_miraclepay_settings'] = [
    'enabled' => 'yes',
    'title' => 'MiraclePay',
    'description' => 'Pay securely with MiraclePay.',
    'api_base_url' => 'https://pay.example.com',
    'api_key' => 'mp_live_secretkey',
    'merchant_id' => 'mch_1',
    'webhook_secret' => 'whsec_secret',
];
$blocksMethod->initialize();
check('blocks method active when configured', $blocksMethod->is_active() === true);
$handles = $blocksMethod->get_payment_method_script_handles();
check('blocks script handle returned', $handles === ['miraclepay-blocks']);
check(
    'blocks script points at assets/js/blocks.js',
    str_ends_with($GLOBALS['wp_registered_scripts']['miraclepay-blocks']['src'] ?? '', 'assets/js/blocks.js')
);
$data = $blocksMethod->get_payment_method_data();
check('blocks data carries title', ($data['title'] ?? '') === 'MiraclePay');
check(
    'blocks data leaks no credentials',
    !str_contains((string) json_encode($data), 'mp_live_secretkey')
        && !str_contains((string) json_encode($data), 'whsec_secret')
);
check(
    'blocks.js registers the miraclepay payment method',
    str_contains((string) file_get_contents(__DIR__ . '/../assets/js/blocks.js'), "name: 'miraclepay'")
);

// -- Summary ----------------------------------------------------------------------

echo "\n{$checks} checks, {$failures} failures\n";
exit($failures === 0 ? 0 : 1);
