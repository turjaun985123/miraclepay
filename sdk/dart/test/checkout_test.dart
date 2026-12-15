import 'package:miraclepay/miraclepay.dart';
import 'package:test/test.dart';

Charge sampleCharge() => const Charge(
      id: 'txn_1',
      status: 'pending',
      checkoutUrl: '/checkout/txn_1',
      amountMinor: 2500,
      currency: 'BDT',
      gateway: 'bkash',
      merchantId: 'mch_1',
      reference: 'order-1001',
      providerTrxId: null,
      createdAt: '2026-12-15T00:00:00Z',
    );

void main() {
  group('CheckoutSession.checkoutUrl', () {
    test('resolves the relative checkout path against the origin', () {
      final uri =
          CheckoutSession.checkoutUrl('https://pay.example.com', sampleCharge());
      expect(uri.toString(), 'https://pay.example.com/checkout/txn_1');
    });

    test('trailing slash on the base URL is tolerated', () {
      final uri = CheckoutSession.checkoutUrl(
          'https://pay.example.com/', sampleCharge());
      expect(uri.toString(), 'https://pay.example.com/checkout/txn_1');
    });

    test('return and cancel URLs ride as query parameters', () {
      final uri = CheckoutSession.checkoutUrl(
        'https://pay.example.com',
        sampleCharge(),
        returnUrl: 'myapp://checkout/return',
        cancelUrl: 'myapp://checkout/cancel',
      );
      expect(uri.queryParameters['return_url'], 'myapp://checkout/return');
      expect(uri.queryParameters['cancel_url'], 'myapp://checkout/cancel');
      expect(uri.path, '/checkout/txn_1');
    });

    test('absolute checkout URLs pass through', () {
      final uri = CheckoutSession.checkoutUrlForPath(
        'https://pay.example.com',
        'https://other.example/checkout/abc?x=1',
        returnUrl: 'myapp://return',
      );
      expect(uri.host, 'other.example');
      expect(uri.queryParameters['x'], '1');
      expect(uri.queryParameters['return_url'], 'myapp://return');
    });

    test('payment link URL is the public pay page', () {
      final uri =
          CheckoutSession.paymentLinkUrl('https://pay.example.com', 'demo store');
      expect(uri.toString(), 'https://pay.example.com/pay/demo%20store');
    });
  });

  group('CheckoutSession.parseCheckoutResult', () {
    const returnUrl = 'myapp://checkout/return';
    const cancelUrl = 'myapp://checkout/cancel';

    test('status parameter decides the outcome', () {
      expect(
        CheckoutSession.parseCheckoutResult(
            Uri.parse('myapp://checkout/return?status=completed')),
        CheckoutResult.completed,
      );
      expect(
        CheckoutSession.parseCheckoutResult(
            Uri.parse('https://pay.example.com/checkout/txn_1?status=success')),
        CheckoutResult.completed,
      );
      expect(
        CheckoutSession.parseCheckoutResult(
            Uri.parse('myapp://checkout/return?status=failed')),
        CheckoutResult.failed,
      );
      expect(
        CheckoutSession.parseCheckoutResult(
            Uri.parse('myapp://checkout/return?result=cancelled')),
        CheckoutResult.cancelled,
      );
      expect(
        CheckoutSession.parseCheckoutResult(
            Uri.parse('myapp://checkout/return?status=processing')),
        CheckoutResult.pending,
      );
    });

    test('cancel URL match is cancelled even without a status', () {
      expect(
        CheckoutSession.parseCheckoutResult(
          Uri.parse('myapp://checkout/cancel'),
          returnUrl: returnUrl,
          cancelUrl: cancelUrl,
        ),
        CheckoutResult.cancelled,
      );
    });

    test('bare return URL is pending (poll the charge)', () {
      expect(
        CheckoutSession.parseCheckoutResult(
          Uri.parse('myapp://checkout/return'),
          returnUrl: returnUrl,
          cancelUrl: cancelUrl,
        ),
        CheckoutResult.pending,
      );
    });

    test('ordinary in-checkout navigation is unknown', () {
      expect(
        CheckoutSession.parseCheckoutResult(
          Uri.parse('https://pay.example.com/checkout/txn_1'),
          returnUrl: returnUrl,
          cancelUrl: cancelUrl,
        ),
        CheckoutResult.unknown,
      );
      expect(
        CheckoutSession.parseCheckoutResult(
            Uri.parse('https://pay.example.com/checkout/txn_1?gateway=bkash')),
        CheckoutResult.unknown,
      );
    });

    test('terminal results are completed/failed/cancelled only', () {
      expect(isTerminalCheckoutResult(CheckoutResult.completed), isTrue);
      expect(isTerminalCheckoutResult(CheckoutResult.failed), isTrue);
      expect(isTerminalCheckoutResult(CheckoutResult.cancelled), isTrue);
      expect(isTerminalCheckoutResult(CheckoutResult.pending), isFalse);
      expect(isTerminalCheckoutResult(CheckoutResult.unknown), isFalse);
    });
  });
}
