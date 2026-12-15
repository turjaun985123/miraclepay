// Merchant-brand contrast gate check (Wave D1 F3). Imports the real
// brandAccent from src/lib/ui.ts (Node type-stripping) and asserts
// the computed on-colour passes WCAG AA >= 4.5:1 for a sweep of
// colours, including the ones the old >= 3:1 white-only gate
// wrongly admitted (#0e9f6e = 3.39 white, #dc6803 = 3.49 white)
// and the dark-mode trap navy #1e3a8a.
import { brandAccent, luminanceOf } from "../src/lib/ui.ts";

function ratio(onColor, hex) {
  const lum = luminanceOf(hex);
  return onColor === "white" ? 1.05 / (lum + 0.05) : (lum + 0.05) / 0.05;
}

const cases = [
  "#0e9f6e", "#dc6803", "#1e3a8a", "#0b7a55", "#fdb022", "#808080",
  "#ffffff", "#000000", "#ff0000", "#00ff00", "#0000ff", "#7c3aed",
];
let failures = 0;
for (const hex of cases) {
  const accent = brandAccent(hex);
  if (!accent) { console.error(`FAIL ${hex}: rejected`); failures++; continue; }
  const r = ratio(accent.onColor, hex);
  console.log(`${hex} -> ${accent.onColor} text, ${r.toFixed(2)}:1, hover ${accent.hover}`);
  if (r < 4.5) { console.error(`FAIL ${hex}: ${r.toFixed(2)}:1 < 4.5:1`); failures++; }
  if (!accent.hover.startsWith("color-mix(")) { console.error(`FAIL ${hex}: hover not color-mix`); failures++; }
}
for (const bad of [null, undefined, "", "red", "#fff", "#12345g"]) {
  if (brandAccent(bad) !== null) { console.error(`FAIL ${bad}: should be null`); failures++; }
}
if (failures) process.exit(1);
console.log(`brand contrast gate: ${cases.length} colours pass >= 4.5:1`);
