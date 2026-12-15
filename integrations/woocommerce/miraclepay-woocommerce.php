<?php

declare(strict_types=1);

/**
 * Plugin Name:       MiraclePay for WooCommerce
 * Plugin URI:        https://github.com/turjaun985123/miraclepay
 * Description:       Accept payments through MiraclePay: checkout creates a charge on the MiraclePay charges façade and redirects the customer to the hosted pay page; signed webhooks (v1 + v2 HMAC) settle the WooCommerce order.
 * Version:           0.0.8-w3
 * Author:            MiraclePay contributors
 * License:           AGPL-3.0
 * Requires PHP:      8.1
 * WC requires at least: 7.0
 * WC tested up to:   9.0
 *
 * HPOS (custom order tables) and Cart/Checkout Blocks
 * compatibility are declared on `before_woocommerce_init`
 * (v0.0.9 Wave C), and the block checkout gets a registered
 * payment method (`assets/js/blocks.js`) driving the same
 * hosted-redirect flow as the classic checkout.
 *
 * Clean-room module written from the public WooCommerce payment
 * gateway conventions and MiraclePay's own API contract
 * (docs/API.md §4.5.1 charges façade, docs/webhooks.md signing).
 * The webhook signature validator mirrors sdk/php's
 * Client::validateWebhookSignature exactly (v1 hex HMAC-SHA256 of
 * the raw body; v2 `t=<unix>,v2=<hex>` over "{t}.{body}" with a
 * 300 s replay window).
 */

if (!defined('ABSPATH')) {
    exit; // No direct access outside WordPress.
}

// ---------------------------------------------------------------------------
// API core (framework-independent, unit-testable)
// ---------------------------------------------------------------------------

/**
 * Build the POST /api/v1/charges payload for an order.
 *
 * @param array{merchant_id: string, gateway: string, amount_minor: int,
 *              currency: string, customer_email?: ?string,
 *              customer_phone?: ?string, reference: string} $input
 * @return array<string, mixed>
 */
function miraclepay_wc_build_charge_payload(array $input): array
{
    $payload = [
        'merchant_id' => (string) $input['merchant_id'],
        'gateway' => (string) $input['gateway'],
        'amount_minor' => (int) $input['amount_minor'],
        'currency' => (string) ($input['currency'] ?? 'BDT'),
        'reference' => (string) $input['reference'],
    ];
    if (!empty($input['customer_email'])) {
        $payload['customer_email'] = (string) $input['customer_email'];
    }
    if (!empty($input['customer_phone'])) {
        $payload['customer_phone'] = (string) $input['customer_phone'];
    }
    return $payload;
}

/** Convert a WooCommerce decimal total ("1250.50") to minor units. */
function miraclepay_wc_amount_to_minor(string $total): int
{
    return (int) round(((float) $total) * 100);
}

/**
 * Create a charge on the charges façade.
 *
 * Transport is injectable for tests; by default WordPress's
 * wp_remote_post is used when available, falling back to cURL.
 *
 * @param array<string, mixed> $settings Gateway settings (api_base_url, api_key).
 * @param array<string, mixed> $payload  From miraclepay_wc_build_charge_payload().
 * @param null|callable(string, string, array, ?string): array{status: int, body: string} $transport
 * @return array<string, mixed> The decoded charge ({id, checkout_url, …}).
 * @throws RuntimeException On transport failure, non-2xx, or a charge without a checkout URL.
 */
