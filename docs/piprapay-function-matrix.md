# PipraPay vs MiraclePay — Function-by-Function Matrix

*Audit date: 2026-12-15 · User order: "piprapay vs miracle pay end to end compare
word by word function by function and dont stop untill its completed"*

**Method (clean-room):** every PipraPay function below was inventoried from PUBLIC
sources only (piprapay.com, github.com/PipraPay public READMEs, help/docs sites,
WordPress.org + WHMCS Marketplace listings, pub.dev, public tutorial chapter
lists, Google Play listing). Each function is described in our own words with its
public source cited; no PipraPay code, copy, CSS, images or logo were used. The
flagged reference clones were never touched. MiraclePay's side was verified
empirically against the released v0.0.8 binary (sandbox) and the v0.0.8 source
tree; rows without evidence are flagged UNVERIFIED in-cell.

**Comparator state on 2026-12-15:** piprapay.com is still a holding page
(v3.0.1 "in development", infrastructure migration); the PipraPay GitHub org
and main repo are archived/read-only (since 2026-11-09), 332 stars, 145 forks,
6 sponsors, FB group badge 1.3K, WordPress plugin 200+ active installs.
help.piprapay.com / docs / readme.io were unreachable or empty shells — functions
documented only there are listed as unverifiable rather than guessed.

## Counts

389 PipraPay function rows across 20 categories, judged against MiraclePay
v0.0.8, plus 4 self-inflicted BEHIND rows (our own stale landing/custom-domain
UI gaps) and 73 MiraclePay-only AHEAD rows.

| | AHEAD | PARITY | BEHIND | MISSING | N-A | Total |
|---|---|---|---|---|---|---|
| Before fixes (v0.0.8) | 65 | 162 | 92 | 66 | 4 | 389 |
| After Wave A (merged to main, CI green) | 65 | 205 | 79 | 36 | 4 | 389 |
| After Waves A+B+C merged (v0.0.9) | 65 | 237 | 57 | 26 | 4 | 389 |
| After Wave D merged (v0.0.10) | 65 | 254 | 48 | 18 | 4 | 389 |

Wave A closed 43 BEHIND/MISSING rows (13 BEHIND + 30 MISSING → PARITY):
per-gateway fixed+percent payer fee and min/max limits, customer_name +
metadata, return/cancel/per-payment webhook URLs, domain whitelist, webhook
events payment.processing/failed/expired/cancelled + invoice.paid (catalogue
12→17), V2 API aliases, OpenAPI completeness (149 ops), and the W8-F1
unconfigured-gateway error fix. 945 Rust tests on the branch.

**Re-score for v0.0.9 (Waves B and C merged to main, green branch CI):**
gateways now 29, OpenAPI now 166 ops. Waves B+C moved 32 rows to PARITY
(23 BEHIND + 9 MISSING) and 1 row MISSING to BEHIND (A-1.20, partial):
PARITY 205+32=237, BEHIND 79-23+1=57, MISSING 36-9-1=26, AHEAD 65 and
N-A 4 unchanged; 65+237+57+26+4=389. Changed rows carry a
"v0.0.9 Wave B/C:" evidence note in-cell, with explicit caveats where
delivery is partial (stub-tested-only integrations, undeliverable
sms/webhook notification channels, recurring links without
auto-charge/reminders, Binance Pay without a live provider call).
Rows considered but deliberately not upgraded keep their status with the
reason in-cell (e.g. A-4.26/B-6.6/B-6.9/C-18.14 WHMCS/auto-charge,
E-N7/B-6.4/E-B4 invoice branding, D-P29 SDK depth, F-17.25/F-17.26
distribution/ecosystem). Note: the cluster subtotal tables below are the
original v0.0.8 snapshots (Matrix 1 GAP LIST statuses were updated for
the Wave B/C rows; the other GAP LISTs remain snapshots), and Wave A row closures are
recorded in the counts above rather than re-edited row by row; this top
table plus the v0.0.9 Wave B/C in-cell notes are the current score. The
4 self-inflicted S rows and the 73 MiraclePay-only AHEAD rows are outside
the 389: S1/S2 closed at merge time by the coordinator in the main clone
(landing wall now lists all 29 gateways incl. crypto + Binance Pay;
ops claim 166, tests claim 980+ vs 989 counted on main CI) —
Wave D has since merged (see v0.0.10 re-score below; S3 closed, S4 stays BEHIND), and no MP-only row changed
status (scheduler/settlement/subscription/recovery-code notes appended
where B/C strengthened them).

**Re-score for v0.0.10 (Wave D merged to main, branch CI 49544193105 green):**
dashboard Bangla/i18n depth (233 keys), custom-domain + allowed-domains
settings UI, connect-device QR pairing page + app pairing import,
privacy/data-deletion/support/docs/setup pages, CONTRIBUTING/FUNDING,
landing truth fixes, Android Keystore AES-GCM encrypted credentials and
manager panel. Wave D moved 17 rows to PARITY (12 BEHIND + 5 MISSING) and
3 rows MISSING to BEHIND (E-A10/E-A11/E-N8, partial): PARITY 237+17=254,
BEHIND 57-12+3=48, MISSING 26-5-3=18, AHEAD 65 and N-A 4 unchanged;
65+254+48+18+4=389. Changed rows carry a "v0.0.10 Wave D:" evidence note
in-cell with caveats (paste-import pairing, read-only users, activity
summary not live, /docs without search, /setup with env-seeded admin).
Self-inflicted S3 closed; S4 improved but stays BEHIND (dashboard JS
bodies largely English). The v0.0.10 release ships this state.

**Rows that stay open by principle/architecture:** social proof/testimonials
(cannot fabricate), shared-cPanel install (architecturally impossible for a
Rust binary), npm/Play Store/WordPress.org/WHMCS Marketplace publication
(owner accounts), live provider sandbox calls (credentials), Android runtime
(KVM/device), provider-custody crypto policy.

---
# Matrix 1 — Gateways / Checkout / SMS / Dashboard / Links / Invoices / Customers / Reports

MiraclePay v0.0.8 (repo main 22c713a) vs PipraPay public claims. Inputs: inv-A (71 rows), inv-B (74 rows), mp-backend, mp-frontend; repo greps done 2026-12-15 for whitelist/Binance/banks, gateway fee/limits, return/metadata fields, Woo block/HPOS, team UI, invoice pay-link, recurring links. READ-ONLY on repo.

**Status key:** AHEAD = MiraclePay demonstrably exceeds the public claim · PARITY = equivalent present · BEHIND = partial/weaker · MISSING = absent · N-A = not applicable. No-evidence cells say UNVERIFIED and status is best-judgment flagged. PipraPay source tags: [WHMCS]=marketplace.whmcs.com/product/7907-piprapay-gateway · [WHMCS-group]=marketplace.whmcs.com/group/piprapay · [WP]=wordpress.org/plugins/piprapay-gateway · [README]=github.com/PipraPay/PipraPay · [dev-guide]=github.com/PipraPay/PipraPay-Open-Source-Web/issues/1 · [pub.dev]=pub.dev/documentation/piprapay · [tutorial]=youtube.com/watch?v=JxYiBDD45rs chapters · [V2]=github.com/PipraPay/PipraPay-V2 README · [WHMCS-gh]=github.com/PipraPay/whmcs-piprapay-gateway. Full per-row URLs are in the inventory files. MiraclePay evidence pointers: mp-backend sections (b)/(c)/(d)/(e)/(f)/(g)/(i)/(j), ops = API operation numbers, live = live-proof rows; mp-frontend sections A-K / rows B/C/E/F/G/H/I/K.

## Counts summary

| Scope | AHEAD | PARITY | BEHIND | MISSING | N-A | Total |
|---|---|---|---|---|---|---|
| PipraPay A (gateways/checkout/SMS) | 3 | 44 | 12 | 12 | 0 | 71 |
| PipraPay B (dashboard/links/invoices/customers/reports) | 6 | 36 | 25 | 7 | 0 | 74 |
| PipraPay rows total | 9 | 80 | 37 | 19 | 0 | 145 |
| MiraclePay-only rows | 29 | 0 | 0 | 0 | 0 | 29 |

Gap rows (BEHIND+MISSING): 56 — severity high 5, med 35, low 16. Duplicate page/function rows across A/B and within B (e.g. whitelist B-2.18/B-2.19, recurring A-4.26/B-6.9) are kept as inventoried and counted as written; the GAP LIST notes shared fixes.

## A — Gateways (1.x), Checkout/payer flow (4.x), SMS verification (13.x) — 71 rows

| ID | Function | PipraPay (paraphrased, source) | MiraclePay equivalent + evidence | Status | Gap action if BEHIND/MISSING |
|---|---|---|---|---|---|
| A-1.1 | bKash Personal collection | Personal-account variant listed separately; headline personal collection [WHMCS] | bkash gateway: manual send-money + SMS verify, dual with API (mp-backend b1, live catalogue 24) | PARITY | — |
| A-1.2 | bKash Merchant/API collection | Merchant variant; dev guide worked example: token grant, create, redirect, sandbox/live [dev-guide] | Tokenized Checkout grant-create-execute + POST /callbacks/bkash execute-verified (b1); provider creds env-global, not per-merchant | PARITY | — |
| A-1.3 | Nagad Personal collection | Personal variant listed separately [WHMCS] | nagad SMS/manual initiate + parser attribution (b2, e2) | PARITY | — |
| A-1.4 | Nagad Merchant collection | Merchant variant listed; type undescribed [WHMCS] | Only optional verify GET when NAGAD_API_BASE/MERCHANT_ID set; adapter never claims success, no merchant initiate API (b2) | BEHIND | Implement Nagad PG API initiate+verify (RSA-signed) behind env creds; keep SMS fallback |
| A-1.5 | Rocket wallet | Named in README + listings; type unstated [README] | rocket SMS/manual, 11+1-digit numbers, parser (b3) | PARITY | — |
| A-1.6 | Upay wallet | Named; type unstated [README] | upay SMS/manual + parser (b4) | PARITY | — |
| A-1.7 | SureCash wallet | Named in README only; type unstated [README] | surecash/MyCash SMS/manual + attribution (b5) | PARITY | — |
| A-1.8 | Cellfin wallet | Named in WP supported list; type unstated [WP] | cellfin SMS/manual, matched before IBBL (b6) | PARITY | — |
| A-1.9 | Tap wallet | Named in WP list; type unstated [WP] | tap SMS/manual + sender attribution (b7) | PARITY | — |
| A-1.10 | OK Wallet | Named in WP list; type unstated [WP] | okwallet SMS/manual + attribution (b8) | PARITY | — |
| A-1.11 | SSLCommerz aggregator | Named in WP list; type unstated [WP] | API hosted aggregator: session init to GatewayPageURL, IPN re-validated via validation API (b13, live 202 unverified) | PARITY | — |
| A-1.12 | IBBL bank transfer | Bank-transfer option; per-bank type unspecified [WHMCS] | ibbl manual transfer + native SMS attribution (b9) | PARITY | — |
| A-1.13 | DBBL/Dutch-Bangla transfer | Bank transfer + internet banking; type unspecified [WHMCS] | dbblbank manual transfer, manual-verify only (DBBL SMS attributes to Rocket) (b10) | PARITY | — |
| A-1.14 | BRAC Bank transfer | Bank-transfer option; type unspecified [WHMCS] | bracbank manual + SMS attribution, debit alerts rejected (b11) | PARITY | — |
| A-1.15 | Agrani Bank transfer | Bank-transfer option; type unspecified [WHMCS] | agrani manual transfer, manual-verify only (b12) | PARITY | — |
| A-1.16 | Bank Asia transfer | Named in WHMCS changelog as supported bank [WHMCS] | No bank-asia gateway in 24-gateway catalogue; grep repo: no match (only comparison doc) **v0.0.9 Wave B/C:** Wave C manual Bank Asia gateway added (gateways now 29); manual-verify pattern, no SMS attribution evidenced. | PARITY | — |
| A-1.17 | EBL internet banking | Eastern Bank under internet banking [WHMCS] | No EBL gateway; grep: no match **v0.0.9 Wave B/C:** Wave C manual EBL gateway added (gateways now 29); manual-verify pattern, no SMS attribution evidenced. | PARITY | — |
| A-1.18 | Standard Chartered internet banking | Named under BD internet banking [WHMCS] | No SCB gateway; grep: no match **v0.0.9 Wave B/C:** Wave C manual Standard Chartered gateway added (gateways now 29); manual-verify pattern, no SMS attribution evidenced. | PARITY | — |
| A-1.19 | City Bank internet banking | Named under internet banking [WHMCS] | No City Bank gateway; grep: no match **v0.0.9 Wave B/C:** Wave C manual City Bank gateway added (gateways now 29); manual-verify pattern, no SMS attribution evidenced. | PARITY | — |
| A-1.20 | Additional BD banks (15+ aggregate) | 15+ further banks claimed, unnamed [WHMCS] | Only 4 named BD banks (ibbl/dbbl/brac/agrani) + generic manual; cannot match unnamed 15+ **v0.0.9 Wave B/C:** Wave C added 4 named BD banks (Bank Asia/EBL/Standard Chartered/City Bank), so this is now partial, but the claimed 15+ additional unnamed banks are still not matched; generic manual covers the long tail only manually. | BEHIND | Batch-add further manual BD bank gateways; generic manual already covers long tail manually |
| A-1.21 | Generic manual bank transfer | Manual bank gateway; payer uploads slip, tx pending [WHMCS-group/dev-guide] | manual gateway (any currency, merchant instructions, human verify) + shipped manual_bank_transfer JS plugin (b24-b25) | PARITY | — |
| A-1.22 | UPI | Indian rail named; type unstated [README] | upi SMS/manual to validated VPA + bank-sender attribution (b15) | PARITY | — |
| A-1.23 | Paytm | Named; type unstated [README] | SMS/manual initiate + checksum-verified callback; no initiate API (b16, live 503 unconfigured) | PARITY | — |
| A-1.24 | PhonePe | Named; type unstated [README] | SMS/manual initiate + X-VERIFY callback; no initiate API (b17) | PARITY | — |
| A-1.25 | Razorpay | Indian aggregator named [README] | API: Orders create, refund, HMAC webhook (b18) | PARITY | — |
| A-1.26 | Major Indian banks (aggregate) | Coverage claimed, none named [README] | No Indian bank gateways; only UPI attribution via ~25 bank sender headers + generic manual (e11) | MISSING | Add manual IN bank-transfer gateways (IFSC/account instructions + proof/confirm) reusing in_manual.rs |
| A-1.27 | Easypaisa | Pakistani wallet named [README] | easypaisa SMS/manual, PK mobile validated (b19) | PARITY | — |
| A-1.28 | JazzCash | Pakistani wallet named [README] | jazzcash SMS/manual (b20) | PARITY | — |
| A-1.29 | Leading Pakistani banks (aggregate) | Coverage claimed, none named [README] | No PK bank gateways; generic manual only | MISSING | Add manual PK bank-transfer gateways reusing pk_manual.rs pattern |
| A-1.30 | Stripe | Global gateway via plugin/custom; Checkout API example with secret+webhook secret [dev-guide] | Native API: Checkout Session, refund, signature webhook 300s window (b21) | PARITY | — |
| A-1.31 | PayPal | Global gateway via plugin/custom; Checkout example client ID+secret [dev-guide] | Native API: OAuth+Orders, capture refund, verify-webhook-signature (b22) | PARITY | — |
| A-1.32 | Binance (crypto) | Named in WP supported list; assets/type unstated [WP] | No Binance Pay; only manual crypto BTC/USDT addresses, merchant-confirmed, no on-chain verify (b23); grep binance only in comparison doc **v0.0.9 Wave B/C:** Wave C Binance Pay API adapter delivered (NotConfigured without credentials, signed webhook + server query). **Caveat:** no live provider call evidenced; merchant credentials and custody policy remain the owner's. | PARITY | Caveat: live Binance Pay verification needs merchant credentials; custody policy is an owner decision |
| A-1.33 | Custom/third-party gateway plugins | Developers register own gateway plugin, isolated admin+checkout, no core change [README] | 5 plugin kinds (gateway/sms_parser/notification/webhook_transformer/http), confined JS, admin install/enable/config/invoke/logs (d1-d14) | AHEAD | — |
| A-1.34 | Multi-country, multi-currency framing | BD+IN+PK+global; BDT default, USD etc possible; dynamic order currency in modules [pub.dev/WP] | 24 gateways BD/IN/PK/global; 5 currencies BDT/INR/PKR/USD/EUR minor-unit Money (g1) | PARITY | — |
| A-4.1 | Hosted checkout via redirect | API creates charge, returns checkout URL, payer sent to hosted page [WHMCS-gh] | POST /payments + /charges returns checkout_url; GET /checkout/{id}; live settle loop verified (mp-backend live 9) | PARITY | — |
| A-4.2 | Payment-link entry point | Custom links, described unlimited, one-time/recurring [WHMCS-group] | Payment links CRUD+public pay, live-verified; recurring missing (see B-5.5) **v0.0.9 Wave B/C:** Wave C recurring links are now link-native. **Caveat:** no auto-charge/reminders. | PARITY | — |
| A-4.3 | Invoice entry point | Branded invoices sent with payment links [WHMCS-group] | Invoices create/send/pay/PDF exist; no shareable pay link in invoice/email (see B-6.5) **v0.0.9 Wave B/C:** Wave C: tokenised public invoice pay page API delivered, pay link embedded in invoice email and PDF. | PARITY | — |
| A-4.4 | Payer identity fields on charge | Charge requires full name, valid email, mobile with country code (v3+) [pub.dev] | CreatePayment/CreateCharge: customer_email/phone optional, no customer_name field (handlers/payments.rs CreatePaymentReq; customer_name=None) | BEHIND | Add customer_name + per-merchant required-fields policy; validate email/phone format |
| A-4.5 | Amount + currency on charge | Amount + currency code, BDT default, dynamic order currency [WP] | amount_minor + currency (5 codes), defaults BDT on charges (charges.rs) | PARITY | — |
| A-4.6 | Gateway selection at checkout | Payer chooses among enabled gateways, each own checkout screen [dev-guide] | Gateway picker cards when >1 offered, per-gateway steps/numbers (mp-frontend E4/E15) | PARITY | — |
| A-4.7 | Personal vs merchant variant choice | bKash/Nagad personal and merchant are distinct gateway options [WHMCS] | Single bkash/nagad gateway merges manual+API; no variant choice exposed to payer/merchant | BEHIND | Add variant field to gateway config + checkout option (personal number vs merchant API) per wallet |
| A-4.8 | Manual slip-upload step | Payer uploads payment slip; tx pending verification [dev-guide] | Proof attach is name+HTTPS URL reference only, no file bytes upload (POST /checkout/{id}/proof, E10) | BEHIND | Multipart proof upload with size/type limits + storage (disk/S3) + merchant view |
| A-4.9 | Redirect-to-provider step | API gateways redirect payer to provider hosted page (bKash/Stripe/PayPal examples) [dev-guide] | Initiate returns redirect_url for API gateways (payments.rs:500); Stripe/PayPal/SSLCommerz/aamarPay/Razorpay hosted flows | PARITY | — |
| A-4.10 | Per-gateway fee added to payable | Each gateway fixed + percentage charge added to payable total [dev-guide] | No per-gateway fee: only platform/merchant fee_bps deducted at settlement (settings.rs, settlement.rs); GatewayConfig has no fee fields (grep) | MISSING | Add fixed_minor+percent_bps to gateway config; compute payable at checkout, show breakdown, settle on base |
| A-4.11 | Currency conversion to gateway currency | Charge converted to gateway currency before fee/payable [dev-guide] | FX is indicative display-only; payments priced in own currency, no conversion of payable (g10, E3) | BEHIND | Convert payable using operator FX table at initiate, store rate+converted amount on tx |
| A-4.12 | Per-gateway amount limits | Gateway settings include limits [dev-guide] | GatewayConfigView: number/key/secret/extra/sandbox/enabled only, no min/max (handlers/gateways.rs) | MISSING | Add min/max minor to config; enforce at create + hide/disable at checkout out of range |
| A-4.13 | Sandbox vs live per gateway | Sandbox/live toggle where provider allows [dev-guide] | sandbox bool per merchant gateway config + provider env sandbox flags (gateways.rs:74, B36) | PARITY | — |
| A-4.14 | Return/redirect URL after payment | Merchant return URL; v2 also cancel URL + GET/POST return type [pub.dev] | CreateCharge/CreatePayment have no return_url/cancel_url (charges.rs, payments.rs grep) | MISSING | Add validated return_url/cancel_url to charge; checkout redirects with signed status params |
| A-4.15 | Cancel/failure outcomes | Success/cancel/failure distinguished; verify status completed/failed/pending [pub.dev] | Tx statuses pending/processing/completed/failed/refunded; checkout terminal states + polling (E9) | PARITY | — |
| A-4.16 | Pending awaiting verification | Pending state tracked on dashboard [WHMCS-group] | Pending to processing on submit, completed on SMS; live-verified (live 9) | PARITY | — |
| A-4.17 | Server-side verification after return | Re-verify by pp_id/tx id, not trusting redirect [WHMCS-gh] | GET /charges/{id}, GET /transactions/{id}, POST /transactions/{id}/verify re-verify+settle (ops 74,90) | PARITY | — |
| A-4.18 | Webhook/IPN to merchant | Status-change POST to merchant webhook; API key validated [WHMCS-gh] | 12 events, multi-endpoint, HMAC v1+v2, retries, live-delivered+verified (c1-c22) | AHEAD | — |
| A-4.19 | Metadata/order reference passthrough | Custom metadata + custom order id echoed for reconciliation [pub.dev] | reference passthrough only; metadata is internal (crypto_asset/link slug), caller cannot set it (payments.rs grep) | BEHIND | Accept caller metadata object on charge/payment, echo in API + webhook payload |
| A-4.20 | Refund full/partial | API refunds incl. partial [pub.dev] | POST /transactions/{id}/refunds + /charges/{id}/refund partial; adapter refunds Stripe/PayPal/Razorpay, manual-pending else (g4) | PARITY | — |
| A-4.21 | In-app WebView checkout | Flutter opens hosted checkout in WebView, detects result [pub.dev] | Dart SDK has public-link calls, no WebView widget/result detection (H19-H25) **v0.0.9 Wave B/C:** Wave C Dart WebView checkout helper delivered. | PARITY | — |
| A-4.22 | Checkout branding: logo | Woo checkout logo configurable, icon show/hide [WP] | Brand logo URL rendered on checkout/pay headers (K3-K4) | PARITY | — |
| A-4.23 | Brand settings for hosted pages | Brand Settings chapter; collect under own brand [tutorial] | Brand name/colour/logo/message settings UI+API, contrast-safe accent (K1-K4) | PARITY | — |
| A-4.24 | Domain/URL whitelist gate | Whitelist-domain chapter; v3 whitelist fixes in modules [WP] | No whitelist anywhere; grep whitelist only in comparison doc | MISSING | Merchant domain whitelist gating charge creation/return URLs (pairs with A-4.14) |
| A-4.25 | FAQ/support links at checkout | Core helpers fetch FAQ/support links for gateway screens [dev-guide] | Trust block: support email from platform settings + FAQ link EN/BN (E11, checkout astro:261-265) | PARITY | — |
| A-4.26 | Recurring/subscription via WHMCS | WHMCS recurring cycles, automated invoicing/subscriptions, instant confirmation [WHMCS] | WHMCS module pays existing invoices only; core plans/subscriptions API exists but billing engine not driven by worker (g11-g12, I7-I11) **v0.0.9 Wave B/C:** Wave B scheduler now drives core subscription billing (invoice+email), but no WHMCS recurring hooks and no saved-gateway auto-charge are evidenced — stays BEHIND. | BEHIND | WHMCS recurring hooks + saved-gateway auto-charge per cycle |
| A-4.27 | WooCommerce block + classic checkout | Block checkout + HPOS; digital orders auto-Processing [WP] | Woo module exists (settings/process/return/webhook) but grep block/HPOS/StoreApi: no match — UNVERIFIED for block/HPOS **v0.0.9 Wave B/C:** Wave C WooCommerce HPOS + block checkout delivered, **stub-tested only**. **Caveat:** real WordPress/WooCommerce runtime still unverified. | PARITY | Caveat: test in real WP/WooCommerce |
| A-13.1 | SMS verification engine (core) | SMS verification/automation engine headline feature [README] | Scored matcher + 16 native attributions + plugin parsers; live settle verified (e1-e25) | AHEAD | — |
| A-13.2 | Automating manual SMS checking | Replace manual SMS verification/reconciliation with automation [README] | Forwarded SMS auto-settles pending payment, webhook fires (live 9,11) | PARITY | — |
| A-13.3 | Verification for wallets without APIs | For local wallets lacking APIs / no Stripe-PayPal regions [README] | BD/IN/PK manual wallets all SMS-verified (b1-b20) | PARITY | — |
| A-13.4 | Android companion as SMS source | Official Android companion for payment automation [README] | Android forwarder app v0.0.8: receiver, outbox, WorkManager retry, EN/BN (G1-G24) | PARITY | — |
| A-13.5 | Connect-device pairing | Connect Device dashboard step; method no public detail [tutorial] | No pairing page/QR: merchant copies API key into app manually; guidance section only (B49, G8) **v0.0.10 Wave D:** connect-device page shows QR + pairing payload (server URL + scoped device key); app imports via paste/scan payload — paste-import caveat, no in-app camera scanner claimed. | PARITY | QR/deep-link pairing: dashboard shows one-time code encoding server+device key, app scans |
| A-13.6 | Personal-account verify, no merchant API | Personal bKash/Nagad receiving depends on SMS/manual route [WHMCS-group] | Personal-number manual gateways + SMS settle live-verified | PARITY | — |
| A-13.7 | Pending-until-verified state | Awaiting verification sits pending [WHMCS-group] | Pending/processing until SMS verified; probable flagged not settled (e21-e22) | PARITY | — |
| A-13.8 | Webhook on verified payment | Status change incl. verification triggers webhook automation [README] | payment.completed delivered live on SMS verify (live 11) | PARITY | — |
| A-13.9 | SMS/manual gateway configuration | Admin: name, credentials/number, fees, limits, status [dev-guide] | Config has number/key/secret/sandbox/enabled but no fees/limits (see A-4.10/A-4.12) | BEHIND | Same fix as A-4.10 + A-4.12 (fee + limit fields on gateway config) |
| A-13.10 | Self-hosted custody of SMS data | Runs on merchant server; data stays on merchant infra [README] | Single-binary self-host, Postgres or in-memory, AGPL; SMS log on own server (j1-j9) | PARITY | — |

