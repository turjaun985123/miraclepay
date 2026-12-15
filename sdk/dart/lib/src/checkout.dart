import 'models.dart';

/// Outcome of a hosted-checkout session, as detected from the
/// URL the WebView navigates to when the payer returns.
enum CheckoutResult {
  /// Payment completed (`status=completed|success|paid`).
  completed,

  /// Payment failed (`status=failed|error`).
  failed,

  /// Payer cancelled (cancel URL reached, or
  /// `status=cancelled|canceled`).
  cancelled,

  /// Payment is still in flight (`status=pending|processing`) —
  /// keep the WebView open or poll the charge server-side.
  pending,

  /// The URL carries no recognisable checkout outcome.
  unknown,
}

/// Whether [result] ends the checkout session (the WebView can
/// be closed and the outcome acted on). [CheckoutResult.pending]
/// and [CheckoutResult.unknown] are not terminal.
bool isTerminalCheckoutResult(CheckoutResult result) =>
    result == CheckoutResult.completed ||
    result == CheckoutResult.failed ||
    result == CheckoutResult.cancelled;

/// Helpers for running MiraclePay's hosted checkout inside an
/// in-app WebView (Flutter `webview_flutter`, or any WebView):
/// build the checkout URL to load, then feed every navigation
/// URL to [parseCheckoutResult] and close the WebView on a
/// terminal result.
///
/// This package stays pure Dart (no Flutter dependency), so the
/// WebView widget itself lives in your app — see the README for
/// the `webview_flutter` wiring. The URL/result contract mirrors
/// the JS/PHP SDKs: a charge's `checkout_url` is a
/// platform-relative path (`/checkout/<id>`) resolved against the
/// instance origin, and the return navigation carries the outcome
/// in its `status` query parameter.
///
/// Settlement truth is always the server: after a
/// [CheckoutResult.completed] navigation, confirm with
/// `MiraclePayClient.getCharge` (or your webhook) before
/// fulfilling — a return URL alone proves nothing.
abstract final class CheckoutSession {
  /// Absolute hosted-checkout URL for [charge], resolved against
  /// [baseUrl] (the MiraclePay instance origin). Optional
  /// [returnUrl] / [cancelUrl] are appended as `return_url` /
  /// `cancel_url` query parameters so the hosted page can send
  /// the payer back into your app (deep link or sentinel URL the
  /// WebView intercepts).
  static Uri checkoutUrl(
    String baseUrl,
    Charge charge, {
    String? returnUrl,
    String? cancelUrl,
  }) =>
      checkoutUrlForPath(
        baseUrl,
        charge.checkoutUrl,
        returnUrl: returnUrl,
        cancelUrl: cancelUrl,
      );

  /// Absolute hosted-checkout URL for a platform-relative
  /// [checkoutPath] (e.g. a charge's `checkout_url`), or an
  /// already-absolute URL passed through with the return/cancel
  /// parameters appended.
  static Uri checkoutUrlForPath(
    String baseUrl,
    String checkoutPath, {
    String? returnUrl,
    String? cancelUrl,
  }) {
    final base = baseUrl.replaceAll(RegExp(r'/+$'), '');
    final uri = checkoutPath.startsWith('http://') ||
            checkoutPath.startsWith('https://')
        ? Uri.parse(checkoutPath)
        : Uri.parse('$base/${checkoutPath.replaceAll(RegExp(r'^/+'), '')}');
    final query = Map<String, String>.from(uri.queryParameters);
    if (returnUrl != null && returnUrl.isNotEmpty) {
      query['return_url'] = returnUrl;
    }
    if (cancelUrl != null && cancelUrl.isNotEmpty) {
      query['cancel_url'] = cancelUrl;
    }
    return uri.replace(queryParameters: query.isEmpty ? null : query);
  }

  /// Absolute public pay-page URL for a payment link [slug]
  /// (`/pay/<slug>` on the instance origin) — the page a WebView
  /// or browser opens to pay the link.
  static Uri paymentLinkUrl(String baseUrl, String slug) {
    final base = baseUrl.replaceAll(RegExp(r'/+$'), '');
    return Uri.parse('$base/pay/${Uri.encodeComponent(slug)}');
  }

  /// Detect the checkout outcome from a navigation [uri].
  ///
  /// Rules, in order:
  /// 1. If [cancelUrl] is given and [uri] matches its origin +
  ///    path, the result is [CheckoutResult.cancelled].
  /// 2. A `status` (or `result`) query parameter decides:
  ///    `completed|success|paid` → completed,
  ///    `failed|error` → failed,
  ///    `cancelled|canceled` → cancelled,
  ///    `pending|processing` → pending.
  /// 3. If [returnUrl] is given and [uri] matches its origin +
  ///    path but carries no status, the payer returned without
  ///    an outcome — [CheckoutResult.pending] (poll the charge).
  /// 4. Anything else is [CheckoutResult.unknown] (ordinary
  ///    in-checkout navigation; keep the WebView open).
  static CheckoutResult parseCheckoutResult(
    Uri uri, {
    String? returnUrl,
    String? cancelUrl,
  }) {
    if (cancelUrl != null && _matchesOriginAndPath(uri, cancelUrl)) {
      return CheckoutResult.cancelled;
    }
    final status = (uri.queryParameters['status'] ??
            uri.queryParameters['result'] ??
            '')
        .trim()
        .toLowerCase();
    switch (status) {
      case 'completed':
      case 'success':
      case 'paid':
        return CheckoutResult.completed;
      case 'failed':
      case 'error':
        return CheckoutResult.failed;
      case 'cancelled':
      case 'canceled':
        return CheckoutResult.cancelled;
      case 'pending':
      case 'processing':
        return CheckoutResult.pending;
    }
    if (returnUrl != null && _matchesOriginAndPath(uri, returnUrl)) {
      return CheckoutResult.pending;
    }
    return CheckoutResult.unknown;
  }

  static bool _matchesOriginAndPath(Uri uri, String target) {
    final parsed = Uri.tryParse(target);
    if (parsed == null) return false;
    // Deep-link sentinels (myapp://checkout/return) have no host
    // in the http sense; compare scheme + host + path uniformly.
    return uri.scheme == parsed.scheme &&
        uri.host == parsed.host &&
        _normalisedPath(uri.path) == _normalisedPath(parsed.path);
  }

  static String _normalisedPath(String path) =>
      path.length > 1 && path.endsWith('/')
          ? path.substring(0, path.length - 1)
          : path;
}
