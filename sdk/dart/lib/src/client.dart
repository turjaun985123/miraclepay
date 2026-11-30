import 'dart:convert';

import 'exception.dart';
import 'models.dart';
import 'transport.dart';

/// MiraclePay Dart SDK — a thin client for the MiraclePay REST
/// API, mirroring the PHP SDK (`sdk/php`) contract. Every method
/// maps to exactly one API operation.
///
/// Auth: pass either [token] (a JWT from
/// `POST /api/v1/auth/login`) or [apiKey] (a merchant API key,
/// `mp_live_…` / `mp_test_…`). The credential is sent as
/// `Authorization: Bearer <credential>` (docs/API.md §2.1–2.2);
/// the token wins when both are given, exactly as in the PHP SDK.
///
/// The HTTP transport is injectable via [transport] (tests use
/// this to stub the network); without one, `package:http` is used.
class MiraclePayClient {
  MiraclePayClient({
    required String baseUrl,
    this.token,
    this.apiKey,
    HttpTransport? transport,
  })  : baseUrl = baseUrl.replaceAll(RegExp(r'/+$'), ''),
        _transport = transport ?? HttpTransportImpl() {
    if (baseUrl.isEmpty) {
      throw ArgumentError('MiraclePayClient: baseUrl is required');
    }
  }

  /// API origin, e.g. `https://pay.example.com` (no trailing slash).
  final String baseUrl;

  /// JWT access token, when authenticating as a user.
  final String? token;

  /// Merchant API key, used when no [token] is set.
  final String? apiKey;

  final HttpTransport _transport;

  // -- Charges (the simple façade) -----------------------------------

  /// POST /api/v1/charges — create a charge and get its
  /// hosted-checkout URL back.
  Future<Charge> createCharge(CreateChargeInput input) async {
    final json = await request('POST', '/api/v1/charges', input.toJson());
    return Charge.fromJson(json);
  }

  /// GET /api/v1/charges/{id} — read a charge back, incl. status.
  Future<Charge> getCharge(String id) async {
    final json =
        await request('GET', '/api/v1/charges/${Uri.encodeComponent(id)}');
    return Charge.fromJson(json);
  }

  /// POST /api/v1/charges/{id}/refund — refund (part of) a charge.
  /// Returns the created refund record.
  Future<Refund> refundCharge(
    String id, [
    RefundChargeInput input = const RefundChargeInput(),
  ]) async {
    final json = await request(
      'POST',
      '/api/v1/charges/${Uri.encodeComponent(id)}/refund',
      input.toJson(),
    );
    return Refund.fromJson(json);
  }

  // -- Payment links (public API) --------------------------------------

  /// GET /api/v1/payment-links/public/{slug} — public pay-page
  /// data for a link. No credential is required (the slug is the
  /// capability); a configured credential is still sent, as in the
  /// sibling SDKs, and the server ignores it on public routes.
  Future<PublicPaymentLink> getPublicPaymentLink(String slug) async {
    final json = await request(
      'GET',
      '/api/v1/payment-links/public/${Uri.encodeComponent(slug)}',
    );
    return PublicPaymentLink.fromJson(json);
  }

  /// POST /api/v1/payment-links/public/{slug}/pay — pay a link.
  /// Returns the created transaction's id and status (`pending`).
  Future<PaymentLinkPayment> createPaymentLinkPayment(
    String slug,
    PayPaymentLinkInput input,
  ) async {
    final json = await request(
      'POST',
      '/api/v1/payment-links/public/${Uri.encodeComponent(slug)}/pay',
      input.toJson(),
    );
    return PaymentLinkPayment.fromJson(json);
  }

  // -- Transport ---------------------------------------------------------

  /// Core request helper. Returns the decoded JSON object body
  /// (an empty map for an empty response).
  ///
  /// Throws [MiraclePayException] carrying the HTTP status and the
  /// API error body on a non-2xx response.
  Future<Map<String, dynamic>> request(
    String method,
    String path, [
    Map<String, dynamic>? body,
  ]) async {
    final headers = <String, String>{'accept': 'application/json'};
    final credential = token ?? apiKey;
    if (credential != null) {
      headers['authorization'] = 'Bearer $credential';
    }
    String? rawBody;
    if (body != null) {
      headers['content-type'] = 'application/json';
      rawBody = jsonEncode(body);
    }

    final response =
        await _transport.send(method, Uri.parse('$baseUrl$path'), headers, rawBody);
    final text = response.body;

    Object? parsed;
    if (text.isNotEmpty) {
      try {
        parsed = jsonDecode(text);
      } on FormatException {
        parsed = text;
      }
    }
    final status = response.statusCode;
    if (status < 200 || status >= 300) {
      String? message;
      String? code;
      if (parsed is Map<String, dynamic>) {
        final error = parsed['error'];
        if (error is Map<String, dynamic>) {
          message = error['message'] as String?;
          code = (error['code'] ?? parsed['code']) as String?;
        } else if (error is String) {
          message = error;
          code = parsed['code'] as String?;
        }
      }
      throw MiraclePayException(
        message != null && message.isNotEmpty ? message : 'HTTP $status',
        status: status,
        code: code,
        body: parsed,
      );
    }
    return parsed is Map<String, dynamic> ? parsed : <String, dynamic>{};
  }
}
