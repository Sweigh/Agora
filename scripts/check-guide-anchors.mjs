// Checks that every guide step's `anchor` (src/guides/*.tsx) still exists as a
// `data-guide="…"` in src/ (or a SettingsGroup `guide="…"`). A UI rework that
// drops or renames one would otherwise leave the step pointing at nothing
// (the guide shows "This part of Agora isn't on screen right now").
//
//   node scripts/check-guide-anchors.mjs
//
// Exit code 1 lists the missing anchors.

import { readdirSync, readFileSync, statSync } from "node:fs";
import { join, relative } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(fileURLToPath(import.meta.url), "..", "..");
const src = join(root, "src");

function walk(dir, out = []) {
  for (const name of readdirSync(dir)) {
    const p = join(dir, name);
    if (statSync(p).isDirectory()) walk(p, out);
    else if (/\.(tsx?|jsx?)$/.test(name)) out.push(p);
  }
  return out;
}

const files = walk(src);
const defined = new Set();
let navTemplate = false;
for (const f of files) {
  const text = readFileSync(f, "utf8");
  for (const m of text.matchAll(/data-guide="([^"]+)"/g)) defined.add(m[1]);
  for (const m of text.matchAll(/\bguide="([^"]+)"/g)) defined.add(m[1]);
  if (text.includes("data-guide={`nav.${item.id}`}")) navTemplate = true;
}

// Navigation's items: data-guide={`nav.${item.id}`} for every ViewType
if (navTemplate) {
  const types = readFileSync(join(src, "types", "index.ts"), "utf8");
  const m = types.match(/export type ViewType\s*=\s*([^;]+);/);
  for (const v of m ? m[1].matchAll(/'([a-z-]+)'/g) : []) defined.add(`nav.${v[1]}`);
}

const missing = [];
let count = 0;
for (const f of walk(join(src, "guides"))) {
  const text = readFileSync(f, "utf8");
  const ids = [...text.matchAll(/\banchor:\s*"([^"]+)"/g)].map((m) => m[1]);
  // include: ["a", "b"] (extra elements framed with the anchor)
  for (const m of text.matchAll(/\binclude:\s*\[([^\]]*)\]/g)) {
    for (const q of m[1].matchAll(/"([^"]+)"/g)) ids.push(q[1]);
  }
  for (const id of ids) {
    count++;
    if (!defined.has(id)) missing.push(`${relative(root, f)}: ${id}`);
  }
}

if (missing.length) {
  console.error(`Guide anchors with no data-guide element in src/:\n  ${missing.join("\n  ")}`);
  process.exit(1);
}
console.log(`All ${count} guide anchors exist (${defined.size} data-guide ids in src/).`);
