<?php

declare(strict_types=1);

namespace MiraclePay\Exception;

/**
 * A non-2xx response from the MiraclePay API.
 *
 * Carries the HTTP status and the API's stable machine-readable
 * error code (the Wave 45 error envelope; see docs/errors.md) when
 * the response provided one.
 */
class ApiException extends MiraclePayException
{
    public function __construct(
        string $message,
        public readonly int $status = 0,
        public readonly ?string $errorCode = null,
        public readonly mixed $body = null,
    ) {
        parent::__construct($message, $status);
    }
}
