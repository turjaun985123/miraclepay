# MiraclePay — Deep Design Analysis (v0.0.10, 2026-12-15)

Method: released v0.0.10 binary run in sandbox; all **31 pages** captured with headless
Chrome — desktop 1440 + mobile 390, light + dark, EN + BN (166 PNGs, full-page) —
plus a static design-system audit (token adherence counts, computed WCAG contrast,
component census) and an Android static audit attempt (flag-blocked, see §6).
Contact sheets: `miraclepay-design-contact-sheets.zip`. Raw notes: design-audit/notes-A.md, notes-B.md.

## 1. Headline finding (P0)

**Most component styling does not apply in the shipped binary.** Buttons render as raw
browser buttons, links blue-underlined, forms unstyled, gateway picker an inline radio
list, stat cards plain text runs ("Available balanceBDT 38,810.00Ready to withdraw").
Root cause verified in served CSS: shared classes in `BaseLayout.astro`'s `<style>`
are Astro-scoped (`.btn[data-astro-cid-…]`) and match only BaseLayout's own elements;
the style block lacks `is:global`. Only the landing page (own CSS bundle) and global
tokens/nav look designed. Every prior "design programme" verdict was made against
code, not rendered pages — this audit is the first screenshot-driven one, and it shows.

## 2. Rubric scores before (0–5, 15 dimensions averaged per surface)

| Surface | Score | Why |
|---|---|---|
| Landing | 3.4 | Styled, hierarchy works; left-edge clipping of stats/feature grid, broken shields.io badges (CSP), unlabelled mock figures, "3 regions" vs 6 groups |
| Public (docs/privacy/support/data-deletion/setup) | 1.8 | Unstyled text walls, no BN at all, blue links |
| Auth (login/register/forgot) | 1.6 | Unstyled forms, raw "Unauthorized" error |
| Pay / checkout | 1.9 | Money-first structure good; gateway picker unstyled radio run, steps "1. 1Review", support@example.com shipped, no sticky amount, pay lacks fee row |
| Dashboard (16 pages) | 1.5 | Unstyled components, 9 pages overflow at 390px (up to 1229px), mixed BN |
| Admin (4 pages) | 1.5 | Same + worst overflow (1150–1170px) |
| Android | unverified | Static audit flag-blocked (§6); runtime needs device/KVM |

What already passes (measured): 0 hard-coded colours outside tokens; core contrast AA
both modes (ink/bg 16.58/16.99, on-brand/brand 5.34/7.83); skip-link + landmarks
31/31; labels 128/128; reduced-motion handled; one consistent 25-icon SVG set;
zero emoji; tables uniformly componentised (24/24); no fabricated testimonials.

## 3. Numbered fix list

P0/P1 (user-facing correctness / AA):
- F1. `BaseLayout.astro` `<style>` → `is:global` (or extract shared CSS to a global
  stylesheet) so component classes reach page content. Re-shoot everything after.
- F2. CSP: QR modal `blob:` image blocked (`img-src 'self' data:`) → add `blob:`.
  Landing shields.io badges blocked by same CSP → replace with self-hosted/text
  badges (no external requests) or remove.
- F3. Merchant-brand contrast gate admits ≥3.0:1 behind 0.9375rem button text
  (needs 4.5:1); no dark-mode logic (navy → 1.61:1). Raise gate / compute on-colour.
- F4. Checkout completed-check white-on-dark-brand 2.12:1 → on-brand token + Icon.
- F5. Payer pages ship `support@example.com` href="#" → hide until real address loads.
- F6. Mobile overflow 9 dashboard/admin pages at 390px (406–1229px) → table-wrap
  enforcement, shell-bar wrap, minmax(min(300px,100%),1fr) reports grid.
- F7. Login error raw "Unauthorized" → human message (EN+BN).

P2 (consistency with visible effect):
- F8. Undefined token `--text-md`; undefined class `alert-warning` (+8 used-undefined
  classes) → define alert-warning/info; add undefined-var + used-vs-defined checks to CI lint.
- F9. Dark completeness: chart tokens 1–5 never re-pointed (chart-3 dark 2.50:1);
  manual dark misses 4 shadow tokens → unify dark blocks, re-point charts.
- F10. Contrast edges: muted-on-brand-soft 4.45:1 light → adjust token.
- F11. Sticky amount/receiving-number bar on checkout+pay ≤640px (`.sticky-summary`
  exists, unused); pay page gains fee row; translate checkout "Gateway fee" + payer leftovers.
- F12. Tap targets: ~79 btn-sm uses at 36px → 44px except dense table rows (documented);
  shell toggles 44px; dedupe btn-sm/btn-small.
- F13. States: skeleton on list pages (45 "Loading…" texts), EmptyState adoption
  (17 hand-rolled), success→toast (28 hand-placed alert-success), aria-live on loaders.
- F14. BN: no Bengali webfont loaded (stack names fonts, zero @font-face) → self-host
  Hind Siliguri woff2 (OFL, licence kept); dashboard BN depth per page or don't
  half-apply; public pages BN or explicit EN-only note.
- F15. Landing: fix left-edge clipping (container overflow), label hero mock as
  illustration / remove invented figures, reconcile "3 regions", gateway chips
  non-button-looking or links.
- F16. Gateway grid collapse to 1 column <480px; shell-bar wrap/icon-ify.

