/**
 * MiraclePay payment provider for Medusa (v0.0.9 Wave C).
 *
 * Clean-room implementation written from MiraclePay's own API
 * contract (docs/API.md §4.5.1 charges façade, docs/webhooks.md
 * signing) and the public Medusa payment-provider shape: a
 * provider class whose methods Medusa's payment module calls
 * (initiate / authorize / capture / refund / status / delete /
 * retrieve / update) plus a webhook handler that turns signed
 * MiraclePay deliveries into Medusa payment actions.
 *
 * Flow: `initiatePayment` creates a charge on the charges façade
 * and returns its hosted-checkout URL in the session data — the
 * storefront redirects the customer there. Settlement is proven
 * by the signed webhook (`payment.completed`), never by the
 * customer's return. `authorizePayment` re-reads the charge from
 * MiraclePay and only authorizes a completed one.
 *
 * Honesty label: stub-tested (test/provider.test.mjs, injectable
 * fetch). NOT live-tested against a real Medusa installation or
 * a live MiraclePay provider account. The class intentionally
 * has no Medusa framework imports so it can be unit-tested with
 * plain Node; `src/index.js` shows the registration shape.
 */

import { createHmac, timingSafeEqual } from "node:crypto";

/** Medusa payment-session statuses this provider reports. */
export const PaymentSessionStatus = {
  PENDING: "pending",
  AUTHORIZED: "authorized",
  CAPTURED: "captured",
  CANCELED: "canceled",
  ERROR: "error",
};

/** Map a MiraclePay charge status onto a Medusa session status. */
export function mapChargeStatus(status) {
  switch (String(status || "").toLowerCase()) {
    case "completed":
      return PaymentSessionStatus.CAPTURED;
    case "processing":
      return PaymentSessionStatus.AUTHORIZED;
    case "pending":
      return PaymentSessionStatus.PENDING;
    case "failed":
    case "cancelled":
    case "canceled":
    case "expired":
      return PaymentSessionStatus.CANCELED;
    default:
      return PaymentSessionStatus.ERROR;
  }
}

/**
 * Verify a MiraclePay webhook signature against the RAW body.
 * Mirrors sdk/js exactly: v1 = hex HMAC-SHA256 of the body;
 * v2 = header value containing "v2=" parsed as t=<unix>,v2=<hex>
 * over "{t}.{body}" with a replay tolerance (default 300 s).
 */
export function validateWebhookSignature(
  secret,
  payload,
  signatureHeader,
  toleranceSeconds = 300,
  nowSeconds = Math.floor(Date.now() / 1000),
) {
  if (!secret || !signatureHeader) return false;
  const body = Buffer.isBuffer(payload) ? payload.toString("utf8") : String(payload);
  if (signatureHeader.includes("v2=")) {
    let timestamp = null;
    let signature = null;
    for (const part of signatureHeader.split(",")) {
      const trimmed = part.trim();
      if (trimmed.startsWith("t=")) timestamp = Number(trimmed.slice(2));
      else if (trimmed.startsWith("v2=")) signature = trimmed.slice(3);
    }
    if (!timestamp || !signature) return false;
    if (Math.abs(nowSeconds - timestamp) > toleranceSeconds) return false;
    const expected = createHmac("sha256", secret)
      .update(`${timestamp}.${body}`)
      .digest("hex");
    return safeEqualHex(expected, signature);
  }
  const expected = createHmac("sha256", secret).update(body).digest("hex");
  return safeEqualHex(expected, signatureHeader.trim());
}

function safeEqualHex(expected, given) {
  const a = Buffer.from(expected.toLowerCase(), "utf8");
  const b = Buffer.from(String(given).toLowerCase(), "utf8");
  return a.length === b.length && timingSafeEqual(a, b);
}