function miraclepay_wc_create_charge(array $settings, array $payload, ?callable $transport = null): array
{
    $baseUrl = rtrim((string) ($settings['api_base_url'] ?? ''), '/');
    $apiKey = (string) ($settings['api_key'] ?? '');
    if ($baseUrl === '' || $apiKey === '') {
        throw new RuntimeException('MiraclePay is not configured: API base URL and API key are required.');
    }
    $transport ??= static function (string $method, string $url, array $headers, ?string $body): array {
        if (function_exists('wp_remote_post')) {
            $headerLines = [];
            foreach ($headers as $name => $value) {
                $headerLines[$name] = $value;
            }
            $response = wp_remote_post($url, ['headers' => $headerLines, 'body' => $body ?? '', 'timeout' => 30]);
            if (is_wp_error($response)) {
                throw new RuntimeException('MiraclePay HTTP transport failed: ' . $response->get_error_message());
            }
            return [
                'status' => (int) wp_remote_retrieve_response_code($response),
                'body' => (string) wp_remote_retrieve_body($response),
            ];
        }
        if (!function_exists('curl_init')) {
            throw new RuntimeException('MiraclePay requires wp_remote_post or the cURL extension.');
        }
        $handle = curl_init($url);
        if ($handle === false) {
            throw new RuntimeException('could not initialise cURL');
        }
        $headerLines = [];
        foreach ($headers as $name => $value) {
            $headerLines[] = $name . ': ' . $value;
        }
        curl_setopt_array($handle, [
            CURLOPT_CUSTOMREQUEST => $method,
            CURLOPT_HTTPHEADER => $headerLines,
            CURLOPT_RETURNTRANSFER => true,
            CURLOPT_TIMEOUT => 30,
        ]);
        if ($body !== null) {
            curl_setopt($handle, CURLOPT_POSTFIELDS, $body);
        }
        $result = curl_exec($handle);
        if ($result === false) {
            $error = curl_error($handle);
            curl_close($handle);
            throw new RuntimeException('MiraclePay HTTP transport failed: ' . $error);
        }
        $status = (int) curl_getinfo($handle, CURLINFO_RESPONSE_CODE);
        curl_close($handle);
        return ['status' => $status, 'body' => (string) $result];
    };

    $response = $transport('POST', $baseUrl . '/api/v1/charges', [
        'accept' => 'application/json',
        'content-type' => 'application/json',
        'authorization' => 'Bearer ' . $apiKey,
    ], (string) json_encode($payload));

    $status = (int) ($response['status'] ?? 0);
    $decoded = json_decode((string) ($response['body'] ?? ''), true);
    if ($status < 200 || $status >= 300 || !is_array($decoded)) {
        $message = is_array($decoded) && isset($decoded['error']['message'])
            ? (string) $decoded['error']['message']
            : 'HTTP ' . $status;
        throw new RuntimeException('MiraclePay charge creation failed: ' . $message);
    }
    if (empty($decoded['checkout_url']) || empty($decoded['id'])) {
        throw new RuntimeException('MiraclePay charge response is missing id/checkout_url.');
    }
    return $decoded;
}

/**
 * Resolve the hosted pay URL for a charge: the façade returns a
 * platform-relative checkout_url ("/checkout/{id}"), so prefix the
 * configured API base URL unless it is already absolute.
 *
 * @param array<string, mixed> $charge
 */
function miraclepay_wc_checkout_url(array $settings, array $charge): string
{
    $url = (string) $charge['checkout_url'];
    if (str_starts_with($url, 'http://') || str_starts_with($url, 'https://')) {
        return $url;
    }
    return rtrim((string) ($settings['api_base_url'] ?? ''), '/') . '/' . ltrim($url, '/');
}

/**
 * Verify a MiraclePay webhook signature against the RAW body.
 * Mirrors sdk/php Client::validateWebhookSignature exactly:
 * v1 = hex HMAC-SHA256 of the body; v2 = header value containing
 * "v2=" is parsed as t=<unix>,v2=<hex> over "{t}.{body}" with a
 * replay tolerance (default 300 s).
 */
function miraclepay_wc_validate_webhook_signature(
    string $secret,
    string $payload,
    string $signatureHeader,
    int $toleranceSeconds = 300,
    ?int $now = null,
): bool {
    if (str_contains($signatureHeader, 'v2=')) {
        $now ??= time();
        $timestamp = null;
        $signature = null;
        foreach (explode(',', $signatureHeader) as $part) {
            $part = trim($part);
            if (str_starts_with($part, 't=')) {
                $timestamp = (int) substr($part, 2);
            } elseif (str_starts_with($part, 'v2=')) {
                $signature = substr($part, 3);
            }
        }
        if ($timestamp === null || $signature === null || $signature === '') {
            return false;
        }
        if (abs($now - $timestamp) > $toleranceSeconds) {
            return false;
        }
        $expected = hash_hmac('sha256', $timestamp . '.' . $payload, $secret);
        return hash_equals($expected, strtolower($signature));
    }
    $expected = hash_hmac('sha256', $payload, $secret);
    return hash_equals($expected, strtolower(trim($signatureHeader)));
}

