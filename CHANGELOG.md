# Changelog

All notable changes to MiraclePay. Versions follow the wave log
in `WAVES.md`; the API surface is specified by the OpenAPI
document the server itself serves (`GET /openapi.json`).

## [0.0.6] — 2026-11-30

The **empirical scorecard follow-up** release. The post-build
scorecard (`docs/piprapay-comparison.md` §11) re-scored v0.0.5 with
measured values and found two feasible BEHIND rows; this release
closes both:

- **Merchant overview date range** — the overview sales chart gains
  a 7/14/30/90-day range selector (persisted per browser), backed
  by the analytics endpoint's existing `?days=` window; a new
  integration test (`merchant_analytics_days_window_contract`)
  pins the series-length/clamping contract.
- **Full landing Bangla** — every landing string is externalised
  (94 `landing_*` keys, 105 tagged strings, verified key parity)
  with a nav language toggle following the stored `mp-lang`
  choice, like the payer pages. The stale "119 operations" API
  feature copy is corrected to the measured 137, and the
  open-source proof line now cites 880+ Rust tests.

889 Rust tests (was 888). No API changes.

## [0.0.5] — 2026-11-29

The **PipraPay Parity Challenge** release. A ten-agent end-to-end
audit compared MiraclePay against PipraPay's public feature
surface (`docs/piprapay-comparison.md`), and eight waves (W1–W8)
closed the gaps it found; every deferral is named and reasoned in
the comparison document (§9).

### Added
- **Landing & trust (W1):** FAQ section, original CSS product
  visual, full 14-gateway wall, Bangla landing section, working
  footer links, Open Graph / canonical meta, "built in the open"
  proof strip (no invented testimonials or social proof).
- **Merchant dashboard (W2):** payment-link QR codes (SVG),
  deactivate + expiry, transaction search / date filters / CSV
  export, invoice PDF download + send in the UI, gateway
  test-connection, password change with session revocation, new
  **Customers** and **Reports** surfaces.
- **Admin (W3):** overview date range + attention counters,
  merchant status management fixed end-to-end, admin Transactions
  and SMS viewer screens, platform gateway summary, full settings
  surface, audit-log filters/pagination in the UI.
- **Hosted checkout (W4):** dynamic gateway picker from the API,
  per-gateway merchant instructions on the pay page, proof/slip
  upload + TrxID form, support contact + wrong-payment guidance,
  still-verifying polling tail state, public FX rates.
- **Gateways & verification (W5):** Cellfin, TAP, OK Wallet,
  IBBL, DBBL Bank, BRAC Bank, Agrani Bank and SSLCommerz (hosted
  init + server-validated IPN) — 22 native adapters; Razorpay
  inbound webhook receiver; adapter-level refunds for Stripe,
  PayPal and Razorpay; per-gateway last-known balance from SMS.
- **API, SDKs, webhooks, plugins (W6):** `POST /api/v1/charges`
  simple charge façade, webhook subscriptions with per-event
  filters, enforced API-key scopes, sandbox test keys, the **PHP
  SDK** (with CI tests), plugin zip install from the admin panel.
  OpenAPI operations 119 → **137**.
- **Android (W7):** delivered-history screen, per-item outbox
  actions, daily forwarding stats, failure alerts, permissions
  rationale screen with a Settings deep-link.
- **Docs, performance, updates (W8):** merchant docs
  (getting-started, gateway setup for all 22 gateways,
  troubleshooting, Bangla quickstart), template gateway plugin,
  `scripts/install.sh` one-command VPS install, in-app update
  check (`GET /api/v1/admin/update-check`), stripped release
  binaries, arm64 server artifacts, non-blocking GHCR publish on
  version tags.

### Changed
- App version 0.0.5 across the Rust workspace, frontend, JS SDK,
  PHP SDK and the Android app (`versionCode 8`).
- Rust tests 787 (v0.0.4) → **888**; JS SDK 12 tests; PHP SDK 23
  checks — all in CI.

## [0.0.2] — unreleased

### Added
- **Runtime Postgres persistence** for all API state (28
  collections): snapshot + hydrate over the record store, with
  real-Postgres integration tests in CI. In-memory mode remains
  the no-`DATABASE_URL` fallback.
- **Live gateway calls** (sandbox by default) for bKash
  tokenized, Stripe Checkout, PayPal Orders and Razorpay Orders
  behind env credentials; signed webhook receivers for Stripe
  and PayPal and a server-verified bKash callback. Without
  credentials every provider answers NotConfigured — nothing is
  ever faked.
- **Plugin system** (see `docs/plugins.md`): psychoscript-based
  confined JS plugins + an HTTP plugin lane. Manifest
  (`plugin.toml`), host functions (allowlisted `http.fetch`,
  own-config, per-plugin KV, log, HMAC), hard runtime limits,
  admin management API + dashboard page, pilot plugins for
  manual bank transfer and BRAC Bank SMS parsing.
- **Auth completion**: password reset and email verification
  (one-time hashed tokens), session list/revoke, admin user
  suspend/activate.
- **Product depth**: merchant onboarding checklist, team
  members, API-key authentication with scope enforcement,
  dispute evidence files, payout schedules, transaction CSV
  export, dashboard search, gateway test-connection,
  payment-link analytics, receipt PDFs.
- **Production hardening**: SMTP STARTTLS, graceful shutdown
  with a final persistence snapshot, startup config validation
  (fail-fast in production), `/health/live` + `/health/ready`,
  backup/restore drill in CI, env-gated signed Android release
  builds.

### Changed
- App version 0.0.2 across the Rust workspace, frontend, JS SDK
  and the Android app (`versionCode 2`).
- Invoice/receipt PDFs now carry the correct version footer.

### Fixed
- Full AGPL-3.0 `LICENSE` at the repo root (the GitHub license
  API previously 404'd).
- Docker frontend image now takes `PUBLIC_API_URL` as a build
  argument wired through Compose — previously the bundle always
  pointed at the visitor's `localhost:8080`.

## [0.0.1] — 2026-11-26

First release: clean-room PipraPay-class payment automation —
Rust (Axum) API with 14 gateway adapters, SMS verification,
payment links, invoices, subscriptions, refunds, settlements,
disputes, webhooks with retries, TOTP 2FA, refresh-token
rotation, fraud signals, KYC, Astro dashboard (Bangla + English),
Java Android SMS forwarder. 678 Rust + 7 JS SDK tests, 89
OpenAPI operations. State was in-memory at runtime (Postgres
schema shipped); gateway adapters were spec/config only.
