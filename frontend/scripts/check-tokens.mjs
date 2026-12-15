// Design-token drift lint (Waves 158/199, design-audit/10 Gate 0).
// Hex literals may live ONLY in src/styles/tokens.css (primitives),
// src/components/Icon.astro (none expected) and public/favicon.svg.
// Everywhere else they are drift. Ratchet: TOTAL_BASELINE may only go
// DOWN as waves migrate pages onto tokens; Wave 199 target is 0.
import { readdirSync, readFileSync, statSync } from "node:fs";
import { join, relative } from "node:path";

const TOTAL_BASELINE = 0;
const root = new URL("../src/", import.meta.url).pathname;
const allowed = new Set(["styles/tokens.css"]);
const hexRe = /#[0-9a-fA-F]{3,8}\b/g;

let total = 0;
const offenders = [];
function walk(dir) {
  for (const name of readdirSync(dir)) {
    const p = join(dir, name);
    if (statSync(p).isDirectory()) walk(p);
    else if (/\.(astro|ts|css)$/.test(name)) {
      const rel = relative(root, p);
      if (allowed.has(rel)) continue;
      // Strip link targets / ids / anchors so href="#features" and
      // text like "#1042" are not mistaken for colour literals.
      const text = readFileSync(p, "utf8")
        .replace(/(href|id|for|aria-labelledby|value|placeholder)="[^"]*"/g, '$1=""')
        .replace(/#\d{3,}\b/g, "#N") // order/reference numbers in copy
        .replace(/url\(#[^)]*\)/g, "url()");
      const hits = text.match(hexRe) ?? [];
      if (hits.length) { offenders.push(`${rel}: ${hits.length}`); total += hits.length; }
    }
  }
}
walk(root);
console.log(`hex literals outside tokens.css: ${total} (baseline ${TOTAL_BASELINE})`);
for (const o of offenders) console.log("  " + o);
if (total > TOTAL_BASELINE) {
  console.error("FAIL: design-token drift increased. Move colours into tokens.css.");
  process.exit(1);
}

// ── Undefined var() check (Wave D1 F8) ──────────────────────────
// Every var(--x) used under src/ must be defined somewhere under
// src/ (tokens.css, a page style, or a JS setProperty call). This
// catches the --text-md class of bug: a declaration that silently
// computes to nothing because the token never existed.
const defined = new Set();
const used = new Map(); // name -> first file using it
function collect(dir) {
  for (const name of readdirSync(dir)) {
    const p = join(dir, name);
    if (statSync(p).isDirectory()) collect(p);
    else if (/\.(astro|ts|css)$/.test(name)) {
      const rel = relative(root, p);
      const text = readFileSync(p, "utf8");
      for (const m of text.matchAll(/(--[a-zA-Z0-9_-]+)\s*:/g)) defined.add(m[1]);
      for (const m of text.matchAll(/setProperty\(\s*['"](--[a-zA-Z0-9_-]+)['"]/g)) defined.add(m[1]);
      for (const m of text.matchAll(/var\(\s*(--[a-zA-Z0-9_-]+)/g)) {
        if (!used.has(m[1])) used.set(m[1], rel);
      }
    }
  }
}
collect(root);
const undefinedVars = [...used].filter(([name]) => !defined.has(name));
console.log(`undefined var() references: ${undefinedVars.length}`);
for (const [name, rel] of undefinedVars) console.log(`  ${name} (first used in ${rel})`);
if (undefinedVars.length) {
  console.error("FAIL: var() references a token that is never defined.");
  process.exit(1);
}

// ── Dark-block drift check (Wave D1 F9) ─────────────────────────
// System dark (@media) and manual dark (:root[data-theme="dark"])
// must carry identical declarations; manual dark previously missed
// the shadow tokens because the duplicated blocks drifted.
const tokensCss = readFileSync(join(root, "styles/tokens.css"), "utf8");
function darkBlock(re) {
  const m = tokensCss.match(re);
  if (!m) return null;
  return m[1].replace(/\/\*[\s\S]*?\*\//g, "").replace(/\s+/g, " ").trim();
}
const systemDark = darkBlock(/:root:not\(\[data-theme="light"\]\)\s*\{([\s\S]*?)\n\s*\}/);
const manualDark = darkBlock(/:root\[data-theme="dark"\]\s*\{([\s\S]*?)\n\s*\}/);
if (!systemDark || !manualDark || systemDark !== manualDark) {
  console.error("FAIL: dark token blocks differ (system vs manual data-theme).");
  process.exit(1);
}
console.log("dark token blocks: identical (system + manual)");

// ── Legacy alias ban (Wave D2 F17) ──────────────────────────────
// Pre-token alias names must not return; use the semantic tokens.
const LEGACY = ["--bg","--surface","--ink","--muted","--brand","--brand-dark",
  "--brand-soft","--brand-green","--border","--danger","--danger-soft",
  "--warning","--warning-soft","--accent","--radius","--shadow","--font"];
const legacyHits = LEGACY.filter((n) => used.has(n) || defined.has(n));
console.log(`legacy alias references: ${legacyHits.length}`);
if (legacyHits.length) {
  console.error(`FAIL: legacy token aliases returned: ${legacyHits.join(", ")}`);
  process.exit(1);
}
