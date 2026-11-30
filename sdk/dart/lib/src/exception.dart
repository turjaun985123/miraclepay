/// Base exception for every error raised by the MiraclePay Dart
/// SDK — the mirror of the PHP SDK's `MiraclePayException` /
/// `ApiException` pair, combined into one type that carries the
/// HTTP [status] and the decoded API error [body].
class MiraclePayException implements Exception {
  MiraclePayException(this.message, {this.status = 0, this.code, this.body});

  /// Human-readable message: the server's `error` message when the
  /// API provided one, otherwise `HTTP <status>`.
  final String message;

  /// HTTP status code of the failed response (0 for local errors).
  final int status;

  /// The API's stable machine-readable error code (the Wave 45
  /// error envelope; see docs/errors.md), when one was provided.
  final String? code;

  /// The decoded response body (a JSON object) when available.
  final Object? body;

  @override
  String toString() =>
      'MiraclePayException(status: $status, code: $code): $message';
}
