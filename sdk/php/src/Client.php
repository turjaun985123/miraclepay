<?php

declare(strict_types=1);

namespace MiraclePay;

use MiraclePay\Exception\ApiException;
use MiraclePay\Exception\MiraclePayException;

/**
 * MiraclePay PHP SDK — a thin, zero-dependency client for the
 * MiraclePay REST API. Every method maps to exactly one API
 * operation, the same one-operation-one-endpoint rule the server
 * follows.
 *
 * Auth: pass either `token` (a JWT from POST /api/v1/auth/login)
 * or `apiKey` (a merchant API key, `mp_live_…` / `mp_test_…`, sent
 * as a bearer <redacted> API keys authenticate the merchant-scoped
 * endpoints their scopes allow).
 *
 * The HTTP transport is injectable: pass a callable with the
 * signature
 *
 *   fn(string $method, string $url, array $headers, ?string $body):
 *       array{status: int, body: string}
 *
 * to the constructor's $transport option (tests use this to stub
 * the network). Without one, cURL is used.
 */
final class Client
{
    private string $baseUrl;
    private ?string $token;
    private ?string $apiKey;
    /** @var null|callable(string, string, array, ?string): array{status: int, body: string} */
    private $transport;

    /**
     * @param array{baseUrl?: string, token?: string, apiKey?: string,
     *               transport?: callable} $options
     */
    public function __construct(array $options = [])
    {
        $baseUrl = $options['baseUrl'] ?? null;
        if (!is_string($baseUrl) || $baseUrl === '') {
            throw new \InvalidArgumentException('MiraclePay Client: baseUrl is required');
        }
        $this->baseUrl = rtrim($baseUrl, '/');
        $this->token = $options['token'] ?? null;
        $this->apiKey = $options['apiKey'] ?? null;
        $this->transport = $options['transport'] ?? null;
    }

    // -- Charges (the simple façade) -----------------------------------

    /**
     * POST /api/v1/charges — create a charge and get its
     * hosted-checkout URL back.
     *
     * @param array{merchant_id: string, gateway: string,
     *              amount_minor: int, currency?: string,
     *              customer_email?: string, customer_phone?: string,
     *              reference?: string} $input
     * @return array<string, mixed> The charge: {id, status,
     *         checkout_url, amount_minor, currency, gateway, …}.
     */
    public function createCharge(array $input): array
    {
        return $this->request('POST', '/api/v1/charges', $input);
    }

    /**
     * GET /api/v1/charges/:id — read a charge back, incl. status.
     *
     * @return array<string, mixed>
     */
    public function getCharge(string $id): array
    {
        return $this->request('GET', '/api/v1/charges/' . rawurlencode($id));
    }

    /**
     * POST /api/v1/charges/:id/refund — refund (part of) a charge.
     *
     * @param array{amount_minor?: int, reason?: string} $input
     * @return array<string, mixed> The created refund record.
     */
    public function refundCharge(string $id, array $input = []): array
    {
        return $this->request('POST', '/api/v1/charges/' . rawurlencode($id) . '/refund', $input);
    }

    // -- Payments --------------------------------------------------------

    /**
     * POST /api/v1/payments — create (initiate) a payment.
     *
     * @param array<string, mixed> $input
     * @return array<string, mixed>
     */
    public function createPayment(array $input): array
    {
        return $this->request('POST', '/api/v1/payments', $input);
    }

    /**
     * GET /api/v1/payments/:id — fetch one payment.
     *
     * @return array<string, mixed>
     */
    public function getPayment(string $id): array
    {
        return $this->request('GET', '/api/v1/payments/' . rawurlencode($id));
    }

    // -- Webhook signatures ----------------------------------------------

