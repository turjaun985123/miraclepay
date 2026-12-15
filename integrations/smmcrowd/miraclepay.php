<?php

declare(strict_types=1);

/**
 * MiraclePay payment module for SMMCrowd-style SMM panels
 * (v0.0.9 Wave C).
 *
 * Clean-room module written from MiraclePay's own API contract
 * (docs/API.md §4.5.1 charges façade, docs/webhooks.md signing)
 * and the same callback pattern as the WHMCS module
 * (integrations/whmcs): adding funds creates a charge on the
 * charges façade server-side and redirects the user to the
 * hosted pay page; MiraclePay's signed webhook (IPN) credits the
 * user's panel balance.
 *
 * The webhook signature validator mirrors sdk/php's
 * Client::validateWebhookSignature exactly (v1 hex HMAC-SHA256 of
 * the raw body; v2 `t=<unix>,v2=<hex>` over "{t}.{body}" with a
 * 300 s replay window).
 *
 * Honesty label: the decision logic in this file is stub-tested
 * (tests/SmmCrowdTest.php, injectable transport + credit
 * callables). It has NOT been live-tested against a real
 * SMMCrowd installation — the host wiring in ipn.php documents
 * the two functions the panel must supply (user lookup + balance
 * credit), because panel internals differ per deployment.
 */

// ---------------------------------------------------------------------------
// Settings / payload construction
// ---------------------------------------------------------------------------

/**
 * True only when every credential the flow needs is present.
 *
 * @param array<string, mixed> $settings api_base_url, api_key,
 *                                       merchant_id, webhook_secret
 */
function miraclepay_smm_configured(array $settings): bool
{
    return (string) ($settings['api_base_url'] ?? '') !== ''
        && (string) ($settings['api_key'] ?? '') !== ''
        && (string) ($settings['merchant_id'] ?? '') !== ''
        && (string) ($settings['webhook_secret'] ?? '') !== '';
}

/** Convert a panel decimal amount ("1250.50") to minor units. */
function miraclepay_smm_amount_to_minor(string $amount): int
{
    return (int) round(((float) $amount) * 100);
}

/** Convert minor units back to a panel decimal string. */
function miraclepay_smm_minor_to_amount(int $minor): string
{
    return number_format($minor / 100, 2, '.', '');
}

/**
 * Build the POST /api/v1/charges payload for a balance top-up.
 * The reference encodes the panel user id
 * (`smmcrowd-user-<id>`) — the IPN recovers it to credit the
 * right balance, exactly like the WHMCS module's
 * `whmcs-invoice-<id>` reference.
 *
 * @param array<string, mixed> $settings Gateway settings.
 * @param array{user_id: int|string, amount: string, currency?: string,
 *              email?: ?string} $input
 * @return array<string, mixed>
 */
function miraclepay_smm_build_charge_payload(array $settings, array $input): array
{
    $payload = [
        'merchant_id' => (string) ($settings['merchant_id'] ?? ''),
        'gateway' => (string) ($settings['gateway'] ?? 'bkash'),
        'amount_minor' => miraclepay_smm_amount_to_minor((string) $input['amount']),
        'currency' => (string) ($input['currency'] ?? 'BDT'),
        'reference' => 'smmcrowd-user-' . (string) $input['user_id'],
    ];
    if (!empty($input['email'])) {
        $payload['customer_email'] = (string) $input['email'];
    }
    return $payload;
}

/**
 * Create a charge on the charges façade.
 *
 * Transport is injectable for tests; by default cURL is used.
 *
 * @param array<string, mixed> $settings Gateway settings (api_base_url, api_key).
 * @param array<string, mixed> $payload  From miraclepay_smm_build_charge_payload().
 * @param null|callable(string, string, array, ?string): array{status: int, body: string} $transport
 * @return array<string, mixed> The decoded charge ({id, checkout_url, …}).
 * @throws RuntimeException On missing config, transport failure,
 *                          non-2xx, or a charge without a checkout URL.
 */
