/**
 * Starts a new theme's token block (see CLAUDE.md "Adding a theme").
 *
 *   node scripts/theme-palette.mjs --id <theme-id> --ground <hex> [--from <theme-id>]
 *
 * --ground: the surface the theme's text is checked against, its
 *   --contrast-ground: for a light theme the DARKEST surface text sits on (a
 *   pressed row), for a dark one the LIGHTEST (a raised card).
 * --from: the theme to start from (default: the existing theme of the same
 *   scheme, light or dark, judged from the ground).
 *
 * Prints a complete [data-theme="<id>"] block for styles/tokens.css:
 * - FITTED to the ground: every colour with a meaning of its own (the game
 *   colours --poe-*, the hues --hue-*, status, chart series, tablet types).
 *   Each keeps the default theme's hue (rare stays yellow, magic blue …) at the
 *   shade that reaches 4.6:1 on the ground: on a light ground the LIGHTEST such
 *   shade (so yellow is a dark gold, not an olive), on a dark one the default's
 *   own value, lifted only if it falls short. Badge fills become pale tints of
 *   their hue on a light ground.
 * - COPIED from --from, marked "design": the ground, surfaces, ink, accent,
 *   lines, shadows. Those are the theme's character: choose them, then fit
 *   again if the ground changed.
 * Then add the theme to src/themes/registry.ts and config_service::THEMES, and
 * run `npm run check:colours`.
 */

import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import postcss from "postcss";
import { contrast, formatColor, oklchToRgb, parseColor, rgbToOklch } from "./colour.mjs";

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const arg = (name) => {
  const i = process.argv.indexOf(`--${name}`);
  return i > 0 ? process.argv[i + 1] : undefined;
};
const id = arg("id");
const ground = parseColor(arg("ground") ?? "");
if (!id || !/^[a-z0-9-]+$/.test(id) || !ground) {
  console.error("usage: node scripts/theme-palette.mjs --id <theme-id> --ground <hex> [--from <theme-id>]");
  process.exit(2);
}
const MIN = 4.6;
const isLight = rgbToOklch(ground.rgb).L > 0.6;

// The token blocks
const blocks = {};
const adjustable = []; // [name, default] a theme may override (its character)
let defaultId = null;
postcss.parse(fs.readFileSync(path.join(ROOT, "src/styles/tokens.css"), "utf8")).walkRules((r) => {
  const ids = [...r.selector.matchAll(/\[data-theme="([\w-]+)"\]/g)].map((m) => m[1]);
  const order = [];
  r.walkDecls((d) => {
    if (d.prop.startsWith("--")) order.push([d.prop, d.value.trim()]);
  });
  if (ids.length === 0 && r.nodes.some((n) => n.type === "comment" && /adjustable by a theme/.test(n.text))) adjustable.push(...order);
  for (const t of ids) {
    blocks[t] = order;
    if (r.selector.split(",").some((s) => s.trim() === ":root")) defaultId = t;
  }
});
const from = arg("from") ?? Object.keys(blocks).find((t) => (Object.fromEntries(blocks[t])["--scheme"] === "light") === isLight);
if (!blocks[from]) {
  console.error(`no theme "${from}" in tokens.css`);
  process.exit(2);
}
const source = Object.fromEntries(blocks[defaultId]); // hues come from the default (the game's own colours)

const FIT_TEXT = /^--(status-(ok|warn|bad|info)$|poe-(?!.*-(bg|ink)$)|hue-(?!.*-bg$)|chart-(series-\d|rise|fall|price)$|color-(success|warning|error|accent-text|accent-bright|accent-light)$)/;
const FIT_FILL = /^--(poe|hue)-.*-bg$/;
const FIT_TABLET = /^--tablet-[\w-]+-rgb$/;

/** The shade of `rgb`'s hue that reaches MIN on the ground (see the header).
    `on(rgb)` is what the colour sits on: the ground, or (tablet types) its own
    12% tint over the ground. */
function fitText(rgb, on = () => ground.rgb) {
  let c = rgbToOklch(rgb);
  let out = rgb;
  if (isLight) {
    c = { L: 0.66, C: Math.min(0.2, c.C * 1.12), h: c.h };
    out = oklchToRgb(c);
    for (let k = 0; k < 80 && contrast(out, on(out)) < MIN; k++) out = oklchToRgb((c = { ...c, L: c.L - 0.01 }));
  } else {
    for (let k = 0; k < 80 && contrast(out, on(out)) < MIN; k++) out = oklchToRgb((c = { ...c, L: c.L + 0.01 }));
  }
  return out;
}
const ownTint = (rgb) => rgb.map((v, i) => Math.round(v * 0.12 + ground.rgb[i] * 0.88));

const lines = [`/* ===== ${id} (started with scripts/theme-palette.mjs from ${from}; ground ${arg("ground")}) ===== */`, `[data-theme="${id}"] {`];
const report = [];
for (const [name, value] of blocks[from]) {
  let out = value;
  let note = "design";
  const src = source[name] ?? value;
  if (name === "--scheme") [out, note] = [isLight ? "light" : "dark", "fitted"];
  else if (name === "--contrast-ground") [out, note] = [formatColor(ground.rgb, 1), "fitted"];
  else if (FIT_TABLET.test(name)) {
    const rgb = fitText(src.split(",").map((n) => +n), ownTint);
    [out, note] = [rgb.join(", "), "fitted"];
  } else if (FIT_TEXT.test(name) && parseColor(src)) {
    const p = parseColor(src);
    const rgb = fitText(p.rgb);
    [out, note] = [formatColor(rgb, p.a), "fitted"];
    report.push([name, contrast(rgb, ground.rgb)]);
  } else if (FIT_FILL.test(name) && parseColor(src)) {
    const p = parseColor(src);
    const c = rgbToOklch(p.rgb);
    out = isLight ? formatColor(oklchToRgb({ L: 0.9, C: Math.min(0.07, Math.max(0.03, c.C * 0.55)), h: c.h }), Math.max(p.a, 0.9)) : src;
    note = "fitted";
  }
  lines.push(`  ${name}: ${out};${note === "design" ? "  /* design: choose */" : ""}`);
}
lines.push("");
lines.push("  /* Character (optional): uncomment to change shape, ground, ornament, fonts or motion.");
lines.push("     Fonts or a ground image: run the browser checks (CLAUDE.md), then record them in");
lines.push("     this block with a comment starting \"checked in the preview:\". */");
for (const [name, value] of adjustable) lines.push(`  /* ${name}: ${value}; */`);
lines.push("}");
console.log(lines.join("\n"));
const worst = report.sort((a, b) => a[1] - b[1])[0];
console.error(`\nFitted ${report.length} text colours to ${arg("ground")} (${isLight ? "light" : "dark"} scheme); lowest ${worst?.[1].toFixed(2)}:1 (${worst?.[0]}).`);
console.error(`Next: paste into src/styles/tokens.css, choose the "design" values, add "${id}" to src/themes/registry.ts and config_service::THEMES, run npm run check:colours.`);