/**
 * Pick the signature header value to verify: prefer the v2 header
 * (x-miraclepay-signature-v2), fall back to v1
 * (x-miraclepay-signature). Header names are matched
 * case-insensitively; $headers is a name => value map.
 *
 * @param array<string, string> $headers
 */
function miraclepay_wc_signature_header(array $headers): string
{
    $v1 = '';
    $v2 = '';
    foreach ($headers as $name => $value) {
        $lower = strtolower((string) $name);
        if ($lower === 'x-miraclepay-signature-v2') {
            $v2 = (string) $value;
        } elseif ($lower === 'x-miraclepay-signature') {
            $v1 = (string) $value;
        }
    }
    return $v2 !== '' ? $v2 : $v1;
}

/**
 * Handle one webhook delivery end to end (pure logic; the gateway
 * class wires real WooCommerce order access into the callables).
 *
 * @param array<string, mixed> $settings Gateway settings (webhook_secret).
 * @param array<string, string> $headers Request headers.
 * @param callable(string): ?array{id: int|string, total_minor: int, paid_txn: ?string} $findOrderByChargeId
 *        Resolve the WC order that a charge/transaction id belongs to.
 * @param callable(int|string, string): void $markPaid   (order id, transaction id)
 * @param callable(int|string, string): void $markFailed (order id, reason)
 * @return array{status: int, result: string}
 */
function miraclepay_wc_handle_webhook(
    array $settings,
    string $rawBody,
    array $headers,
    callable $findOrderByChargeId,
    callable $markPaid,
    callable $markFailed,
): array {
    $secret = (string) ($settings['webhook_secret'] ?? '');
    if ($secret === '') {
        return ['status' => 500, 'result' => 'webhook secret not configured'];
    }
    $signature = miraclepay_wc_signature_header($headers);
    if ($signature === '' || !miraclepay_wc_validate_webhook_signature($secret, $rawBody, $signature)) {
        return ['status' => 401, 'result' => 'invalid signature'];
    }
    $event = json_decode($rawBody, true);
    if (!is_array($event) || !isset($event['payload']) || !is_array($event['payload'])) {
        return ['status' => 400, 'result' => 'malformed event'];
    }
    $payload = $event['payload'];
    $transactionId = (string) ($payload['transaction_id'] ?? '');
    if ($transactionId === '') {
        return ['status' => 400, 'result' => 'event has no transaction_id'];
    }
    $order = $findOrderByChargeId($transactionId);
    if ($order === null) {
        return ['status' => 404, 'result' => 'no order for charge'];
    }
    $eventType = (string) ($event['event_type'] ?? '');

    if ($eventType === 'payment.completed') {
        // Amount must match the order total exactly — a signed but
        // under-paid delivery never settles an order.
        $paidMinor = isset($payload['amount_minor']) ? (int) $payload['amount_minor'] : null;
        if ($paidMinor === null || $paidMinor !== (int) $order['total_minor']) {
            return ['status' => 422, 'result' => 'amount mismatch'];
        }
        // Idempotent: a redelivery for an already-paid order is a no-op.
        if (($order['paid_txn'] ?? null) === $transactionId) {
            return ['status' => 200, 'result' => 'already processed'];
        }
        $markPaid($order['id'], $transactionId);
        return ['status' => 200, 'result' => 'paid'];
    }
    if ($eventType === 'payment.failed') {
        if (($order['paid_txn'] ?? null) === $transactionId) {
            return ['status' => 200, 'result' => 'already processed'];
        }
        $markFailed($order['id'], 'MiraclePay reported the payment as failed.');
        return ['status' => 200, 'result' => 'failed marked'];
    }
    // Any other event type is acknowledged and ignored.
    return ['status' => 200, 'result' => 'ignored'];
}

// ---------------------------------------------------------------------------
// WooCommerce gateway class
// ---------------------------------------------------------------------------