    /**
     * Verify a webhook delivery signature against the RAW request
     * body. Supports both signature schemes (docs/webhooks.md):
     *
     *  * v1 — the hex HMAC-SHA256 of the body (the
     *    `x-miraclepay-signature` header value);
     *  * v2 — the `t=<unix>,v2=<hex>` header value
     *    (`x-miraclepay-signature-v2`): the HMAC covers
     *    "{t}.{body}" and the timestamp must be within
     *    $toleranceSeconds of now (default 300 s), which is what
     *    stops replayed deliveries.
     *
     * The scheme is chosen by the header value's shape: a value
     * containing `v2=` is verified as v2, anything else as v1.
     */
    public static function validateWebhookSignature(
        string $secret,
        string $payload,
        string $signatureHeader,
        int $toleranceSeconds = 300,
        ?int $now = null,
    ): bool {
        if (str_contains($signatureHeader, 'v2=')) {
            return self::verifyV2($secret, $payload, $signatureHeader, $toleranceSeconds, $now ?? time());
        }
        $expected = hash_hmac('sha256', $payload, $secret);
        return hash_equals($expected, strtolower(trim($signatureHeader)));
    }

    private static function verifyV2(
        string $secret,
        string $payload,
        string $headerValue,
        int $toleranceSeconds,
        int $now,
    ): bool {
        $timestamp = null;
        $signature = null;
        foreach (explode(',', $headerValue) as $part) {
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

    // -- Transport ---------------------------------------------------------

    /**
     * Core request helper. Returns the decoded JSON body as an
     * array (empty array for an empty response).
     *
     * @param array<string, mixed>|null $body
     * @return array<mixed>
     * @throws ApiException on a non-2xx response.
     */
    public function request(string $method, string $path, ?array $body = null): array
    {
        $headers = ['accept' => 'application/json'];
        $credential = $this->token ?? $this->apiKey;
        if ($credential !== null) {
            $headers['authorization'] = 'Bearer ' . $credential;
        }
        $rawBody = null;
        if ($body !== null) {
            $headers['content-type'] = 'application/json';
            $rawBody = json_encode($body);
            if ($rawBody === false) {
                throw new MiraclePayException('request body is not JSON-encodable');
            }
        }

        $url = $this->baseUrl . $path;
        $transport = $this->transport ?? self::curlTransport();
        $response = $transport($method, $url, $headers, $rawBody);
        $status = (int) ($response['status'] ?? 0);
        $text = (string) ($response['body'] ?? '');

        $parsed = null;
        if ($text !== '') {
            $decoded = json_decode($text, true);
            $parsed = is_array($decoded) ? $decoded : $text;
        }
        if ($status < 200 || $status >= 300) {
            $message = null;
            $code = null;
            if (is_array($parsed)) {
                $error = $parsed['error'] ?? null;
                if (is_array($error)) {
                    $message = $error['message'] ?? null;
                    $code = $error['code'] ?? ($parsed['code'] ?? null);
                } elseif (is_string($error)) {
                    $message = $error;
                    $code = $parsed['code'] ?? null;
                }
            }
            throw new ApiException(
                is_string($message) && $message !== '' ? $message : 'HTTP ' . $status,
                $status,
                is_string($code) ? $code : null,
                $parsed,
            );
        }
        return is_array($parsed) ? $parsed : [];
    }

    /**
     * The default transport: cURL. Returns a callable shaped like
     * the injectable transport documented on the class.
     *
     * @return callable(string, string, array, ?string): array{status: int, body: string}
     */
    private static function curlTransport(): callable
    {
        return static function (string $method, string $url, array $headers, ?string $body): array {
            if (!function_exists('curl_init')) {
                throw new MiraclePayException(
                    'the cURL extension is required when no transport is injected'
                );
            }
            $handle = curl_init($url);
            if ($handle === false) {
                throw new MiraclePayException('could not initialise cURL');
            }
            $headerLines = [];
            foreach ($headers as $name => $value) {
                $headerLines[] = $name . ': ' . $value;
            }
            curl_setopt_array($handle, [
                CURLOPT_CUSTOMREQUEST => $method,
                CURLOPT_HTTPHEADER => $headerLines,
                CURLOPT_RETURNTRANSFER => true,
            ]);
            if ($body !== null) {
                curl_setopt($handle, CURLOPT_POSTFIELDS, $body);
            }
            $result = curl_exec($handle);
            if ($result === false) {
                $error = curl_error($handle);
                curl_close($handle);
                throw new MiraclePayException('HTTP transport failed: ' . $error);
            }
            $status = (int) curl_getinfo($handle, CURLINFO_RESPONSE_CODE);
            curl_close($handle);
            return ['status' => $status, 'body' => (string) $result];
        };
    }
}
