<?php

declare(strict_types=1);

/**
 * MiraclePay payment gateway module for WHMCS.
 *
 * Clean-room module written from the public WHMCS gateway-module
 * conventions and MiraclePay's own API contract (docs/API.md
 * §4.5.1 charges façade, docs/webhooks.md signing).
 *
 * Flow: miraclepay_link() builds an invoice payment form whose
 * server-side step creates a charge on the charges façade and
 * redirects the client to the hosted pay URL; the callback file
 * (modules/gateways/callback/miraclepay.php) validates the signed
 * webhook and applies the payment through WHMCS's own functions.
 *
 * The signature validator mirrors sdk/php's
 * Client::validateWebhookSignature exactly (v1 hex HMAC-SHA256 of
 * the raw body; v2 `t=<unix>,v2=<hex>` over "{t}.{body}" with a
 * 300 s replay window).
 */

if (!defined('WHMCS')) {
    die('This file cannot be accessed directly');
}

// ---------------------------------------------------------------------------
// Module definition (WHMCS convention)
// ---------------------------------------------------------------------------

/**
 * WHMCS gateway config fields.
 *
 * @return array<string, array<string, mixed>>
 */
function miraclepay_config(): array
{
    return [
        'FriendlyName' => [
            'Type' => 'System',
            'Value' => 'MiraclePay',
        ],
        'api_base_url' => [
            'FriendlyName' => 'API Base URL',
            'Type' => 'text',
            'Size' => '50',
            'Default' => '',
            'Description' => 'Base URL of your MiraclePay instance, e.g. https://pay.example.com',
        ],
        'api_key' => [
            'FriendlyName' => 'API Key',
            'Type' => 'password',
            'Size' => '50',
            'Default' => '',
            'Description' => 'Merchant API key (mp_live_… / mp_test_…) with the payments_write scope.',
        ],
        'merchant_id' => [
            'FriendlyName' => 'Merchant ID',
            'Type' => 'text',
            'Size' => '36',
            'Default' => '',
            'Description' => 'The MiraclePay merchant the charges are collected for.',
        ],
        'gateway' => [
            'FriendlyName' => 'Gateway',
            'Type' => 'text',
            'Size' => '25',
            'Default' => 'bkash',
            'Description' => 'Gateway identifier used when creating the charge, e.g. bkash.',
        ],
        'webhook_secret' => [
            'FriendlyName' => 'Webhook Secret',
            'Type' => 'password',
            'Size' => '50',
            'Default' => '',
            'Description' => 'Secret of the MiraclePay webhook endpoint that points at the callback URL (whsec_…).',
        ],
        'test_mode' => [
            'FriendlyName' => 'Test Mode',
            'Type' => 'yesno',
            'Description' => 'Tick to use test credentials (mp_test_ keys on a sandbox instance).',
        ],
    ];
}

/** True only when every credential the flow needs is present. */
function miraclepay_whmcs_configured(array $params): bool
{
    return (string) ($params['api_base_url'] ?? '') !== ''
        && (string) ($params['api_key'] ?? '') !== ''
        && (string) ($params['merchant_id'] ?? '') !== ''
        && (string) ($params['webhook_secret'] ?? '') !== '';
}

// ---------------------------------------------------------------------------
// API core (framework-independent, unit-testable)
// ---------------------------------------------------------------------------

/** Convert a WHMCS decimal amount ("1250.50") to minor units. */
function miraclepay_whmcs_amount_to_minor(string $amount): int
{
    return (int) round(((float) $amount) * 100);
}

/** Convert minor units back to a WHMCS decimal string. */
function miraclepay_whmcs_minor_to_amount(int $minor): string
{
    return number_format($minor / 100, 2, '.', '');
}

/**
 * Build the POST /api/v1/charges payload for a WHMCS invoice.
 *
 * @param array<string, mixed> $params WHMCS gateway params.
 * @return array<string, mixed>
 */
