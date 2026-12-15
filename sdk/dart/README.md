# MiraclePay Dart SDK

A thin client for the [MiraclePay](../../docs/API.md) REST API —
the Dart/Flutter counterpart of the [PHP](../php) and
[JS](../js) SDKs, with the same contract: every method maps to
exactly one API operation, the HTTP transport is injectable, and
webhook signatures validate for both signing schemes. Pure Dart
(Flutter and server-side Dart alike); dependencies are only
`package:http` and `package:crypto`.

## Quickstart

```dart
import 'package:miraclepay/miraclepay.dart';

final client = MiraclePayClient(
  baseUrl: 'https://pay.example.com',
  // A merchant API key (dashboard → API keys). Scopes decide what
  // the key may do: charges need payments_write, reads need
  // payments_read, refunds need refunds_write.
  apiKey: 'mp_live_…',
  // …or a JWT from POST /api/v1/auth/login:
  // token: jwt,
);

// 1. Create a charge and send the payer to its checkout URL.
final charge = await client.createCharge(const CreateChargeInput(
  merchantId: 'mch_…',
  gateway: 'bkash',
  amountMinor: 2500, // 25.00 BDT
  currency: 'BDT', // optional, defaults to BDT
  reference: 'order-1001',
));
print('https://pay.example.com${charge.checkoutUrl}');

// 2. Read the charge back (e.g. on the return page / in a cron).
final chargeBack = await client.getCharge(charge.id);
if (chargeBack.status == 'completed') {
  // fulfil the order
}

// 3. Refund when needed.
final refund = await client.refundCharge(
  charge.id,
  const RefundChargeInput(amountMinor: 2500),
);
```

## Public payment links

The public link pair needs no credential — the slug is the
capability:

```dart
final link = await client.getPublicPaymentLink('demo-store-pay');
print('${link.title} — ${link.amount?.amountMinor} ${link.amount?.currency}');

final payment = await client.createPaymentLinkPayment(
  'demo-store-pay',
  const PayPaymentLinkInput(gateway: 'bkash', amountMinor: 50000),
);
print('${payment.transactionId}: ${payment.status}'); // pending
```

## In-app WebView checkout (Flutter)

`CheckoutSession` builds the hosted-checkout URL to load in a
WebView and detects the outcome from the return navigation. The
package stays pure Dart (no Flutter dependency) — the WebView
widget lives in your app:

```dart
import 'package:miraclepay/miraclepay.dart';
import 'package:webview_flutter/webview_flutter.dart';

const returnUrl = 'myapp://checkout/return';
const cancelUrl = 'myapp://checkout/cancel';

final charge = await client.createCharge(/* … */);
final url = CheckoutSession.checkoutUrl(
  'https://pay.example.com',
  charge,
  returnUrl: returnUrl,
  cancelUrl: cancelUrl,
);

final controller = WebViewController()
  ..setJavaScriptMode(JavaScriptMode.unrestricted)
  ..setNavigationDelegate(NavigationDelegate(
    onNavigationRequest: (request) {
      final result = CheckoutSession.parseCheckoutResult(
        Uri.parse(request.url),
        returnUrl: returnUrl,
        cancelUrl: cancelUrl,
      );
      if (isTerminalCheckoutResult(result)) {
        // Close the WebView and act on `result`. Confirm a
        // `completed` outcome server-side (getCharge / webhook)
        // before fulfilling — a return URL alone proves nothing.
        Navigator.of(context).pop(result);
        return NavigationDecision.prevent;
      }
      return NavigationDecision.navigate;
    },
  ))
  ..loadRequest(url);
```

`parseCheckoutResult` reads the `status`/`result` query
parameter on the return navigation (`completed`, `failed`,
`cancelled`, `pending`); reaching the cancel URL is `cancelled`,
and a bare return with no status is `pending` (poll
`client.getCharge(charge.id)`).

## Verifying webhooks

Always verify against the **raw** request body, and prefer the v2
signature (it carries a timestamp, so captured deliveries cannot
be replayed):

```dart
final ok = WebhookValidator.validateWebhookSignature(
  secret: webhookSecret,
  payload: rawBody, // the exact request body string
  signatureHeader: headers['x-miraclepay-signature-v2'] ?? '',
  // …or the v1 header value (hex HMAC) for legacy senders:
  // signatureHeader: headers['x-miraclepay-signature'] ?? '',
);
if (!ok) {
  // reject the delivery
}
```

Both schemes are supported by the one call — the header value's
shape selects the scheme. See [docs/webhooks.md](../../docs/webhooks.md).

## Custom transport

Implement `HttpTransport` (the test suite uses this to stub the
network):

```dart
class MyTransport implements HttpTransport {
  @override
  Future<HttpResponse> send(String method, Uri url,
      Map<String, String> headers, String? body) async {
    // …call the API however you like…
    return const HttpResponse(statusCode: 200, body: '{}');
  }
}

final client = MiraclePayClient(
  baseUrl: 'https://pay.example.com',
  apiKey: 'mp_test_…', // test keys work on sandbox deployments
  transport: MyTransport(),
);
```

## Errors

Non-2xx responses throw `MiraclePayException` with `status`,
`code` (the API's stable error code) and `body`.

## Tests

```sh
dart analyze
dart test   # fake transport — no server needed
```
