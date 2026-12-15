/**
 * MiraclePay payment provider for Medusa — package entry
 * (v0.0.9 Wave C).
 *
 * Registration shape (Medusa v2 payment module): add the
 * provider to `medusa-config` under the payment module's
 * `providers` with options from the environment:
 *
 *   {
 *     resolve: "@miraclepay/medusa-provider",
 *     id: "miraclepay",
 *     options: {
 *       apiBaseUrl: process.env.MIRACLEPAY_API_BASE_URL,
 *       apiKey: process.env.MIRACLEPAY_API_KEY,
 *       merchantId: process.env.MIRACLEPAY_MERCHANT_ID,
 *       gateway: process.env.MIRACLEPAY_GATEWAY || "bkash",
 *       webhookSecret: process.env.MIRACLEPAY_WEBHOOK_SECRET,
 *     },
 *   }
 *
 * The storefront redirects the customer to
 * `session.data.checkout_url` after initiating payment; the
 * signed webhook settles the order. See README.md.
 *
 * Honesty label: stub-tested, not live-tested against a real
 * Medusa installation.
 */

import { MiraclePayProvider } from "./provider.js";

export { MiraclePayProvider, PaymentSessionStatus, mapChargeStatus } from "./provider.js";
export { validateWebhookSignature, signatureHeader } from "./provider.js";
export default MiraclePayProvider;