function miraclepay_whmcs_build_charge_payload(array $params): array
{
    $payload = [
        'merchant_id' => (string) $params['merchant_id'],
        'gateway' => (string) ($params['gateway'] ?? 'bkash'),
        'amount_minor' => miraclepay_whmcs_amount_to_minor((string) $params['amount']),
        'currency' => (string) ($params['currency'] ?? 'BDT'),
        // The callback recovers the invoice id from this reference.
        'reference' => 'whmcs-invoice-' . (string) $params['invoiceid'],
    ];
    $email = (string) ($params['clientdetails']['email'] ?? '');
    if ($email !== '') {
        $payload['customer_email'] = $email;
    }
    $phone = (string) ($params['clientdetails']['phonenumber'] ?? '');
    if ($phone !== '') {
        $payload['customer_phone'] = $phone;
    }
    return $payload;
}

/**
 * Create a charge on the charges façade.
 *
 * Transport is injectable for tests; cURL is used by default.
 *
 * @param array<string, mixed> $params Gateway params (api_base_url, api_key).
 * @param array<string, mixed> $payload From miraclepay_whmcs_build_charge_payload().
 * @param null|callable(string, string, array, ?string): array{status: int, body: string} $transport
 * @return array<string, mixed> The decoded charge ({id, checkout_url, …}).
 * @throws RuntimeException On transport failure, non-2xx, or a charge without a checkout URL.
 */
