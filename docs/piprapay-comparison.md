# MiraclePay vs PipraPay — End-to-End Comparison (Challenge Programme, v0.0.5)

**Programme shipped in v0.0.5** — tag `v0.0.5` pushed 2026-11-29, GitHub Release published 2026-11-30 (GitHub Release "MiraclePay v0.0.5 — PipraPay Parity Challenge"). The §9 deferral table below is unchanged from the audit and remains accurate for this release.

*Audit date: 2026-11-29 · 10 read-only audit agents · PipraPay evidence from PUBLIC sources only
(piprapay.com, github.com/PipraPay, WordPress.org/WHMCS listings, pub.dev, public tutorial index).
No PipraPay code, copy, images or CSS were used — parity is structural/coverage parity in
MiraclePay's own original implementation.*

**Comparator caveat:** piprapay.com is currently a holding page ("We'll Be Back Soon — v3.0.1 in
development") and help.piprapay.com was unreachable from the audit environment, so PipraPay's
design/feature baseline rests on its public GitHub README (333★, AGPL-3.0, Laravel 12), its
official tutorial chapter list, marketplace listings and its plugin-developer guide. Where public
evidence was thin, items are marked † (breadth-only scoring).

Status key: **MISSING** (they have it, we don't) · **BEHIND** (we have it, weaker) ·
**PARITY** · **AHEAD** (we exceed them).

## 1. Landing / marketing

| Element | Status | Evidence / note |
|---|---|---|
| Hero | AHEAD | Ours: concrete SMS-verification hero + 2 CTAs; PipraPay site is a holding page |
| Product visual | BEHIND | Ours was a 2-row text card; no dashboard/checkout visual → **fixed W1 (original CSS product visual)** |
| Gateway wall | BEHIND | Text chips, 13 listed vs "14 built in" claim, no bank row → **fixed W1 + W5 (banks/Cellfin/Tap/OK Wallet ship)** |
| How-it-works | AHEAD | Numbered 3-step flow; PipraPay README has bullets only |
| Features | PARITY→AHEAD | Ours deeper copy but lacked plugin/SDK/Android cards → **fixed W1** |
| Pricing | AHEAD | Explicit ৳0 / 0% card with honest caveats; PipraPay publishes none |
| FAQ | MISSING | → **fixed W1** (custody, AGPL, support, privacy, regulatory — honest answers) |
| Social proof | MISSING | PipraPay: 333★, FB group 1.3K, 6 sponsors. Ours: **no invented proof** — GitHub badges + "built in the open" release/CI proof block (W1); testimonials deferred until real ones exist |
| Footer | BEHIND | Missing Docs/Changelog/License/Support links → **fixed W1** |
| Bangla landing | BEHIND | Landing EN-only despite i18n infra → **partially fixed W1 (Bangla section/hero toggle keys); full landing i18n deferred (dashboard/payer flows already BN)** |
| SEO/meta | BEHIND | Doubled `<title>` brand, no OG meta → **fixed W1** |

## 2. Merchant dashboard

| Area | Status | Note |
|---|---|---|
| Sidebar IA breadth | BEHIND | PipraPay tutorial IA adds Customers, Brands/Domains, Staff, Devices, Whitelist, Reports † → **Customers + Reports added W2; Staff/Brands/Whitelist deferred (multi-brand is a product-model change, see §9)** |
| Overview stats/charts | PARITY | Fixed 14-day bars; date range + breakdowns → **improved W3 admin-side; merchant overview date-range deferred (14-day + totals retained)** |
| Transactions table | PARITY | Missing search/date/CSV → **fixed W2** |
| Payment links | BEHIND | No edit/deactivate/expiry/QR → **fixed W2** |
| Invoices | BEHIND | No PDF/email-send in UI → **fixed W2 (PDF endpoint existed; send wired)** |
| Gateways config | BEHIND | No test-connection button in UI → **fixed W2 (API existed)** |
| Webhooks | AHEAD | Delivery log + redeliver + test-signature; per-event subscriptions → **fixed W6** |
| API keys | AHEAD | Scoped keys; scope enforcement gaps → **fixed W6** |
| Settings depth | BEHIND | 3 shallow cards → **password/security card added W2; brand/domain/staff split deferred (§9)** |
| Disputes / Payouts | AHEAD | No public PipraPay equivalent found |
| Search / empty states / dark mode | PARITY–AHEAD | Kept |

## 3. Hosted checkout / pay

| Item | Status | Note |
|---|---|---|
| Merchant branding | BEHIND | Core fields parity; no custom domain/theme → **deferred (§9: per-merchant domains are an infra feature)** |
| Gateway selection | PARITY | Pay page hard-coded 6 cards → **fixed W4 (dynamic from API)** |
| Instructions clarity | BEHIND | Generic text; merchant `instructions` never reached the API response → **fixed W4 (contract + per-gateway steps)** |
| Receiving number | AHEAD | Copyable, per-gateway, safe exposure (v0.0.4) |
| TrxID/sender form | BEHIND | No slip upload; pay page had no proof form → **slip upload + pay-page proof form fixed W4** |
| Trust signals | BEHIND | No support contact / recourse → **fixed W4 (support block + wrong-payment guidance)** |
| Status polling | AHEAD | In-page polling; tail after cap → **fixed W4 (still-verifying state)** |
| Mobile | PARITY | — |
| Bangla | AHEAD | Leaks: hard-coded EN at submit/confirm → **fixed W4** |
| Multi-currency display | BEHIND | `/fx/rates` auth-walled for anonymous payers → **fixed W4 (public rates)** |

## 4. Admin

| Area | Status | Note |
|---|---|---|
| Overview/metrics | BEHIND | No date range, no attention counters → **fixed W3** |
| User/merchant mgmt | BEHIND | Suspend/activate backend had no UI; **merchant-status value bug** (UI `rejected/disabled` vs API `pending/active/suspended/closed`) → **fixed W3** |
| Transaction oversight | MISSING (UI) | No admin tx screen; fraud/dispute/verify backends unsurfaced → **fixed W3** |
| Gateway/plugin mgmt | PARITY / plugins AHEAD | `dispatch_stats` unrendered → **fixed W3**; platform gateway view → **fixed W3 (aggregate counts)** |
| Settings | BEHIND | UI omitted `default_currency`, `webhook_max_attempts`, `fx_rates` → **fixed W3** |
| Audit visibility | PARITY | Details/IP/actor filter/pagination unexposed → **fixed W3** |
| SMS/device data | MISSING (UI) | PipraPay has sms-data screens → **fixed W3 (admin SMS viewer incl. parsed balances)** |
| KYC queue | AHEAD | No public PipraPay equivalent |

## 5. Android app

| Item | Status | Note |
|---|---|---|
| SMS forwarding core | AHEAD | Cleaner WorkManager taxonomy; stricter manifest security |
| Permissions onboarding | AHEAD | Rationale + Settings deep-link → **fixed W7** |
| Status/stats UI | AHEAD | Lifetime only → **daily stats fixed W7** |
| Queue/outbox | PARITY | No history/log surface → **delivered-history screen fixed W7**; per-item actions → **fixed W7** |
| Settings | AHEAD | Single config; multi-config **deferred (§9)** |
| Notifications | BEHIND | Bare FG notice → **failure alerts fixed W7** |
| Bangla | AHEAD | Complete values-bn (PipraPay app: none) |
| Material design | AHEAD | Full M3 DayNight; Material You/font **deferred (cosmetic)** |

## 6. Gateways + verification (features)

| Item | Status | Note |
|---|---|---|
| BD wallets (5) | PARITY | bKash live API; Nagad verify-only; others SMS/manual |
| BD wallets Cellfin / Tap / OK Wallet | MISSING | In PipraPay's WP listing → **fixed W5 (SMS/manual gateways + patterns)** |
| SSLCommerz (aamarPay) | MISSING | → **SSLCommerz fixed W5 (hosted init + IPN validation); aamarPay deferred (§9)** |
| BD banks IBBL/DBBL/BRAC/Agrani | BEHIND | → **fixed W5 (first-class bank gateways)** |
| India (UPI/Paytm/PhonePe/Razorpay) | PARITY | Razorpay webhook receiver **missing → fixed W5** |
| Pakistan (Easypaisa/JazzCash) | PARITY | SMS/manual |
| Stripe / PayPal | AHEAD | Native + live (PipraPay: via plugins) |
| Crypto (Binance/NOWPayments) | MISSING | **Deferred (§9)** — generic manual gateway covers address-based collection today |
| Manual transfer | PARITY/AHEAD | Native + plugin variants |
| SMS match rules / TrxID / replay | AHEAD | Scored matching, channel binding, failure-notice rejection, persisted TrxID registry — none publicly documented for PipraPay |
| Balance verification | BEHIND | Balance parsed, never surfaced → **fixed W3/W5 (admin SMS viewer + per-gateway last balance)** |
| Provider webhook verify | PARITY/AHEAD | Razorpay/Paytm/PhonePe/Nagad receivers → **Razorpay fixed W5; Paytm/PhonePe/Nagad deferred (§9 — SMS remains their completion proof, as in PipraPay's model)** |
| Adapter-level refunds | BEHIND | All adapters returned Unsupported → **Stripe/PayPal/Razorpay fixed W5** |

## 7. API / SDK / webhooks / plugins

| Item | Status | Note |
|---|---|---|
| REST breadth | AHEAD | ~119 ops vs PipraPay's 3-op merchant API |
| Simple charge flow | BEHIND | No create→redirect→verify façade → **fixed W6 (`/api/v1/charges`)** |
| API docs accuracy | BEHIND | API.md stale (0.0.1 header) → **fixed W8** |
| SDK languages | BEHIND | JS only; PipraPay has Dart/Flutter + PHP claims → **PHP SDK fixed W6; Dart/Flutter deferred (§9)** |
| SDK distribution | BEHIND | JS SDK unpublished, `Promise<any>` types → **types tightened W6; npm publish deferred (needs owner's npm account)** |
| CMS integrations (WooCommerce/WHMCS) | MISSING | **Deferred (§9)** — largest ecosystem gap; a module is a separate product surface needing its own test stores |
| Webhook catalogue/signing/delivery | AHEAD | 12 events, HMAC v1+v2, 8-attempt retry + dead-letter + redeliver |
| Webhook subscriptions | BEHIND | Single URL, all events → **fixed W6 (multiple endpoints + per-event filter)** |
| Plugin types | AHEAD (kinds) | 5 kinds vs 1 dominant PHP gateway kind |
| Plugin runtime safety | AHEAD | Confined psychoscript vs full-access PHP |
| Plugin distribution | BEHIND | Startup scan only → **zip install via admin fixed W6** |
| API-key scopes in practice | BEHIND | Only payments/SMS consumed scopes → **fixed W6** |
| Integrator sandbox | BEHIND | No test keys → **`mp_test_` keys fixed W6** |

## 8. Docs & onboarding

| Item | Status | Note |
|---|---|---|
| Install guide | BEHIND | Deep but technical; no installer script → **`install.sh` + quickstart fixed W8**; shared-cPanel **deferred (§9 — a Rust binary cannot run on shared PHP hosting)** |
| Quickstart (merchant) | BEHIND | Dev-only → **merchant getting-started fixed W8** |
| Gateway setup guides | BEHIND | 5-row env matrix only → **per-gateway guides fixed W8** |
| API reference | PARITY | Content ahead, freshness behind → **fixed W8** |
| Plugin author guide | PARITY | No boilerplate/FAQ/checklist → **fixed W8** |
| Troubleshooting | BEHIND | No merchant FAQ doc → **fixed W8** |
| Bangla docs | MISSING | → **Bangla quickstart fixed W8 (docs/bn/); full docs translation deferred** |
| Onboarding checklist | AHEAD | Dead `webhook_configured` mapping → **fixed W2 (backend emits the step)** |
| Operator docs | AHEAD | Handbook/runbook/backup exceed public PipraPay equivalents |

## 9. Deferred with reasons (explicit, not silent)

| Item | Reason |
|---|---|
| Testimonials / user counts | Cannot fabricate; slot ships when real, permissioned quotes exist. GitHub badges + release history are the honest proof meanwhile |
| CMS modules (WooCommerce/WHMCS) | Separate product surfaces needing live WP/WHMCS test stores + their own release cycles; the W6 charges façade + webhooks are the integration substrate. Documented as the top ecosystem priority after v0.0.5 |
| Dart/Flutter SDK | No Dart toolchain in CI/VM; shipping an untestable SDK would break the project's verification discipline. PHP SDK ships instead (PipraPay's home ecosystem) |
| npm publication of JS SDK | Requires the owner's npm account/token; package is publish-ready |
| Shared-cPanel install | Architecturally impossible for a compiled Rust binary + Postgres; PipraPay's PHP model fits shared hosting, ours trades that for the single-binary/VPS model (documented honestly in install docs) |
| Multi-brand / custom domains / staff roles | Platform product-model changes (tenancy, domain routing, RBAC tables) — larger than a parity wave; admin + merchant IA hooks documented here as the next programme candidate |
| Crypto gateways (Binance/NOWPayments) | Require provider accounts + custody policy decisions; generic manual gateway covers manual address collection today |
| aamarPay | Second BD aggregator; SSLCommerz closes the aggregator gap for v0.0.5 |
| Paytm/PhonePe/Nagad inbound webhooks | These rails' completion proof in both systems is SMS/manual verify; Razorpay (which had live order creation with no completion path) was the real hole and is fixed |
| Android multi-config + Material You/font | Single-merchant device is the companion app's design centre; cosmetic items deferred |
| Full landing/dashboard Bangla | Payer flows + Android are fully BN; dashboard chrome BN exists; landing BN section added — full landing string externalisation is a follow-up |

## 10. Performance & footprint

| Item | Status | Note |
|---|---|---|
| Install footprint / runtime deps | AHEAD | 35 MB self-contained, glibc-only vs PHP+Apache+MySQL+6 extensions |
| Startup | AHEAD | ~88 ms to /health, ~11 MB RSS (measured on release binary) |
| Download size | BEHIND→fixed | Release binaries were unstripped → **strip step added W8** |
| Published min spec / benchmarks | MISSING | → **min spec + release-build benchmark notes fixed W8** |
| Prebuilt container image | BEHIND | → **GHCR publish on tag attempted W8** |
| arm64 server binary | BEHIND | → **attempted W8; deferred if cross-build fails in CI** |
| Update path | AHEAD | Versioned releases + auto-migrations + rollback doc; in-app update check → **fixed W8** |

*Programme execution: Phase 2/3 waves W1–W8 (see WAVES.md v0.0.5 section). Every "fixed"
item above names its wave; every wave carries a design/feature reviewer sign-off in WAVES.md.*

## 11. Post-build empirical scorecard (measured 2026-11-30, v0.0.5 as shipped)

*Every value below was measured against the packaged v0.0.5 release binary or the
shipped tree on this VM, or points at a named test/endpoint/file. Timings are
**indicative** (shared VM, local loopback, median of 20 requests). PipraPay has no
public figures for size/RSS/throughput — those cells say so instead of guessing.*

### 11.1 Performance & footprint (measured)

| Metric | MiraclePay v0.0.5 (measured) | PipraPay |
|---|---|---|
| Release download, x86_64 | **10,647,358 B** tar.gz (api 28,114,160 B stripped + worker 647,880 B) — `gh release view v0.0.5` | no public figure |
| Release download, arm64 | **10,116,524 B** tar.gz (api 25,830,432 B stripped) — release read-back | no public figure |
| APK sizes | debug **6,199,340 B** · release-unsigned **4,982,472 B** — release read-back | no public figure |
| RSS, fresh sandbox instance | **14,064 KB** after boot + first requests (`ps`, PID-matched, 2026-11-30) | no public figure |
| RSS, after full payment proof loop | **34,668 KB** (in-memory store holding seed + proof records) | no public figure |
| `GET /health` | median **1.02 ms**, 139 B | no public figure |
| `GET /` (landing) | median **1.01 ms**, 27,440 B | site is a holding page |
| `GET /dashboard/` | median **0.89 ms**, 23,783 B | no public figure |
| `GET /api/v1/payment-links/public/demo-store-pay` | median **0.93 ms**, 611 B | no public figure |
| Load test (repo scripts, v0.0.4 binary, same VM) | **3,619.7 req/s**, p50 1.8 ms, 0 errors / 54,299 requests — `docs/operations/performance.md` | no public figure |

### 11.2 Design parity — counted, not adjectived

| Surface | Counted facts (v0.0.5, measured on the served build) |
|---|---|
| Landing | **9 `<section>` elements** in served `/` HTML; **8 FAQ items** (`<details>`); gateway wall backed by the live 22-gateway API list (§11.3); sections: hero, proof strip, gateway wall, how-it-works, features, ecosystem cards, pricing, FAQ, Bangla block + footer |
| Dashboard | **22 built pages** total in `frontend/dist` (find count of `index.html`); merchant surfaces include Overview, Transactions, Payment Links, Invoices, Customers, Reports, Disputes, Payouts, Webhooks, Plugins, API Keys, Settings (nav in `frontend/src/components/DashboardNav.astro`) |
| Checkout / pay | Gateway cards rendered **dynamically from the API**: the public-link response enumerates **22 gateway ids** (measured live, §11.3); per-gateway instructions EN+BN (W4, 22 i18n keys); receiving-number copy field live since v0.0.4 (test `public_payment_link_flow_settles_via_sms`) |
| Admin | Platform Transactions + SMS viewer + disputes decide + update-check banner shipped W3/W8; admin ops are part of the 137-operation count below |

### 11.3 Feature counts — verified pointers

| Claim | Measured value | Pointer |
|---|---|---|
| Gateways | **22** | Live list in `GET /api/v1/payment-links/public/demo-store-pay` response (2026-11-30 proof run): bkash, nagad, rocket, upay, surecash, cellfin, tap, okwallet, ibbl, dbblbank, bracbank, agrani, sslcommerz, upi, paytm, phonepe, razorpay, easypaisa, jazzcash, stripe, paypal, manual |
| REST surface | **119 paths / 137 operations** | Counted from the v0.0.5 binary's own `/openapi.json` |
| Rust tests | **888 passed / 0 failed** | `cargo test --workspace` (WAVES.md W8) + CI run 46289105313, twice-verified |
| JS SDK tests | **12** | `sdk/js` test suite, CI Frontend job |
| PHP SDK checks | **23** | `sdk/php` stub-transport runner, CI `php-sdk` job (run 46285981862) |
| Webhook event catalogue | **12 event types** with per-event endpoint subscriptions | Domain fan-out tests in `crates/api/tests/wave6_api_parity.rs` |
| Plugins shipped in-repo | **5** (2 production pilots + 3 examples), **5 plugin kinds** | `plugins/`: manual-bank-transfer, brac-bank-sms, example-gateway, example-notify, example-webhook-transform |
| Android strings parity | **89 / 89** `<string>` entries EN vs BN (grep count; W7 key-set diff identical) | `android/app/src/main/res/values{,-bn}/strings.xml` |
| End-to-end SMS settle | **proven on the packaged binary** | v0.0.5 proof: pay → `pending` → submit → `processing` → SMS `{"outcome":"verified"}` → `completed` (WAVES.md release entry) |
| PipraPay public footprint (audit, 2026-11-29) | GitHub **333★**, FB group **1.3K**, **6 sponsors**; piprapay.com = holding page | Public sources only; social proof remains the one axis where they are ahead and we refuse to fabricate |

### 11.4 Re-score of the remaining gaps (post-build)

Everything §1–§8 marked "fixed" was re-verified against the pointers above and
holds in the shipped build. What remains BEHIND/MISSING is exactly the §9 table
plus three partial rows, re-scored honestly:

| Item | Post-build status | Next step |
|---|---|---|
| Social proof (testimonials/counts) | **MISSING — by principle** (cannot fabricate) | Ship when real, permissioned quotes exist |
| Merchant overview date range | **FIXED in v0.0.6** — overview gains a 7/14/30/90 selector over the analytics `?days=` window; contract pinned by test `merchant_analytics_days_window_contract` | Closed |
| Full landing Bangla | **FIXED in v0.0.6** — all landing strings externalised (94 `landing_*` keys, 105 tagged strings in the built page, key parity mechanically verified) + nav language toggle | Closed |
| §9 deferrals (CMS modules, Dart SDK, npm publish, cPanel, multi-brand/domains/staff RBAC, crypto, aamarPay, Paytm/PhonePe/Nagad webhooks, Android multi-config/Material You, full docs BN) | **Unchanged — deferred with the reasons in §9** | Each needs an owner decision, a third-party account, or a product-model programme; none is a silent drop |