if (class_exists('WC_Payment_Gateway')) {

    class WC_Gateway_MiraclePay extends WC_Payment_Gateway
    {
        public function __construct()
        {
            $this->id = 'miraclepay';
            $this->method_title = 'MiraclePay';
            $this->method_description = 'Accept payments via MiraclePay hosted checkout (charges façade).';
            $this->has_fields = false;
            $this->supports = ['products'];

            $this->init_form_fields();
            $this->init_settings();

            $this->title = (string) $this->get_option('title', 'MiraclePay');
            $this->description = (string) $this->get_option('description', 'Pay securely with MiraclePay.');
            $this->enabled = (string) $this->get_option('enabled', 'no');

            add_action('woocommerce_update_options_payment_gateways_' . $this->id, [$this, 'process_admin_options']);
            // Webhook/IPN endpoint: /wc-api/miraclepay_webhook/
            add_action('woocommerce_api_miraclepay_webhook', [$this, 'webhook_handler']);
            // Customer return from the hosted pay page.
            add_action('woocommerce_api_miraclepay_return', [$this, 'return_handler']);
        }

        /** @return array<string, array<string, mixed>> */
        public function init_form_fields(): array
        {
            $this->form_fields = [
                'enabled' => [
                    'title' => 'Enable/Disable',
                    'type' => 'checkbox',
                    'label' => 'Enable MiraclePay',
                    'default' => 'no',
                ],
                'title' => [
                    'title' => 'Title',
                    'type' => 'text',
                    'default' => 'MiraclePay',
                ],
                'description' => [
                    'title' => 'Description',
                    'type' => 'text',
                    'default' => 'Pay securely with MiraclePay.',
                ],
                'api_base_url' => [
                    'title' => 'API base URL',
                    'type' => 'text',
                    'description' => 'Base URL of your MiraclePay instance, e.g. https://pay.example.com',
                    'default' => '',
                ],
                'api_key' => [
                    'title' => 'API key',
                    'type' => 'password',
                    'description' => 'Merchant API key (mp_live_… / mp_test_…) with the payments_write scope.',
                    'default' => '',
                ],
                'merchant_id' => [
                    'title' => 'Merchant ID',
                    'type' => 'text',
                    'description' => 'The MiraclePay merchant the charges are collected for.',
                    'default' => '',
                ],
                'gateway' => [
                    'title' => 'Gateway',
                    'type' => 'text',
                    'description' => 'Gateway identifier used when creating the charge, e.g. bkash.',
                    'default' => 'bkash',
                ],
                'webhook_secret' => [
                    'title' => 'Webhook secret',
                    'type' => 'password',
                    'description' => 'Secret of the MiraclePay webhook endpoint that points at this store (whsec_…).',
                    'default' => '',
                ],
                'test_mode' => [
                    'title' => 'Test mode',
                    'type' => 'checkbox',
                    'label' => 'Use test credentials (mp_test_ keys, sandbox instance)',
                    'default' => 'no',
                ],
            ];
            return $this->form_fields;
        }

        /** True only when every credential the flow needs is present. */
        public function miraclepay_configured(): bool
        {
            return (string) $this->get_option('api_base_url', '') !== ''
                && (string) $this->get_option('api_key', '') !== ''
                && (string) $this->get_option('merchant_id', '') !== ''
                && (string) $this->get_option('webhook_secret', '') !== '';
        }

        public function is_available(): bool
        {
            // No credentials → unavailable at checkout, never a fake success.
            return $this->enabled === 'yes' && $this->miraclepay_configured();
        }

        public function admin_options(): void
        {
            if (!$this->miraclepay_configured()) {
                echo '<div class="notice notice-error"><p>'
                    . 'MiraclePay is not fully configured: API base URL, API key, merchant ID and webhook secret are all required before the gateway can take payments.'
                    . '</p></div>';
            }
            parent::admin_options();
        }

        /**
         * Checkout: create the charge and redirect the customer to
         * the hosted pay URL returned by the API.
         *
         * @return array{result: string, redirect?: string}
         */
        public function process_payment($order_id): array
        {
            $order = wc_get_order($order_id);
            if ($order === false || $order === null) {
                wc_add_notice('MiraclePay: order not found.', 'error');
                return ['result' => 'failure'];
            }
            if (!$this->miraclepay_configured()) {
                wc_add_notice('MiraclePay is not configured. Please contact the store owner.', 'error');
                return ['result' => 'failure'];
            }
            $settings = [
                'api_base_url' => (string) $this->get_option('api_base_url', ''),
                'api_key' => (string) $this->get_option('api_key', ''),
            ];
            $payload = miraclepay_wc_build_charge_payload([
                'merchant_id' => (string) $this->get_option('merchant_id', ''),
                'gateway' => (string) $this->get_option('gateway', 'bkash'),
                'amount_minor' => miraclepay_wc_amount_to_minor((string) $order->get_total()),
                'currency' => (string) $order->get_currency(),
                'customer_email' => (string) $order->get_billing_email(),
                'customer_phone' => (string) $order->get_billing_phone(),
                'reference' => 'wc-order-' . $order->get_id(),
            ]);
            try {
                $charge = miraclepay_wc_create_charge($settings, $payload);
            } catch (RuntimeException $e) {
                wc_add_notice('MiraclePay payment could not be started: ' . $e->getMessage(), 'error');
                $order->add_order_note('MiraclePay charge creation failed: ' . $e->getMessage());
                return ['result' => 'failure'];
            }
            $order->update_meta_data('_miraclepay_charge_id', (string) $charge['id']);
            $order->add_order_note('MiraclePay charge created: ' . (string) $charge['id']);
            $order->save();
            return [
                'result' => 'success',
                'redirect' => miraclepay_wc_checkout_url($settings, $charge),
            ];
        }

        /** Customer return handler: send them to the order-received page. */
        public function return_handler(): void
        {
            $orderId = isset($_GET['order_id']) ? (int) $_GET['order_id'] : 0;
            $order = $orderId > 0 ? wc_get_order($orderId) : null;
            if ($order) {
                wp_safe_redirect($this->get_return_url($order));
            } else {
                wp_safe_redirect(wc_get_page_permalink('shop'));
            }
            exit;
        }

        /** Webhook/IPN endpoint (WC API callback): /wc-api/miraclepay_webhook/ */
        public function webhook_handler(): void
        {
            $rawBody = (string) file_get_contents('php://input');
            $headers = function_exists('getallheaders') ? (array) getallheaders() : [];
            $settings = ['webhook_secret' => (string) $this->get_option('webhook_secret', '')];

            $findOrder = static function (string $chargeId): ?array {
                $query = new WC_Order_Query([
                    'meta_key' => '_miraclepay_charge_id',
                    'meta_value' => $chargeId,
                    'limit' => 1,
                ]);
                $orders = $query->get_orders();
                if (!is_array($orders) || $orders === []) {
                    return null;
                }
                $order = $orders[0];
                return [
                    'id' => $order->get_id(),
                    'total_minor' => miraclepay_wc_amount_to_minor((string) $order->get_total()),
                    'paid_txn' => ($order->get_meta('_miraclepay_paid_txn') ?: null),
                ];
            };
            $markPaid = static function ($orderId, string $transactionId): void {
                $order = wc_get_order($orderId);
                if ($order) {
                    $order->payment_complete($transactionId);
                    $order->update_meta_data('_miraclepay_paid_txn', $transactionId);
                    $order->save();
                }
            };
            $markFailed = static function ($orderId, string $reason): void {
                $order = wc_get_order($orderId);
                if ($order) {
                    $order->update_status('failed', $reason);
                }
            };

            $result = miraclepay_wc_handle_webhook($settings, $rawBody, $headers, $findOrder, $markPaid, $markFailed);
            status_header($result['status']);
            echo esc_html($result['result']);
            exit;
        }
    }
}