function miraclepay_whmcs_create_charge(array $params, array $payload, ?callable $transport = null): array
{
    $baseUrl = rtrim((string) ($params['api_base_url'] ?? ''), '/');
    $apiKey = (string) ($params['api_key'] ?? '');
    if ($baseUrl === '' || $apiKey === '') {
        throw new RuntimeException('MiraclePay is not configured: API base URL and API key are required.');
    }
    $transport ??= static function (string $method, string $url, array $headers, ?string $body): array {
        if (!function_exists('curl_init')) {
            throw new RuntimeException('MiraclePay requires the cURL extension.');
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
 * @param array<string, mixed> $params
 * @param array<string, mixed> $charge
 */
function miraclepay_whmcs_checkout_url(array $params, array $charge): string
{
    $url = (string) $charge['checkout_url'];
    if (str_starts_with($url, 'http://') || str_starts_with($url, 'https://')) {
        return $url;
    }
    return rtrim((string) ($params['api_base_url'] ?? ''), '/') . '/' . ltrim($url, '/');
}

/**
 * Verify a MiraclePay webhook signature against the RAW body.
 * Mirrors sdk/php Client::validateWebhookSignature exactly.
 */
function miraclepay_whmcs_validate_webhook_signature(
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
 * (x-miraclepay-signature-v2), fall back to v1. Header names are
 * matched case-insensitively.
 *
 * @param array<string, string> $headers
 */
function miraclepay_whmcs_signature_header(array $headers): string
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
 * Handle one callback delivery end to end (pure logic; the
 * callback file wires the real WHMCS functions into the deps).
 *
 * @param array<string, mixed> $params Gateway params (webhook_secret).
 * @param array<string, string> $headers Request headers.
 * @param array{find_invoice: callable(int): ?array{id: int, total_minor: int},
 *              trans_seen: callable(string): bool,
 *              apply_payment: callable(int, string, string): void,
 *              log: callable(string, string): void} $deps
 * @return array{status: int, result: string}
 */
function miraclepay_whmcs_handle_callback(array $params, string $rawBody, array $headers, array $deps): array
{
    $log = $deps['log'];
    $secret = (string) ($params['webhook_secret'] ?? '');
    if ($secret === '') {
        $log('Not Configured', 'webhook secret missing');
        return ['status' => 500, 'result' => 'webhook secret not configured'];
    }
    $signature = miraclepay_whmcs_signature_header($headers);
    if ($signature === '' || !miraclepay_whmcs_validate_webhook_signature($secret, $rawBody, $signature)) {
        $log('Invalid Signature', 'signature validation failed');
        return ['status' => 401, 'result' => 'invalid signature'];
    }
    $event = json_decode($rawBody, true);
    if (!is_array($event) || !isset($event['payload']) || !is_array($event['payload'])) {
        $log('Malformed Event', 'event JSON has no payload object');
        return ['status' => 400, 'result' => 'malformed event'];
    }
    $payload = $event['payload'];
    $eventType = (string) ($event['event_type'] ?? '');
    if ($eventType !== 'payment.completed') {
        // Acknowledged, nothing to apply.
        return ['status' => 200, 'result' => 'ignored'];
    }
    $transactionId = (string) ($payload['transaction_id'] ?? '');
    $reference = (string) ($payload['reference'] ?? '');
    if ($transactionId === '' || !preg_match('/^whmcs-invoice-(\d+)$/', $reference, $m)) {
        $log('Malformed Event', 'missing transaction_id or whmcs reference');
        return ['status' => 400, 'result' => 'malformed event'];
    }
    $invoiceId = (int) $m[1];
    $invoice = ($deps['find_invoice'])($invoiceId);
    if ($invoice === null) {
        $log('Invalid Invoice ID', 'invoice ' . $invoiceId . ' not found');
        return ['status' => 404, 'result' => 'invoice not found'];
    }
    // Amount must match the invoice total exactly.
    $paidMinor = isset($payload['amount_minor']) ? (int) $payload['amount_minor'] : null;
    if ($paidMinor === null || $paidMinor !== (int) $invoice['total_minor']) {
        $log('Amount Mismatch', 'paid ' . var_export($paidMinor, true) . ' vs invoice total ' . $invoice['total_minor']);
        return ['status' => 422, 'result' => 'amount mismatch'];
    }
    // Idempotent: WHMCS transaction ids are unique — a redelivery
    // of the same charge is acknowledged without double-applying.
    if (($deps['trans_seen'])($transactionId)) {
        $log('Duplicate Transaction', $transactionId);
        return ['status' => 200, 'result' => 'already processed'];
    }
    ($deps['apply_payment'])($invoiceId, $transactionId, miraclepay_whmcs_minor_to_amount($paidMinor));
    $log('Successful', 'invoice ' . $invoiceId . ' paid by ' . $transactionId);
    return ['status' => 200, 'result' => 'paid'];
}

// ---------------------------------------------------------------------------
// Invoice payment form (WHMCS convention)
// ---------------------------------------------------------------------------

/**
 * WHMCS calls this to render the payment button/form on the
 * invoice. The form posts back to this same page flow via the
 * `miraclepay_start` marker; to keep the module self-contained the
 * charge is created here server-side when the client clicks Pay —
 * implemented as a small self-posting form handled at the top of
 * the client-area request by WHMCS's gateway invocation. Because
 * WHMCS renders the link output directly, we create the charge
 * lazily through a redirect endpoint encoded in the form action:
 * the form simply links to the hosted flow starter below.
 *
 * @param array<string, mixed> $params WHMCS gateway params.
 */
function miraclepay_link(array $params): string
{
    if (!miraclepay_whmcs_configured($params)) {
        // Never fake success: an unconfigured gateway shows a clear
        // unavailable message instead of a payment button.
        return '<p class="text-danger">MiraclePay is currently unavailable. Please contact support.</p>';
    }
    // Link output is rendered on every invoice view, so the charge
    // must NOT be created here. The form posts to this module's
    // callback file with ?start=1, which creates the charge
    // server-side (miraclepay_whmcs_start_payment()) and redirects
    // the client to the hosted pay URL.
    $systemUrl = (string) ($params['systemurl'] ?? '');
    $invoiceId = (int) ($params['invoiceid'] ?? 0);
    $action = $systemUrl . 'modules/gateways/callback/miraclepay.php?start=1&invoiceid=' . $invoiceId;
    $langPayNow = (string) ($params['langpaynow'] ?? 'Pay Now');
    return '<form method="POST" action="' . htmlspecialchars($action, ENT_QUOTES, 'UTF-8') . '">'
        . '<input type="submit" class="btn btn-primary" value="' . htmlspecialchars($langPayNow, ENT_QUOTES, 'UTF-8') . '" />'
        . '</form>';
}

/**
 * Starter step (invoked by the callback file with ?start=1):
 * create the charge for the invoice and return the hosted pay URL
 * to redirect the client to.
 *
 * @param array<string, mixed> $params Gateway params for the invoice.
 * @param null|callable(string, string, array, ?string): array{status: int, body: string} $transport
 */
function miraclepay_whmcs_start_payment(array $params, ?callable $transport = null): string
{
    if (!miraclepay_whmcs_configured($params)) {
        throw new RuntimeException('MiraclePay is not configured.');
    }
    $payload = miraclepay_whmcs_build_charge_payload($params);
    $charge = miraclepay_whmcs_create_charge($params, $payload, $transport);
    return miraclepay_whmcs_checkout_url($params, $charge);
}