/** Pick the signature header: prefer v2, fall back to v1. */
export function signatureHeader(headers) {
  let v1 = "";
  let v2 = "";
  for (const [name, value] of Object.entries(headers || {})) {
    const lower = name.toLowerCase();
    if (lower === "x-miraclepay-signature-v2") v2 = String(value);
    else if (lower === "x-miraclepay-signature") v1 = String(value);
  }
  return v2 || v1;
}

export class MiraclePayProvider {
  static identifier = "miraclepay";

  /**
   * @param {object} options
   * @param {string} options.apiBaseUrl  MiraclePay instance origin.
   * @param {string} options.apiKey      Merchant API key (payments_write;
   *                                     payments_read for status reads).
   * @param {string} options.merchantId  Merchant charges are collected for.
   * @param {string} [options.gateway]   Gateway id for charges (default "bkash").
   * @param {string} [options.webhookSecret] whsec_… of the webhook endpoint.
   * @param {Function} [options.fetch]   Injectable fetch (tests).
   */
  constructor(options = {}) {
    this.apiBaseUrl = String(options.apiBaseUrl || "").replace(/\/+$/, "");
    this.apiKey = options.apiKey || "";
    this.merchantId = options.merchantId || "";
    this.gateway = options.gateway || "bkash";
    this.webhookSecret = options.webhookSecret || "";
    this.fetch = options.fetch || globalThis.fetch;
  }

  /** True only when every credential the flow needs is present. */
  isConfigured() {
    return Boolean(this.apiBaseUrl && this.apiKey && this.merchantId);
  }

  requireConfigured() {
    if (!this.isConfigured()) {
      throw new Error(
        "MiraclePay provider is not configured: apiBaseUrl, apiKey and merchantId are required.",
      );
    }
  }

  async request(method, path, body) {
    this.requireConfigured();
    const response = await this.fetch(`${this.apiBaseUrl}${path}`, {
      method,
      headers: {
        accept: "application/json",
        "content-type": "application/json",
        authorization: `Bearer ${this.apiKey}`,
      },
      body: body === undefined ? undefined : JSON.stringify(body),
    });
    const text = await response.text();
    let decoded = null;
    try {
      decoded = text ? JSON.parse(text) : null;
    } catch {
      decoded = null;
    }
    if (response.status < 200 || response.status >= 300 || !decoded) {
      const message =
        decoded?.error?.message || decoded?.error || `HTTP ${response.status}`;
      throw new Error(`MiraclePay request failed: ${message}`);
    }
    return decoded;
  }

  checkoutUrl(charge) {
    const url = String(charge.checkout_url || "");
    if (url.startsWith("http://") || url.startsWith("https://")) return url;
    return `${this.apiBaseUrl}/${url.replace(/^\/+/, "")}`;
  }

  /**
   * Create a payment session: a MiraclePay charge whose hosted
   * checkout URL the storefront redirects the customer to.
   * `input.amount` is in minor units (Medusa v2 convention for
   * this provider — documented in the README); `input.currency_code`
   * is the ISO code; `input.context` may carry the cart/session
   * reference and customer email.
   */
  async initiatePayment(input) {
    const amountMinor = Math.round(Number(input.amount));
    if (!Number.isFinite(amountMinor) || amountMinor <= 0) {
      throw new Error("MiraclePay initiatePayment: amount must be positive minor units.");
    }
    const reference =
      input.context?.reference ||
      input.context?.cart_id ||
      input.context?.session_id ||
      undefined;
    const charge = await this.request("POST", "/api/v1/charges", {
      merchant_id: this.merchantId,
      gateway: this.gateway,
      amount_minor: amountMinor,
      currency: String(input.currency_code || "BDT").toUpperCase(),
      customer_email: input.context?.customer?.email || undefined,
      reference: reference ? `medusa-${reference}` : undefined,
    });
    if (!charge.id || !charge.checkout_url) {
      throw new Error("MiraclePay charge response is missing id/checkout_url.");
    }
    return {
      id: charge.id,
      status: mapChargeStatus(charge.status),
      data: {
        charge_id: charge.id,
        checkout_url: this.checkoutUrl(charge),
        reference: charge.reference || null,
      },
    };
  }