## B — Dashboard (2.x), Payment links (5.x), Invoices (6.x), Customers (7.x), Reports (8.x) — 74 rows

| ID | Function | PipraPay (paraphrased, source) | MiraclePay equivalent + evidence | Status | Gap action if BEHIND/MISSING |
|---|---|---|---|---|---|
| B-2.1 | Dashboard overview page | Tutorial chapter; widgets no public detail [tutorial] | Overview: balance cards, chart, onboarding, search, recent tx (B1-B11) | PARITY | — |
| B-2.2 | Watch payments live | Live dashboard for all payments [WHMCS-group] | 30s auto-refresh Live chart + recent tx table (B7,B9) | PARITY | — |
| B-2.3 | Watch pending requests | Pending requests visible [WHMCS-group] | Transactions status filter incl. pending/processing (B12) | PARITY | — |
| B-2.4 | Gateways page | Tutorial chapter, longest segment [tutorial] | dashboard/gateways.astro card grid by country (A15,B34) | PARITY | — |
| B-2.5 | Configure a gateway | Gateway configuration topic; fields no public detail [tutorial] | Configure form number/key/secret/sandbox/enabled + test connection (B36,B39) | PARITY | — |
| B-2.6 | Set method minimum amount | Methods hidden at checkout if min/max unset [V2] | No min field in gateway config (handlers/gateways.rs) | MISSING | Same as A-4.12 min/max fields + checkout hiding |
| B-2.7 | Set method maximum amount | Paired with minimum [V2] | No max field in gateway config | MISSING | Same as A-4.12 |
| B-2.8 | Switch method on/off | Enable disabled method to show at checkout [V2] | enabled toggle per gateway config (B36) | PARITY | — |
| B-2.9 | Transactions page | Tutorial chapter; columns/filters no public detail [tutorial] | Filter status/gateway/search/dates, paginate, refund, CSV (B12-B15) | AHEAD | — |
| B-2.10 | Invoices page | Tutorial chapter [tutorial] | dashboard/invoices.astro create/list/send/PDF (B23-B24) | PARITY | — |
| B-2.11 | Payment Links page | Tutorial chapter [tutorial] | dashboard/payment-links.astro (B20-B22) | PARITY | — |
| B-2.12 | Customers area | Customer management topic [tutorial] | dashboard/customers.astro aggregated table (B29) | PARITY | — |
| B-2.13 | Brand Settings page | Tutorial chapter; fields no public detail [tutorial] | Branding in settings page: name/colour/logo/message (K1) | PARITY | — |
| B-2.14 | Collect under own brand | Collect/manage under merchant brand [WHMCS-group] | Branding rendered checkout+pay; custom domain API (K3,K6) | PARITY | — |
| B-2.15 | API Keys page | Tutorial chapter [tutorial] | Scoped keys page: 6 scopes, one-time reveal, revoke (B46-B48) | AHEAD | — |
| B-2.16 | Find/check API key and secret | Verify key+secret from admin panel [V2] | Secret hashed, shown once, prefix only thereafter (f16); cannot re-view by design | BEHIND | Do not store plaintext; add key rotate/regenerate action instead |
| B-2.17 | Connect Device page | Tutorial chapter; pairing no public detail [tutorial] | No page; pairing guidance inside API-keys page (B49) **v0.0.10 Wave D:** dedicated dashboard connect-device page shipped (QR pairing, see A-13.5). | PARITY | Same as A-13.5 QR pairing page |
| B-2.18 | Whitelist Domain page | Tutorial chapter [tutorial] | No whitelist page or API; grep only comparison doc | MISSING | Same as A-4.24 whitelist + settings UI |
| B-2.19 | URL whitelisting in v3+ | Changelogs note fixed URL-whitelist issue [WP] | No URL whitelist implemented | MISSING | Same as A-4.24 |
| B-2.20 | Staff Management page | Tutorial chapter [tutorial] | Team API list/invite/remove exists (ops 93-95) but no dashboard page (grep team in frontend: none) **v0.0.9 Wave B/C:** Wave B: invite flow (hashed token, 7-day expiry, accept endpoint), central viewer/staff/admin/owner enforcement across merchant-scoped routes, and a team dashboard page delivered. | PARITY | — |
| B-2.21 | User and role management | Managing users and roles topic [tutorial] | Roles admin/merchant/staff/customer in domain; no role assignment UI/API evidence for team **v0.0.9 Wave B/C:** Wave B: invite flow (hashed token, 7-day expiry, accept endpoint), central viewer/staff/admin/owner enforcement across merchant-scoped routes, and a team dashboard page delivered. | PARITY | — |
| B-2.22 | Team/client permissions | Teams, clients, permissions, role-based access [WHMCS-group] | Owner-scoping + admin only; no granular merchant-team permissions **v0.0.9 Wave B/C:** Wave B: invite flow (hashed token, 7-day expiry, accept endpoint), central viewer/staff/admin/owner enforcement across merchant-scoped routes, and a team dashboard page delivered. | PARITY | — |
| B-2.23 | Two-factor authentication | 2FA claimed with RBAC [WHMCS-group] | TOTP setup/enable/disable + login TOTP field (B11,F1) **v0.0.9 Wave B/C:** Wave B TOTP recovery codes added (10, hashed, single-use, regenerate, cleared on disable). Kept PARITY, not AHEAD: PipraPay recovery is unpublished, so exceeding it cannot be demonstrated. | PARITY | — |
| B-2.24 | Security Settings area | Security settings topic; contents no public detail [tutorial] | Scattered: 2FA on overview, change-password in settings, sessions API only; no security page **v0.0.9 Wave B/C:** Wave B: TOTP recovery codes (10, hashed, single-use at login, regenerate, cleared on disable) + unified Security page delivered. **Caveat:** session-revoke UI is not separately named in the delivered evidence. | PARITY | Caveat: session-revoke UI not separately evidenced |
| B-2.25 | Plugin Management area | Plugin management topic [tutorial] | Admin plugins page install/enable/config/invoke/logs (C11-C16); admin-only | PARITY | — |
| B-2.26 | Installed Plugins list | Admin to plugin to installed plugins [V2] | GET /admin/plugins with load errors+enabled (op 82) | PARITY | — |
| B-2.27 | Activate payment-method plugin | Activate needed payment plugins [V2] | POST /admin/plugins/{id}/enable (op 84) | PARITY | — |
| B-2.28 | Developer Tools area | Developer tools topic; contents no public detail [tutorial] | Scattered dev surfaces (keys, webhooks, test-signature, OpenAPI); no dev-tools area | BEHIND | Dev tools page linking OpenAPI, signature tester, webhook deliveries, sandbox keys |
| B-2.29 | Webhooks area/automation | Webhooks topic + webhook automation feature [tutorial/README] | Full webhooks page: endpoints/events/deliveries/redeliver/test (B40-B45) | AHEAD | — |
| B-2.30 | Reports & Analytics area | Reports/analytics topic [tutorial] | Reports page windows/breakdowns/chart (B30-B33) | PARITY | — |
| B-2.31 | Notifications area | Notifications topic; channels no public detail [tutorial] | Notify toggles only; queue dispatched manually by admin, no inbox/page, SMS/in-app channels enum-only (i2-i11) **v0.0.9 Wave B/C:** Wave B: notify_on_payment/refund honoured on all settle/refund paths (owner email + in-app inbox, deduped), inbox API (list/read/read-all), dashboard notifications page + nav bell, scheduler dispatch. **Caveat:** sms/webhook notification channels are marked undeliverable (no sender) — not delivered. | PARITY | Caveat: sms/webhook channels undeliverable (no sender) |
| B-2.32 | Settings/System Settings page | Tutorial chapter + system settings topic [tutorial] | Merchant settings page + admin platform settings (B50-B55,C9) | PARITY | — |
| B-2.33 | Cron settings, copyable command | Copy cron command, run every 10 min to auto-verify pending [V2] | No cron UI/command; webhook executor in-process, but settlement/subscription/notification engines unscheduled (j3) **v0.0.9 Wave B/C:** Wave B real periodic scheduler in the API process (subscription billing to invoice+email, settlement auto-run honouring auto_settle/threshold/payout schedule, payment expiry sweep emitting payment.expired, notification dispatch), admin manual trigger endpoint, worker binary can drive externally. **Caveat:** no copyable cron command/settings UI evidenced — the built-in scheduler removes the need, but the literal PipraPay cron-command surface is not replicated. | PARITY | Caveat: no copyable cron command; built-in scheduler + admin trigger instead |
| B-2.34 | Currency settings/rate editing | Correct exchange rate in currency settings [V2] | FX rates editable only as admin JSON in platform settings; no merchant currency settings (C9,g10) | BEHIND | Merchant default-currency + rate override UI over FX table |
| B-2.35 | Appearance customise screen | Admin to appearance to customise [V2] | Branding fields + dark toggle only; no appearance/theme customise screen | BEHIND | Appearance section: theme, accent, logo preview (extends branding) |
| B-2.36 | Auto-redirect after success toggle | Enable auto-redirect in appearance [V2] | No return URL at all (A-4.14), so no auto-redirect | MISSING | With A-4.14: auto-redirect toggle + countdown on success screen |
| B-2.37 | Admin login page | Admin login referenced [V2] | Login page + admin gating (A2,C-pages) | PARITY | — |
| B-2.38 | Admin password reset | Config-flag toggle then reset on login page [V2] | Email token reset, always-200, revokes sessions; no server flag needed (f5,F3) | AHEAD | — |
| B-2.39 | Configure SMTP mailer module | Modules to SMTP mailer configure credentials [V2] | SMTP env-only (SMTP_HOST/FROM/...), no UI config (config.rs, smtp_transport.rs) **v0.0.9 Wave B/C:** Wave B SMTP settings delivered: platform + per-merchant stored config, write-only password, UI card, merchant-to-platform-to-env resolution. | PARITY | — |
| B-2.40 | Send test email | Built-in email test tool [V2] | No test-email endpoint/UI in 148 ops **v0.0.9 Wave B/C:** Wave B SMTP test-send delivered. | PARITY | — |
| B-2.41 | Dashboard theming/branding | Theme support for admin dashboard branding [V2] | Dark mode + checkout brand accent; dashboard itself not brandable/themed | BEHIND | Apply brand accent/logo to dashboard shell; theme picker |
| B-2.42 | Collect into personal accounts | Receive directly into personal accounts [WHMCS-group] | Personal-number manual/SMS gateways live-verified | PARITY | — |
| B-2.43 | Multiple currencies | Supports multiple currencies/methods [WP FAQ] | 5 currencies, per-charge currency, FX display (g1,g10) | PARITY | — |
| B-5.1 | Payment Links page | Tutorial chapter [tutorial] | dashboard/payment-links.astro (A10) | PARITY | — |
| B-5.2 | Create custom payment links | Merchants create custom links [WHMCS-group] | Create title/desc/amount/currency/max-uses/expiry (B20) | PARITY | — |
| B-5.3 | No stated cap on links | Links described unlimited [WHMCS-group] | No cap found in inventories — UNVERIFIED (no limit evidenced either way) | PARITY | — |
| B-5.4 | One-time payment links | Links serve one-time payments [WHMCS-group] | Fixed/open amount, max_uses incl. 1 (g14) | PARITY | — |
| B-5.5 | Recurring payment links | Links serve recurring payments; mechanics no public detail [WHMCS-group] | Links have no recurring field (grep recurring in payment_link/dashboard: none); subscriptions separate **v0.0.9 Wave B/C:** Wave C: recurring payment links delivered (interval/max cycles, instance regeneration, instances endpoint). **Caveat:** no auto-charge and no reminders — payer pays each generated instance. | PARITY | Caveat: auto-charge/reminders not delivered |
| B-5.6 | Link embedded in invoice | Invoices carry payment links [WHMCS-group] | Invoice pay API exists but no shareable link in invoice/email (invoices.rs send body has no URL) **v0.0.9 Wave B/C:** Wave C: tokenised public invoice pay page API delivered, pay link embedded in invoice email and PDF. | PARITY | — |
| B-6.1 | Invoices page | Tutorial chapter, invoice system [tutorial] | dashboard/invoices.astro (A11) | PARITY | — |
| B-6.2 | Generate invoice | Smart invoicing generation claimed [WHMCS-group] | Line items, tax bps, discount, due days, live totals (B23) | AHEAD | — |
| B-6.3 | Send invoice | Generated invoices can be sent; channel no public detail [WHMCS-group] | POST /invoices/{id}/send queues email; delivery needs manual admin dispatch, no auto scheduler (i7,i10) **v0.0.9 Wave B/C:** Wave B invoice send dispatches immediately when SMTP is configured, else queued with an honest note; scheduler drives notification dispatch. | PARITY | — |
| B-6.4 | Branded invoice presentation | Sent invoices described branded [WHMCS-group] | Invoice PDF has no brand/logo (grep invoice_pdf.rs: merchant_id only) **v0.0.9 Wave B/C:** Wave C pay-link embed in email/PDF is not brand name/logo/colour rendering — stays BEHIND. | BEHIND | Render brand name/logo/colour into invoice PDF + email |
| B-6.5 | Invoice carries payment link | Invoice sending paired with payment links [WHMCS-group] | No pay URL in send email body (notification.rs invoice_sent_body) **v0.0.9 Wave B/C:** Wave C: tokenised public invoice pay page API delivered, pay link embedded in invoice email and PDF. | PARITY | — |
| B-6.6 | Automated invoicing via WHMCS | Module automated invoicing/subscription mgmt [WHMCS] | Module charges existing WHMCS invoices; does not generate invoices **v0.0.9 Wave B/C:** Wave B core subscription invoicing is scheduler-driven, but that is not WHMCS automated invoicing — stays BEHIND. | BEHIND | WHMCS hooks to auto-create/charge on invoice generation (with A-4.26) |
| B-6.7 | Invoice metadata tracking (WHMCS) | Invoice-metadata support for tracking [WHMCS-gh] | Only reference whmcs-invoice-<id> passthrough; no metadata (I9, A-4.19) | BEHIND | Caller metadata on charge (A-4.19) + WHMCS sends invoice fields |
| B-6.8 | WHMCS invoice auto-marked paid | Payment auto-marks invoice paid in test flow [WHMCS-gh] | Callback signature-verify + idempotent apply-payment (I10) | PARITY | — |
| B-6.9 | Recurring billing via WHMCS | Full hosting subscription cycles [WHMCS] | No recurring in module; core billing engine undriven (g12) **v0.0.9 Wave B/C:** Wave B core subscription billing is scheduler-driven, but WHMCS recurring automation is not evidenced — stays BEHIND. | BEHIND | Same as A-4.26 |
| B-7.1 | Customer management area | Customer management topic [tutorial] | Customers page aggregated from transactions (B29, op 47) | PARITY | — |
| B-7.2 | Customer details on dashboard | Live dashboard tracks customer details [WHMCS-group] | Customer/contact/counts/totals/last-seen table, searchable (B29) | PARITY | — |
| B-7.3 | Client management | Clients can be managed [WHMCS-group] | Read-only aggregation; no customer create/edit/delete/detail page | BEHIND | Customer records CRUD + detail with tx/invoice history |
| B-7.4 | Team management | Teams can be managed [WHMCS-group] | Team API only, no UI (B-2.20) **v0.0.9 Wave B/C:** Wave B: invite flow (hashed token, 7-day expiry, accept endpoint), central viewer/staff/admin/owner enforcement across merchant-scoped routes, and a team dashboard page delivered. | PARITY | — |
| B-7.5 | Permissions over clients/teams | Permissions + role-based access [WHMCS-group] | No granular permissions (B-2.22) **v0.0.9 Wave B/C:** Wave B: invite flow (hashed token, 7-day expiry, accept endpoint), central viewer/staff/admin/owner enforcement across merchant-scoped routes, and a team dashboard page delivered. | PARITY | — |
| B-7.6 | Customer name captured | Name/email/phone sent during payment [WP] | No customer_name on charge/payment; name only on invoice create (A-4.4) | BEHIND | Same as A-4.4 customer_name |
| B-7.7 | Customer email captured | Sent during payment [WP] | customer_email optional on charge; link email collection toggle (E14) | PARITY | — |
| B-7.8 | Customer phone captured | Sent during payment [WP] | customer_phone optional; link phone collection (E14) | PARITY | — |
| B-7.9 | Payer identity on charge creation | Full name + email-or-mobile in SDK example [Laravel SDK] | Email/phone optional, name absent (A-4.4) | BEHIND | Same as A-4.4 |
| B-7.10 | Order amount/currency tied to payment | Amount+currency sent with customer data [WP] | amount_minor+currency on charge (A-4.5) | PARITY | — |
| B-8.1 | Reports & Analytics area | Topic listed; types no public detail [tutorial] | Reports summary totals/breakdowns/daily series (op 48, B30-B33) | AHEAD | — |
| B-8.2 | Live payment tracking | Real-time dashboard tracking payments [WHMCS-group] | Live chart 30s refresh + recent tx (B7) | PARITY | — |
| B-8.3 | Pending-request tracking | Pending tracked on dashboard [WHMCS-group] | Status filter + pending stat cards (B12,B31) | PARITY | — |
| B-8.4 | Customer-detail tracking | Customer details tracked [WHMCS-group] | Customers aggregation (B29) | PARITY | — |
| B-8.5 | Real-time tx updates/reporting (WHMCS) | Changelog: real-time updates and reporting, module context [WHMCS] | Webhook instant callback to WHMCS; in-WHMCS reporting UNVERIFIED | PARITY | — |
| B-8.6 | Instant payment-confirmation notifications | Instant confirmation claimed, module context [WHMCS] | payment.completed webhook delivered ~2s live (live 11) | PARITY | — |

