/**
 * Checks Agora's colours and themes (run before a release; exits 1 on a problem):
 *
 * 1. No literal colour outside styles/tokens.css. Every colour is a token, so
 *    every theme gives it a value. Allowed: a rule marked
 *    `/* same in both themes *\/` (the guide's gold Next button and glints),
 *    and colours built from a variable (`rgb(var(--tablet-rgb))`).
 * 2. The themes are in step: src/themes/registry.ts, the [data-theme="<id>"]
 *    blocks in tokens.css and config_service::THEMES (Rust) list the same ids,
 *    and the default theme's block is also :root.
 * 3. Every theme block is complete: it sets every token the default theme sets
 *    (a missing one would silently show the default's value), never one from the
 *    fixed shared block (it may override the ADJUSTABLE one: shape, ground image,
 *    ornament size, fonts, motion), and its --scheme (light | dark) and
 *    --contrast-ground. A theme that changes fonts or sets a ground image must
 *    record the browser checks in its block: a comment "checked in the preview: …"
 *    (CLAUDE.md "Adding a theme": fonts change text widths, a texture changes
 *    the contrast under text).
 * 4. Every text colour token reaches 4.5:1 on its theme's --contrast-ground
 *    (the lightest surface of a dark theme, the darkest of a light one), text on
 *    its own fill (PAIRS) too, and each tablet colour on its own 12% tint.
 *    Known exceptions are in ALLOW with the reason.
 *
 *   node scripts/check-colours.mjs          (problems only)
 *   node scripts/check-colours.mjs --all    (every token's contrast too)
 */

import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import postcss from "postcss";
import { contrast, parseColor, replaceColors } from "./colour.mjs";

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const STYLES = path.join(ROOT, "src/styles");
const SHOW_ALL = process.argv.includes("--all");
const MARK = "same in both themes";
let problems = 0;
const fail = (msg) => {
  problems++;
  console.log(msg);
};

/* ---------- 1. literal colours ---------- */

for (const f of fs.readdirSync(STYLES).filter((f) => f.endsWith(".css"))) {
  // tokens.css holds the values; index.css isn't loaded (see CLAUDE.md)
  if (f === "tokens.css" || f === "index.css") continue;
  const root = postcss.parse(fs.readFileSync(path.join(STYLES, f), "utf8"));
  root.walkDecls((d) => {
    if (d.parent.nodes?.some((n) => n.type === "comment" && n.text.trim() === MARK)) return;
    replaceColors(d.value, (tok) => {
      if (parseColor(tok)) fail(`literal colour  ${f}:${d.source.start.line}  ${d.prop}: ${tok}  (use a token from tokens.css)`);
      return tok;
    });
  });
}

/* ---------- 2. the themes in step ---------- */

const registrySrc = fs.readFileSync(path.join(ROOT, "src/themes/registry.ts"), "utf8");
const registryIds = [...registrySrc.matchAll(/\bid:\s*'([\w-]+)'/g)].map((m) => m[1]);
const defaultId = registrySrc.match(/DEFAULT_THEME:\s*ThemeId\s*=\s*'([\w-]+)'/)?.[1];
const rustSrc = fs.readFileSync(path.join(ROOT, "src-tauri/src/services/config_service.rs"), "utf8");
const rustIds = [...(rustSrc.match(/pub const THEMES: &\[&str\] = &\[([^\]]*)\]/)?.[1] ?? "").matchAll(/"([\w-]+)"/g)].map((m) => m[1]);

const shared = {}; // fixed: no theme sets these
const adjustable = {}; // defaults a theme may override
const notes = {}; // id -> the block's comments
const blocks = {}; // id -> { vars, isRoot }
postcss.parse(fs.readFileSync(path.join(STYLES, "tokens.css"), "utf8")).walkRules((r) => {
  const vars = {};
  r.walkDecls((d) => {
    if (d.prop.startsWith("--")) vars[d.prop] = d.value.trim();
  });
  const ids = [...r.selector.matchAll(/\[data-theme="([\w-]+)"\]/g)].map((m) => m[1]);
  const isRoot = r.selector.split(",").some((s) => s.trim() === ":root");
  const comments = r.nodes.filter((n) => n.type === "comment").map((n) => n.text);
  if (ids.length === 0 && isRoot) Object.assign(comments.some((c) => /adjustable by a theme/.test(c)) ? adjustable : shared, vars);
  for (const id of ids) {
    blocks[id] = { vars: { ...(blocks[id]?.vars ?? {}), ...vars }, isRoot: isRoot || blocks[id]?.isRoot };
    notes[id] = (notes[id] ?? []).concat(comments);
  }
});

const same = (a, b) => [...a].sort().join() === [...b].sort().join();
if (!same(registryIds, Object.keys(blocks))) fail(`themes out of step: registry.ts [${registryIds}] vs tokens.css blocks [${Object.keys(blocks)}]`);
if (!same(registryIds, rustIds)) fail(`themes out of step: registry.ts [${registryIds}] vs config_service::THEMES [${rustIds}] (a theme the backend doesn't know isn't saved)`);
if (!defaultId || !blocks[defaultId]?.isRoot) fail(`the default theme (${defaultId}) must be the :root block too`);

/* ---------- 3. every theme block complete ---------- */

