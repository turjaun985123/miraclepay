import 'dart:convert';

import 'package:crypto/crypto.dart';

/// Webhook signature validation for BOTH MiraclePay schemes —
/// a line-for-line mirror of the PHP SDK's
/// `Client::validateWebhookSignature` (see docs/webhooks.md):
///
///  * v1 — the hex HMAC-SHA256 of the raw body (the
///    `x-miraclepay-signature` header value);
///  * v2 — the `t=<unix>,v2=<hex>` header value
///    (`x-miraclepay-signature-v2`): the HMAC covers
///    `"{t}.{body}"` and the timestamp must be within
///    [toleranceSeconds] of now (default 300 s), which is what
///    stops replayed deliveries.
///
/// The scheme is chosen by the header value's shape: a value
/// containing `v2=` is verified as v2, anything else as v1.
/// Always verify against the RAW request body, never a
/// re-serialised parse of it. Malformed input returns false —
/// this never throws.
class WebhookValidator {
  const WebhookValidator._();

  static bool validateWebhookSignature({
    required String secret,
    required String payload,
    required String signatureHeader,
    int toleranceSeconds = 300,
    int? now,
  }) {
    if (signatureHeader.contains('v2=')) {
      return _verifyV2(
        secret,
        payload,
        signatureHeader,
        toleranceSeconds,
        now ?? DateTime.now().millisecondsSinceEpoch ~/ 1000,
      );
    }
    final expected = _hmacHex(secret, payload);
    return _constantTimeEquals(expected, signatureHeader.trim().toLowerCase());
  }

  static bool _verifyV2(
    String secret,
    String payload,
    String headerValue,
    int toleranceSeconds,
    int now,
  ) {
    int? timestamp;
    String? signature;
    for (final rawPart in headerValue.split(',')) {
      final part = rawPart.trim();
      if (part.startsWith('t=')) {
        timestamp = int.tryParse(part.substring(2));
      } else if (part.startsWith('v2=')) {
        signature = part.substring(3);
      }
    }
    if (timestamp == null || signature == null || signature.isEmpty) {
      return false;
    }
    if ((now - timestamp).abs() > toleranceSeconds) {
      return false;
    }
    final expected = _hmacHex(secret, '$timestamp.$payload');
    return _constantTimeEquals(expected, signature.toLowerCase());
  }

  static String _hmacHex(String secret, String data) {
    final hmac = Hmac(sha256, utf8.encode(secret));
    return hmac.convert(utf8.encode(data)).toString();
  }

  /// Length-checked constant-time string comparison (the mirror
  /// of PHP's `hash_equals`).
  static bool _constantTimeEquals(String a, String b) {
    if (a.length != b.length) return false;
    var diff = 0;
    for (var i = 0; i < a.length; i++) {
      diff |= a.codeUnitAt(i) ^ b.codeUnitAt(i);
    }
    return diff == 0;
  }
}
