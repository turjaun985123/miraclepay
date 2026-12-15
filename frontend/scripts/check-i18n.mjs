// i18n parity check (v0.0.9 Wave D): every data-i18n key used in
// src/ must exist in the dictionary, and every dictionary entry
// must carry both en and bn. Fails the build on drift (S4).
// Dynamic keys are covered too: nav_<link.key> / nav_group_<group>
// from DashboardNav.astro, the landing_* families built from the
// `k:` values in index.astro, and literal t('...') calls.
import { readFileSync, readdirSync, statSync } from "node:fs";
import { join } from "node:path";
const srcDir = new URL("../src", import.meta.url).pathname;
const dict = readFileSync(join(srcDir, "lib/i18n.ts"), "utf8");
const keys = new Map();
for (const m of dict.matchAll(/^\s{2}([a-z0-9_]+):\s*\{/gim)) keys.set(m[1], true);
let bad = 0;
const need = (key, where) => {
  if (!keys.has(key)) { console.error(`unknown i18n key ${key} (${where})`); bad++; }
};
let identical = 0;
for (const key of keys.keys()) {
  const block = dict.slice(dict.indexOf(key + ":"));
  const seg = block.slice(0, block.indexOf("},") + 2);
  const en = seg.match(/en:\s*'((?:[^'\\]|\\.)*)'/)?.[1];
  const bn = seg.match(/bn:\s*'((?:[^'\\]|\\.)*)'/)?.[1];
  if (en === undefined || bn === undefined) { console.error(`missing en/bn: ${key}`); bad++; continue; }
  if (!en.trim() || !bn.trim()) { console.error(`empty en/bn: ${key}`); bad++; }
  // Identical bn is sometimes legitimate (brand names, numbers,
  // URLs) — report the count so copy-paste drift stays visible
  // without failing the build on proper nouns.
  if (en === bn) identical++;
}
function walk(dir) {
  for (const name of readdirSync(dir)) {
    const f = join(dir, name);
    if (statSync(f).isDirectory()) walk(f);
    else if (/\.(astro|ts)$/.test(name) && name !== "i18n.ts") {
      const text = readFileSync(f, "utf8");
      for (const m of text.matchAll(/data-i18n="([a-z0-9_]+)"/g)) need(m[1], f);
      for (const m of text.matchAll(/titleKey="([a-z0-9_]+)"/g)) need(m[1], f);
      for (const m of text.matchAll(/\bt\(['"]([a-z0-9_]+)['"]\)/g)) need(m[1], f);
      // Dynamic data-i18n templates are covered only for the known
      // families below (DashboardNav + landing); a new prefix must
      // extend this checker instead of drifting silently.
      const knownPrefixes = ["nav_", "nav_group_", "landing_stat_", "landing_region_", "landing_feat_", "landing_step_", "landing_faq_"];
      for (const m of text.matchAll(/data-i18n=\{`([a-z0-9_]+)\$\{/g)) {
        if (!knownPrefixes.includes(m[1])) {
          console.error(`dynamic data-i18n template in ${f} (prefix ${m[1]}) — extend check-i18n.mjs families`); bad++;
        }
      }
    }
  }
}
walk(srcDir);

// Dynamic: DashboardNav link keys and groups.
const nav = readFileSync(join(srcDir, "components/DashboardNav.astro"), "utf8");
for (const m of nav.matchAll(/\{\s*key:\s*"([a-z-]+)"/g)) {
  need(`nav_${m[1].replaceAll("-", "_")}`, "DashboardNav link");
}
for (const m of nav.matchAll(/group:\s*"([A-Za-z]+)"/g)) {
  need(`nav_group_${m[1].toLowerCase()}`, "DashboardNav group");
}

// Dynamic: landing families from index.astro `k:` values, per array.
const index = readFileSync(join(srcDir, "pages/index.astro"), "utf8");
const families = {
  gatewayGroups: (k) => [`landing_region_${k}`],
  features: (k) => [`landing_feat_${k}_title`, `landing_feat_${k}_desc`],
  steps: (k) => [`landing_step_${k}_title`, `landing_step_${k}_desc`],
  faqs: (k) => [`landing_faq_${k}_q`, `landing_faq_${k}_a`],
  stats: (k) => [`landing_stat_${k}`],
};
for (const [arrayName, toKeys] of Object.entries(families)) {
  const start = index.indexOf(`const ${arrayName} = [`);
  if (start < 0) { console.error(`array ${arrayName} not found in index.astro`); bad++; continue; }
  const seg = index.slice(start, index.indexOf("\n];", start));
  for (const m of seg.matchAll(/\bk:\s*"([a-z0-9_]+)"/g)) {
    for (const key of toKeys(m[1])) need(key, `index.astro ${arrayName}`);
  }
}

for (const required of ["nav_plugins", "nav_connect_device", "forgot_heading"]) {
  need(required, "required");
}
if (bad) process.exit(1);
console.log(`i18n parity ok: ${keys.size} keys, en+bn present and non-empty (${identical} identical en=bn, brand/number strings), all static+dynamic keys known`);
