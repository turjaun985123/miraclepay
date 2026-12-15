<?php

declare(strict_types=1);

/**
 * MiraclePay IPN endpoint for SMMCrowd-style panels
 * (v0.0.9 Wave C).
 *
 * Register this URL as a MiraclePay webhook endpoint subscribed
 * to `payment.completed`:
 *
 *     https://your-panel.example/miraclepay/ipn.php
 *
 * All decision logic lives in miraclepay.php
 * (miraclepay_smm_handle_ipn) and is stub-tested; this file only
 * wires host functions into it. SMM panel internals differ per
 * deployment, so the two host functions below are the documented
 * integration seam — implement them against your panel's user /
 * balance tables:
 *
 *   miraclepay_smm_host_find_user(int $userId): bool
 *   miraclepay_smm_host_credit_balance(int $userId, string $amount, string $transactionId): void
 *   miraclepay_smm_host_trans_seen(string $transactionId): bool
 *
 * `trans_seen` must answer from a durable record of credited
 * transaction ids (the credit function should record the
 * transaction id in the same write as the balance update), or a
 * redelivered webhook could credit twice.
 *
 * Settings come from environment variables so no credential is
 * ever committed with the module:
 *   MIRACLEPAY_API_BASE_URL, MIRACLEPAY_API_KEY,
 *   MIRACLEPAY_MERCHANT_ID, MIRACLEPAY_GATEWAY,
 *   MIRACLEPAY_WEBHOOK_SECRET
 *
 * Honesty label: stub-tested core; NOT live-tested against a
 * real SMMCrowd installation.
 */

require_once __DIR__ . '/miraclepay.php';

$settings = [
    'api_base_url' => (string) (getenv('MIRACLEPAY_API_BASE_URL') ?: ''),
    'api_key' => (string) (getenv('MIRACLEPAY_API_KEY') ?: ''),
    'merchant_id' => (string) (getenv('MIRACLEPAY_MERCHANT_ID') ?: ''),
    'gateway' => (string) (getenv('MIRACLEPAY_GATEWAY') ?: 'bkash'),
    'webhook_secret' => (string) (getenv('MIRACLEPAY_WEBHOOK_SECRET') ?: ''),
];

if (
    !function_exists('miraclepay_smm_host_find_user')
    || !function_exists('miraclepay_smm_host_credit_balance')
    || !function_exists('miraclepay_smm_host_trans_seen')
) {
    // The host seam is not implemented: refuse loudly rather than
    // accepting webhooks that credit nothing (or worse, guess).
    http_response_code(501);
    echo 'MiraclePay SMMCrowd module: host functions not implemented (see ipn.php header).';
    exit;
}

$rawBody = (string) file_get_contents('php://input');
$headers = function_exists('getallheaders') ? (array) getallheaders() : [];

$deps = [
    'find_user' => static fn (int $userId): bool => miraclepay_smm_host_find_user($userId),
    'trans_seen' => static fn (string $transactionId): bool => miraclepay_smm_host_trans_seen($transactionId),
    'credit_balance' => static function (int $userId, string $amount, string $transactionId): void {
        miraclepay_smm_host_credit_balance($userId, $amount, $transactionId);
    },
    'log' => static function (string $status, string $message): void {
        error_log('[miraclepay-smmcrowd] ' . $status . ': ' . $message);
    },
];

$result = miraclepay_smm_handle_ipn($settings, $rawBody, $headers, $deps);
http_response_code($result['status']);
echo $result['result'];
