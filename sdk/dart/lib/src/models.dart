/// Typed models for the MiraclePay API surface the SDK exposes.
/// No `dynamic` maps leak from the public API: every response is
/// decoded into one of these classes.

/// A money amount: integer minor units plus an ISO 4217 currency
/// code (`{amount_minor, currency}` on the wire; docs/API.md §3.1).
class Money {
  const Money({required this.amountMinor, required this.currency});

  factory Money.fromJson(Map<String, dynamic> json) => Money(
        amountMinor: (json['amount_minor'] as num).toInt(),
        currency: json['currency'] as String,
      );

  final int amountMinor;
  final String currency;

  Map<String, dynamic> toJson() => <String, dynamic>{
        'amount_minor': amountMinor,
        'currency': currency,
      };
}

/// Input for `POST /api/v1/charges` (docs/API.md §4.5.1).
class CreateChargeInput {
  const CreateChargeInput({
    required this.merchantId,
    required this.gateway,
    required this.amountMinor,
    this.currency,
    this.customerEmail,
    this.customerPhone,
    this.reference,
  });

  final String merchantId;

  /// Gateway identifier, e.g. `bkash`.
  final String gateway;

  /// Amount in the currency's minor unit.
  final int amountMinor;

  /// ISO 4217 currency code; the server defaults to `BDT`.
  final String? currency;
  final String? customerEmail;
  final String? customerPhone;

  /// Caller's own reference for this charge.
  final String? reference;

  Map<String, dynamic> toJson() => <String, dynamic>{
        'merchant_id': merchantId,
        'gateway': gateway,
        'amount_minor': amountMinor,
        if (currency != null) 'currency': currency,
        if (customerEmail != null) 'customer_email': customerEmail,
        if (customerPhone != null) 'customer_phone': customerPhone,
        if (reference != null) 'reference': reference,
      };
}

/// A charge as returned by the charges façade (docs/API.md §4.5.1):
/// `{id, status, checkout_url, amount_minor, currency, gateway,
/// merchant_id, reference, provider_trx_id, created_at}`.
class Charge {
  const Charge({
    required this.id,
    required this.status,
    required this.checkoutUrl,
    required this.amountMinor,
    required this.currency,
    required this.gateway,
    required this.merchantId,
    required this.reference,
    required this.providerTrxId,
    required this.createdAt,
  });

  factory Charge.fromJson(Map<String, dynamic> json) => Charge(
        id: json['id'] as String,
        status: json['status'] as String,
        checkoutUrl: json['checkout_url'] as String,
        amountMinor: (json['amount_minor'] as num).toInt(),
        currency: json['currency'] as String,
        gateway: json['gateway'] as String,
        merchantId: json['merchant_id'] as String,
        reference: json['reference'] as String?,
        providerTrxId: json['provider_trx_id'] as String?,
        createdAt: json['created_at'] as String,
      );

  final String id;
  final String status;

  /// Hosted checkout path for this charge, e.g. `/checkout/<id>`.
  final String checkoutUrl;
  final int amountMinor;
  final String currency;
  final String gateway;
  final String merchantId;
  final String? reference;
  final String? providerTrxId;

  /// RFC 3339 creation timestamp.
  final String createdAt;
}

/// Input for `POST /api/v1/charges/{id}/refund`.
class RefundChargeInput {
  const RefundChargeInput({this.amountMinor, this.reason});

  /// Amount to refund in minor units; omit for the full remaining
  /// refundable amount.
  final int? amountMinor;
  final String? reason;

  Map<String, dynamic> toJson() => <String, dynamic>{
        if (amountMinor != null) 'amount_minor': amountMinor,
        if (reason != null) 'reason': reason,
      };
}

/// A refund record as returned by the refund endpoints. Its
/// `amount` is a [Money] object on the wire.
class Refund {
  const Refund({
    required this.id,
    required this.transactionId,
    required this.merchantId,
    required this.amount,
    required this.status,
    required this.reason,
    required this.providerRefundId,
    required this.createdAt,
  });

  factory Refund.fromJson(Map<String, dynamic> json) => Refund(
        id: json['id'] as String,
        transactionId: json['transaction_id'] as String,
        merchantId: json['merchant_id'] as String,
        amount: Money.fromJson(json['amount'] as Map<String, dynamic>),
        status: json['status'] as String,
        reason: json['reason'] as String?,
        providerRefundId: json['provider_refund_id'] as String?,
        createdAt: json['created_at'] as String,
      );

  final String id;
  final String transactionId;
  final String merchantId;
  final Money amount;
  final String status;
  final String? reason;
  final String? providerRefundId;
  final String createdAt;
}