// ---------------------------------------------------------------------------
// Registration (standard WooCommerce filters)
// ---------------------------------------------------------------------------

function miraclepay_wc_register_gateway(array $gateways): array
{
    $gateways[] = 'WC_Gateway_MiraclePay';
    return $gateways;
}

function miraclepay_wc_init(): void
{
    if (!class_exists('WC_Payment_Gateway')) {
        return; // WooCommerce not active.
    }
    add_filter('woocommerce_payment_gateways', 'miraclepay_wc_register_gateway');
}

if (function_exists('add_action')) {
    add_action('plugins_loaded', 'miraclepay_wc_init');
}

// ---------------------------------------------------------------------------
// HPOS + Cart/Checkout Blocks compatibility (v0.0.9 Wave C)
// ---------------------------------------------------------------------------

/**
 * Declare compatibility with WooCommerce's HPOS custom order
 * tables and the Cart/Checkout Blocks. The gateway only touches
 * orders through the WooCommerce CRUD API (`wc_get_order`,
 * `WC_Order_Query`, order meta via `update_meta_data`/`get_meta`),
 * never post meta directly, so HPOS storage is safe; the block
 * checkout is served by the payment-method registration below.
 *
 * Runs on `before_woocommerce_init`, the documented point for
 * `FeaturesUtil::declare_compatibility()`. Guarded so older
 * WooCommerce versions without FeaturesUtil simply skip it.
 */
