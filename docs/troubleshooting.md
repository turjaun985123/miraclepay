# Troubleshooting — merchant-facing

Work each section top-down: the checks are ordered cheapest
first, and each one names the screen that answers it. Most
problems are one of the five below.

## SMS not arriving (payments never verify automatically)

The chain is: wallet sends SMS → your Android phone receives it →
the MiraclePay app forwards it → the server matches it. Test each
link:

1. **Is the SMS on the phone at all?** Open the phone's messages.
   If the wallet's confirmation SMS never reached the phone, the
   problem is upstream of MiraclePay (wrong SIM, wallet sent to a
   different number, carrier delay).
2. **Is the app seeing it?** Open the app: the history/outbox
   screens show what it forwarded and what is queued. An empty
   outbox after a payment SMS arrived usually means the SMS
   permission was revoked — re-grant it from the app's rationale
   screen or Android Settings → Apps → MiraclePay → Permissions.
3. **Sender filter.** The app forwards messages from recognised
   wallet senders. If your wallet app switched to a new sender
   name/number, the message may sit unforwarded; check the app's
   history for it and report the new sender via GitHub Issues so
   the parser can learn it.
4. **Battery optimisation.** Aggressive phone vendors kill
   background apps. Exempt MiraclePay from battery optimisation
   (Android Settings → Apps → MiraclePay → Battery →
   Unrestricted) and keep the phone online — a sleeping or offline
   phone queues SMS in the outbox and forwards them when it wakes,
   which looks like a long delay, not a failure.
5. **Device key.** If the app reports authorisation failures, the
   device key is wrong or revoked: the key is an API key from
   **Dashboard → API Keys**, sent by the app as `x-device-key`.
   The API Keys page shows each key's device status — if it says
   revoked or never connected, create a fresh key, paste it into
   the app's settings, and use the app's test-connection action.
   Remember the raw key is shown once at creation.
6. **Server side.** The admin **SMS viewer** (Admin → SMS) lists
   every SMS the server received, with the parsed amount, TrxID,
   balance and outcome. Nothing there = the forward never arrived
   (back to steps 2–5). Something there with outcome `unmatched`
   = it arrived but did not match — next section.

## Payment stuck in "processing"

The transaction detail shows the state; the usual causes:

- **TrxID mismatch.** The payer typed a transaction ID that
  differs from the SMS (a transposed digit is enough). The SMS
  viewer's parsed TrxID next to the payer's submitted one makes
  this visible at a glance. Fix: correct the reference, or verify
  manually from the transaction screen if you can see the money
  in your wallet.
- **Amount mismatch.** A TrxID match with a contradicting amount
  **never** settles automatically — that is a deliberate safety
  rule, not a bug (it stops a small payment being claimed against
  a large invoice). Underpayments and overpayments go to manual
  review: check the actual received amount in the SMS, then
  decide from the transaction screen.
- **The SMS was a failure notice.** Messages saying a transfer
  failed are rejected outright by the matcher, even if they carry
  a TrxID. The payment stays pending because no money moved —
  ask the payer to retry the transfer.
- **Duplicate TrxID.** A provider reference can settle exactly
  one transaction. If the payer reuses an old TrxID, the outcome
  is `duplicate` and nothing settles twice.
- **Probable, not exact.** Matches that score below the exact
  threshold are flagged for review instead of settling. Review
  them from the dashboard rather than asking the payer to pay
  again.

## Webhook not firing

1. **Deliveries page first.** Dashboard → Webhooks shows every
   delivery with its status and the receiver's response code.
   No delivery row = the event never targeted your endpoint
   (check the endpoint is active and subscribed to that event
   type — per-event filters are easy to set too narrowly).
   A row with failures = your receiver answered non-2xx or was
   unreachable; the response is recorded there.
2. **Retries are automatic** — 8 attempts with backoff, then the
   delivery dead-letters. After fixing your receiver, use
   **Redeliver** on the dead-lettered delivery instead of waiting.
3. **Signature failures on your side** look like "not firing"
   from the merchant's chair: if your code rejects the signature,
   it drops events the platform did send. Verify against the
   endpoint's current secret and both schemes in
   [`webhooks.md`](webhooks.md) — and check you are verifying the
   raw body, not a re-serialised one.
4. **Legacy single URL vs endpoints.** A merchant with webhook
   endpoints gets deliveries per endpoint; the legacy single
   `webhook_url` is only the fallback when no endpoints exist.

## API key rejected (401 / 403)

- **401 — the key is not accepted at all.** Wrong or revoked key,
  a typo'd header, or a **test key outside sandbox**: `mp_test_…`
  keys only authenticate while the server runs in sandbox mode.
  On a production server they are refused by design — create an
  `mp_live_…` key for production.
- **403 — the key is real but not allowed.** Keys are **scoped**:
  a key created without the scope an endpoint needs (for example
  payments or SMS ingest) is refused with 403 even though it
  authenticates. Check the key's scopes on the API Keys page and
  create a key with the scopes the integration actually uses —
  keys cannot be widened after creation.
- **Device key vs API key confusion.** There is one credential:
  the Android app uses the same key as `x-device-key`, server
  integrations use it as a bearer token. A key that works in one
  place and 403s in the other is almost always a scope issue.
- A lost raw key cannot be recovered (only its hash is stored).
  Revoke it and create a new one.

## Plugin not loading

1. **Admin → Plugins** lists every plugin with its load state;
   a refused plugin shows the reason there and in the admin logs
   (`GET /admin/plugins/:id/logs` in the API).
2. **Manifest first:** `plugin.toml` must parse and carry `id`,
   `name`, `version`, `kind`, and `min_api_version`. The most
   common refusal is an API-version mismatch: `min_api_version`
   must share the core's major version (currently **1.0**) and
   not be newer than the core.
3. **Entry point:** the JS lane loads `main.js` (or the manifest's
   `entry`). A missing or misnamed file refuses the load.
4. **Installed but silent?** Check the plugin is **enabled**
   (install ≠ enable), and for gateway plugins that no native
   gateway already owns the id in `provides` — native ids always
   win. Notification/transformer dispatch counters on the plugins
   page show whether the plugin is being called at all.
5. Zip-installed plugins land in the same directory scan as
   folder plugins; a corrupt archive is rejected at install time
   with the reason shown to the admin.

## Still stuck?

Collect, before asking: the transaction id, the SMS viewer's row
for the message (time, outcome), and the server's `/health`
output. File at https://github.com/turjaun985123/miraclepay/issues
— with those three, most reports are diagnosable in one pass.
Operator-side incidents (database down, worker stalled) live in
the [operations runbook](operations/runbook.md).
