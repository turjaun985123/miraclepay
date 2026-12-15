<?php

declare(strict_types=1);

/**
 * Minimal WordPress / WooCommerce stubs for unit-testing the
 * MiraclePay gateway without a WordPress install. Only the
 * functions and classes the plugin actually uses are stubbed.
 */

if (!defined('ABSPATH')) {
    define('ABSPATH', __DIR__ . '/');
}

$GLOBALS['wp_actions'] = [];
$GLOBALS['wp_filters'] = [];
$GLOBALS['wc_orders'] = [];        // id => WC_Order
$GLOBALS['wc_notices'] = [];
$GLOBALS['wc_test_settings'] = []; // gateway settings for init_settings()
$GLOBALS['wp_remote_calls'] = [];
$GLOBALS['wp_remote_canned'] = ['status' => 201, 'body' => '{}'];

function add_action(string $hook, $callback): void
{
    $GLOBALS['wp_actions'][$hook][] = $callback;
}

function add_filter(string $hook, $callback): void
{
    $GLOBALS['wp_filters'][$hook][] = $callback;
}

function apply_filters(string $hook, $value)
{
    foreach ($GLOBALS['wp_filters'][$hook] ?? [] as $callback) {
        $value = $callback($value);
    }
    return $value;
}

function is_wp_error($thing): bool
{
    return $thing instanceof WP_Error;
}

class WP_Error
{
    public function __construct(private string $message = '')
    {
    }

    public function get_error_message(): string
    {
        return $this->message;
    }
}

/** Canned wp_remote_post: records the call, replays $GLOBALS['wp_remote_canned']. */
function wp_remote_post(string $url, array $args): array
{
    $GLOBALS['wp_remote_calls'][] = ['url' => $url, 'args' => $args];
    return $GLOBALS['wp_remote_canned'];
}

function wp_remote_retrieve_response_code(array $response): int
{
    return (int) $response['status'];
}

function wp_remote_retrieve_body(array $response): string
{
    return (string) $response['body'];
}

function wp_safe_redirect(string $url): void
{
    $GLOBALS['wp_redirect'] = $url;
}

function wc_get_page_permalink(string $page): string
{
    return 'https://store.test/shop/';
}

function wc_add_notice(string $message, string $type = 'success'): void
{
    $GLOBALS['wc_notices'][] = ['message' => $message, 'type' => $type];
}

function status_header(int $code): void
{
    $GLOBALS['wp_status_header'] = $code;
}

function esc_html(string $text): string
{
    return htmlspecialchars($text, ENT_QUOTES, 'UTF-8');
}

function wc_get_order($id)
{
    return $GLOBALS['wc_orders'][(int) $id] ?? false;
}

class WC_Order
{
    /** @var array<string, string> */
    public array $meta = [];
    /** @var string[] */
    public array $notes = [];
    public ?string $paidWithTxn = null;
    public string $status = 'pending';

    public function __construct(
        private int $id,
        private string $total,
        private string $currency = 'BDT',
        private string $email = 'buyer@example.com',
        private string $phone = '01712345678',
    ) {
    }

    public function get_id(): int
    {
        return $this->id;
    }

    public function get_total(): string
    {
        return $this->total;
    }

    public function get_currency(): string
    {
        return $this->currency;
    }

    public function get_billing_email(): string
    {
        return $this->email;
    }

    public function get_billing_phone(): string
    {
        return $this->phone;
    }

    public function update_meta_data(string $key, $value): void
    {
        $this->meta[$key] = (string) $value;
    }

    public function get_meta(string $key): string
    {
        return $this->meta[$key] ?? '';
    }

    public function add_order_note(string $note): void
    {
        $this->notes[] = $note;
    }

    public function save(): void
    {
    }

    public function payment_complete(string $transactionId = ''): void
    {
        $this->paidWithTxn = $transactionId;
        $this->status = 'processing';
    }

    public function update_status(string $status, string $note = ''): void
    {
        $this->status = $status;
        if ($note !== '') {
            $this->notes[] = $note;
        }
    }
}

class WC_Order_Query
{
    public function __construct(private array $args)
    {
    }

    /** @return WC_Order[] */
    public function get_orders(): array
    {
        $key = (string) ($this->args['meta_key'] ?? '');
        $value = (string) ($this->args['meta_value'] ?? '');
        $found = [];
        foreach ($GLOBALS['wc_orders'] as $order) {
            if (($order->meta[$key] ?? null) === $value) {
                $found[] = $order;
            }
        }
        return $found;
    }
}

class WC_Payment_Gateway
{
    public string $id = '';
    public string $method_title = '';
    public string $method_description = '';
    public bool $has_fields = false;
    /** @var string[] */
    public array $supports = [];
    /** @var array<string, mixed> */
    public array $form_fields = [];
    /** @var array<string, mixed> */
    public array $settings = [];
    public string $title = '';
    public string $description = '';
    public string $enabled = 'no';

    public function init_settings(): void
    {
        $this->settings = $GLOBALS['wc_test_settings'];
    }

    public function get_option(string $key, $default = '')
    {
        return $this->settings[$key] ?? $default;
    }

    public function process_admin_options(): void
    {
    }

    public function admin_options(): void
    {
        echo '<div class="gateway-settings"></div>';
    }

    public function get_return_url($order = null): string
    {
        return 'https://store.test/checkout/order-received/' . ($order ? $order->get_id() : '');
    }
}

// ---------------------------------------------------------------------------
// HPOS / Blocks stubs (v0.0.9 Wave C)
// ---------------------------------------------------------------------------

$GLOBALS['wc_compatibility_declarations'] = []; // [feature, file, compatible]
$GLOBALS['wp_options'] = [];                    // option name => value
$GLOBALS['wp_registered_scripts'] = [];         // handle => [src, deps, version]

function get_option(string $name, $default = false)
{
    return $GLOBALS['wp_options'][$name] ?? $default;
}

function plugins_url(string $path, string $file): string
{
    return 'https://store.test/wp-content/plugins/miraclepay-woocommerce/' . $path;
}

function wp_register_script(string $handle, string $src, array $deps = [], $version = false, bool $inFooter = false): void
{
    $GLOBALS['wp_registered_scripts'][$handle] = [
        'src' => $src,
        'deps' => $deps,
        'version' => $version,
        'in_footer' => $inFooter,
    ];
}