function miraclepay_wc_declare_compatibility(): void
{
    $featuresUtil = 'Automattic\WooCommerce\Utilities\FeaturesUtil';
    if (!class_exists($featuresUtil)) {
        return;
    }
    $featuresUtil::declare_compatibility('custom_order_tables', __FILE__, true);
    $featuresUtil::declare_compatibility('cart_checkout_blocks', __FILE__, true);
}

if (function_exists('add_action')) {
    add_action('before_woocommerce_init', 'miraclepay_wc_declare_compatibility');
}

// ---------------------------------------------------------------------------
// Checkout Blocks payment method (v0.0.9 Wave C)
// ---------------------------------------------------------------------------

if (class_exists('Automattic\WooCommerce\Blocks\Payments\Integrations\AbstractPaymentMethodType')) {

    /**
     * Block-checkout payment method for MiraclePay. It collects
     * no fields in the block: placing the order runs the classic
     * gateway's `process_payment()`, which creates the charge and
     * redirects to the hosted pay page; the signed webhook
     * settles the order. Settings are read from the classic
     * gateway's option row so both checkouts share one config.
     */
    class WC_MiraclePay_Blocks_Payment_Method extends \Automattic\WooCommerce\Blocks\Payments\Integrations\AbstractPaymentMethodType
    {
        /** @var string Payment method name (matches the classic gateway id). */
        protected $name = 'miraclepay';

        /** Load the classic gateway settings row. */
        public function initialize(): void
        {
            $this->settings = get_option('woocommerce_miraclepay_settings', []);
            if (!is_array($this->settings)) {
                $this->settings = [];
            }
        }

        /** Active only when enabled AND fully configured — the
         *  same rule as the classic gateway's `is_available()`. */
        public function is_active(): bool
        {
            return ($this->settings['enabled'] ?? 'no') === 'yes'
                && (string) ($this->settings['api_base_url'] ?? '') !== ''
                && (string) ($this->settings['api_key'] ?? '') !== ''
                && (string) ($this->settings['merchant_id'] ?? '') !== ''
                && (string) ($this->settings['webhook_secret'] ?? '') !== '';
        }

        /**
         * Register + return the block script handle.
         *
         * @return string[]
         */
        public function get_payment_method_script_handles(): array
        {
            wp_register_script(
                'miraclepay-blocks',
                plugins_url('assets/js/blocks.js', __FILE__),
                ['wc-blocks-registry', 'wc-settings', 'wp-element'],
                '0.0.8-w3',
                true
            );
            return ['miraclepay-blocks'];
        }

        /**
         * Data exposed to the block script. Title/description/
         * supports only — credentials never cross to the browser.
         *
         * @return array<string, mixed>
         */
        public function get_payment_method_data(): array
        {
            return [
                'title' => (string) ($this->settings['title'] ?? 'MiraclePay'),
                'description' => (string) ($this->settings['description'] ?? 'Pay securely with MiraclePay.'),
                'supports' => ['products'],
            ];
        }
    }
}

/** Register the block payment method with WooCommerce Blocks. */
function miraclepay_wc_register_blocks_payment_method($registry): void
{
    if (class_exists('WC_MiraclePay_Blocks_Payment_Method')) {
        $registry->register(new WC_MiraclePay_Blocks_Payment_Method());
    }
}

if (function_exists('add_action')) {
    add_action(
        'woocommerce_blocks_payment_method_type_registration',
        'miraclepay_wc_register_blocks_payment_method'
    );
}