const required = Object.keys(blocks[defaultId]?.vars ?? {});
for (const [id, { vars }] of Object.entries(blocks)) {
  for (const name of required) if (!(name in vars)) fail(`incomplete theme  ${id} doesn't set ${name} (it would show ${defaultId}'s value)`);
  for (const name of Object.keys(vars)) if (name in shared) fail(`theme ${id} sets ${name}, which is shared by every theme (move it to the adjustable block if themes may change it)`);
  const risky = Object.keys(vars).filter((n) => /^--(font-|label-|canvas-image$)/.test(n));
  if (risky.length && !notes[id].some((c) => /^checked in the preview:/i.test(c.trim())))
    fail(`theme ${id} sets ${risky.join(", ")}: run the browser checks (CLAUDE.md "Adding a theme") and record them in its block: /* checked in the preview: … */`);
  if (!/^(light|dark)$/.test(vars["--scheme"] ?? "")) fail(`theme ${id}: --scheme must be light or dark`);
  if (!parseColor(vars["--contrast-ground"] ?? "")) fail(`theme ${id}: --contrast-ground must be a colour`);
}

/* ---------- 4. contrast, every theme ---------- */

/** Resolves a token to [r, g, b, a] (follows var() references; null if not a plain colour) */
function resolve(vars, name, depth = 0) {
  const v = vars[name];
  if (!v || depth > 5) return null;
  const ref = v.match(/^var\((--[\w-]+)\)$/);
  if (ref) return resolve(vars, ref[1], depth + 1);
  const triple = v.match(/^(\d+),\s*(\d+),\s*(\d+)$/); // --tablet-*-rgb
  if (triple) return [+triple[1], +triple[2], +triple[3], 1];
  const p = parseColor(v);
  return p ? [...p.rgb, p.a] : null;
}
const over = (top, bottom) => top.slice(0, 3).map((c, i) => Math.round(c * top[3] + bottom[i] * (1 - top[3])));

const TEXT = /^--(text-\d|color-text-|accent-text|color-accent-text|color-accent-bright|status-(ok|warn|bad|info)$|poe-(?!.*-(bg|ink)$)|hue-(?!.*-bg$)|chart-(text|series-\d))/;
/** Text colours allowed under 4.5:1, per scheme, and why */
const ALLOW = {
  dark: {
    "--poe-rarity-unique": "the game's unique colour, kept as in game (CLAUDE.md); readable text uses --poe-unique-text",
    "--poe-corrupted": "the game's corrupted red, kept as in game; chips use --status-bad",
    "--poe-socket-r": "the game's red socket colour (a socket letter), as in game",
  },
  light: {},
};
/** Text on its own fill: [text, fill] */
const PAIRS = [
  ["--on-accent", "--accent"],
  ["--poe-tier-t1", "--poe-tier-t1-bg"],
  ["--poe-tier-crafted-ink", "--poe-tier-crafted-bg"],
  ["--banner-text", "--banner-warn-bg"],
  ["--banner-text", "--banner-ok-bg"],
  ["--alert-new-ink", "--alert-new-bg"],
];

const lowest = {};
for (const [id, block] of Object.entries(blocks)) {
  const vars = { ...shared, ...adjustable, ...blocks[defaultId].vars, ...block.vars };
  const scheme = vars["--scheme"];
  const ground = parseColor(vars["--contrast-ground"] ?? "")?.rgb;
  if (!ground) continue;
  const rows = [];
  for (const name of Object.keys(vars).filter((n) => TEXT.test(n) && !(n === "--poe-tier-t1"))) {
    const c = resolve(vars, name);
    if (c) rows.push({ name, ratio: contrast(over(c, ground), ground), on: "--contrast-ground", allow: ALLOW[scheme]?.[name] });
  }
  for (const [text, fill] of PAIRS) {
    const t = resolve(vars, text);
    const b = resolve(vars, fill);
    if (!t || !b) continue;
    const bg = over(b, ground);
    rows.push({ name: text, ratio: contrast(over(t, bg), bg), on: fill });
  }
  for (const name of Object.keys(vars).filter((n) => /^--tablet-[\w-]+-rgb$/.test(n))) {
    const c = resolve(vars, name);
    const tint = over([...c.slice(0, 3), 0.12], ground);
    rows.push({ name, ratio: contrast(c.slice(0, 3), tint), on: "its 12% tint" });
  }
  for (const r of rows) {
    const bad = r.ratio < 4.5 && !r.allow;
    if (bad) fail(`LOW CONTRAST  ${id.padEnd(12)} ${r.name.padEnd(28)} ${r.ratio.toFixed(2)}:1 on ${r.on}`);
    else if (SHOW_ALL) console.log(`ok  ${id.padEnd(12)} ${r.name.padEnd(28)} ${r.ratio.toFixed(2)}:1 on ${r.on}${r.allow && r.ratio < 4.5 ? `  (allowed: ${r.allow})` : ""}`);
  }
  lowest[id] = Math.min(...rows.filter((r) => !r.allow).map((r) => r.ratio));
}

console.log(`Themes: ${registryIds.join(", ")} (default ${defaultId}); ${required.length} tokens per theme, ${Object.keys(shared).length} shared, ${Object.keys(adjustable).length} adjustable.`);
console.log(`Text tokens, lowest: ${Object.entries(lowest).map(([id, r]) => `${r.toFixed(2)}:1 in ${id}`).join(", ")} (minimum 4.5).`);
console.log(problems ? `${problems} problem(s).` : "No problems: no literal colours, every theme complete and readable.");
process.exit(problems ? 1 : 0);