MiraclePay-only = no evidence in the PipraPay public sources inventoried for A/B (not proof PipraPay lacks it privately); each verified from mp inventories/repo, caveats inline.

## MiraclePay-only rows — 29 rows

| ID | Function | PipraPay (paraphrased, source) | MiraclePay equivalent + evidence | Status | Gap action |
|---|---|---|---|---|---|
| MP-1 | Disputes UI + API | No public PipraPay evidence in A/B | Open/list/get, evidence+files, admin decide won/lost; dashboard disputes page (ops 79-81,91,103-104; B16-B19) | AHEAD | — |
| MP-2 | Payouts/settlements UI | No public evidence | Settlements run/list, payout recording, balance cards, schedule settings (ops 63-66; B25-B28); payout rail manual-record only **v0.0.9 Wave B/C:** Wave B settlement auto-run now honours auto_settle/threshold/payout schedule via the scheduler; payout rail remains manual-record only. | AHEAD | — |
| MP-3 | Scored SMS matching | Matching rules not publicly described | TrxID 100/amount 50/sender 30/gateway 20; exact settles, probable flagged, wrong-amount never settles (e21) | AHEAD | — |
| MP-4 | Replay/spoof guards | Not publicly described | Used-TrxID registry (live duplicate), failure-notice + OTP/promo rejection, sender attribution (e19-e22, live 10) | AHEAD | — |
| MP-5 | Gateway picker cards | Selection claimed (A-4.6); card UX no public detail | Picker cards with per-gateway steps/numbers EN+BN (E4,E6,E15) | AHEAD | — |
| MP-6 | Receiving-number display + copy | No public detail | Per-gateway receiving number/address with copy button, selected-asset-only crypto address (E7) | AHEAD | — |
| MP-7 | Payment-link QR code | No public evidence | GET /payment-links/{id}/qr.svg + dialog/download (op 46, B22) | AHEAD | — |
| MP-8 | CSV transaction export | No public evidence (fork-only, excluded) | GET /transactions/export.csv + dashboard download (op 96, B15) | AHEAD | — |
| MP-9 | Date-range analytics | No public evidence | 7/14/30/90-day sales chart, reports windows, daily series, by-status/gateway (B7,B30-B33) | AHEAD | — |
| MP-10 | Manual crypto rail BTC/USDT | Binance listed (A-1.32); address rail no public detail | crypto gateway per-asset addresses, tx-hash submit, merchant confirm; no on-chain verify (b23,E5) | AHEAD | — |
| MP-11 | aamarPay aggregator | No PipraPay public listing found | API session to payment_url, IPN re-validated via transaction-check (b14) | AHEAD | — |
| MP-12 | Custom-domain checkout | Brand chapter only; domain no public detail | PUT custom-domain, host-scoped pay/checkout resolution, tests; API-only, no UI (K6-K10) | AHEAD | — |
| MP-13 | Dark mode | No public detail | OS + manual toggle persisted, token layer (F10-F11) | AHEAD | — |
| MP-14 | EN/BN bilingual surfaces | Checkout language no public detail | 182-key EN/BN dictionary landing/checkout/pay; Android 90 strings x2 (F7,G20); dashboard bodies EN-only | AHEAD | — |
| MP-15 | Webhook signing v1+v2, redeliver, test tool | Webhook claimed; signing no public detail | HMAC v1 + timestamped v2 300s, 8-attempt backoff, redeliver, test-signature; live verified (c13-c22) | AHEAD | — |
| MP-16 | Scoped API keys | Key/secret viewable claim only | 6 scopes, hash-only storage, prefix, revoke, last-used, test keys sandbox-only (f10-f17) | AHEAD | — |
| MP-17 | Invoice PDF + line items/tax/discount | Invoice fields no public detail | PDF download, line items, tax bps, discount, due days, overdue (ops 51-57,B23-B24) | AHEAD | — |
| MP-18 | Link expiry/max-uses/stats/deactivate | No public evidence | Expiry, max_uses, view/conversion stats, deactivate, copy URL (g14,B21) | AHEAD | — |
| MP-19 | Checkout polling + proof + steps | Polling no public detail | 6s polling x30 + manual check, proof attach, 3-step progress, trust block (E1,E9-E11) | AHEAD | — |
| MP-20 | Global search | No public detail | Search tx/links/invoices from overview (B6, op 97) | AHEAD | — |
| MP-21 | Fraud/risk scoring (admin) | No public evidence | Explainable rules, flagged >=30 admin view, never auto-blocks (g19,C21) | AHEAD | — |
| MP-22 | Merchant KYC workflow | No public evidence | KYC submit (trade licence/NID) + admin review queue/decision (B10,C5) | AHEAD | — |
| MP-23 | Audit log | No public detail | Admin audit table with filter/load-more (op 140,C10) | AHEAD | — |
| MP-24 | FX display conversion at checkout | Conversion claimed server-side (A-4.11); display selector no detail | Display-currency selector + converted hint, /fx/rates+convert live (E3, live 15) | AHEAD | — |
| MP-25 | Receipt PDF | No public evidence | GET /transactions/{id}/receipt.pdf (op 100) | AHEAD | — |
| MP-26 | Onboarding checklist | No public evidence | 8-step checklist derived from live state with deep links (B4, op 92) | AHEAD | — |
| MP-27 | Gateway test-connection + SMS balance | Test-connection no public detail | POST /gateways/{provider}/test + last SMS-parsed balance per gateway (B35,B39) | AHEAD | — |
| MP-28 | Android outbox/history/stats | Companion claimed; mechanics no public detail | Offline outbox cap 200, retry/delete, history, stats, sender allowlist, battery exemption (G2-G16) | AHEAD | — |
| MP-29 | Plans/subscriptions API | Recurring via WHMCS/links claimed; core API no public detail | Plans CRUD, subscribe/cancel/pause/resume, 5 webhook events; billing cycle engine library-only, not worker-driven (g11-g12) **v0.0.9 Wave B/C:** Wave B scheduler now drives the billing cycle (invoice+email); no auto-charge evidenced. | AHEAD | — |

## GAP LIST — every BEHIND/MISSING row

| ID | Function | Status | Severity | Feasible? | Fix sketch |
|---|---|---|---|---|---|
| A-1.4 | Nagad Merchant collection | BEHIND | med | Yes | Implement Nagad PG API initiate+verify (RSA-signed) behind env creds; keep SMS fallback |
| A-1.16 | Bank Asia transfer | PARITY | low | Yes | Add manual/SMS bank gateway clone of bd_banks.rs pattern + sender attribution if SMS format known |
| A-1.17 | EBL internet banking | PARITY | low | Yes | Add manual bank-transfer gateway (account/instructions + proof + merchant confirm); SMS attribution if format obtainable |
| A-1.18 | Standard Chartered internet banking | PARITY | low | Yes | Same manual-bank pattern as A-1.17 |
| A-1.19 | City Bank internet banking | PARITY | low | Yes | Same manual-bank pattern as A-1.17 |
| A-1.20 | Additional BD banks (15+ aggregate) | BEHIND | med | Yes | Batch-add manual bank gateways for major BD banks from bd_banks.rs template; generic manual already covers long tail manually |
| A-1.26 | Major Indian banks (aggregate) | MISSING | low | Yes | Add manual IN bank-transfer gateways (IFSC/account instructions + proof/confirm) reusing in_manual.rs |
| A-1.29 | Leading Pakistani banks (aggregate) | MISSING | low | Yes | Add manual PK bank-transfer gateways reusing pk_manual.rs pattern |
| A-1.32 | Binance (crypto) | PARITY | med | Needs provider account + custody decision | Binance Pay merchant API needs provider account + custody policy decision; interim manual crypto already covers address collection |
| A-4.3 | Invoice entry point | PARITY | med | Yes | Embed public invoice pay URL (tokenised) in PDF + send email body |
| A-4.4 | Payer identity fields on charge | BEHIND | med | Yes | Add customer_name + per-merchant required-fields policy; validate email/phone format |
| A-4.7 | Personal vs merchant variant choice | BEHIND | med | Yes | Add variant field to gateway config + checkout option (personal number vs merchant API) per wallet |
| A-4.8 | Manual slip-upload step | BEHIND | med | Yes | Multipart proof upload with size/type limits + storage (disk/S3) + merchant view |
| A-4.10 | Per-gateway fee added to payable | MISSING | high | Yes | Add fixed_minor+percent_bps to gateway config; compute payable at checkout, show breakdown, settle on base |
| A-4.11 | Currency conversion to gateway currency | BEHIND | med | Yes | Convert payable using operator FX table at initiate, store rate+converted amount on tx |
| A-4.12 | Per-gateway amount limits | MISSING | med | Yes | Add min/max minor to config; enforce at create + hide/disable at checkout out of range |
| A-4.14 | Return/redirect URL after payment | MISSING | high | Yes | Add validated return_url/cancel_url to charge; checkout redirects with signed status params |
| A-4.19 | Metadata/order reference passthrough | BEHIND | med | Yes | Accept caller metadata object on charge/payment, echo in API + webhook payload |
| A-4.21 | In-app WebView checkout | PARITY | low | Yes | Ship Dart WebView checkout helper detecting return/status URL (depends on A-4.14) |
| A-4.24 | Domain/URL whitelist gate | MISSING | med | Yes | Merchant domain whitelist gating charge creation/return URLs (pairs with A-4.14) |
| A-4.26 | Recurring/subscription via WHMCS | BEHIND | high | Yes | Drive subscription billing cycle in worker + WHMCS recurring hooks; charge saved gateway per cycle |
| A-4.27 | WooCommerce block + classic checkout | PARITY | med | Yes | Add Woo Blocks payment method registration + HPOS compatibility declaration; test in real WP |
| A-13.5 | Connect-device pairing | PARITY | med | Yes | QR/deep-link pairing: dashboard shows one-time code encoding server+device key, app scans |
| A-13.9 | SMS/manual gateway configuration | BEHIND | med | Yes | Same fix as A-4.10 + A-4.12 (fee + limit fields on gateway config) |
| B-2.6 | Set method minimum amount | MISSING | med | Yes | Same as A-4.12 min/max fields + checkout hiding |
| B-2.7 | Set method maximum amount | MISSING | med | Yes | Same as A-4.12 |
| B-2.16 | Find/check API key and secret | BEHIND | low | Yes, but undesirable (plaintext secret) — rotate instead | Do not store plaintext; add key rotate/regenerate action instead |
| B-2.17 | Connect Device page | PARITY | med | Yes | Same as A-13.5 QR pairing page |
| B-2.18 | Whitelist Domain page | MISSING | med | Yes | Same as A-4.24 whitelist + settings UI |
| B-2.19 | URL whitelisting in v3+ | MISSING | med | Yes | Same as A-4.24 |
| B-2.20 | Staff Management page | PARITY | med | Yes | Team settings UI over existing API |
| B-2.21 | User and role management | PARITY | med | Yes | Role field on team invite + permission checks per role |
| B-2.22 | Team/client permissions | PARITY | med | Yes | Permission matrix (payments/refunds/settings) enforced in handlers |
| B-2.24 | Security Settings area | PARITY | low | Yes | Consolidate security page: 2FA, sessions list/revoke UI, password |
| B-2.28 | Developer Tools area | BEHIND | low | Yes | Dev tools page linking OpenAPI, signature tester, webhook deliveries, sandbox keys |
| B-2.31 | Notifications area | PARITY | med | Yes | Auto-dispatch scheduler + merchant notification inbox; honour notify flags |
| B-2.33 | Cron settings, copyable command | PARITY | high | Yes | Worker scheduler loop for settlements/subscriptions/notifications; document optional cron |
| B-2.34 | Currency settings/rate editing | BEHIND | low | Yes | Merchant default-currency + rate override UI over FX table |
| B-2.35 | Appearance customise screen | BEHIND | low | Yes | Appearance section: theme, accent, logo preview (extends branding) |
| B-2.36 | Auto-redirect after success toggle | MISSING | med | Yes | With A-4.14: auto-redirect toggle + countdown on success screen |
| B-2.39 | Configure SMTP mailer module | PARITY | med | Yes | Admin SMTP settings form (encrypted secret) falling back to env |
| B-2.40 | Send test email | PARITY | low | Yes | Admin test-email action using configured SMTP |
| B-2.41 | Dashboard theming/branding | BEHIND | low | Yes | Apply brand accent/logo to dashboard shell; theme picker |
| B-5.5 | Recurring payment links | PARITY | med | Yes | Recurring link type creating subscription on first pay (needs B-2.33 scheduler) |
| B-5.6 | Link embedded in invoice | PARITY | med | Yes | Same as A-4.3 tokenised invoice pay URL |
| B-6.3 | Send invoice | PARITY | med | Yes | Auto-dispatch queued mail in worker (B-2.33) |
| B-6.4 | Branded invoice presentation | BEHIND | low | Yes | Render brand name/logo/colour into invoice PDF + email |
| B-6.5 | Invoice carries payment link | PARITY | med | Yes | Same as A-4.3 |
| B-6.6 | Automated invoicing via WHMCS | BEHIND | med | Yes | WHMCS hooks to auto-create/charge on invoice generation (with A-4.26) |
| B-6.7 | Invoice metadata tracking (WHMCS) | BEHIND | low | Yes | Caller metadata on charge (A-4.19) + WHMCS sends invoice fields |
| B-6.9 | Recurring billing via WHMCS | BEHIND | high | Yes | Same as A-4.26 |
| B-7.3 | Client management | BEHIND | med | Yes | Customer records CRUD + detail with tx/invoice history |
| B-7.4 | Team management | PARITY | med | Yes | Same as B-2.20 team UI |
| B-7.5 | Permissions over clients/teams | PARITY | med | Yes | Same as B-2.22 |
| B-7.6 | Customer name captured | BEHIND | med | Yes | Same as A-4.4 customer_name |
| B-7.9 | Payer identity on charge creation | BEHIND | med | Yes | Same as A-4.4 |

