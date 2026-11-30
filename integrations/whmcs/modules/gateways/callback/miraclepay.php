<?php

declare(strict_types=1);

/**
 * MiraclePay callback for WHMCS (modules/gateways/callback/).
 *
 * Two entry points, per WHMCS callback convention:
 *
 *  1. Starter (?start=1&invoiceid=N, posted from the invoice's Pay
 *     Now form): loads the invoice + gateway params, creates a
 *     charge on the MiraclePay charges façade server-side, and
 *     redirects the client to the hosted pay URL.
 *
 *  2. Webhook (POST from MiraclePay): validates the v1/v2 HMAC
 *     signature over the raw body, checks the payload's invoice
 *     reference + amount against the WHMCS invoice, and applies
 *     the payment with addInvoicePayment(). Idempotent: WHMCS
 *     transaction ids are unique, so a redelivery is acknowledged
 *     without double-applying (checkCbTransID semantics, enforced
 *     inside miraclepay_whmcs_handle_callback()).
 *
 * All decision logic lives in ../miraclepay.php
 * (miraclepay_whmcs_handle_callback / miraclepay_whmcs_start_payment)
 * and is unit-tested with stubbed WHMCS functions; this file only
 * wires the real WHMCS functions into it.
 */

// WHMCS bootstrap (callback convention: three levels up).
require_once __DIR__ . '/../../../../init.php';
require_once __DIR__ . '/../../../../includes/gatewayfunctions.php';
require_once __DIR__ . '/../../../../includes/invoicefunctions.php';

// The gateway module itself (function definitions only at include time).
if (!defined('WHMCS')) {
    define('WHMCS', true);
}
require_once __DIR__ . '/../miraclepay.php';

use WHMCS\Database\Capsule;

$gatewayModuleName = 'miraclepay';
$gatewayParams = getGatewayVariables($gatewayModuleName);
if (!$gatewayParams['type']) {
    die('Module Not Activated');
}

// ---------------------------------------------------------------------------
// 1. Starter: create the charge and redirect to the hosted pay page.
// ---------------------------------------------------------------------------

if (isset($_GET['start'])) {
    $invoiceId = (int) ($_GET['invoiceid'] ?? 0);
    $invoice = Capsule::table('tblinvoices')->where('id', $invoiceId)->first();
    if ($invoice === null) {
        die('Invoice not found.');
    }
    $client = Capsule::table('tblclients')->where('id', $invoice->userid)->first();
    $params = $gatewayParams + [
        'invoiceid' => $invoiceId,
        'amount' => (string) $invoice->total,
        'currency' => (string) ($gatewayParams['currency'] ?? 'BDT'),
        'clientdetails' => [
            'email' => (string) ($client->email ?? ''),
            'phonenumber' => (string) ($client->phonenumber ?? ''),
        ],
    ];
    try {
        $payUrl = miraclepay_whmcs_start_payment($params);
    } catch (RuntimeException $e) {
        logTransaction($gatewayModuleName, $_GET, 'Charge Creation Failed: ' . $e->getMessage());
        die('Payment could not be started. Please contact support.');
    }
    header('Location: ' . $payUrl);
    exit;
}

// ---------------------------------------------------------------------------
// 2. Webhook: validate the signature and apply the payment.
// ---------------------------------------------------------------------------

$rawBody = (string) file_get_contents('php://input');
$headers = function_exists('getallheaders') ? (array) getallheaders() : [];

$deps = [
    'find_invoice' => static function (int $invoiceId): ?array {
        // checkCbInvoiceID semantics: the invoice must exist.
        $invoice = Capsule::table('tblinvoices')->where('id', $invoiceId)->first();
        if ($invoice === null) {
            return null;
        }
        return [
            'id' => $invoiceId,
            'total_minor' => miraclepay_whmcs_amount_to_minor((string) $invoice->total),
        ];
    },
    'trans_seen' => static function (string $transactionId): bool {
        // checkCbTransID semantics: has this transaction id already
        // been applied to any invoice?
        return Capsule::table('tblaccounts')->where('transid', $transactionId)->exists();
    },
    'apply_payment' => static function (int $invoiceId, string $transactionId, string $amount): void {
        addInvoicePayment($invoiceId, $transactionId, $amount, 0, 'miraclepay');
    },
    'log' => static function (string $status, string $message) use ($gatewayModuleName, $rawBody): void {
        logTransaction($gatewayModuleName, ['body' => $rawBody, 'detail' => $message], $status);
    },
];

$result = miraclepay_whmcs_handle_callback($gatewayParams, $rawBody, $headers, $deps);
http_response_code($result['status']);
echo $result['result'];