  /**
   * Authorize: re-read the charge server-side. Only a completed
   * charge authorizes (as captured — MiraclePay settles in one
   * step); anything else stays pending/canceled, never a fake
   * authorization.
   */
  async authorizePayment(sessionData) {
    const charge = await this.retrieveCharge(sessionData);
    return {
      status: mapChargeStatus(charge.status),
      data: { ...sessionData, charge_id: charge.id, charge_status: charge.status },
    };
  }

  /** Capture is a no-op re-read: MiraclePay captures on completion. */
  async capturePayment(sessionData) {
    const charge = await this.retrieveCharge(sessionData);
    return {
      status: mapChargeStatus(charge.status),
      data: { ...sessionData, charge_id: charge.id, charge_status: charge.status },
    };
  }

  async getPaymentStatus(sessionData) {
    const charge = await this.retrieveCharge(sessionData);
    return { status: mapChargeStatus(charge.status), data: sessionData };
  }

  async retrievePayment(sessionData) {
    return this.retrieveCharge(sessionData);
  }

  async retrieveCharge(sessionData) {
    const id = sessionData?.charge_id || sessionData?.id;
    if (!id) throw new Error("MiraclePay: session data has no charge_id.");
    return this.request("GET", `/api/v1/charges/${encodeURIComponent(id)}`);
  }

  /** Refund (part of) a charge through the charges façade. */
  async refundPayment(sessionData, amount) {
    const id = sessionData?.charge_id || sessionData?.id;
    if (!id) throw new Error("MiraclePay: session data has no charge_id.");
    const body = {};
    if (amount !== undefined && amount !== null) {
      body.amount_minor = Math.round(Number(amount));
    }
    const refund = await this.request(
      "POST",
      `/api/v1/charges/${encodeURIComponent(id)}/refund`,
      body,
    );
    return { data: { ...sessionData, refund_id: refund.id || null } };
  }

  /** Delete = cancel locally; an unpaid charge simply expires. */
  async deletePayment(sessionData) {
    return { status: PaymentSessionStatus.CANCELED, data: sessionData };
  }

  /** Update is not supported by the façade; re-initiate instead. */
  async updatePayment() {
    throw new Error(
      "MiraclePay provider does not support updating a payment session; initiate a new one.",
    );
  }

  /**
   * Turn one signed webhook delivery into a Medusa payment
   * action. Returns `{ action, data }` where action is one of
   * "captured" (payment.completed), "failed", or "not_supported"
   * (acknowledged, ignored). Throws on a bad signature — an
   * unverifiable delivery must never settle an order.
   *
   * @param {{headers: object, rawData: Buffer|string}} payload
   */
  async getWebhookActionAndData(payload) {
    if (!this.webhookSecret) {
      throw new Error("MiraclePay webhook secret is not configured.");
    }
    const signature = signatureHeader(payload.headers);
    if (
      !signature ||
      !validateWebhookSignature(this.webhookSecret, payload.rawData, signature)
    ) {
      throw new Error("MiraclePay webhook: invalid signature.");
    }
    const body =
      typeof payload.rawData === "string" || Buffer.isBuffer(payload.rawData)
        ? JSON.parse(payload.rawData.toString("utf8"))
        : payload.rawData;
    const inner = body?.payload || {};
    const sessionId = inner.transaction_id || "";
    if (body?.event_type === "payment.completed") {
      return {
        action: "captured",
        data: {
          session_id: sessionId,
          amount: inner.amount_minor,
          reference: inner.reference || null,
        },
      };
    }
    if (body?.event_type === "payment.failed") {
      return { action: "failed", data: { session_id: sessionId } };
    }
    return { action: "not_supported", data: { session_id: sessionId } };
  }
}

export default MiraclePayProvider;