### Highest-leverage shared fixes (one change closes several gap rows)

- **Gateway config fee+limits fields** → A-4.10, A-4.12, A-13.9, B-2.6, B-2.7.
- **Return/cancel URL + domain whitelist** → A-4.14, A-4.24, B-2.18, B-2.19, B-2.36 (and unblocks A-4.21 WebView detection).
- **Worker scheduler** (settlements/subscriptions/notifications) → B-2.33, B-2.31, B-6.3, and enables A-4.26/B-6.9/B-5.5 recurring.
- **Caller metadata + customer_name on charge** → A-4.4, A-4.19, B-6.7, B-7.6, B-7.9.
- **Tokenised invoice pay URL in PDF/email** → A-4.3, B-5.6, B-6.5 (+B-6.4 branding in same pass).
- **Manual-bank gateway batch** (bd_banks/in_manual/pk_manual templates) → A-1.16–A-1.20, A-1.26, A-1.29.
- **Team UI + roles/permissions** → B-2.20, B-2.21, B-2.22, B-7.4, B-7.5.
# Matrix Cluster 2 — Admin / Security / Money / API / Webhooks / Plugins

MiraclePay v0.0.8 (main `22c713a`, read-only) vs PipraPay public-source inventory
C (49 rows) + D (98 rows) = **147 rows**, numbering kept (`C-3.1`…`C-18.16`,
`D-A1`…`D-P31`). PipraPay column paraphrased from inv-C/inv-D with source family;
MiraclePay evidence from mp-backend.md (live v0.0.8 binary), mp-frontend.md
(source census) and targeted repo greps 2026-12-15. **UNVERIFIED** = no
evidence found in those inputs/greps, not proof of absence.

Status: **AHEAD** MP exceeds · **PARITY** equivalent (shape may differ) ·
**BEHIND** exists but shallower/fragmented · **MISSING** no equivalent ·
**N-A** not applicable. Gap action only where BEHIND/MISSING or a parity caveat
matters for migration.

Headline findings from the targeted checks:

- **2FA is real and complete**: TOTP setup→enable→login enforcement→disable
  (`crates/api/src/handlers/auth.rs:177-183,274-361`, dashboard UI, conditional
  TOTP field on login). No recovery codes found.
- **Team/RBAC is a roster, not access control**: `GET/POST/DELETE
  /merchants/{id}/team` stores email+role (`admin|staff|viewer`) but nothing
  else reads `merchant_members` — no invite email/accept flow, no permission
  enforcement (`merchant_owned` checks owner/admin only), no dashboard UI.
  Platform roles (`admin/merchant/staff/customer`) only gate the admin panel.
- **Fee model is platform/merchant bps deducted at settlement** (default
  250 bps, per-merchant override, `compute_fee` half-up) — there is **no
  per-gateway fixed+percent payer-added charge**, no fee/discount/total fields
  on transactions or webhook payloads, and `GatewayConfig` has no fee/limit
  fields (credentials/`extra`/`sandbox`/`enabled` only,
  `crates/gateways/src/types.rs:265-285`).
- **No domain whitelist** anywhere (grep: only comparison doc + plugin
  allowlist comment). MP's inverse exists: per-merchant custom domain
  (API-only, no UI).
- **Charges façade is thinner than PipraPay create**: no `customer_name`,
  `metadata`, `return_url`/`cancel_url`, or per-payment `webhook_url` accepted
  (`handlers/charges.rs:39-56`, `handlers/payments.rs:67-84`); `checkout_url`
  is a relative path. Refund is richer: optional `amount_minor`+`reason`.
- **Webhook events**: 12 named types but **no `payment.failed` /
  pending / cancelled / expired** event (`EVENT_TYPES`,
  `crates/domain/src/webhook.rs:232+`).
- **Cron/scheduler surface is a shell**: worker binary is a 60 s tick loop;
  webhook executor runs in the API process (~2 s drain); settlement,
  subscription-billing and notification engines are library code driven
  manually (admin dispatch / run endpoints). Payout schedule + auto-settle
  settings are stored/validated but nothing drives them.
- **SMTP is env-only** (`SMTP_*`, `SmtpConfig::from_env`,
  `handlers/admin.rs:170`): no admin configure/test-send UI or endpoint.
- **SMMCrowd and Medusa: absent** (grep 0 hits; `integrations/` = woocommerce
  + whmcs only).

## C — Admin panel (C-3.1–C-3.21)

| ID | Function | PipraPay (paraphrased, source) | MiraclePay equivalent + evidence | Status | Gap action |
|---|---|---|---|---|---|
| C-3.1 | Dashboard overview | Overview chapter; real-time payments/pending/customers claim (tutorial, WHMCS listing) | `/dashboard`: balance cards, 7/14/30/90-day sales chart + 30 s live refresh, onboarding %, global search, recent tx (mp-frontend B1–B9) | AHEAD | — |
| C-3.2 | Transaction management | Transactions section; search/filter/export depth unpublished (tutorial) | `/dashboard/transactions`: status/gateway/search/date filters, pagination, inline refund, CSV export, receipt PDF, re-verify; admin platform tx list (B12–B15, C20–C22) | AHEAD | — |
| C-3.3 | Invoice management | Invoice system; branded invoices with payment links (WHMCS listing) | Create w/ line items, tax bps, discount, due days; list/send/PDF/pay/cancel (ops 51–57, B23–B24) **v0.0.9 Wave B/C:** Wave C: tokenised public invoice pay page API delivered, pay link embedded in invoice email and PDF. | AHEAD | — |
| C-3.4 | Payment-link management | Unlimited custom links, one-time **or recurring** (WHMCS listing) | Links: fixed/open amount, slug, QR SVG, max_uses, expiry, deactivate, view/conversion stats, public pay (ops 42–50, 99); **no recurring link** — subscriptions are a separate, undriven engine **v0.0.9 Wave B/C:** Wave C: recurring payment links delivered (interval/max cycles, instance regeneration, instances endpoint). **Caveat:** no auto-charge and no reminders — payer pays each generated instance; Wave B scheduler also drives core subscription billing (invoice+email). | PARITY | Caveat: auto-charge/reminders not delivered |
| C-3.5 | Customer management | Customer-management topic; details on dashboard (tutorial) | Read-only aggregate only: `GET /api/v1/customers` + searchable table (tx count, totals, last seen); no customer record CRUD/detail/edit (routes.rs:219, B29) | BEHIND | Customer detail page + notes/tags; edit contact |
| C-3.6 | Gateway configuration | Gateways chapter; API/plugin/SMS gateways in one panel (tutorial) | `/dashboard/gateways`: 24-gateway catalogue by country, configure, test-connection, last SMS balance per gateway (ops 32–35, 78, 98; B34–B39) | AHEAD | — |
| C-3.7 | Per-gateway admin settings form | Plugin-supplied form; saved settings = credentials, **fees, limits**, mode/status (dev guide) | Fixed form (merchant number, API key/secret, sandbox, enabled; manual instructions; crypto addresses). `GatewayConfig` has **no fee/limit fields** (types.rs:265-285) | BEHIND | Add per-gateway fee (fixed+percent) + min/max limits to config + form (see C-18.8/C-18.10) |
| C-3.8 | Plugin management / custom gateways | Plugin topic; register gateways without core changes; install mechanics unpublished (README) | `/admin/plugins`: list w/ load errors, **zip install**, enable/disable, schema-generated config, invoke, logs (ops 82–89, C11–C16) | AHEAD | — |
| C-3.9 | Developer tools section | Developer-tools topic, contents unpublished (tutorial) | No single section; equivalents scattered: API-keys page, webhooks page w/ test-signature tool + event catalogue, `/openapi.json`, docs/API.md | PARITY | Optional: group under one Developer nav section |
| C-3.10 | API-key administration | API-keys chapter; key from dashboard; scopes/rotation unpublished (tutorial, SDK) | Named scoped keys (6 scopes), one-time reveal, prefix/last-used list, revoke, `mp_live_`/`mp_test_` (ops 107–109, B46–B49). No expiry/rotation | AHEAD | Add expiry + rotate (see gap list) |
| C-3.11 | Webhook administration | Webhooks topic + automation claim; endpoints/retries/logs unpublished (README) | Multi-endpoint CRUD, per-event subscriptions, events+deliveries lists, redeliver, test-signature (ops 67–72, 76–77, B40–B45) | AHEAD | — |
| C-3.12 | Reports and analytics | Reports/analytics topic; types/export unpublished (tutorial) | `/dashboard/reports` 7/30/90-day cards, daily chart, by-status/by-gateway; merchant analytics series; admin platform analytics (ops 27, 48, 130) | AHEAD | — |
| C-3.13 | Staff / user-and-role administration | Staff chapter; teams/clients/permissions claim (WHMCS listing) | Team roster API only (list/invite-by-email/remove, roles admin/staff/viewer); **no UI, no invite delivery/accept, roles never enforced** (`handlers/product.rs:171-270`; `merchant_members` read nowhere else) **v0.0.9 Wave B/C:** Wave B: invite flow (hashed token, 7-day expiry, accept endpoint), central viewer/staff/admin/owner enforcement across merchant-scoped routes, and a team dashboard page delivered. | PARITY | — |
| C-3.14 | Security settings screen | Security-settings topic, contents unpublished (tutorial) | Fragmented: 2FA controls on dashboard overview, change-password in settings, sessions API-only (ops 13–14, no UI found — UNVERIFIED UI), no unified screen **v0.0.9 Wave B/C:** Wave B: TOTP recovery codes (10, hashed, single-use at login, regenerate, cleared on disable) + unified Security page delivered. **Caveat:** session-revoke UI is not separately named in the delivered evidence. | PARITY | Caveat: session-revoke UI not separately evidenced |
| C-3.15 | Notifications | Notifications topic; instant confirmation claim (WHMCS module) | Notify-on-payment/refund toggles stored but **no sender reads them**; email queue dispatched only by manual admin POST; no in-app inbox (mp-backend §i) **v0.0.9 Wave B/C:** Wave B: notify_on_payment/refund honoured on all settle/refund paths (owner email + in-app inbox, deduped), inbox API (list/read/read-all), dashboard notifications page + nav bell, scheduler dispatch. **Caveat:** sms/webhook notification channels are marked undeliverable (no sender) — not delivered. | PARITY | Caveat: sms/webhook channels undeliverable (no sender) |
| C-3.16 | System settings | System-settings topic/chapter (tutorial) | Admin platform settings form: name, currency, fee bps, webhook attempts, session minutes, support email, maintenance, FX JSON (ops 141–142, C9) | AHEAD | — |
| C-3.17 | Brand settings | Brand-settings chapter; collect under own brand (tutorial, listing) | Per-merchant brand name/colour/logo/message w/ server validation + contrast-safe rendering on checkout/pay; custom domain API (ops 24–26; mp-frontend §K). **No custom-domain UI** | AHEAD | Add custom-domain field to settings UI |
| C-3.18 | Global site/app settings exposed to plugins | Core helper returns branding/currency settings to gateway plugins (dev guide) | Platform settings exist but are **not exposed to plugins**; host fns are only `http.fetch`/`config.get` (own config)/`kv.*`/`log.*`/`crypto.hmac_sha256` (docs/plugins.md) | BEHIND | Add read-only `platform.get` host fn (branding, currency, support) |
| C-3.19 | Connect a companion device | Connect-device chapter; Android companion for verification/automation (README) | Android SMS forwarder + device key (`x-device-key`), presence via `last_used_at`, `/sms/recent` balances, pairing guidance on API-keys page (ops 110, 117, 146; B35, B49) | AHEAD | — |
| C-3.20 | Whitelist a domain (admin action) | Whitelist-domain chapter; V3+ URL-whitelist fixes imply return/webhook URLs checked (WP/WHMCS changelogs) | **No whitelist** (grep 0 in code/UI). Inverse only: custom-domain host scoping | MISSING | Per-merchant allowed return/webhook domains, enforced on create + webhook delivery |
| C-3.21 | Mobile panel management | Panel app: connect w/ link+credentials, view tx, manage users, monitor live (Play listing) | Android app is SMS-forwarder only (status/outbox/history); no panel management in app. Web dashboard on mobile: UNVERIFIED **v0.0.9 Wave B/C:** Wave B team/notifications/Security pages are web dashboard surfaces, not a mobile panel app — stays BEHIND. **v0.0.10 Wave D:** manager panel: connect, login, transactions, read-only users, activity summary (caveats E-A10/E-A11). | PARITY | Responsive audit of dashboard; or read-only panel view in app |

## C — Security (C-15.1–C-15.12)

