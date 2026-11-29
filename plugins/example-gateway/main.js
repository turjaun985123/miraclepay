// =====================================================================
// TEMPLATE — example gateway plugin (Challenge Wave 8)
//
// A complete, commented TEMPLATE gateway plugin for a FICTIONAL
// wallet, "ExampleWallet". It is not a real integration: the
// provider host is an .invalid domain and no real money can move
// through it. Copy this folder, rename it, and adapt the three
// operations to your provider's documented API.
//
// Contract (docs/plugins.md, kind = "gateway"): implement any of
// these top-level functions; each takes one JSON argument and
// returns JSON data.
//
//   create_payment(req)    -> {provider_ref, redirect_url?, instructions?}
//   verify_payment({provider_ref})
//                          -> {verified, provider_trx_id, amount_minor, sender}
//   refund({provider_ref, amount_minor, reason})
//                          -> {provider_refund_id, status}
//
// Host functions — the ONLY outside access a plugin gets:
//   http.fetch(url, {method, headers, body}) -> {status, body}
//     (host must be in the manifest's allowed_hosts)
//   config.get(key)        this plugin's admin-set configuration
//   kv.get(key) / kv.set(key, value)
//                          this plugin's persistent store
//   log.info/warn/error(msg)
//   crypto.hmac_sha256(key, message) -> lowercase hex
//
// Rules the core enforces, worth designing around:
//  * provider_ref is required from create_payment and must stay
//    stable — verify and refund address the payment by it.
//  * The core settles a payment only when verify_payment returns
//    verified:true AND amount_minor equals the transaction amount.
//    Never round, convert loosely, or "verify" on the payer's word.
//  * Any throw / non-2xx provider answer is a provider error — the
//    core never treats it as a successful payment.
// =====================================================================

// The fictional provider's API base. A real plugin would pick the
// sandbox vs live host from config.get("sandbox").
function apiBase() {
  return config.get("sandbox")
    ? "https://api.examplewallet.invalid/sandbox/v1"
    : "https://api.examplewallet.invalid/v1";
}

// Shared headers for the fictional provider: bearer auth from the
// admin-set API key. Real providers differ (HMAC signing is what
// crypto.hmac_sha256 is for) — follow your provider's docs.
function apiHeaders() {
  return {
    "Authorization": "Bearer " + (config.get("api_key") || ""),
    "Content-Type": "application/json"
  };
}

// ---------------------------------------------------------------------
// create_payment(req)
// req: {merchant_id, amount_minor, currency, reference,
//       customer_name, customer_email, customer_phone,
//       callback_url, metadata}
// ---------------------------------------------------------------------
function create_payment(req) {
  // Ask the fictional provider to open a payment session. The
  // platform reference goes in the body so the provider can echo
  // it back for reconciliation.
  var res = http.fetch(apiBase() + "/payments", {
    method: "POST",
    headers: apiHeaders(),
    body: {
      amount_minor: req.amount_minor,
      currency: req.currency,
      reference: req.reference,
      callback_url: req.callback_url
    }
  });
  if (res.status !== 200 && res.status !== 201) {
    // Throwing surfaces a provider error; nothing is settled.
    throw new Error("examplewallet create failed: HTTP " + res.status);
  }
  var created = JSON.parse(res.body);

  // Remember what we opened, keyed by provider_ref, so
  // verify_payment can check the amount the provider reports
  // against the amount we actually asked for.
  kv.set("payment:" + created.id, {
    amount_minor: req.amount_minor,
    currency: req.currency,
    reference: req.reference
  });

  return {
    provider_ref: created.id,
    // Hosted-page providers return a URL to send the payer to:
    redirect_url: created.checkout_url || null,
    // Send-money providers instead return instructions built from
    // config (here: the receiving wallet number).
    instructions:
      "Send " + req.currency + " " + (req.amount_minor / 100) +
      " to ExampleWallet " + (config.get("merchant_wallet") || "") +
      ", then keep your transaction ID for verification."
  };
}

// ---------------------------------------------------------------------
// verify_payment({provider_ref})
// Ask the provider, server-to-server, whether this payment really
// completed, for how much, and from whom. This answer — not the
// payer's claim — is what the core settles on.
// ---------------------------------------------------------------------
function verify_payment(args) {
  var res = http.fetch(apiBase() + "/payments/" + args.provider_ref, {
    method: "GET",
    headers: apiHeaders()
  });
  if (res.status !== 200) {
    throw new Error("examplewallet verify failed: HTTP " + res.status);
  }
  var payment = JSON.parse(res.body);
  var opened = kv.get("payment:" + args.provider_ref);

  // Verified only when the provider says completed AND the amount
  // is exactly the amount create_payment opened with.
  var verified =
    payment.status === "completed" &&
    opened !== null &&
    payment.amount_minor === opened.amount_minor;

  if (!verified) {
    log.warn("examplewallet verify: not settling " + args.provider_ref +
      " (status=" + payment.status + ")");
  }
  return {
    verified: verified,
    provider_trx_id: payment.trx_id || null,
    amount_minor: payment.amount_minor,
    sender: payment.sender || null
  };
}

// ---------------------------------------------------------------------
// refund({provider_ref, amount_minor, reason})
// ---------------------------------------------------------------------
function refund(args) {
  var res = http.fetch(apiBase() + "/payments/" + args.provider_ref + "/refund", {
    method: "POST",
    headers: apiHeaders(),
    body: { amount_minor: args.amount_minor, reason: args.reason || "" }
  });
  if (res.status !== 200 && res.status !== 201) {
    throw new Error("examplewallet refund failed: HTTP " + res.status);
  }
  var refunded = JSON.parse(res.body);
  return {
    provider_refund_id: refunded.id,
    status: refunded.status || "processing"
  };
}