function miraclepay_smm_create_charge(array $settings, array $payload, ?callable $transport = null): array
{
    $baseUrl = rtrim((string) ($settings['api_base_url'] ?? ''), '/');
    $apiKey = (string) ($settings['api_key'] ?? '');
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
 * platform-relative checkout_url ("/checkout/{id}"), so prefix
 * the configured API base URL unless it is already absolute.
 *
 * @param array<string, mixed> $settings
 * @param array<string, mixed> $charge
 */
function miraclepay_smm_checkout_url(array $settings, array $charge): string
{
    $url = (string) $charge['checkout_url'];
    if (str_starts_with($url, 'http://') || str_starts_with($url, 'https://')) {
        return $url;
    }
    return rtrim((string) ($settings['api_base_url'] ?? ''), '/') . '/' . ltrim($url, '/');
}

/**
 * Start a top-up: build the payload, create the charge, return
 * the hosted pay URL to redirect the user to.
 *
 * @param array<string, mixed> $settings
 * @param array{user_id: int|string, amount: string, currency?: string, email?: ?string} $input
 * @throws RuntimeException When unconfigured or charge creation fails.
 */
function miraclepay_smm_start_topup(array $settings, array $input, ?callable $transport = null): string
{
    if (!miraclepay_smm_configured($settings)) {
        throw new RuntimeException('MiraclePay is not configured.');
    }
    $charge = miraclepay_smm_create_charge(
        $settings,
        miraclepay_smm_build_charge_payload($settings, $input),
        $transport
    );
    return miraclepay_smm_checkout_url($settings, $charge);
}

// ---------------------------------------------------------------------------
// Webhook (IPN) handling
// ---------------------------------------------------------------------------

/**
 * Verify a MiraclePay webhook signature against the RAW body.
 * Mirrors sdk/php Client::validateWebhookSignature exactly:
 * v1 = hex HMAC-SHA256 of the body; v2 = header value containing
 * "v2=" is parsed as t=<unix>,v2=<hex> over "{t}.{body}" with a
 * replay tolerance (default 300 s).
 */
function miraclepay_smm_validate_webhook_signature(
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
function miraclepay_smm_signature_header(array $headers): string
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
 * Handle one IPN delivery end to end (pure logic; ipn.php wires
 * the real panel functions into $deps).
 *
 * A balance is credited ONLY when: the signature verifies, the
 * event is `payment.completed`, the reference parses as
 * `smmcrowd-user-<id>` for a user the panel knows, the paid
 * amount is positive, and the transaction id has not been
 * credited before (idempotent redelivery). The credited amount
 * is exactly the paid amount — a top-up has no fixed invoice
 * total to match against, so the signed amount is the truth.
 *
 * @param array<string, mixed> $settings Gateway settings (webhook_secret).
 * @param array<string, string> $headers Request headers.
 * @param array{
 *     find_user: callable(int): bool,
 *     trans_seen: callable(string): bool,
 *     credit_balance: callable(int, string, string): void,
 *     log: callable(string, string): void,
 * } $deps credit_balance(user id, amount decimal string, transaction id)
 * @return array{status: int, result: string}
 */
function miraclepay_smm_handle_ipn(array $settings, string $rawBody, array $headers, array $deps): array
{
    $log = $deps['log'];
    $secret = (string) ($settings['webhook_secret'] ?? '');
    if ($secret === '') {
        $log('Not Configured', 'webhook secret missing');
        return ['status' => 500, 'result' => 'webhook secret not configured'];
    }
    $signature = miraclepay_smm_signature_header($headers);
    if ($signature === '' || !miraclepay_smm_validate_webhook_signature($secret, $rawBody, $signature)) {
        $log('Invalid Signature', 'signature verification failed');
        return ['status' => 401, 'result' => 'invalid signature'];
    }
    $event = json_decode($rawBody, true);
    if (!is_array($event) || !isset($event['payload']) || !is_array($event['payload'])) {
        $log('Malformed Event', 'missing payload');
        return ['status' => 400, 'result' => 'malformed event'];
    }
    $payload = $event['payload'];
    $transactionId = (string) ($payload['transaction_id'] ?? '');
    $reference = (string) ($payload['reference'] ?? '');
    if ($transactionId === '' || !preg_match('/^smmcrowd-user-(\d+)$/', $reference, $m)) {
        $log('Malformed Event', 'missing transaction_id or smmcrowd reference');
        return ['status' => 400, 'result' => 'malformed event'];
    }
    $userId = (int) $m[1];
    $eventType = (string) ($event['event_type'] ?? '');
    if ($eventType !== 'payment.completed') {
        // Acknowledged and ignored (failed/expired top-ups credit nothing).
        $log('Ignored', 'event type ' . $eventType);
        return ['status' => 200, 'result' => 'ignored'];
    }
    if (!($deps['find_user'])($userId)) {
        $log('Unknown User', 'user ' . $userId . ' not found');
        return ['status' => 404, 'result' => 'unknown user'];
    }
    $paidMinor = isset($payload['amount_minor']) ? (int) $payload['amount_minor'] : 0;
    if ($paidMinor <= 0) {
        $log('Invalid Amount', 'amount_minor ' . $paidMinor);
        return ['status' => 422, 'result' => 'invalid amount'];
    }
    if (($deps['trans_seen'])($transactionId)) {
        // Idempotent: a redelivery never credits twice.
        $log('Already Credited', 'transaction ' . $transactionId);
        return ['status' => 200, 'result' => 'already processed'];
    }
    ($deps['credit_balance'])(
        $userId,
        miraclepay_smm_minor_to_amount($paidMinor),
        $transactionId
    );
    $log('Credited', 'user ' . $userId . ' transaction ' . $transactionId);
    return ['status' => 200, 'result' => 'credited'];
}
