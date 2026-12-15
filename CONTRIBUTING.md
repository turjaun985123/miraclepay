# Contributing to MiraclePay

MiraclePay is self-hosted, AGPL-3.0 payment-automation software.
Contributions of code, docs, translations (especially Bangla),
gateway parsers and tests are welcome.

## Ground rules

- **Licence:** by contributing you agree your work is licensed
  under AGPL-3.0, the project licence.
- **No secrets, ever:** never commit credentials, tokens, keystores
  or `.env` files. Use environment variables; scan your diff before
  pushing. Rendered frames/photos do not belong in git either.
- **Honest claims:** documentation and UI copy must match shipped
  behaviour. If a feature is partial, say so in the same sentence.
- **Tests with fixes:** every bug fix lands with a regression test;
  every new surface lands with tests or a check script.

## Development

| Area | Where | Verify |
|---|---|---|
| Rust backend | `crates/` | `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` |
| Frontend | `frontend/` (Astro) | `npm install && npm run check:tokens && npm run check:i18n && npm run build` |
| Android | `android/` (Java) | `gradle assembleDebug testProdDebugUnitTest testSandboxDebugUnitTest` |
| SDKs / integrations | `sdk/`, `integrations/` | each package's own test command (see CI) |

CI (`.github/workflows/ci.yml`) runs all of the above on every push
and pull request; a change is done when CI is green at job level.

## Pull requests

1. Branch from `main`, keep the change one coherent topic.
2. Describe what changed, how it was verified, and what remains
   unverified (real-device, real-gateway and real-WordPress/WHMCS
   behaviour can only be confirmed by humans with those systems).
3. Update `WAVES.md` / docs when behaviour or surfaces change.
4. Small, reviewable commits beat one giant rewrite.

## Reporting bugs & support

See the support page (`/support` on any instance) — GitHub issues
are the support channel. Include version, deployment route and
redacted logs; never post secrets.
