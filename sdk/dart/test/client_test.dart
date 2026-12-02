import 'dart:convert';

import 'package:miraclepay/miraclepay.dart';
import 'package:test/test.dart';

/// A fake transport that records calls and replays a canned
/// response — the mirror of the stub transport in the PHP SDK's
/// `tests/ClientTest.php`.
class FakeTransport implements HttpTransport {
  FakeTransport(this.statusCode, this.jsonBody);

  final int statusCode;
  final Map<String, dynamic>? jsonBody;
  final List<RecordedCall> calls = <RecordedCall>[];

  @override
  Future<HttpResponse> send(
    String method,
    Uri url,
    Map<String, String> headers,
    String? body,
  ) async {
    calls.add(RecordedCall(
      method: method,
      url: url.toString(),
      headers: Map<String, String>.of(headers),
      body: body,
    ));
    return HttpResponse(
      statusCode: statusCode,
      body: jsonBody == null ? '' : jsonEncode(jsonBody),
    );
  }
}

class RecordedCall {
  const RecordedCall({
    required this.method,
    required this.url,
    required this.headers,
    required this.body,
  });

  final String method;
  final String url;
  final Map<String, String> headers;
  final String? body;
}

const chargeJson = <String, dynamic>{
  'id': 'txn_1',
  'status': 'pending',
  'checkout_url': '/checkout/txn_1',
  'amount_minor': 2500,
  'currency': 'BDT',
  'gateway': 'bkash',
  'merchant_id': 'mch_1',
  'reference': 'order-1001',
  'provider_trx_id': null,
  'created_at': '2026-11-26T00:00:00Z',
};

