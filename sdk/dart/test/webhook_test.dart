import 'dart:convert';

import 'package:crypto/crypto.dart';
import 'package:miraclepay/miraclepay.dart';
import 'package:test/test.dart';

/// Webhook signature validation tests. The vectors are generated
/// exactly the way the PHP SDK's tests generate them
/// (`sdk/php/tests/ClientTest.php`): `hash_hmac('sha256', …)` over
/// the raw body for v1, and over `"{t}.{body}"` for v2.
///
/// Cross-SDK known-answer vectors (secret `whsec_test`, payload
/// `{"id":"evt_1","type":"payment.completed"}`), computed
/// independently of both SDKs with Python's hmac/hashlib — the
/// same values PHP's `hash_hmac` and this package's HMAC produce:
///
///  * v1 = 40fb6b7d28d28bbb3dd74434be845cff8bad0df07409834c3b1b0d0abc16e7e3
///  * v2 (t=1700000000) =
///    d786e8f9b96c39ee0857d99b72abf80d5b4d1be6646a6b70f7b4e390821fa209
void main() {
  const secret = 'whsec_test';
  const payload = '{"id":"evt_1","type":"payment.completed"}';
  const now = 1700000000;

  String hmacHex(String key, String data) =>
      Hmac(sha256, utf8.encode(key)).convert(utf8.encode(data)).toString();

  group('v1 (x-miraclepay-signature)', () {
    final v1 = hmacHex(secret, payload);

    test('known-answer vector agrees with the PHP algorithm', () {
      expect(
        v1,
        '40fb6b7d28d28bbb3dd74434be845cff8bad0df07409834c3b1b0d0abc16e7e3',
      );
    });

    test('valid signature verifies', () {
      expect(
        WebhookValidator.validateWebhookSignature(
          secret: secret,
          payload: payload,
          signatureHeader: v1,
        ),
        isTrue,
      );
    });

    test('tampered signature fails', () {
      expect(
        WebhookValidator.validateWebhookSignature(
          secret: secret,
          payload: payload,
          signatureHeader: '0' * 64,
        ),
        isFalse,
      );
    });

    test('tampered payload fails', () {
      expect(
        WebhookValidator.validateWebhookSignature(
          secret: secret,
          payload: '$payload ',
          signatureHeader: v1,
        ),
        isFalse,
      );
    });

    test('wrong secret fails', () {
      expect(
        WebhookValidator.validateWebhookSignature(
          secret: 'whsec_other',
          payload: payload,
          signatureHeader: v1,
        ),
        isFalse,
      );
    });
  });

  group('v2 (x-miraclepay-signature-v2)', () {
    final v2sig = hmacHex(secret, '$now.$payload');
    final v2header = 't=$now,v2=$v2sig';

    test('known-answer vector agrees with the PHP algorithm', () {
      expect(
        v2sig,
        'd786e8f9b96c39ee0857d99b72abf80d5b4d1be6646a6b70f7b4e390821fa209',
      );
    });

    test('valid header verifies', () {
      expect(
        WebhookValidator.validateWebhookSignature(
          secret: secret,
          payload: payload,
          signatureHeader: v2header,
          now: now,
        ),
        isTrue,
      );
    });

    test('in-window (299 s later) verifies', () {
      expect(
        WebhookValidator.validateWebhookSignature(
          secret: secret,
          payload: payload,
          signatureHeader: v2header,
          now: now + 299,
        ),
        isTrue,
      );
    });

    test('replayed after the window fails', () {
      expect(
        WebhookValidator.validateWebhookSignature(
          secret: secret,
          payload: payload,
          signatureHeader: v2header,
          now: now + 301,
        ),
        isFalse,
      );
    });

    test('tampered payload fails', () {
      expect(
        WebhookValidator.validateWebhookSignature(
          secret: secret,
          payload: '${payload}x',
          signatureHeader: v2header,
          now: now,
        ),
        isFalse,
      );
    });

    test('tampered signature fails', () {
      expect(
        WebhookValidator.validateWebhookSignature(
          secret: secret,
          payload: payload,
          signatureHeader: 't=$now,v2=${'0' * 64}',
          now: now,
        ),
        isFalse,
      );
    });

    test('wrong secret fails', () {
      expect(
        WebhookValidator.validateWebhookSignature(
          secret: 'whsec_other',
          payload: payload,
          signatureHeader: v2header,
          now: now,
        ),
        isFalse,
      );
    });

    test('malformed headers fail', () {
      expect(
        WebhookValidator.validateWebhookSignature(
          secret: secret,
          payload: payload,
          signatureHeader: 't=abc,v2=zz',
          now: now,
        ),
        isFalse,
      );
      expect(
        WebhookValidator.validateWebhookSignature(
          secret: secret,
          payload: payload,
          signatureHeader: 'v2=$v2sig',
          now: now,
        ),
        isFalse,
      );
    });
  });
}
