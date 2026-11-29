# Getting started — the merchant path, end to end

This guide takes a new merchant from nothing to a verified first
payment, in order. It assumes no programming. Deeper topics link
out to the specialist documents at each step.

**The shape of the whole thing, in one paragraph:** you run (or are
given) a MiraclePay server. You create an account and a merchant,
tell MiraclePay the wallet number customers should send money to,
and put the MiraclePay Android app on the phone that receives that
wallet's SMS. A customer pays your wallet, the wallet's confirmation
SMS reaches that phone, the app forwards it, MiraclePay matches it
to the pending payment (transaction ID + amount + sender), the
payment completes, and your webhook — if you set one — is told.

---

## 1. Install the server

Two supported routes:

- **One-command install (VPS / bare metal):**
  `curl -fsSL https://raw.githubusercontent.com/turjaun985123/miraclepay/main/scripts/install.sh | sh`
  downloads the latest release binaries, installs them to
  `/opt/miraclepay`, and writes a systemd unit. See
  [`deployment/bare-metal.md`](deployment/bare-metal.md) for the
  manual equivalent and the environment variables you must set
  (`JWT_SECRET`, `DATABASE_URL`, `ADMIN_EMAIL` / `ADMIN_PASSWORD`).
- **Docker:** `docker compose up -d --build` — see
  [`deployment/docker.md`](deployment/docker.md).

Minimum spec and the production topology are in the README's
quickstart. Confirm the server is up before continuing:

```bash
curl -s http://localhost:8080/health
# {"status":"ok", ... "db":"postgres","sandbox":false}
```

In production `db` should say `postgres` and `sandbox` should be
`false`. Anything else is a misconfiguration — see the
[operations runbook](operations/runbook.md).

> Shared (cPanel-style) hosting cannot run MiraclePay: it is a
> compiled Rust binary plus PostgreSQL, not a PHP application.
> A small VPS is the intended home.

## 2. Register and verify your email

1. Open the server in a browser and choose **Create account**.
2. Register with your name, email and a password.
3. Open the verification email and follow its link. Unverified
   accounts can sign in, but merchant actions that depend on a
   confirmed address stay blocked until verification completes.
4. Sign in. On first sign-in you are asked to create a **merchant**
   (your business): name, and the details you want customers to see
   at checkout. You can create more merchants later; gateways,
   payment links and API keys all belong to one merchant.

## 3. Configure a bKash personal gateway

1. Go to **Dashboard → Gateways**.
2. Click the **bKash** card.
3. Set **Merchant number** to the bKash personal/agent number that
   will receive customer payments — this is the number shown to
   payers at checkout, so enter it exactly as customers should send
   to it.
4. Tick **Enabled**. Leave **Sandbox** off for real money (sandbox
   is for test credentials; a personal number has no sandbox).
5. Save, then use **Test connection** if it is offered for the
   gateway — for a personal number the real test is the first small
   payment in step 6.

That is the whole configuration for SMS-verified personal
gateways: the number is the identity. API-credential gateways
(bKash tokenized, Stripe, …) take keys in the same form — every
gateway's fields are listed in
[`gateway-setup.md`](gateway-setup.md).

## 4. Install the Android app and pair it

The app is what makes verification automatic: it forwards the
wallet's confirmation SMS to your server.

1. **Create a device API key first.** In the dashboard go to
   **Dashboard → API Keys**, create a key, and copy the raw key —
   it is shown **once**. There is no separate device credential:
   this same key is the device key (the app sends it in the
   `x-device-key` header).
2. **Install the app** on the Android phone whose SIM receives the
   bKash SMS (the release APK is attached to each GitHub release).
3. Open the app and enter:
   - **Server URL** — your server's public address, e.g.
     `https://pay.example.com` (the phone must be able to reach it;
     `localhost` on the phone is the phone, not your server).
   - **Device key** — the API key from step 1.
4. Grant the SMS permission when asked — the rationale screen
   explains why; without it the app can see nothing. Also exempt
   the app from battery optimisation when the phone offers it, or
   Android may sleep the forwarder (see
   [`troubleshooting.md`](troubleshooting.md)).
5. Use the app's **Test connection** action: it probes the server
   and confirms the key is accepted. The dashboard's API Keys page
   shows the key's device status once the phone has connected.

Keep that phone charged, online, and with the wallet SIM in it —
it is part of your payment infrastructure now.

## 5. Create a payment link

1. Go to **Dashboard → Payment Links** and create a link: amount
   (or let the payer choose, where offered), title, and the
   gateways to offer — include bKash.
2. Optionally set an expiry or a maximum number of uses.
3. Copy the link (or its QR code) and share it wherever you sell:
   a Facebook page, a chat thread, a printed card.

## 6. Take a first payment

Use a second phone/wallet for this test so you see exactly what a
customer sees:

1. Open the payment link. The pay page shows the amount, your
   business name, the gateways you offered, and — for bKash — the
   receiving number from step 3 with a copy button.
2. Send the money from the customer's bKash app to that number.
3. Enter the **transaction ID (TrxID)** and the sender number in
   the pay-page form and submit. (The SMS path in step 4 can settle
   the payment even before this form is used; the form is how the
   payer claims the payment explicitly.)
4. Watch the dashboard: the transaction moves to **completed**
   when the forwarded SMS matches on TrxID + amount + sender.
   The pay page polls and shows the confirmed state to the payer.

If it does not complete within a minute or two, work through
[`troubleshooting.md`](troubleshooting.md) — SMS not arriving and
TrxID/amount mismatches are the two usual causes, and both are
diagnosable from the admin SMS viewer and the transaction detail.

## 7. What the customer sees

- A hosted pay page with your business name, the amount, the
  offered gateways, and per-gateway instructions (send-money steps
  written for that wallet, including the receiving number).
- A form for the TrxID and sender number after they pay, plus
  guidance for the "I paid the wrong amount / wrong number" case
  and your support contact where you configured one.
- A live status area: still-verifying while the SMS is in flight,
  then a clear completed state. No account, no app install, and
  Bangla is available across the payer flow.

## 8. Set a webhook (optional, for your own systems)

If a shop system, bot, or spreadsheet automation should react the
moment a payment completes:

1. Go to **Dashboard → Webhooks** and add an endpoint: your HTTPS
   URL and the events you want (start with `payment.completed`).
2. Copy the signing secret the endpoint is issued.
3. Verify signatures on your side before trusting a delivery —
   both signing schemes, the retry schedule (8 attempts, then
   dead-letter), and the redeliver button on the deliveries page
   are documented in [`webhooks.md`](webhooks.md).

No webhook? No problem — the dashboard, invoices, and CSV exports
cover manual operation completely.

---

## Where to go next

| Need | Document |
|---|---|
| Every gateway's fields | [`gateway-setup.md`](gateway-setup.md) |
| Something not working | [`troubleshooting.md`](troubleshooting.md) |
| REST API + OpenAPI | [`API.md`](API.md) |
| Webhook signing/retries | [`webhooks.md`](webhooks.md) |
| Writing a plugin | [`plugins.md`](plugins.md) |
| Day-2 operations | [`operations/runbook.md`](operations/runbook.md) |
| Upgrades + rollback | [`operations/upgrade-guide.md`](operations/upgrade-guide.md) |
| Bangla quickstart | [`bn/quickstart.md`](bn/quickstart.md) |