| ID | Function | PipraPay (paraphrased, source) | MiraclePay equivalent + evidence | Status | Gap action |
|---|---|---|---|---|---|
| C-15.1 | Panel login email/username + password | Panel link + email/username + password (Play listing); policy/reset unpublished | Email+password, Argon2id, ≥8+digit policy, reset (always-200, 1 h token, revokes sessions), email verification, session list/revoke, auth rate-limit 10/min (ops 4–14) | AHEAD | — |
| C-15.2 | Two-factor authentication | 2FA claimed; method/enrolment/recovery unpublished (WHMCS listing) | **TOTP verified end-to-end**: `POST /auth/2fa/setup` (secret+otpauth URI) → `/enable` (code confirm) → login requires `totp_code` when enabled (`auth.rs:177-183`) → `/disable` with code; RFC 6238, ±1 step; dashboard UI + login field (B11, F1). No recovery codes **v0.0.9 Wave B/C:** Wave B TOTP recovery codes delivered (10, hashed, single-use at login, regenerate, cleared on disable) + unified Security page; admin 2FA-reset still not evidenced. | AHEAD | Admin 2FA-reset |
| C-15.3 | Role-based access control | RBAC + user control claimed; no role names/matrix published (WHMCS listing) | Platform roles admin/merchant/staff/customer, but only admin-vs-rest is enforced; merchant team roles (admin/staff/viewer) stored, never checked **v0.0.9 Wave B/C:** Wave B: invite flow (hashed token, 7-day expiry, accept endpoint), central viewer/staff/admin/owner enforcement across merchant-scoped routes, and a team dashboard page delivered. | PARITY | — |
| C-15.4 | Team/client permission management | Manage teams, clients, permissions; staff chapter (listing, tutorial) | Roster CRUD only; invite = row insert (no email, no accept, invitee gains nothing); no per-merchant scoping effect **v0.0.9 Wave B/C:** Wave B: invite flow (hashed token, 7-day expiry, accept endpoint), central viewer/staff/admin/owner enforcement across merchant-scoped routes, and a team dashboard page delivered. | PARITY | — |
| C-15.5 | Security settings area | Topic listed, contents unpublished (tutorial) | As C-3.14: fragmented across overview/settings/API **v0.0.9 Wave B/C:** Wave B: TOTP recovery codes (10, hashed, single-use at login, regenerate, cleared on disable) + unified Security page delivered. **Caveat:** session-revoke UI is not separately named in the delivered evidence. | PARITY | Caveat: session-revoke UI not separately evidenced |
| C-15.6 | API-key authentication | API key authenticates calls (WP listing, SDK); header unpublished in official sources | `x-api-key` or `Authorization: Bearer` (`key_auth.rs:53-60`), SHA-256 hash-only storage, scope-checked per operation, last-used tracked | AHEAD | — |
| C-15.7 | API-key issuance + scopes | Key from dashboard; **no scopes/expiry/rotation/revocation evidence** (SDK) | 6 scopes (payments_read/write, invoices_write, webhooks_manage, refunds_write, full_access), named, shown once, revocable, test keys sandbox-only. No expiry/rotation | AHEAD | Expiry + one-click rotate |
| C-15.8 | Webhook caller validation | Shared API key in header compared by receiver; HMAC not established (SDK) | HMAC-SHA256 v1 + timestamped v2 (300 s replay window), per-endpoint `whsec_` secret, live-verified (mp-backend live #12) | AHEAD | — |
| C-15.9 | Domain/URL whitelisting | Whitelist chapter + V3+ fixes; binding target unspecified (WHMCS/WP) | None (see C-3.20) | MISSING | See C-3.20 |
| C-15.10 | Self-hosted control of data/credentials | Fully self-hosted, no hosted custody (README) | Self-hosted AGPL, single binary + optional Postgres, env-only provider credentials | PARITY | — |
| C-15.11 | Encrypted credential storage in panel app | Credentials encrypted at rest + in transit, no third-party sharing (Play listing) | Android stores server URL + device key in plain `MODE_PRIVATE` SharedPreferences; no Keystore/EncryptedSharedPreferences (grep 0) **v0.0.10 Wave D:** Android credentials encrypted at rest via Keystore AES-GCM (KeystoreSecretCipher/SecretEnvelope) with plaintext migration. | PARITY | Move device key to EncryptedSharedPreferences/Keystore |
| C-15.12 | Transport/webhook security claims | Secure webhook handling, HTTPS (WP listing, SDK) | Security headers (nosniff/DENY/CSP/HSTS) live-verified, CORS off by default w/ allowlist, HMAC webhooks, rate limits | AHEAD | — |

## C — Multi-merchant / money (C-18.1–C-18.16)

| ID | Function | PipraPay (paraphrased, source) | MiraclePay equivalent + evidence | Status | Gap action |
|---|---|---|---|---|---|
| C-18.1 | Brand profile (tenancy unit) | Singular brand settings; multi-brand isolation unconfirmed (tutorial) | True multi-merchant: many merchants per user/platform, per-merchant branding, settings, gateways, keys, custom domain (ops 19–26) | AHEAD | — |
| C-18.2 | Branded collection artefacts | Branded invoices + payment links (WHMCS listing) | Branding on checkout + pay pages (logo/name/message/accent); invoice PDF exists (branding on PDF UNVERIFIED) | AHEAD | Verify/add branding on invoice + receipt PDFs |
| C-18.3 | Multi-user operation | Teams/staff/roles in one panel; no merchant onboarding/approval evidence (listing) | Merchant onboarding checklist, KYC queue + approve/reject, admin merchant/user suspend, cross-merchant oversight (ops 28–31, 92, 101–102, 133–136); team depth shallow (C-3.13) **v0.0.9 Wave B/C:** Wave B team depth now real: invite flow (hashed token, 7-day expiry, accept endpoint), central viewer/staff/admin/owner enforcement across merchant-scoped routes, and a team dashboard page delivered. | AHEAD | Team enforcement (C-3.13) |
| C-18.4 | Direct settlement to operator's own accounts | Funds land in personal/MFS accounts; panel verifies, holds no balance (listing) | Manual/SMS gateways settle direct to merchant number; API gateways settle at provider; MP additionally keeps balance/settlement ledger w/ fee deduction — different money model, both operator-controlled | PARITY | Document model difference for migrants |
| C-18.5 | Many gateways unified | MFS/banks/global via API/plugin/SMS, BD/IN/PK (README) | 24 native gateways BD/IN/PK/global + plugin gateways, one registry (mp-backend §b) **v0.0.9 Wave B/C:** Wave C gateways now 29 (Bank Asia/EBL/Standard Chartered/City Bank + Binance Pay added). | AHEAD | — |
| C-18.6 | Multi-currency charging | Multiple currencies, dynamic order currency; list unpublished (WP listing) | 5 currencies (BDT/INR/PKR/USD/EUR), integer minor units; some gateways currency-locked (Razorpay INR, Easypaisa/JazzCash PKR) | PARITY | More currencies only if gateways demand |
| C-18.7 | Currency conversion to local/default amount | Amount converted to gateway/default currency before fee math; local net in payload (dev guide, SDK) | FX table (BDT-based, admin-editable as raw JSON in platform settings) is **display/reporting only** — checkout display hint + `/fx/convert`; never applied to charge amount or fees (ops 105–106, E3) | BEHIND | Optional convert-at-checkout: charge in gateway currency, record rate + local net |
| C-18.8 | Per-gateway fixed + percentage charge | Fee = configured fixed + % of converted base, added on top for payer, per gateway (dev guide) | **Absent.** Only platform default 250 bps / per-merchant `fee_bps` override, deducted from gross at settlement (`settings.rs:33,75,120`; `settlement.rs:122`). No fixed component, not per-gateway, not payer-added | MISSING | Per-gateway fixed+percent fee config + payer-added total at checkout (money-model change, needs ruling) |
| C-18.9 | Fee/discount/total per payment | Payloads carry amount, fee, discount, total (SDK V3+) | Tx/webhook carry amount+currency only; discount exists only inside invoices (`discount_minor`, invoice.rs:107); fee visible only in settlement gross/fee/net | BEHIND | Add fee/discount/total fields to tx + webhook payload (depends C-18.8) |
| C-18.10 | Per-gateway limits and mode | Saved settings include limits + mode; semantics unspecified (dev guide) | Mode yes (`sandbox` + `enabled` per config); **limits no** (no min/max/daily fields anywhere, grep 0) | BEHIND | Min/max amount per gateway config, enforced at create/checkout |
| C-18.11 | Full refund via API | Refund completed payment by reference, returns status+amount (SDK) | `POST /transactions/{id}/refunds` + `POST /charges/{id}/refund`, adapter-executed (Stripe/PayPal/Razorpay) else manual-pending, settle endpoint (ops 60–62, 75) | AHEAD | — |
| C-18.12 | Partial refund | Advertised but dashboard-dependent; no amount parameter documented (SDK) | First-class: optional `amount_minor` (omitted = full remaining) + `reason` (`charges.rs:60-66`), inline partial-refund UI (B14), partially-refunded status | AHEAD | — |
| C-18.13 | Refund state reporting | Refund amount + refunded status in verify/webhook data (SDK) | Refund list/statuses (pending/processing/succeeded/failed), tx flips refunded/partially-refunded, `payment.refunded`/`refund.succeeded`/`refund.failed` events | AHEAD | — |
| C-18.14 | Recurring collection | Recurring payment links; WHMCS recurring billing; core engine undescribed (listings) | Plans + subscriptions CRUD (trialing/active/past_due/cancelled/expired, pause/resume) but **billing-cycle engine is library-only, worker doesn't drive it**; links not recurring; WHMCS module has no recurring automation found **v0.0.9 Wave B/C:** Wave B scheduler drives subscription billing (invoice+email) and Wave C recurring links regenerate instances, but no auto-charge, reminders or dunning are evidenced and WHMCS recurring is absent; this row is broader than B-5.5/C-3.4 — stays BEHIND. | BEHIND | Auto-charge/dunning + WHMCS recurring automation |
| C-18.15 | Sandbox vs production | Sandbox+production modes, separate keys/base URLs (SDK) | `SANDBOX_MODE` seeded demo, `mp_test_` keys rejected on live, per-gateway sandbox flag; no hosted sandbox URL | AHEAD | — |
| C-18.16 | Pricing/commission model | AGPL self-hosted, module free, no platform % found (README) | AGPL, 0%/৳0 positioning; `fee_bps` machinery exists for operator's own platform fee (default 250, operator-set) | PARITY | — |

## D — API (D-A1–D-A35)

| ID | Function | PipraPay (paraphrased, source) | MiraclePay equivalent + evidence | Status | Gap action |
|---|---|---|---|---|---|
| D-A1 | API-key header auth | Key in `MHS-PIPRAPAY-API-KEY` header, required (official reference) | `x-api-key` / `Authorization: Bearer`, scoped (key_auth.rs). Not drop-in compatible header name | PARITY | Accept PipraPay header as alias in a compat layer (see gap list) |
| D-A2 | Sandbox base URL | Hosted `sandbox.piprapay.com/api` (official reference) | No hosted sandbox; self-host `SANDBOX_MODE=1` + `mp_test_` keys | BEHIND | Hosted demo/sandbox instance, or document self-host sandbox as the path |
| D-A3 | Self-hosted base URL | Merchant's own panel domain `/api` (community) | Own domain `/api/v1/...`, version discovery `GET /api/versions` | PARITY | — |
| D-A4 | Official API reference | readme.io reference + help centre (README) | OpenAPI 3.1 at `/openapi.json` (142 ops/124 paths, live), docs/API.md (490 lines), versioning + error catalogue docs | AHEAD | Document the 6 routed-but-undocumented ops |
| D-A5 | Create payment (V3+ redirect) | `POST /api/checkout/redirect` → hosted checkout URL (community) | `POST /api/v1/charges` (scoped key) / `POST /payments` → `checkout_url`; gateway chosen by merchant, not payer-picked at API level | AHEAD | Absolute checkout_url (currently relative `/checkout/{id}`) |
| D-A6 | Verify payment (V3+) | `POST /api/verify-payment` w/ `pp_id` (official) | `GET /charges/{id}` (status) + `POST /transactions/{id}/verify` re-checks gateway and settles | AHEAD | — |
| D-A7 | Refund payment (V3+) | `POST /api/refund-payment` by `pp_id`; 400 = rejected (community) | `POST /charges/{id}/refund` w/ optional amount+reason; scoped `refunds_write` | AHEAD | — |
| D-A8 | Create charge (V2 legacy) | `POST /api/create-charge` → `pp_url` (community merchant docs) | Charges façade is the equivalent shape (create/get/refund), different field names | PARITY | Compat alias endpoint if migrating V2 merchants |
| D-A9 | Verify payments (V2 legacy) | `POST /api/verify-payments` by reference (community) | `GET /charges/{id}` | PARITY | As D-A8 |
| D-A10 | Payer full name (V3+) | `full_name`, required | **Not accepted** on charges/payments create (email+phone only); internal `PaymentRequest.customer_name` always set `None` from API (payments.rs:442) | MISSING | Add `customer_name` to create reqs + tx + payloads |
| D-A11 | Payer email (V3+) | `email_address`, required, validated | `customer_email`, optional | PARITY | — |
| D-A12 | Payer mobile (V3+) | `mobile_number`, required w/ country code | `customer_phone`, optional | PARITY | — |
| D-A13 | Amount (V3+) | `amount` string "100.00" | `amount_minor` integer (safer); string-amount compat absent | PARITY | Compat layer parses string amount |
| D-A14 | Currency (V3+) | Optional, default BDT | Charges: optional, default BDT; payments: required | PARITY | — |
| D-A15 | Metadata (V3+) | Optional custom data; wire format disputed (community) | Tx has `metadata` JSON internally but **create API doesn't accept it** (charges.rs:39-56) | MISSING | Accept + echo `metadata` on create/get/webhook |
| D-A16 | Return URL (V3+) | `return_url`, required; payer redirected after payment | **No return/redirect-after-pay**; `callback_url` internal, always `None` (payments.rs:445); checkout ends on MP page | MISSING | `return_url` (+ signed result params) on charge, redirect from checkout terminal states |
| D-A17 | Webhook URL per payment (V3+) | `webhook_url`, required per payment | Merchant-level endpoints + legacy merchant `webhook_url` only; no per-payment override | MISSING | Optional per-charge webhook_url (or document endpoint model as replacement) |
| D-A18 | Payer full name (V2) | `full_name`, required | As D-A10 | MISSING | As D-A10 |
| D-A19 | Payer email-or-mobile (V2) | `email_mobile`, required, either | Separate optional email/phone fields; no combined field, neither required | BEHIND | Compat layer maps `email_mobile`; optionally require one contact |
| D-A20 | Amount (V2) | `amount` string, required | `amount_minor` integer | PARITY | As D-A13 |
| D-A21 | Metadata (V2) | `metadata`, required in model | As D-A15 | MISSING | As D-A15 |
| D-A22 | Redirect URL (V2) | `redirect_url`, required success target | As D-A16 | MISSING | As D-A16 |
| D-A23 | Return type (V2) | `return_type` GET/POST handing back invoice id | No return mechanism at all | MISSING | Covered by D-A16 fix (choose GET w/ signed params) |
| D-A24 | Cancel URL (V2) | `cancel_url`, required | None | MISSING | `cancel_url` alongside `return_url` |
| D-A25 | Webhook URL (V2) | `webhook_url`, required | As D-A17 | MISSING | As D-A17 |
| D-A26 | Currency (V2) | Optional, default BDT | As D-A14 | PARITY | — |
| D-A27 | Order id (V2) | `order_id`, optional custom identifier | `reference` on charge/payment | PARITY | — |
| D-A28 | Payment reference verify/refund (V3+) | `pp_id`, required | Charge/transaction `id` | PARITY | — |
| D-A29 | Transaction id verify/refund (V2) | `transaction_id`-keyed | Same `id` | PARITY | — |
| D-A30 | Response: payment reference | `pp_id` in create response | `id` in charge view (charges.rs:70-82) | PARITY | — |
| D-A31 | Response: checkout URL | `pp_url` hosted page | `checkout_url` — **relative path**, integrator must absolutise | PARITY | Return absolute URL using public base config |
| D-A32 | Response: status | `status` string, fulfilment field | Richer lifecycle: pending/processing/completed/failed/refunded/partially_refunded/expired (+cancelled UNVERIFIED in enum tail) | AHEAD | — |
| D-A33 | Response: message | Optional human-readable `message` (community SDK) | Success bodies have no message; errors use `{error,code,status}` envelope | PARITY | — |
| D-A34 | Response: invoice id (V2) | Invoice/transaction id via return type | `id` + `reference` echo | PARITY | — |
| D-A35 | Response: payment URL (V2) | `paymentUrl`-style link | `checkout_url` (relative, D-A31) | PARITY | As D-A31 |

## D — Webhooks (D-W1–D-W32)

| ID | Function | PipraPay (paraphrased, source) | MiraclePay equivalent + evidence | Status | Gap action |
|---|---|---|---|---|---|
| D-W1 | Webhook trigger | POST to payment's `webhook_url` on status change (community) | Named events POSTed to subscribed endpoints; live delivery <2 s (mp-backend live #11) | AHEAD | — |
| D-W2 | Webhook format | JSON mirroring verify fields (community SDK) | JSON event+payload; exact payload field set UNVERIFIED in inputs (tx-derived) | AHEAD | Publish payload schema in docs/webhooks.md if absent (UNVERIFIED) |
| D-W3 | Acknowledgement | Answer 200 promptly, async heavy work (community) | Any 2xx = delivered | PARITY | — |
| D-W4 | Retries | May retry/duplicate; count/backoff undocumented (community) | 8 attempts, exponential backoff 60 s→24 h cap, then dead-letter; deliveries list w/ attempts/next_retry | AHEAD | — |
| D-W5 | Signing/authentication | Shared API key header; no HMAC documented (community) | HMAC v1 + v2 timestamped, per-endpoint secret, test-signature endpoint | AHEAD | — |
| D-W6 | Trust model | Re-verify via verify endpoint before fulfilling (community) | Signature makes body trustworthy; `GET /charges/{id}` re-check available | PARITY | — |
| D-W7 | Webhook automation (claim) | Advertised, no detail (README) | Full system above + redeliver + transformer plugins | AHEAD | — |
| D-W8 | Completed status/event | `status: completed` | `payment.completed` event, live-delivered | AHEAD | — |
| D-W9 | Pending status/event | `status: pending` | `payment.created` exists; no pending/processing event | BEHIND | Add `payment.pending`/`payment.processing` or document created≡pending |
| D-W10 | Failed status/event | `status: failed` | **No `payment.failed` in EVENT_TYPES** (webhook.rs:232+); failure visible only by polling | MISSING | Add `payment.failed` event |
| D-W11 | Cancelled status/event | Failure-class in SDK helpers | No cancelled event; tx cancelled state UNVERIFIED | MISSING | Add `payment.cancelled` + cancel path if absent |
| D-W12 | Expired status/event | Failure-class in SDK helpers | Tx has expired state; no `payment.expired` event | MISSING | Add `payment.expired` event |
| D-W13 | Refunded status/event | `status: refunded`, is-refunded check (SDK) | `payment.refunded` + `refund.succeeded`/`refund.failed`, partially-refunded status | AHEAD | — |
| D-W14 | Payload: payment reference | `pp_id`, required | Tx `id` (payload field name UNVERIFIED) | PARITY | Confirm/publish field names (D-W2) |
| D-W15 | Payload: payer name | `full_name`, optional | No customer name stored (D-A10) | MISSING | As D-A10 |
| D-W16 | Payload: payer email | `email_address`, optional | `customer_email` on tx (payload inclusion UNVERIFIED) | PARITY | Confirm in payload schema |
| D-W17 | Payload: payer mobile | `mobile_number`, optional | `customer_phone` on tx (payload UNVERIFIED) | PARITY | As D-W16 |
| D-W18 | Payload: gateway used | `gateway`, optional | `gateway` on tx/charge view | PARITY | — |
| D-W19 | Payload: amount | `amount` string, required | `amount_minor` + currency | PARITY | — |
| D-W20 | Payload: fee | `fee`, optional | No per-payment fee exists (C-18.8) | MISSING | Depends C-18.8 |
| D-W21 | Payload: discount amount | Discount field, optional | Invoice-only discount; not on payment payload | MISSING | Depends C-18.9 |
| D-W22 | Payload: total | `total` grand total, optional | Amount is the total; no separate field | BEHIND | Add `total_minor` (= amount + fee − discount) with C-18.8 |
| D-W23 | Payload: local net amount | Local-currency net, optional | None (FX display-only, C-18.7) | MISSING | Depends C-18.7 |
| D-W24 | Payload: currency | `currency`, required | Currency code on tx | PARITY | — |
| D-W25 | Payload: local currency | Local currency code, optional | None | MISSING | Depends C-18.7 |
| D-W26 | Payload: sender | `sender` account/number, optional | `sender_number` on tx (SMS-verified payments) | PARITY | — |
| D-W27 | Payload: external transaction id | `transaction_id` provider ref, optional | `provider_trx_id` on tx/charge view | PARITY | — |
| D-W28 | Payload: status | `status`, required | Status on tx; event type also named | PARITY | — |
| D-W29 | Payload: date | `date` string, optional | `created_at` timestamp | PARITY | — |
| D-W30 | Payload: metadata echo | Merchant metadata echoed for order matching | Metadata internal-only, merchant can't set it (D-A15) | BEHIND | As D-A15 |
| D-W31 | Internal hook: transaction IPN | Action hook on payment notification, callback gets tx id (dev guide) | No in-process hook API; equivalents: notification plugins (payment.completed/failed, fire-and-forget) + webhook_transformer plugins | PARITY | Document plugin kinds as the hook replacement |
| D-W32 | Internal hook: invoice IPN | Action hook on invoice status update (dev guide) | No invoice-status plugin hook/event found (no invoice.* in EVENT_TYPES) | MISSING | Add `invoice.paid`/`invoice.*` webhook events (+ plugin notify) |

## D — Plugins / integrations / SDKs (D-P1–D-P31)

| ID | Function | PipraPay (paraphrased, source) | MiraclePay equivalent + evidence | Status | Gap action |
|---|---|---|---|---|---|
| D-P1 | Plugin-based architecture | Register gateways/connectors without core changes (README) | 5 confined plugin kinds (gateway, sms_parser, notification, webhook_transformer, http), JS sandbox, no fs/env/process | AHEAD | — |
| D-P2 | Gateway plugin location | Isolated folder per method, kebab-case slug (dev guide) | `plugins/<slug>/` scanned at startup, `PLUGINS_DIR` override, zip install to same tree | PARITY | — |
| D-P3 | Plugin manifest | `meta.json`: type, slug, name, module dir (dev guide) | `plugin.toml`: kind, provides, config_schema, min_api_version, allowed_hosts, timeout — richer | AHEAD | — |
| D-P4 | Plugin entry file | `<slug>-class.php` w/ metadata, autoloaded when active (dev guide) | JS entry in confined runtime (psychoscript), 32 MiB heap/1 MiB output/timeout caps; not PHP | PARITY | — |
| D-P5 | Admin page contract | Plugin renders own admin config view (dev guide) | No plugin-rendered page; config form **generated from JSON-Schema** `config_schema` (C14) — safer, less flexible | PARITY | — |
| D-P6 | Checkout page contract | Plugin renders pay-flow view for a payment id (dev guide) | Gateway plugins return instructions/redirect only; checkout page is core-rendered (branding + steps) | MISSING | Optional plugin checkout fragment/instruction blocks (sandboxed) — low priority, security-sensitive |
| D-P7 | Plugin settings storage | Plugins table + JSON settings blob (credentials/fees/limits/mode) (dev guide) | Admin config get/put per plugin + namespaced PG-backed `kv.get/set`; fee/limit semantics absent (C-3.7) | AHEAD | — |
| D-P8 | Plugin activation state | Active/inactive; only active load (dev guide) | Enable/disable admin ops; load errors block enabling; invalid manifest refuses load, never crashes platform | AHEAD | — |
| D-P9 | Helper: global settings | Core returns site/app settings (branding, currency) (dev guide) | No equivalent host fn (C-3.18) | MISSING | `platform.get` read-only host fn |
| D-P10 | Helper: plugin info | Registration info by slug (dev guide) | Admin list API exposes info; plugins can't query own/other plugin info | BEHIND | `plugin.info()` self-info host fn (minor) |
| D-P11 | Helper: plugin settings | Saved settings by slug at checkout (dev guide) | `config.get(key)` own config | PARITY | — |
| D-P12 | Helper: transaction lookup | Transaction record for payment id (dev guide) | Plugins receive payment args in create/verify/refund; no lookup host fn | MISSING | `tx.get(id)` scoped to own gateway's transactions |
| D-P13 | Helper: FAQ content | FAQ content for checkout pages (dev guide) | None; checkout trust block is core copy + support email | MISSING | Platform FAQ settings + expose to checkout/plugins (minor) |
| D-P14 | Helper: support links | Support links for checkout pages (dev guide) | `support_email` platform setting rendered in trust block; not plugin-exposed, no links list | BEHIND | Support links in platform settings + D-P9 exposure |
| D-P15 | Helper: payment link builder | Builds payment link for payment id (dev guide) | Core builds `checkout_url`; plugins don't construct links | BEHIND | Minor; covered if D-P12 lands |
| D-P16 | Helper: settle by slip | Record manual slip submission w/ status (dev guide) | Payer proof attach (`POST /checkout/{id}/proof`) + merchant confirm (`POST /transactions/{id}/confirm`); not a plugin helper | PARITY | — |
| D-P17 | Helper: currency conversion | Convert to default currency for fee maths (dev guide) | FX API exists for merchants; no plugin host fn, conversion not in fee path | MISSING | `fx.convert` host fn (with C-18.7) |
| D-P18 | Helper: safe number / fee maths | Sanitise fixed/percent charges; payable = base + fixed + percent (dev guide) | No fee maths to sanitise (C-18.8) | MISSING | Depends C-18.8 |
| D-P19 | Manual / slip-upload flow | Bank transfer pattern: slip upload → pending (dev guide) | Manual/bank/crypto gateways, proof attach, merchant confirm, SMS attribution where available | AHEAD | — |
| D-P20 | Redirect / API flow | Token → create → redirect to provider (dev guide) | Native API gateways (Stripe/PayPal/Razorpay/bKash tokenized/SSLCommerz/aamarPay) + http plugin kind | AHEAD | — |
| D-P21 | Automation gateway guide | Help-centre guide for SMS-automation gateways | docs/plugins.md covers sms_parser kind + shipped brac-bank-sms pilot | PARITY | — |
| D-P22 | Manual gateway guide | Help-centre guide for manual gateways | docs/plugins.md + manual-bank-transfer shipped plugin w/ config_schema | PARITY | — |
| D-P23 | API gateway guide | Help-centre guide for API gateways | docs/plugins.md gateway + http kinds, allowed_hosts, hmac helper | PARITY | — |
| D-P24 | WooCommerce plugin (WP.org) | API integration, checkout logo/settings, webhooks, HPOS + block checkout, dynamic currency, auto-Processing (WP.org listing) | `integrations/woocommerce` (536 lines): settings incl. test_mode, charge create, return + HMAC v1/v2 webhook handler, amount check, idempotent. HPOS/block-checkout compat + logo upload UNVERIFIED/absent in census **v0.0.9 Wave B/C:** Wave C HPOS + block checkout delivered, stub-tested only; WP.org listing presence and logo upload still unverified. | PARITY | Verify in real WP; WP.org listing presence UNVERIFIED |
| D-P25 | WooCommerce plugin (GitHub) | Org repo, archived (GitHub) | In-repo `integrations/woocommerce` + tests (27 checks) | PARITY | — |
| D-P26 | WHMCS gateway module | Recurring billing automation, instant confirmation, v3+ + whitelist fix (marketplace) | `integrations/whmcs`: config, pay form, charge start, HMAC callback w/ idempotent apply-payment (21 checks). Recurring automation not found | PARITY | WHMCS recurring/tokenised billing if hosting segment targeted |
| D-P27 | SMMCrowd payment module | Org repo: controller folder + IPN route in SMMCrowd app (GitHub) | **Absent** (grep 0; integrations = Woo+WHMCS only) **v0.0.9 Wave B/C:** Wave C SMMCrowd module delivered, **stub-tested only**. **Caveat:** no real SMMCrowd runtime verification evidenced. | PARITY | Caveat: verify in a real SMMCrowd install |
| D-P28 | Medusa provider | Community plugin: provider config + Next.js checkout component (community docs) | **Absent** (grep 0) **v0.0.9 Wave B/C:** Wave C Medusa provider delivered, **stub-tested only**. **Caveat:** no real Medusa runtime verification evidenced. | PARITY | Caveat: verify in a real Medusa store |
| D-P29 | Dart/Flutter SDK | Community pub.dev pkg: V2+V3 create/verify/refund, WebView checkout w/ result detection, webhook validation, validators, example app | First-party `sdk/dart`: charges + public-link pay + webhook validator v1/v2 + 11 models (22 tests). **No WebView checkout widget**, narrower surface **v0.0.9 Wave B/C:** Wave C Dart WebView checkout helper closes A-4.21, but broader SDK depth and pub.dev publication remain unverified — stays BEHIND. | BEHIND | Verify/refund helper depth; pub.dev publication UNVERIFIED |
| D-P30 | PHP SDK / Laravel-ready (claim) | Listed as developer feature; no Packagist pkg found (marketplace) | Real `sdk/php`: charges/payments + webhook validator v1/v2, zero-dep. Laravel package/provider not found; Packagist publication UNVERIFIED | AHEAD | Publish to Packagist; optional Laravel service provider |
| D-P31 | REST API + SDK support (claim) | Advertised generally, languages unnamed (README) | REST 142 ops + JS/PHP/Dart SDKs first-party (JS webhook-signature helper missing — PHP/Dart have it) | AHEAD | Add JS SDK webhook validator |

## MiraclePay-only AHEAD rows (no PipraPay equivalent in C+D public evidence)

| ID | Function | Evidence |
|---|---|---|
| MP-1 | Scoped API keys (6 scopes, write≠read, full_access) | domain api_key.rs; ops 107–109 |
| MP-2 | Test keys `mp_test_` sandbox-only, rejected live | key_auth.rs; live-verified |
| MP-3 | 142 OpenAPI ops / 124 paths (148 routed) vs 5 documented PipraPay endpoints | live /openapi.json |
| MP-4 | Charges façade w/ per-op scope auth (write/read/refunds) | ops 73–75 |
| MP-5 | Webhook HMAC v1 + timestamped v2 w/ replay window, per-endpoint `whsec_` | webhook.rs; live-verified |
| MP-6 | Webhook dead-letter after 8 attempts + deliveries/redeliver/test-signature admin | webhook.rs; ops 67–68, 76–77 |
| MP-7 | 12 named webhook event types w/ per-endpoint subscriptions | EVENT_TYPES; ops 69–72 |
| MP-8 | Confined plugins, 5 kinds (gateway/sms_parser/notification/webhook_transformer/http) | plugin_spi manifest; docs/plugins.md |
| MP-9 | Plugin zip install (base64), schema config UI, invoke, logs, load-error isolation | ops 82–89 |
| MP-10 | Plugin sandbox caps: allowed_hosts, private-IP refusal, heap/output/timeout, kv store | plugin_spi engine; docs/plugins.md |
| MP-11 | KYC submit + admin review queue + verify/reject | ops 28–31; B10, C5 |
| MP-12 | Fraud/risk scoring (explainable rules, admin flagged ≥30, never auto-blocks) | domain fraud.rs; op 132 |
| MP-13 | Audit log of security/money actions (admin, filterable UI) | op 140; C10 |
| MP-14 | Disputes: open/evidence/evidence-files/admin decide won-lost | ops 79–81, 91, 103–104, 138 |
| MP-15 | Settlements: period run gross−fee=net, payout recording, settlement.paid event | ops 63–66 **v0.0.9 Wave B/C:** Wave B settlement auto-run honouring auto_settle/threshold/payout schedule. |
| MP-16 | Subscriptions: plans + lifecycle (pause/resume/cancel-at-period-end) | ops 119–127 (billing undriven, C-18.14) **v0.0.9 Wave B/C:** Wave B scheduler now drives billing (invoice+email); no auto-charge evidenced. |
| MP-17 | SDKs JS (28 methods) + PHP + Dart, first-party, w/ webhook validators (PHP/Dart) | sdk/; mp-frontend §H |
| MP-18 | Platform super-admin: stats/analytics, user+merchant suspend, gateway summary, update-check, maintenance mode | ops 101–102, 128–142 |
| MP-19 | TOTP 2FA full enrolment + login enforcement (PipraPay: claim only) | auth.rs:177-361 **v0.0.9 Wave B/C:** Wave B + 10 hashed single-use recovery codes, regenerate, cleared on disable. |
| MP-20 | Sessions list/revoke, refresh-token rotation, password-reset revokes all sessions | ops 7–8, 13–14 |
| MP-21 | Rate limiting (auth/SMS/general), security headers, CORS allowlist | rate_limit.rs, security.rs; live |
| MP-22 | Custom domain per merchant w/ host scoping (API-only) | op 26; custom_domain.rs |
| MP-23 | Multi-merchant tenancy + merchant switcher + onboarding checklist | ops 19–27, 92 |
| MP-24 | Search across tx/links/invoices; CSV export; receipt + invoice PDFs | ops 54, 96–97, 100 |
| MP-25 | Provider webhook receivers w/ signature verification (Stripe/PayPal/Razorpay/bKash/aamarPay/SSLCommerz/Paytm/PhonePe) | ops 111–116, 147–148 |
| MP-26 | Prometheus /metrics + health/live/ready probes | ops 2–3, 143–144; live |
| MP-27 | Idempotency: provider-ref settle, SMS TrxID single-use, duplicate IPN no-op | live duplicate outcome |
| MP-28 | Gateway config test-connection against provider | op 98; B39 |
| MP-29 | Payment-link QR SVG + view/conversion stats | ops 46, 99 |
| MP-30 | Error envelope + error-code catalogue + API version discovery | docs/errors.md; op 1 |

**MP-only count: 30.**

## Counts (147 PipraPay rows)

| Scope | Rows | AHEAD | PARITY | BEHIND | MISSING | N-A |
|---|---|---|---|---|---|---|
| C admin/security/money | 49 | 25 | 5 | 16 | 3 | 0 |
| D API/webhooks/plugins | 98 | 20 | 42 | 9 | 27 | 0 |
| **Total** | **147** | **45** | **47** | **25** | **30** | **0** |

Plus **30 MiraclePay-only AHEAD rows** (MP-1–MP-30). Reading: MP is ahead or
at parity on 92/147 (63%); the 55 BEHIND/MISSING rows cluster into ~14 root
gaps below (many are one missing field counted per PipraPay parameter/payload
row, e.g. metadata, return_url, per-gateway fee).

## GAP LIST (BEHIND + MISSING, severity, feasibility, fix sketch)

Severity: **H** blocks migration/parity claim · **M** visible shallowness ·
**L** minor/compat polish. Feasible = within current architecture, no ruling
needed unless noted.

Grouped by root cause; every BEHIND/MISSING ID appears exactly once.

| Gap | IDs | Severity | Feasible? | Fix sketch |
|---|---|---|---|---|
| G1 Team/RBAC unenforced roster | C-3.13, C-15.3, C-15.4 | **H** | Yes | Invite email+accept (reuse notification queue), link membership to user account, enforce viewer/staff/admin in merchant-access checks, dashboard Team page |
| G2 Per-gateway fixed+percent payer fee absent | C-18.8, C-3.7, C-18.9, D-W20, D-W21, D-W22, D-P18 | **H** | Needs ruling (money model) | `fee_fixed_minor`+`fee_percent_bps` on GatewayConfig + form; payable=base+fee at checkout; fee/discount/total fields on tx+webhook; keep settlement bps separate |
| G3 Create-charge fields: customer_name + metadata | D-A10, D-A18, D-A15, D-A21, D-W15, D-W30 | **H** | Yes | Add `customer_name`, `metadata` (JSON object) to charges/payments create, persist on tx, echo in charge view + webhook payload |
| G4 Return/cancel redirect after checkout | D-A16, D-A22, D-A23, D-A24 | **H** | Yes | `return_url`/`cancel_url` on charge; checkout terminal states redirect w/ signed result params; validate against G5 whitelist |
| G5 Domain whitelist | C-3.20, C-15.9 | **H** | Yes | Per-merchant allowed domains list (settings UI+API); enforce on return/webhook URLs at create + delivery |
| G6 Per-payment webhook_url | D-A17, D-A25 | M | Yes | Optional per-charge webhook_url creating implicit single-payment endpoint (HMAC still applied) |
| G7 Missing webhook events | D-W9, D-W10, D-W11, D-W12, D-W32 | **H** | Yes | Add `payment.failed`, `payment.expired`, `payment.cancelled`, `payment.processing`, `invoice.paid` to EVENT_TYPES + emit sites |
| G8 Recurring not driven | C-3.4, C-18.14 | **H** | Yes | Worker scheduler loop driving subscription billing cycle + notification dispatch + settlement runs (also fixes payout-schedule/auto-settle dead settings); recurring payment-link option |
| G9 Notifications dead toggles / manual dispatch | C-3.15 | M | Yes | Auto-dispatch in worker (G8), honour notify_on_payment/refund, payment_received email on completion, optional in-app inbox |
| G10 FX conversion not in money path | C-18.7, D-W23, D-W25, D-P17 | M | Needs ruling | Convert-at-checkout option: charge gateway currency, store rate/local net/local currency on tx+payload; `fx.convert` plugin host fn; FX edit UI beyond raw JSON |
| G11 Per-gateway limits | C-18.10 | M | Yes | `min_amount_minor`/`max_amount_minor` (+daily cap) on GatewayConfig, enforce at create/checkout, form fields |
| G12 Plugin host-fn surface | C-3.18, D-P9, D-P10, D-P12, D-P13, D-P14, D-P15 | M | Yes | Read-only `platform.get` (branding/currency/support/FAQ), `plugin.info()`, `tx.get(id)` own-gateway-scoped |
| G13 Plugin checkout rendering | D-P6 | L | Needs ruling (security) | Sandboxed instruction/fragment blocks only; never raw HTML/JS in checkout origin |
| G14 Customer management shallow | C-3.5 | M | Yes | Customer detail (tx history, contacts), notes/tags; keep aggregate as list |
| G15 Security settings fragmented | C-3.14, C-15.5 | M | Yes | Unified Security page (2FA+recovery codes, sessions UI, password, keys); admin 2FA reset |
| G16 Mobile panel management | C-3.21 | M | Yes | Responsive dashboard audit first (UNVERIFIED today); read-only panel in Android app later |
| G17 Android key storage plaintext | C-15.11 | M | Yes | EncryptedSharedPreferences/Keystore for device key |
| G18 Hosted sandbox | D-A2 | L | Ops decision | Public sandbox instance w/ reset, or document self-host SANDBOX_MODE |
| G19 V2 compat field | D-A19 | L | Yes | Compat layer: `email_mobile` split, string amount, `MHS-PIPRAPAY-API-KEY` header alias, pp_id/pp_url aliases (covers D-A1/A8/A13 parity caveats too) |
| G20 SMMCrowd module | D-P27 | M | Yes | PHP module mirroring WHMCS callback (HMAC verify, idempotent credit) |
| G21 Medusa provider | D-P28 | M | Yes | Medusa payment provider package on JS SDK + Next.js checkout component |
| G22 Dart/Flutter SDK depth | D-P29 | M | Yes | WebView checkout widget w/ success/cancel/failure detection, verify/refund helpers, publish pub.dev (UNVERIFIED current publication) |

Cross-cutting scheduler note (task prompt): cron/scheduler surface today =
worker 60 s tick shell + in-API webhook executor; settlement/subscription/
notification engines manual. G8 is the single fix that also activates payout
schedule, auto-settle and SMTP dispatch. SMTP configure/test: env-only
(`SMTP_*`), no admin UI/test-send — add platform-settings SMTP fields +
test-send endpoint (severity M, feasible; fold into G9). API-key scopes are
ahead; remaining key gaps are expiry/rotation (L, feasible). Whitelist
semantics on PipraPay side remain unspecified in public sources — G5 design
should not claim PipraPay-identical semantics.
# MATRIX SYNTHESIS cluster 3 — Android / notifications / i18n / branding / deployment / docs / community / landing

- Repo: `~/workspace/miraclepay` main `22c713a`, v0.0.8 (read-only; HEAD re-verified this pass).
- Inputs: `inv-E-android-notify-i18n-brand.md` (40 rows), `inv-F-deploy-docs-community.md` (57 rows), `mp-backend.md`, `mp-frontend.md`. Spot re-verified in repo: notification enum, custom-domain UI absence (grep `custom_domain|custom-domain` in `frontend/src` = 0), landing "137" + gateway wall, `scripts/install.sh`, AGPL LICENSE, GHCR workflows, Android `ConfigStore` storage.
- Status: **AHEAD** MP demonstrably beyond · **PARITY** equivalent exists · **BEHIND** partial/weaker · **MISSING** no equivalent · **N-A** architectural/contextual, not a gap.
- `UNVERIFIED` = no evidence in inputs/repo spot-check; never counted as parity on faith.
- PipraPay column is paraphrased from the inventories; source = inventory row's public URL (abbreviated).

## E — Android / notifications / i18n / branding (40 rows)

| ID | Function | PipraPay (paraphrased, source) | MiraclePay equivalent + evidence | Status | Gap action |
|---|---|---|---|---|---|
| E-A1 | Companion app purpose | Official Android companion for payment verification/automation (github.com/PipraPay/PipraPay) | SMS-forwarder companion: 3 activities, receiver+WorkManager+outbox/history (mp-frontend G1–G17) | PARITY | — |
| E-A2 | Companion distribution | README links Google Play download; link 404 on fetch, availability unconfirmed (github.com/PipraPay/PipraPay) | APK only as GitHub release assets (debug + release-unsigned, mp-backend j1); no Play listing | BEHIND | Play listing (needs signed AAB, policies E-A5/A6) |
| E-A3 | SMS verification engine | SMS verification turns payment SMS into programmable events; companion is mobile side (github.com/PipraPay) | 16 gateways native SMS attribution, scoring matcher, TrxID single-use, live settle+duplicate verified (mp-backend e1–e25, live 9–10) | PARITY | — (breadth vs theirs UNVERIFIED) |
| E-A4 | Connect-device pairing surface | Dashboard tutorial has dedicated "Connect Device" step (youtube tutorial chapters) | No pairing surface; API-keys page has "Using a key in the Android app" guidance only (mp-frontend B49); manual server-URL+device-key entry in app (G8) **v0.0.10 Wave D:** dashboard connect-device page + QR pairing payload; app paste-import caveat as A-13.5. | PARITY | Dashboard Connect-Device page: QR/deep-link carrying server URL + scoped key |
| E-A5 | Companion privacy policy | Help centre lists companion privacy-policy article (help.piprapay.com) | No privacy policy found in repo/docs (UNVERIFIED beyond census) **v0.0.10 Wave D:** /privacy page published in embedded frontend. | PARITY | Publish privacy policy (Play prerequisite) |
| E-A6 | Companion data-deletion article | Help centre lists companion data-deletion article (help.piprapay.com) | No data-deletion page/process documented **v0.0.10 Wave D:** /data-deletion page published with deletion process. | PARITY | Publish deletion instructions + in-app data clear |
| E-A7 | Payment Panel app: connect to own panel | Separate official app connects to self-hosted panel via panel link (Play com.qube.piprapay) | **No manager app.** Android is SMS companion only; panel management is web dashboard only (22 pages, mp-frontend A) **v0.0.10 Wave D:** manager panel in Android app connects to own panel (ManagerActivity/ManagerApi). | PARITY | Manager app or PWA wrapper over dashboard/API (see gap list) |
| E-A8 | Payment Panel app: login | Email/username + password sign-in (Play listing) | No mobile login; app holds device key only (G8). Web login exists (F1) **v0.0.10 Wave D:** manager login in app (email + password against panel API). | PARITY | With E-A7 |
| E-A9 | Payment Panel app: transactions view | Real-time transactions on phone (Play listing) | No mobile tx view; app shows local forwarding stats/history only (G2,G9) **v0.0.10 Wave D:** manager transactions view in app. | PARITY | With E-A7 |
| E-A10 | Payment Panel app: user management | Users managed from phone (Play listing) | No mobile user mgmt; web admin users table (mp-frontend C6) **v0.0.10 Wave D:** manager panel shows users read-only; no user management actions from phone — MISSING→BEHIND. | BEHIND | With E-A7 |
| E-A11 | Payment Panel app: activity monitoring | Instant panel activity monitoring (Play listing) | No mobile activity view; local outbox/stats only **v0.0.10 Wave D:** manager activity summary present, not live/instant monitoring — MISSING→BEHIND. | BEHIND | With E-A7 (push would exceed theirs, E-N8) |
| E-A12 | Payment Panel credential storage claim | Listing states credentials encrypted, stored securely on device (Play listing) | Device key in plain `SharedPreferences` MODE_PRIVATE, no Keystore/EncryptedSharedPreferences (ConfigStore.java spot-check) **v0.0.10 Wave D:** device key/config Keystore-encrypted at rest, migration from plaintext. | PARITY | Encrypt config at rest (Android Keystore) |
| E-A13 | Payment Panel data-safety declarations | No data shared/collected, encrypted in transit declared (Play listing) | Self-hosted, no third-party collection by design, but no Play data-safety declaration exists (no listing) | BEHIND | Declare on Play submission (E-A2) |
| E-A14 | Enterprise Companion sibling app | Second "enterprise companion" app named; no features retrievable (Play listing) | No enterprise variant; prod/sandbox flavours instead (G18). Their feature set UNVERIFIED | MISSING | None until their scope known; do not fabricate |
| E-A15 | App support contact | Support email on Play listing | GitHub issues only (README:141, landing FAQ); no app support email | BEHIND | Publish support email / in-app support link |
| E-N1 | Dashboard notifications area | Notifications is own dashboard topic (tutorial chapters) | No notifications area/inbox. Settings toggles notify_on_payment/refund exist (B51) but **no sender reads them** (mp-backend i11); channels Sms/InApp/Webhook are enum-only, no transport, no inbox endpoint (i2–i4, notification.rs spot-check). Only Email has SMTP transport, dispatched manually by admin (i1,i10) **v0.0.9 Wave B/C:** Wave B: notify_on_payment/refund honoured on all settle/refund paths (owner email + in-app inbox, deduped), inbox API (list/read/read-all), dashboard notifications page + nav bell, scheduler dispatch. **Caveat:** sms/webhook notification channels are marked undeliverable (no sender) — not delivered. | PARITY | Caveat: sms/webhook channels undeliverable (no sender) |
| E-N2 | Webhook automation | Headline feature, events pushed to merchant systems (github.com/PipraPay/PipraPay) | 12 events, multi-endpoint, v1+v2 HMAC, 8-attempt retry, live delivered+verified (mp-backend c1–c24) | PARITY | — |
| E-N3 | Webhooks dashboard area | Own dashboard area (tutorial chapters) | Webhooks page: endpoints CRUD, events, deliveries, redeliver, signature tester (B40–B45) | PARITY | — |
| E-N4 | WooCommerce webhook handling | Secure webhook handling tied to order verification (wordpress.org) | Woo module v1+v2 verify, amount-mismatch 422, idempotent mark paid/failed (mp-frontend I5) | PARITY | — (real WP runtime UNVERIFIED) |
| E-N5 | WHMCS instant confirmation | Real-time instant payment confirmation (WHMCS marketplace) | WHMCS callback v1+v2 verify, idempotent apply-payment (I10) | PARITY | — (real WHMCS runtime UNVERIFIED) |
| E-N6 | WHMCS real-time tx updates | Changelog: real-time transaction updates/reporting (WHMCS marketplace) | Same callback path settles invoice payment immediately (I9–I10) | PARITY | — |
| E-N7 | Sending branded invoices | Invoices generated+sent with payment links; channel unspecified (WHMCS profile) | Invoice create/PDF/send/pay exists (mp-backend g13) but send only queues email; delivery needs manual admin dispatch, no auto-scheduler (i7,i10); PDF branding UNVERIFIED **v0.0.9 Wave B/C:** Wave B invoice send now dispatches immediately when SMTP is configured (else queued with honest note) and Wave C embeds the pay link, but PDF branding is still unverified — stays BEHIND. | BEHIND | Verify + brand the invoice PDF (B-6.4/E-B4) |
| E-N8 | In-app real-time visibility | Payment Panel real-time tx/activity; no push claimed (Play listing) | No mobile panel visibility (E-A9/A11); Android notifications are local forwarding/failure alerts only (G15) **v0.0.10 Wave D:** in-app manager visibility exists; not real-time/push — MISSING→BEHIND. | BEHIND | With E-A7; add FCM/push to exceed |
| E-I1 | English documentation | README/org/help/Play in English (github.com/PipraPay/PipraPay) | English README + 29 docs files (mp-frontend J) | PARITY | — |
| E-I2 | Bangla tutorial material | Complete dashboard tutorial in Bangla, video (youtube) | Bangla quickstart doc only (docs/bn/quickstart.md, sole BN doc J13); no Bangla video tutorial. Product BN UI is ahead (MP-only) but tutorial medium is behind | BEHIND | Bangla walkthrough video/screencast |
| E-I3 | Multi-currency | Multiple currencies, dynamic order currency in modules (wordpress.org) | 5 currencies BDT/INR/PKR/USD/EUR, FX table+convert live (mp-backend g1,g10) | PARITY | — |
| E-I4 | Regional coverage | BD/IN/PK payment networks (github.com/PipraPay/PipraPay) | BD/IN/PK + global gateways, 24 catalogue (mp-backend b) | PARITY | — |
| E-B1 | Brand Settings area | Dedicated Brand Settings dashboard step (tutorial chapters) | Settings branding UI: name ≤60, colour picker+#rrggbb, logo URL, message ≤200, server-validated (K1–K2) | PARITY | — (their field list UNVERIFIED) |
| E-B2 | Whitelist Domain area | Domain allowlist dashboard step (tutorial chapters) | No whitelist UI. CORS allowlist is env-only (`CORS_ALLOWED_ORIGINS`, security.rs); custom domain is API-only, zero frontend hits (K6–K10) **v0.0.10 Wave D:** settings UI for custom domain + allowed-domains whitelist shipped. | PARITY | Settings UI for custom domain + origin whitelist |
| E-B3 | Collect under own brand | Collect under merchant's own brand (WHMCS profile) | Branding rendered checkout+pay, contrast-safe accent (K3–K4, E20) | PARITY | — |
| E-B4 | Branded invoices | Branded invoice documents with payment links (WHMCS profile) | Invoice PDF exists (op 54); whether PDF carries brand name/logo/colour UNVERIFIED in inputs **v0.0.9 Wave B/C:** Wave C pay-link embed in email/PDF is not brand name/logo/colour rendering — stays BEHIND. | BEHIND | Verify + brand the PDF template |
| E-B5 | Custom payment links | Unlimited custom links, one-time/recurring (WHMCS profile) | Payment links fixed/open amount, slug, QR, max-uses, expiry, stats (g14); recurring via separate subscriptions (g11), not link-native **v0.0.9 Wave B/C:** Wave C recurring is now link-native (interval/max cycles, instance regeneration). **Caveat:** no auto-charge/reminders. | PARITY | Caveat: auto-charge/reminders not delivered |
| E-B6 | Configurable checkout logo (Woo) | Store configures logo shown at checkout (Woo module README) | Woo module has no logo field (9 settings fields, I2); logo comes from MP merchant branding only | BEHIND | Add Woo logo field or document MP-settings route |
| E-B7 | Logo by URL | Admin points checkout logo at custom URL (wordpress.org) | logo_url https-validated in settings UI+API (K1–K2) | PARITY | — |
| E-B8 | Logo by media upload | Logo uploaded via WP media library (wordpress.org) | No upload anywhere; URL only | MISSING | Logo upload endpoint+UI (or Woo media picker) |
| E-B9 | Show/hide checkout icon | Toggle payment icon on checkout (wordpress.org) | No such toggle in Woo module or settings | MISSING | Add toggle (small) |
| E-B10 | Customizable payment settings (Woo) | Module payment settings configurable beyond logo (wordpress.org) | 9-field Woo settings incl. gateway, test mode, webhook secret (I2) | PARITY | — |
| E-B11 | URL whitelist behaviour v3+ | URL-whitelist mechanism confirmed by module changelog fixes (WHMCS marketplace) | No URL/domain whitelist mechanism; only CORS env + custom-domain host scoping (K8) | BEHIND | Per-merchant return/webhook URL whitelist (security feature) |
| E-B12 | Self-hosted own server/domain | Runs on operator's server/domain (github.com/PipraPay) | Self-hosted binary/Docker/GHCR, own domain + per-merchant custom domain API (j2,j4–j7,K6) | PARITY | UI gap at E-B2 |
| E-B13 | Custom gateway plugins | Developers build/register gateway plugins without core changes (github.com/PipraPay/PipraPay) | 5 plugin kinds (gateway/sms_parser/notification/webhook_transformer/http), confined JS, admin install/enable/config/logs (mp-backend d) | PARITY | — |

## F — Deployment / docs / community / landing (57 rows)

| ID | Function | PipraPay (paraphrased, source) | MiraclePay equivalent + evidence | Status | Gap action |
|---|---|---|---|---|---|
| F-17.1 | Deployment model | Self-hosted only, no SaaS advertised (github.com/PipraPay/PipraPay) | Self-hosted only (binary/Docker/compose) | PARITY | — |
| F-17.2 | Runtime stack | PHP/Laravel 12 + MySQL/MariaDB (github.com/PipraPay/PipraPay) | Rust single binary + optional Postgres; in-memory sandbox mode (j2,j9). Different architecture, same job | PARITY | — (footprint edge in MP-only) |
| F-17.3 | Shared-hosting/cPanel fit | Runs on ordinary cPanel/Apache hosting (github issue 42) | Rust binary cannot run on shared PHP hosting; docs/deployment/vps-cpanel.md is VPS-class. **Architectural** | N-A | State requirement plainly in install docs |
| F-17.4 | Web-server requirement | Apache mod_rewrite assumed; nginx pretty routes loop, no official nginx config (issue 42) | Embedded UI in binary, no rewrite rules; any reverse proxy (j2, live GET /) | AHEAD | — |
| F-17.5 | Installer wizard | Browser multi-step installer after upload (third-party live instance) | `scripts/install.sh` one-command VPS install: arch detect, tarball to /opt/miraclepay, systemd unit (j7, spot-checked). No wizard **v0.0.10 Wave D:** /setup first-run flow in embedded UI (caveat: admin creation remains env-seeded, F-17.9). | PARITY | First-run setup wizard in embedded UI (admin, DB, domain) |
| F-17.6 | Installer requirements check | PHP version/extensions/dir-writability checked in wizard | Arch check only; no preflight (ports, disk, Postgres reachability, env) | BEHIND | Preflight checks in install.sh + first boot |
| F-17.7 | Installer requirements variant | Jan 2026 video shows differing extension set incl. ionCube | No equivalent concept (no PHP extensions) | N-A | — |
| F-17.8 | Database setup step | Wizard takes MySQL creds, tests, creates schema (24 tables there) | Postgres NOT installed by install.sh; DATABASE_URL manual, migrations 6 files/20 tables (j7–j8); unset = in-memory, data lost | BEHIND | Installer provisions/validates Postgres or warns loudly |
| F-17.9 | First admin creation | Wizard creates admin, shows admin URL | ADMIN_EMAIL/ADMIN_PASSWORD env seeding on first boot; public register also exists (f23) | BEHIND | Wizard step (F-17.5); disable register-after-admin option UNVERIFIED |
| F-17.10 | Post-install hardening prompt | Completion warns delete /install dir manually | No install directory exists to delete; sandbox/demo seeding only into empty store (j11) | PARITY | — |
| F-17.11 | cPanel install tutorial | Beginner cPanel video walkthrough (youtube) | No video; deployment docs bare-metal/Docker/VPS-cPanel (J14) | MISSING | Install video (VPS/Docker, not cPanel) |
| F-17.12 | Docker deployment | "docker" topic but no official image listed (selfhost.directory) | Multi-stage Dockerfile, compose (PG+API+worker+frontend), GHCR publish on tags (j4–j6, workflows spot-checked; image not pulled this pass) | AHEAD | — |
| F-17.13 | Release distribution | Single GitHub release v3.0.0, 2026-05-24 (releases page) | v0.0.8 with x86_64+arm64 tarballs+APKs, sha256 digests (j1); release count beyond that UNVERIFIED here | AHEAD | — |
| F-17.14 | Repository lifecycle | Main repo+org archived 2026-11-09, read-only | Active repo, CI 8 jobs + publish (j13) | AHEAD | — |
| F-17.15 | Announced next version | Holding page: v3.0.1 in development, site migrating (piprapay.com) | v0.0.8 shipped with live landing; next-version roadmap UNVERIFIED | AHEAD | Publish roadmap |
| F-17.16 | In-admin update check | v2 admin update screen, current version, prepare action (community recording) | `GET /admin/update-check` vs GitHub releases + admin banner linking latest release (op 129, C1) | PARITY | — |
| F-17.17 | Major-version upgrade path | v2→v3 fresh install, no migration tool found (community thread) | docs/operations/upgrade-guide.md exists (J15); cross-major migration untested at v0.0.8, UNVERIFIED | PARITY | Test upgrade path before 1.0 |
| F-17.18 | Auto-update v3 | No public evidence of v3 auto-update; stalled (releases) | Update-**check** only, no auto-updater/self-update; manual tarball/image swap | PARITY | One-click update (download+verify+restart) to move ahead |
| F-17.19 | Licence | AGPL-3.0 (github.com/PipraPay/PipraPay) | AGPL-3.0 LICENSE (spot-checked) | PARITY | — |
| F-17.20 | Pricing model | Free/0 USD, no paid tiers found (selfhost.directory) | ৳0/0% landing pricing (D8), no paid tiers in repo | PARITY | — |
| F-17.21 | Licence activation/keys | None found publicly (absence-of-evidence) | None; no activation code in census | PARITY | — |
| F-17.22 | Monetisation surface | Sponsorship/infrastructure support solicited (github.com/PipraPay) | No sponsorship surface found (no FUNDING/sponsor grep hits, spot-check) **v0.0.10 Wave D:** .github/FUNDING.yml sponsorship surface added. | PARITY | Add GitHub Sponsors/FUNDING.yml if wanted |
| F-17.23 | Sponsors named | 6 sponsor hosting firms listed in README | No sponsors. **Not fabricable** — social proof gap | MISSING | Earn/recruit; never invent |
| F-17.24 | WHMCS module requirements | WHMCS 8.0+, PHP 7.4+, marketplace-distributed | WHMCS module in repo (PHP, callback, tests I7–I11) but not on WHMCS Marketplace; requirements/runtime UNVERIFIED in real WHMCS | BEHIND | Marketplace submission + real-WHMCS test |
| F-17.25 | WordPress plugin requirements | WP 5.2+, PHP 7.4+, WP.org-distributed, tested to 6.8.13 | Woo module in repo (WC ≥7.0, PHP ≥8.1, I1) but not on WordPress.org; real-WP runtime UNVERIFIED **v0.0.9 Wave B/C:** Wave C HPOS/block checkout is stub-tested only; still not on WordPress.org and real-WP runtime unverified — stays BEHIND. | BEHIND | WP.org submission + real-WP test |
| F-17.26 | Ecosystem repo spread | 23 org repos: modules for 12+ platforms + 4 SDKs (org repos) | Woo+WHMCS modules, JS/PHP/Dart SDKs in one repo (j14). Far narrower platform spread **v0.0.9 Wave B/C:** Wave C adds SMMCrowd + Medusa modules, but platform spread is still far narrower than 23 org repos / 12+ platforms — stays BEHIND. | BEHIND | Prioritise next platform by demand; don't chase count |
| F-17.27 | Maintenance/security posture | Archived, no fixes expected; public CVEs for 3.0.0, no patched release (selfhost.directory) | Active CI incl. audit job (j13); MP CVE history UNVERIFIED | AHEAD | — |
| F-20.1 | Help centre/docs site | README links help.piprapay.com; host unreachable 2026-12-15 | 29 Markdown docs in repo (J), no hosted help centre/search **v0.0.10 Wave D:** /docs page in embedded frontend (caveat: no hosted search). | PARITY | Publish docs site from repo Markdown |
| F-20.2 | Docs topic coverage | Install, plugins, API, gateway config, webhooks (README) | All covered: API/ARCHITECTURE/plugins/gateway-setup/webhooks/deployment/operations (J1–J15) | PARITY | — |
| F-20.3 | API reference | readme.io API reference linked; unreachable | OpenAPI 3.1 at /openapi.json (124 paths/142 ops live) + docs/API.md 490 lines | PARITY | 6 routed ops missing from OpenAPI (mp-backend a143–148) |
| F-20.4 | Changelog page | piprapay.com/changelog 404 | CHANGELOG.md in repo (211 lines, J17) + release notes 5 versions (J16) | PARITY | — |
| F-20.5 | Gateway-developer docs | Custom-gateway guide announced Feb 2026 (FB group) | docs/plugins.md 357 lines, 5 kinds (J9) | PARITY | — |
| F-20.6 | Video tutorials | cPanel install video; community points to YouTube | No videos found | MISSING | Install + dashboard walkthrough videos |
| F-20.7 | Community group | Official Facebook group linked from README | No community group; GitHub issues only | MISSING | Create group/Discord/Telegram if support load warrants |
| F-20.8 | Community size figure | README badge 1.3K members (may be static) | No community, no figure. Not fabricable | BEHIND | Follows F-20.7 |
| F-20.9 | Community forum | community.piprapay.com named; unreachable | No forum (GitHub Discussions presence UNVERIFIED) | MISSING | Enable Discussions as low-cost forum |
| F-20.10 | Support contact page | piprapay.com/contact named; 404 | No contact page; landing footer Support→GitHub issues (D12) **v0.0.10 Wave D:** /support page published with contact expectations. | PARITY | Contact/support page with expectations |
| F-20.11 | Support email | Support email exists (redacted in crawl) | Platform `support_email` setting surfaces in checkout trust block (K11) but no published MP support address found, UNVERIFIED | BEHIND | Publish support email |
| F-20.12 | Support phone + hours | BD phone + hours 10AM–6PM BST published (WHMCS listing) | No phone/hours | MISSING | Only if staffed; else state async-only |
| F-20.13 | GitHub stars | 332 stars (2026-12-15) | MP star count UNVERIFIED in inputs — not invented; no evidence of parity | BEHIND | Organic only; verify live before claiming |
| F-20.14 | Forks/watchers/commits | 145 forks / 3 watchers / 79 commits | MP figures UNVERIFIED in inputs | BEHIND | Verify live; organic only |
| F-20.15 | Issues/PRs surface | 13 open issues, 14 PRs, read-only since archive | GitHub issues is the stated support channel (README:141); counts UNVERIFIED | PARITY | — |
| F-20.16 | Social proof in README | Release/group/Laravel/AGPL badges + star-history | Landing built-in-open badges (stars/release/CI/license shields, D11); README badge set UNVERIFIED | PARITY | Fix stale landing numbers (S2) |
| F-20.17 | Contributing surface | UI/UX, dev/extensions, sponsorship invited (org page) | No CONTRIBUTING file (spot-check); contribution path undocumented **v0.0.10 Wave D:** CONTRIBUTING.md published. | PARITY | Add CONTRIBUTING.md + good-first-issues |
| F-20.18 | WordPress plugin adoption | 200+ active installs, v1.0.4, untested warning (WP.org) | Not listed, 0 directory installs. Not fabricable | BEHIND | F-17.25 submission |
| F-20.19 | WHMCS module releases | Marketplace v1.0.0→v1.0.2 (2026-02-18) | In-repo module only, no marketplace releases | BEHIND | F-17.24 submission |
| F-20.20 | Android companion distribution | Via Google Play, linked README/org | Via GitHub release APK only (E-A2) | BEHIND | Play listing |
| F-20.21 | Regulatory context | Bangladesh Bank warning naming PipraPay among 22 platforms (bdnews24) | No such warning known for MP; UNVERIFIED, not a product function | N-A | Keep non-affiliation/compliance copy honest (landing footer D12) |
| F-20.22 | Forks as continuation | Forks market stabilised continuations post-archive | MP is the active upstream; no continuation needed | N-A | — |
| F-L.1 | Brand header | Wordmark + GitHub link (holding page) | Full header nav + বাংলা toggle + CTA (D1) | PARITY | — |
| F-L.2 | Status eyebrow | "Work in progress" dot (holding page) | Live-product eyebrow: Self-hosted · Open source · v0.0.8 (D2) | AHEAD | — |
| F-L.3 | Hero headline | "Building what's next" style (holding page) | Product hero + mock dashboard visual (D2–D3) | AHEAD | Mock data is illustrative, labelled by context |
| F-L.4 | Explainer copy | Moving infrastructure, v3.0.1, site unavailable | Full product explainer, how-it-works 3 steps (D7) | AHEAD | — |
| F-L.5 | Status table | v3.0.1 in-dev / website migrating rows | Shipped version + stats band 24 gateways/3 regions/0%/100% (D4) | AHEAD | Stats accuracy: S1 |
| F-L.6 | Calls to action | View on GitHub + follow development | Get started free + See how it works + GitHub (D2) | PARITY | — |
| F-L.7 | Footer | © 2026, tagline, developer joke | Nav + GitHub/API/Docs/Changelog/License/Support + non-affiliation disclaimer (D12) | PARITY | — |
| F-L.8 | Absent marketing elements | No product visual/gateway wall/features/pricing/FAQ/testimonials/Bangla on live page | All present except testimonials: gateway wall, 10 features, pricing, 8 FAQ, Bangla block (D5–D10,D13). Testimonials absent both sides, not fabricable | AHEAD | Testimonials only when real |

## S — Self-inflicted BEHIND rows (our own making, from mp-frontend drift notes)

| ID | Function | Finding | Evidence | Status | Gap action |
|---|---|---|---|---|---|
| S1 | Landing gateway wall accuracy | Hard-coded `gatewayGroups[]` lists 23 gateways, **crypto missing**, while stats band claims 24 and live catalogue is 24; wall is not API-fed despite comparison-doc claim | mp-frontend D5, drift 2; index.astro spot-check **v0.0.9 Wave B/C:** Wave C catalogue is now 29 gateways; landing wall still lists 23 with crypto missing (landing truth fixes are Wave D, stopped) — gap widened at re-score; **closed at v0.0.9 merge** — hard-coded groups updated to all 29 (coordinator, main clone, verified against `GatewayId::all`). | PARITY | — |
| S2 | Landing ops-count accuracy | Feature card says "137 OpenAPI-documented operations"; v0.0.8 live OpenAPI = 142 ops / 124 paths (148 routed). "880+ tests" still literally true vs 936 | mp-frontend drift 3; index.astro:24 spot-check; mp-backend live 3–4 **v0.0.9 Wave B/C:** OpenAPI is now 166 ops after Waves A+B+C; landing still said 137 at re-score; **closed at v0.0.9 merge** — updated to 166 ops and 980+ tests (989 counted). | PARITY | — |
| S3 | Custom-domain "closed" overstatement | Comparison §13.3 reads closed; merchant cannot self-serve — API-only, no UI (also E-B2) **v0.0.10 Wave D:** custom-domain settings UI shipped — S3 closed. | PARITY | BEHIND | Settings UI + DNS instructions |
| S4 | i18n coverage overstatement risk | Dashboard/admin bodies English-only (nav-only BN, "Plugins" untranslated), login/register partial, forgot-password English-only; dark-mode toggle dashboard-only **v0.0.10 Wave D:** dashboard Bangla depth improved (233 i18n keys, headings, forgot-password BN) but dashboard JS bodies remain largely English — stays BEHIND. | mp-frontend F8–F11, drift 9–10 **v0.0.9 Wave B/C:** Unchanged by Waves B/C; dashboard Bangla is Wave D, stopped, and the language of the new Wave B pages is not evidenced — stays BEHIND. | BEHIND | Translate dashboard bodies or scope claims precisely |

## MiraclePay-ONLY AHEAD rows (no PipraPay counterpart in E+F)

| ID | Function | Evidence |
|---|---|---|
| MP1 | Bangla Android app: 90 string resources ×2 locales, identical key sets, language-neutral failure codes | mp-frontend G20–G21 |
| MP2 | Bangla landing + payer surfaces: 182-key EN/BN dictionary, landing/checkout/pay full toggle persisted | F7–F8, D13, E19 (dashboard bodies excluded, S4) |
| MP3 | Dark mode web: OS preference + manual override persisted, pre-paint | F10 (toggle dashboard-only, S4) |
| MP4 | Material You dynamic colour (API 31+) + Material 3 DayNight Android theme | G19 |
| MP5 | Android product flavours prod + sandbox side-by-side installs | G18 |
| MP6 | One-binary deployment: frontend embedded in API binary, no separate web host/PHP stack | mp-backend j2, live GET / |
| MP7 | arm64 release tarballs alongside x86_64 | j1, install.sh arch detect |
| MP8 | Official GHCR image publish on tags + compose stack | j5–j6 |
| MP9 | Small footprint: README claims 1 vCPU/512 MB min, ~11 MB idle RSS, ~3,600 req/s /health — **claim, not re-measured this pass** | README spot-check; mp-backend j16 |
| MP10 | Android depth: outbox queue w/ retry/delete, history cap 200, lifetime/today stats, sender allowlist, battery-exemption flow, boot receiver | G2,G5–G9,G13,G16 |
| MP11 | Sandbox demo mode: seeded demo merchant/27 tx, published demo login, test keys rejected live | j11, f17 |
| MP12 | Ops surface: /health/live+/ready, Prometheus /metrics, structured logs, request-id | mp-backend live 1–2,6; f26 |
| MP13 | Contrast-safe branding: accent applied only if WCAG-safe; FX display-currency on checkout/pay | E20, E3/E13 |
| MP14 | Per-merchant custom-domain host scoping (API): only that merchant's resources resolve under their domain | K6–K9 (UI missing, S3) |
| — | AGPL-3.0 same as PipraPay — parity, **not** counted as ahead | F-17.19 |

MP-only AHEAD count: **14** (MP1–MP14).

## Counts

| Scope | AHEAD | PARITY | BEHIND | MISSING | N-A | Total |
|---|---|---|---|---|---|---|
| E (Android/notify/i18n/brand) | 0 | 17 | 12 | 11 | 0 | 40 |
| F (deploy/docs/community/landing) | 11 | 18 | 18 | 6 | 4 | 57 |
| **E+F** | **11** | **35** | **30** | **17** | **4** | **97** |
| S self-inflicted (extra) | 0 | 0 | 4 | 0 | 0 | 4 |
| MP-only (extra) | 14 | — | — | — | — | 14 |

Reading: product surface is at/above parity on webhooks, branding fields, deployment mechanics and landing (theirs is a holding page + archived repo); the deficit is concentrated in **mobile panel management (entire Payment Panel app), notification delivery wiring, distribution (Play/WP.org/WHMCS marketplace), installer UX, and community/social proof** — the last being time-earned, not buildable.

## GAP LIST (BEHIND + MISSING + S; severity H/M/L, feasible?, fix sketch)

| ID | Severity | Feasible? | Fix sketch |
|---|---|---|---|
| E-A7–A11,E-N8 | H | Yes, large | Manager app: reuse REST API (JWT login, tx list, users, activity); or installable PWA over dashboard first, native later. Single biggest cluster gap |
| E-N1 | H | Yes | Wire notify flags→queue on payment/refund, auto-dispatch (worker loop), implement or delete Sms/InApp channels, notifications inbox UI |
| E-N7 | M | Yes | Auto-dispatch invoice email (same queue fix); brand PDF |
| F-17.5/17.8/17.9 | H | Yes | First-run wizard in embedded UI + install.sh preflight/Postgres provisioning |
| E-B2,S3 | M | Yes, small | Custom-domain + whitelist settings UI over existing API |
| E-A2,F-20.20 | M | Yes, process | Signed AAB, Play listing, data-safety (E-A13), privacy/deletion pages (E-A5/A6) |
| E-A5,E-A6 | M | Yes, small | Privacy policy + data-deletion pages (Play blockers) |
| E-A4 | M | Yes | Connect-Device dashboard page with QR pairing |
| E-A12 | M | Yes, small | Keystore-encrypted config storage |
| F-17.24/17.25,F-20.18/20.19 | M | Yes, process | WP.org + WHMCS Marketplace submissions; real WP/WHMCS runtime tests first |
| F-17.26 | M | Partial | More platform modules by demand (Blesta/FOSSBilling/Perfex…); count-chasing not advised |
| E-B11 | M | Yes | Per-merchant URL whitelist for return/webhook targets |
| E-B4,E-B6,E-B8,E-B9 | L | Yes, small | Brand invoice PDF; Woo logo field/media upload/show-hide toggle |
| E-A13,E-A15,F-20.10,F-20.11 | L | Yes, small | Data-safety declaration; published support email/page |
| E-A14 | L | Unknown | Enterprise companion scope UNVERIFIED — no action |
| E-I2,F-17.11,F-20.6 | M | Yes | Bangla install+dashboard video tutorials |
| F-20.1 | M | Yes | Hosted docs site from repo Markdown with search |
| F-20.7,F-20.8,F-20.9 | M | Yes / time | Community group + GitHub Discussions; size follows, never fabricated |
| F-20.12 | L | Only if staffed | Support phone/hours or explicit async-only statement |
| F-20.13,F-20.14,F-17.23 | L | No (earned) | Stars/forks/sponsors — organic only, verify live before any claim |
| F-17.22,F-20.17 | L | Yes, small | FUNDING.yml/Sponsors, CONTRIBUTING.md |
| F-17.6 | L | Yes, small | install.sh preflight (disk/port/DB) |
| F-17.18 | L | Yes | One-click self-update beyond update-check (parity today, ahead if shipped) |
| S1 | M | Yes, trivial | Gateway wall: add crypto → 24, or API-feed it |
| S2 | L | Yes, trivial | "137" → 142 ops (or unnumbered); add 6 ops to OpenAPI |
| S4 | M | Yes | Dashboard/admin BN bodies, Plugins key, forgot-password BN, public theme toggle — or narrow claims |