/// One gateway's receiving (merchant) account number, as exposed
/// on public responses (docs/API.md §4.6.1).
class ReceivingNumber {
  const ReceivingNumber({required this.gateway, required this.number});

  factory ReceivingNumber.fromJson(Map<String, dynamic> json) =>
      ReceivingNumber(
        gateway: json['gateway'] as String,
        number: json['number'] as String,
      );

  final String gateway;
  final String number;
}

/// Per-merchant checkout branding on the public link view.
class PublicBranding {
  const PublicBranding({
    required this.displayName,
    required this.brandColor,
    required this.logoUrl,
    required this.checkoutMessage,
  });

  factory PublicBranding.fromJson(Map<String, dynamic> json) => PublicBranding(
        displayName: json['display_name'] as String?,
        brandColor: json['brand_color'] as String?,
        logoUrl: json['logo_url'] as String?,
        checkoutMessage: json['checkout_message'] as String?,
      );

  final String? displayName;
  final String? brandColor;
  final String? logoUrl;
  final String? checkoutMessage;
}

/// Merchant instructions for one gateway, on the public link view.
class GatewayInstruction {
  const GatewayInstruction({required this.gateway, required this.instructions});

  factory GatewayInstruction.fromJson(Map<String, dynamic> json) =>
      GatewayInstruction(
        gateway: json['gateway'] as String,
        instructions: json['instructions'] as String,
      );

  final String gateway;
  final String instructions;
}

/// The public pay-page data for a payment link, from
/// `GET /api/v1/payment-links/public/{slug}` (docs/API.md §4.6).
/// Payer-safe fields only.
class PublicPaymentLink {
  const PublicPaymentLink({
    required this.title,
    required this.description,
    required this.amount,
    required this.merchantName,
    required this.collectPhone,
    required this.collectEmail,
    required this.gateways,
    required this.receivingNumbers,
    required this.branding,
    required this.supportEmail,
    required this.gatewayInstructions,
  });

  factory PublicPaymentLink.fromJson(Map<String, dynamic> json) =>
      PublicPaymentLink(
        title: json['title'] as String,
        description: json['description'] as String?,
        amount: json['amount'] == null
            ? null
            : Money.fromJson(json['amount'] as Map<String, dynamic>),
        merchantName: json['merchant_name'] as String,
        collectPhone: json['collect_phone'] as bool,
        collectEmail: json['collect_email'] as bool,
        gateways: (json['gateways'] as List<dynamic>)
            .map((Object? e) => e as String)
            .toList(),
        receivingNumbers: (json['receiving_numbers'] as List<dynamic>)
            .map((Object? e) =>
                ReceivingNumber.fromJson(e as Map<String, dynamic>))
            .toList(),
        branding:
            PublicBranding.fromJson(json['branding'] as Map<String, dynamic>),
        supportEmail: json['support_email'] as String,
        gatewayInstructions: (json['gateway_instructions'] as List<dynamic>)
            .map((Object? e) =>
                GatewayInstruction.fromJson(e as Map<String, dynamic>))
            .toList(),
      );

  final String title;
  final String? description;

  /// Fixed amount, or null for an open-amount link.
  final Money? amount;
  final String merchantName;
  final bool collectPhone;
  final bool collectEmail;

  /// Gateway ids the payer may choose from.
  final List<String> gateways;
  final List<ReceivingNumber> receivingNumbers;
  final PublicBranding branding;
  final String supportEmail;
  final List<GatewayInstruction> gatewayInstructions;
}

/// Input for `POST /api/v1/payment-links/public/{slug}/pay`.
class PayPaymentLinkInput {
  const PayPaymentLinkInput({
    required this.gateway,
    this.amountMinor,
    this.customerPhone,
    this.customerEmail,
  });

  /// Gateway the customer chose to pay through, e.g. `bkash`.
  final String gateway;

  /// Required for open-amount links; ignored when the link has a
  /// fixed amount.
  final int? amountMinor;
  final String? customerPhone;
  final String? customerEmail;

  Map<String, dynamic> toJson() => <String, dynamic>{
        'gateway': gateway,
        if (amountMinor != null) 'amount_minor': amountMinor,
        if (customerPhone != null) 'customer_phone': customerPhone,
        if (customerEmail != null) 'customer_email': customerEmail,
      };
}

/// Response of `POST /api/v1/payment-links/public/{slug}/pay`: the
/// pending transaction the payment attempt created.
class PaymentLinkPayment {
  const PaymentLinkPayment({required this.transactionId, required this.status});

  factory PaymentLinkPayment.fromJson(Map<String, dynamic> json) =>
      PaymentLinkPayment(
        transactionId: json['transaction_id'] as String,
        status: json['status'] as String,
      );

  final String transactionId;

  /// Starts as `pending`.
  final String status;
}
