/**
 * Dependency-free tests for the MiraclePay Medusa provider.
 * Run with:  node --test integrations/medusa/test/
 * The MiraclePay API is stubbed at the fetch layer.
 */
import assert from "node:assert/strict";
import { createHmac } from "node:crypto";
import { test } from "node:test";

import {
  MiraclePayProvider,
  PaymentSessionStatus,
  mapChargeStatus,
  validateWebhookSignature,
} from "../src/provider.js";

function stubFetch(handler) {
  const calls = [];
  const fetch = async (url, init) => {
    calls.push({ url, init });
    const { status, body } = handler(url, init);
    return {
      status,
      text: async () => (typeof body === "string" ? body : JSON.stringify(body)),
    };
  };
  return { fetch, calls };
}

function provider(fetch) {
  return new MiraclePayProvider({
    apiBaseUrl: "https://pay.example.com",
    apiKey: "mp_live_testkey",
    merchantId: "mch_1",
    gateway: "bkash",
    webhookSecret: "whsec_test",
    fetch,
  });
}

test("mapChargeStatus covers the charge lifecycle", () => {
  assert.equal(mapChargeStatus("completed"), PaymentSessionStatus.CAPTURED);
  assert.equal(mapChargeStatus("processing"), PaymentSessionStatus.AUTHORIZED);
  assert.equal(mapChargeStatus("pending"), PaymentSessionStatus.PENDING);
  assert.equal(mapChargeStatus("failed"), PaymentSessionStatus.CANCELED);
  assert.equal(mapChargeStatus("whatever"), PaymentSessionStatus.ERROR);
});

test("initiatePayment creates a charge and returns the hosted URL", async () => {
  const { fetch, calls } = stubFetch(() => ({
    status: 201,
    body: { id: "txn_1", status: "pending", checkout_url: "/checkout/txn_1", reference: "medusa-cart_9" },
  }));
  const session = await provider(fetch).initiatePayment({
    amount: 125050,
    currency_code: "bdt",
    context: { cart_id: "cart_9", customer: { email: "buyer@example.com" } },
  });
  assert.equal(session.id, "txn_1");
  assert.equal(session.status, "pending");
  assert.equal(session.data.checkout_url, "https://pay.example.com/checkout/txn_1");
  const sent = JSON.parse(calls[0].init.body);
  assert.equal(calls[0].url, "https://pay.example.com/api/v1/charges");
  assert.equal(sent.amount_minor, 125050);
  assert.equal(sent.currency, "BDT");
  assert.equal(sent.reference, "medusa-cart_9");
  assert.equal(calls[0].init.headers.authorization, "Bearer mp_live_testkey");
});

test("unconfigured provider refuses instead of faking success", async () => {
  const p = new MiraclePayProvider({ fetch: async () => { throw new Error("no"); } });
  assert.equal(p.isConfigured(), false);
  await assert.rejects(
    () => p.initiatePayment({ amount: 100, currency_code: "BDT" }),
    /not configured/,
  );
});

test("provider failure surfaces as an error", async () => {
  const { fetch } = stubFetch(() => ({
    status: 400,
    body: { error: { message: "unknown gateway" } },
  }));
  await assert.rejects(
    () => provider(fetch).initiatePayment({ amount: 100, currency_code: "BDT" }),
    /unknown gateway/,
  );
});

test("authorize only authorizes a completed charge", async () => {
  const pending = stubFetch(() => ({ status: 200, body: { id: "txn_1", status: "pending" } }));
  const a = await provider(pending.fetch).authorizePayment({ charge_id: "txn_1" });
  assert.equal(a.status, "pending");

  const done = stubFetch(() => ({ status: 200, body: { id: "txn_1", status: "completed" } }));
  const b = await provider(done.fetch).authorizePayment({ charge_id: "txn_1" });
  assert.equal(b.status, "captured");
});

test("refund posts to the charges façade", async () => {
  const { fetch, calls } = stubFetch(() => ({ status: 201, body: { id: "ref_1" } }));
  const out = await provider(fetch).refundPayment({ charge_id: "txn_1" }, 5000);
  assert.equal(out.data.refund_id, "ref_1");
  assert.equal(calls[0].url, "https://pay.example.com/api/v1/charges/txn_1/refund");
  assert.equal(JSON.parse(calls[0].init.body).amount_minor, 5000);
});

test("webhook signature validation v1 + v2 + tamper", () => {
  const secret = "whsec_test";
  const body = JSON.stringify({ event_type: "payment.completed", payload: { transaction_id: "txn_1" } });
  const v1 = createHmac("sha256", secret).update(body).digest("hex");
  assert.equal(validateWebhookSignature(secret, body, v1), true);
  assert.equal(validateWebhookSignature(secret, body + " ", v1), false);
  const now = 1_700_000_000;
  const v2 = `t=${now},v2=${createHmac("sha256", secret).update(`${now}.${body}`).digest("hex")}`;
  assert.equal(validateWebhookSignature(secret, body, v2, 300, now), true);
  assert.equal(validateWebhookSignature(secret, body, v2, 300, now + 301), false);
});

test("webhook action: completed captures, bad signature throws", async () => {
  const p = provider(async () => { throw new Error("unused"); });
  const body = JSON.stringify({
    event_type: "payment.completed",
    payload: { transaction_id: "txn_1", amount_minor: 125050, reference: "medusa-cart_9" },
  });
  const sig = createHmac("sha256", "whsec_test").update(body).digest("hex");
  const action = await p.getWebhookActionAndData({
    headers: { "x-miraclepay-signature": sig },
    rawData: Buffer.from(body),
  });
  assert.equal(action.action, "captured");
  assert.equal(action.data.session_id, "txn_1");
  assert.equal(action.data.amount, 125050);

  await assert.rejects(
    () =>
      p.getWebhookActionAndData({
        headers: { "x-miraclepay-signature": "0".repeat(64) },
        rawData: Buffer.from(body),
      }),
    /invalid signature/,
  );

  const failedBody = JSON.stringify({
    event_type: "payment.failed",
    payload: { transaction_id: "txn_1" },
  });
  const failedSig = createHmac("sha256", "whsec_test").update(failedBody).digest("hex");
  const failed = await p.getWebhookActionAndData({
    headers: { "x-miraclepay-signature": failedSig },
    rawData: failedBody,
  });
  assert.equal(failed.action, "failed");
});
