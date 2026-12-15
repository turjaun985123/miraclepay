# Changelog

All notable changes to MiraclePay. Versions follow the wave log
in `WAVES.md`; the API surface is specified by the OpenAPI
document the server itself serves (`GET /openapi.json`).

## [0.0.11] — 2026-12-15

**Design programme (Waves D1+D2).** Screenshot audit of v0.0.10
found component CSS Astro-scoped away in BaseLayout (dashboard/
admin/pay/checkout/auth/public largely unstyled); D1+D2 fix the
system end-to-end. Reviewer re-shot 170 PNGs from the CI binary:
APPROVED, overflow 0/170, `support@example.com` 0/170. Scores:
landing 4.3, pay/checkout 4.2, public 3.6, auth 4.2, dashboard
4.0, admin 3.8 (before 3.4/1.9/1.8/1.6/1.5/1.5).

- Global component CSS, CSP blob: + text badges, brand-contrast
  ≥4.5 CI gate, dark chart/shadow completeness, sticky mobile
  bars, pay fee parity, humanised login error.
- Support email empty by default (placeholder domains suppressed
  in payer payloads); checkout/webhooks fit 390px; Reports chart
  and other JS-created elements styled via :global.
- 44px tap targets, self-hosted Hind Siliguri (OFL, no CDN),
  shell icons, StatCard adoption, toast/confirm fixes,
  transactions live filter, legacy aliases removed + lint ban.
- Android: nav-bar icons, M3 roles, legacy launcher icons,
  48dp targets, a11y headings/live regions, sandbox identity;
  strings 149+2 plurals EN/BN. Android versionCode 14.
- Open: dashboard/public BN depth, broader state adoption,
  Android runtime on device. See docs/design-analysis.md.

## [0.0.10] — 2026-12-15

**Wave D** (frontend/Android) completes the function-by-function
programme; matrix score moves to **PARITY 254 / BEHIND 48 /
MISSING 18** (AHEAD 65, N-A 4, total 389):

- Dashboard Bangla/i18n depth (233 keys, checker in CI),
  custom-domain + allowed-domains settings UI, connect-device QR
  pairing page + app pairing import, privacy/data-deletion/
  support/docs/setup pages, CONTRIBUTING/FUNDING, landing truth
  fixes.
- Android Keystore AES-GCM encrypted credentials (plaintext
  migration), manager panel (connect/login/transactions, read-only
  users, activity summary), https-only server-URL rule; strings
  151=151 EN/BN.
- **Counts:** 989 Rust tests, 166 API operations / 145 paths,
  29 gateways, 31 frontend pages, Android versionCode 13.
  Honest remainders: dashboard JS bodies largely English (S4),
  manager users read-only, activity summary not live, no
  real-time push.

## [0.0.9] — 2026-12-15

The **function-by-function** release: a 389-row audit against
PipraPay's public surface (`docs/piprapay-function-matrix.md`) and
three merged gap waves moved the score from PARITY 162 / BEHIND 92 /
MISSING 66 to **PARITY 237 / BEHIND 57 / MISSING 26** (AHEAD 65,
N-A 4):

- **Wave A (money/API):** per-gateway payer fees + min/max limits,
  customer_name/metadata, return/cancel/per-payment webhook URLs,
  domain whitelist, webhook events 12 → 17, W8-F1 fix, OpenAPI
  completeness, V2 aliases.
- **Wave B (platform):** scheduler (subscription billing, settlement
  auto-run, expiry sweep, dispatch), notifications inbox, SMTP
  settings, team/RBAC invites + enforcement, TOTP recovery codes.
- **Wave C (gateways/integrations):** Bank Asia/EBL/Standard
  Chartered/City Bank + Binance Pay (**29 gateways**), invoice
  pay-links, recurring payment links, SMMCrowd + Medusa modules,
  WooCommerce HPOS/block checkout, Dart WebView helper.
- **Counts:** 989 Rust tests, 166 API operations / 145 paths,
  Android versionCode 12. Wave D (frontend/Android polish) stopped
  on an execution-risk flag in its clone and is not in this release.

## [0.0.8] — 2026-12-02