P3 (polish/debt):
- F17. Legacy token aliases 39 refs → rename, delete aliases, lint against return.
- F18. Literal spacing/font-size codemod (80+19, mostly on-scale longhand; 2 off-scale).
- F19. StatCard dead vs 18 hand-rolled; PageHeader partial → adopt or delete.
- F20. Icons: ~9 of 25 used, dashboard zero → adopt in shell/copy/status; prune rest.
- F21. confirmAction danger variant + focus Cancel; toast close + pause on hover/focus.
- F22. Dead classes cleanup; settings duplicate class attr; BADGES key dedupe; font-weight 650→700.
- F23. Transactions search filters only on button click → live filter or clearer affordance.

## 4. Android

Phase 1 static audit was flag-blocked; Wave D2 completed it (design-audit/notes-C2-android.md):
genuine Material 3 (47 Material components, 0 raw widgets, 0 hardcoded layout text/colours,
dynamic colour on, strings exact EN/BN parity). D2 fixes: light-mode navigation-bar icons
(bool resource, night theme deduped), missing M3 colour roles, legacy launcher PNGs below
API 26 + monochrome layer + fixed icon background, notification title from resources,
48dp targets + error-tinted Delete in the outbox, accessibility headings/live regions,
sandbox amber identity + Bangla label, dead dimens/strings removed (149+2 plurals each
locale). Still open: English error fragments inside Bangla messages (ApiClient/ManagerApi),
field-attached errors, in-app theme/language pickers, large-screen adaptation,
edge-to-edge before targetSdk 35. Runtime remains device/KVM-bound — unverified.

## 5. Closure table (2026-12-15, Waves D1+D2 → v0.0.11)

Proof method: reviewer re-shot 170 PNGs from the D2 CI-artifact binary in sandbox
(desktop/mobile × light/dark × EN/BN, 31 pages + states) and returned **APPROVED**
(design-audit/review-d2.md); manifest diagnostics: horizontal overflow 0/170,
`support@example.com` 0/170. D1 branch `wave-design-d1-system` @ 602a7e8 (CI 49571881501);
D2 successor branch `wave-design-d2-consistency` (CI 49578012415; first run 49576531290
failed only Android — three M3 theme attrs absent in Material 1.12, removed).

| Fix | Wave | Proof |
|---|---|---|
| F1 global component CSS | D1 | Styled dashboard/admin/pay/checkout/auth/public in 170 shots |
| F2 CSP blob: + text badges | D1 | QR modal + landing badges render, no external requests |
| F3 brand contrast ≥4.5 gate | D1 | CI brand-contrast check, 12 colours ≥4.5:1 |
| F4 completed-check contrast | D1 | Checkout shots, on-brand token + Icon |
| F5 support@example.com | D2 | Default empty; placeholder domains suppressed in payer payloads; API `support_email=''`; 0/170 shots |
| F6 mobile overflow | D1+D2 | scrollW ≤ innerW on all 170; checkout Reference wraps, webhooks 375≤390 |
| F7 login error humanised | D1 | EN+BN message in login-error state shot |
| F8 undefined tokens/classes + lint | D1 | check-tokens in CI: 0 undefined vars |
| F9 dark chart/shadow completeness | D1 | Dark shots, no light leaks; dark blocks identical (lint) |
| F10 muted-on-brand-soft contrast | D1 | Token adjusted; contrast audit |
| F11 sticky bars + pay fee row | D1 | Sticky viewport state shots; fee parity pay/checkout |
| F12 44px tap targets | D2 | Shell/row/pagination buttons 44px in shots; density accepted by reviewer |
| F13 states | D2 partial | aria-live on 18 loaders, EmptyState id/hidden, skeleton invoices/payment-links; broader adoption open |
| F14 Bangla webfont | D2 partial | Self-hosted Hind Siliguri woff2 400/600/700 + OFL licence, no CDN; BN glyphs clean in shots. Dashboard/public BN depth still open (large) |
| F15 landing clipping/mock/regions | D1 | Landing desktop+mobile shots |
| F16 gateway grid + shell wrap/icons | D1+D2 | 1-column ≤480px; shell wraps; bell/moon/globe/logout icons in shots |
| F17 legacy aliases | D2 | 39 refs renamed, aliases deleted, lint ban (0 legacy refs) |
| F18 literal codemod | D2 | Spacing/font-size literals → tokens, 8 files |
| F19 StatCard/PageHeader | D2 partial | StatCard props + dashboard/payouts adoption; admin/PageHeader remainder open |
| F20 icons | D2 partial | Shell icons adopted; copy-button icons + prune open |
| F21 confirm/toast | D2 | Toast close+pause; confirm focuses Cancel, danger param |
| F22 dead/dup cleanup | D2 | Dead classes, dup class attr, BADGES dup keys, 650→700 |
| F23 transactions live filter | D2 | Debounced search/gateway, date change; filter-empty state shot |
| JS-created scoped-CSS class (found in D2) | D2 | :global for rep-bar/scope-badges/gateway cards/item-row/link rows; Reports chart bars render |

Reviewer non-blocking polish fixed in the same wave: missing-space runs (dashboard
caption, admin disputes), support-page long-link wrap, invoices merchant-name field,
payer help text no longer references an absent support email. Remaining polish
(mobile table scroll cues, chart axis labels, search-card empty state, webhooks
event-name breaks) is recorded in review-d2.md for a later wave.

## 6. Scores after (reviewer, screenshot evidence)

| Surface | Before (v0.0.10) | After D2 |
|---|---|---|
| Landing | 3.4 | 4.3 |
| Pay / checkout | 1.9 | 4.2 |
| Public | 1.8 | 3.6 |
| Auth | 1.6 | 4.2 |
| Dashboard | 1.5 | 4.0 |
| Admin | 1.5 | 3.8 |
| Android | unverified | unverified (static audit + fixes; no device) |