void main() {
  group('createCharge', () {
    test('posts the documented shape and parses the charge', () async {
      final transport = FakeTransport(201, chargeJson);
      final client = MiraclePayClient(
        baseUrl: 'https://pay.test/',
        apiKey: 'mp_live_test',
        transport: transport,
      );

      final charge = await client.createCharge(const CreateChargeInput(
        merchantId: 'mch_1',
        gateway: 'bkash',
        amountMinor: 2500,
        reference: 'order-1001',
      ));

      expect(charge.id, 'txn_1');
      expect(charge.checkoutUrl, '/checkout/txn_1');
      expect(charge.amountMinor, 2500);
      expect(charge.reference, 'order-1001');
      expect(charge.providerTrxId, isNull);

      final call = transport.calls.single;
      expect(call.method, 'POST');
      expect(call.url, 'https://pay.test/api/v1/charges');
      expect(call.headers['authorization'], 'Bearer mp_live_test');
      expect(call.headers['content-type'], 'application/json');
      expect(jsonDecode(call.body!), <String, dynamic>{
        'merchant_id': 'mch_1',
        'gateway': 'bkash',
        'amount_minor': 2500,
        'reference': 'order-1001',
      });
    });
  });

  group('getCharge / refundCharge', () {
    test('getCharge url-encodes the id and the token wins over the api key',
        () async {
      final transport = FakeTransport(200, chargeJson);
      final client = MiraclePayClient(
        baseUrl: 'https://pay.test',
        token: 'jwt-1',
        apiKey: 'mp_live_ignored',
        transport: transport,
      );

      await client.getCharge('txn 1');

      final call = transport.calls.single;
      expect(call.method, 'GET');
      expect(call.url, 'https://pay.test/api/v1/charges/txn%201');
      expect(call.headers['authorization'], 'Bearer jwt-1');
      expect(call.body, isNull);
    });

    test('refundCharge posts to the refund path and parses the refund',
        () async {
      final transport = FakeTransport(201, <String, dynamic>{
        'id': 'rfd_1',
        'transaction_id': 'txn_1',
        'merchant_id': 'mch_1',
        'amount': <String, dynamic>{'amount_minor': 1000, 'currency': 'BDT'},
        'status': 'pending',
        'reason': 'duplicate',
        'provider_refund_id': null,
        'created_at': '2026-11-26T00:00:00Z',
      });
      final client = MiraclePayClient(
        baseUrl: 'https://pay.test',
        apiKey: 'mp_live_refund',
        transport: transport,
      );

      final refund = await client.refundCharge(
        'txn_1',
        const RefundChargeInput(amountMinor: 1000, reason: 'duplicate'),
      );

      expect(refund.id, 'rfd_1');
      expect(refund.amount.amountMinor, 1000);
      expect(refund.amount.currency, 'BDT');

      final call = transport.calls.single;
      expect(call.method, 'POST');
      expect(call.url, 'https://pay.test/api/v1/charges/txn_1/refund');
      expect(jsonDecode(call.body!), <String, dynamic>{
        'amount_minor': 1000,
        'reason': 'duplicate',
      });
    });

    test('refundCharge with no input sends an empty JSON object', () async {
      final transport = FakeTransport(201, <String, dynamic>{
        'id': 'rfd_2',
        'transaction_id': 'txn_1',
        'merchant_id': 'mch_1',
        'amount': <String, dynamic>{'amount_minor': 2500, 'currency': 'BDT'},
        'status': 'pending',
        'reason': null,
        'provider_refund_id': null,
        'created_at': '2026-11-26T00:00:00Z',
      });
      final client = MiraclePayClient(
        baseUrl: 'https://pay.test',
        apiKey: 'k',
        transport: transport,
      );

      await client.refundCharge('txn_1');
      expect(jsonDecode(transport.calls.single.body!), <String, dynamic>{});
    });
  });

  group('public payment links', () {
    test('getPublicPaymentLink hits the public path and parses the view',
        () async {
      final transport = FakeTransport(200, <String, dynamic>{
        'title': 'Donate',
        'description': 'Help out',
        'amount': <String, dynamic>{'amount_minor': 50000, 'currency': 'BDT'},
        'merchant_name': 'Demo Store',
        'collect_phone': true,
        'collect_email': false,
        'gateways': <String>['bkash', 'nagad'],
        'receiving_numbers': <Map<String, dynamic>>[
          <String, dynamic>{'gateway': 'bkash', 'number': '01712345678'},
        ],
        'branding': <String, dynamic>{
          'display_name': 'Demo',
          'brand_color': null,
          'logo_url': null,
          'checkout_message': null,
        },
        'support_email': 'support@example.com',
        'gateway_instructions': <Map<String, dynamic>>[],
      });
      final client = MiraclePayClient(
        baseUrl: 'https://pay.test',
        transport: transport,
      );

      final link = await client.getPublicPaymentLink('donate-abc123');

      expect(link.title, 'Donate');
      expect(link.amount?.amountMinor, 50000);
      expect(link.merchantName, 'Demo Store');
      expect(link.gateways, <String>['bkash', 'nagad']);
      expect(link.receivingNumbers.single.number, '01712345678');
      expect(link.branding.displayName, 'Demo');

      final call = transport.calls.single;
      expect(call.method, 'GET');
      expect(
        call.url,
        'https://pay.test/api/v1/payment-links/public/donate-abc123',
      );
      expect(call.headers.containsKey('authorization'), isFalse);
    });

    test('createPaymentLinkPayment posts the pay body and parses the result',
        () async {
      final transport = FakeTransport(200, <String, dynamic>{
        'transaction_id': 'txn_9',
        'status': 'pending',
      });
      final client = MiraclePayClient(
        baseUrl: 'https://pay.test',
        transport: transport,
      );

      final result = await client.createPaymentLinkPayment(
        'donate-abc123',
        const PayPaymentLinkInput(
          gateway: 'bkash',
          amountMinor: 50000,
          customerPhone: '01712345678',
        ),
      );

      expect(result.transactionId, 'txn_9');
      expect(result.status, 'pending');

      final call = transport.calls.single;
      expect(call.method, 'POST');
      expect(
        call.url,
        'https://pay.test/api/v1/payment-links/public/donate-abc123/pay',
      );
      expect(jsonDecode(call.body!), <String, dynamic>{
        'gateway': 'bkash',
        'amount_minor': 50000,
        'customer_phone': '01712345678',
      });
    });
  });

  group('errors', () {
    test('non-2xx throws MiraclePayException with status, message and code',
        () async {
      final transport = FakeTransport(403, <String, dynamic>{
        'error': <String, dynamic>{
          'code': 'forbidden',
          'message': 'api key lacks the required scope',
        },
      });
      final client = MiraclePayClient(
        baseUrl: 'https://pay.test',
        apiKey: 'k',
        transport: transport,
      );

      await expectLater(
        client.createCharge(const CreateChargeInput(
          merchantId: 'm',
          gateway: 'bkash',
          amountMinor: 1,
        )),
        throwsA(isA<MiraclePayException>()
            .having((e) => e.status, 'status', 403)
            .having((e) => e.message, 'message',
                'api key lacks the required scope')
            .having((e) => e.code, 'code', 'forbidden')),
      );
    });

    test('flat error envelope ({error, code, status}) is mapped too',
        () async {
      final transport = FakeTransport(404, <String, dynamic>{
        'error': 'charge not found: txn_x',
        'code': 'not_found',
        'status': 404,
      });
      final client = MiraclePayClient(
        baseUrl: 'https://pay.test',
        apiKey: 'k',
        transport: transport,
      );

      await expectLater(
        client.getCharge('txn_x'),
        throwsA(isA<MiraclePayException>()
            .having((e) => e.status, 'status', 404)
            .having((e) => e.message, 'message', 'charge not found: txn_x')
            .having((e) => e.code, 'code', 'not_found')),
      );
    });

    test('constructor requires a baseUrl', () {
      expect(
        () => MiraclePayClient(baseUrl: ''),
        throwsArgumentError,
      );
    });
  });
}