The **EVERYTHING** release — every remaining feasible deferred item
from the PipraPay comparison (§9) closed, and the v0.0.7 audit's
UNVERIFIED list exercised live (W7):

- **Gateways 23 → 24:** aamarPay (server-validated IPN) and a native
  manual **crypto** gateway (BTC/USDT addresses, tx-hash submission,
  merchant-confirm settlement; no on-chain verification, labelled).
- **Inbound webhooks:** Paytm (full checksum) and PhonePe (X-VERIFY)
  receivers with the standard 503/400/settle/idempotent semantics.
- **Custom domains (tenancy-lite):** a merchant's hosted pay and
  checkout resolve under their own domain; cross-merchant slugs 404.
- **Integrations:** WooCommerce plugin + WHMCS module (PHP, live
  proof both directions against the sandbox binary) and a **Dart
  SDK** (charges, public links, dual-scheme webhook validation).
- **Android:** prod/sandbox product flavours, Material You dynamic
  colour (API 31+, token-palette fallback), language-neutral failure
  history (`mpf1:` codes, localised at display), EN/BN strings 90/90.
- **W7 live verification:** valid-zip plugin install → enable →
  gateway settles a real payment; 5× SIGKILL mid-write trials
  against Postgres (0 duplicates, 0 corruption, 0 flushed writes
  lost); published GHCR image pulled + run in CI (health + landing);
  password-reset and email-verification completed end-to-end with
  real tokens captured from an SMTP sink.

## [0.0.7] — 2026-11-30

The **deep-audit fix** release. An eleven-agent empirical audit of
the v0.0.6 release binary found two critical defects and a tail of
high/medium findings; this release fixes all of them:

- **Webhooks now deliver.** A delivery executor runs inside the API
  process: pending deliveries are POSTed with the documented
  v1/v2 HMAC signing (per-endpoint `secret`, returned at creation),
  attempts are recorded, failures retry with backoff and exhaust
  to `failed`. Payment-link pays now emit `payment.created`. The
  worker binary remains a heartbeat stub and says so; delivery
  lives in the API.
- **Admin seeding fixed.** `seed_admin` no longer aborts when an
  unrelated user exists, so `SANDBOX_MODE=1` + `ADMIN_*` actually
  creates the admin.
- **JWT merchant scoping.** Transactions, refunds, search and CSV
  export resolve scope from the caller's owned merchants when the
  token carries no merchant claim (owner JWTs work again; API-key
  behaviour unchanged).
- **SMS settlement hardened.** Hyphenated payer numbers parse;
  exact settlement validates the envelope sender against the
  gateway's known sender identities and blocks when the SMS payer
  contradicts the payer recorded at checkout submit — the audit's
  live spoof (envelope "RandomFraud") no longer settles.
- **BRAC Bank settles.** The native template extracts Ref No +
  Avl Bal, and the plugin-parser fallback also runs on partial
  (probable) native parses, in ingest and in `/sms/parse` preview
  (labelled `via: plugin_parser`).
- **Over-refund closed.** Refunds in pending/processing/succeeded
  states count against the payment amount on both refund entry
  points; excess is a 422 envelope error.
- **Receiving numbers** are exposed on checkout/payment-link for
  cellfin, tap, okwallet, ibbl, dbblbank, bracbank and agrani too.
- **Error envelope everywhere.** Extractor rejections (415/422/…)
  return the `{error, code, status}` envelope across the API;
  `PUT /admin/settings` checks admin before validating the body.
  Unconfigured-gateway errors are structured
  (`gateway_not_configured`).
- **Plugin gateways confirmable by merchants.**
  `POST /transactions/:id/confirm` dispatches to the plugin
  gateway's confirm for the owning merchant (manual-bank-transfer
  settles without an admin).
- **Checkout submit** accepts `processing` payments (gateway
  change on a submitted transaction still 409s).
- **Docs/OpenAPI corrected**: SMS device-key scope + security
  scheme, required fields, register response shape, auth rate
  limits, settlements pay marked admin-only, onboarding
  `first_payment` counts completed payments only, 138 operations.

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
