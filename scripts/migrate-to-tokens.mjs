/**
 * First pass of migrating a view's CSS to the design tokens (styles/tokens.css).
 *
 *   node scripts/migrate-to-tokens.mjs "<selector regex>" [--files=components,views] [--write]
 *
 * For every rule in src/styles/{layout,components,views,market,settings,guides}.css
 * whose selector matches the regex, plain colour literals in single-colour
 * declarations are replaced by the token for their ROLE and level:
 * - text: neutral -> --text-1 / -2 / -3 by lightness; gold / bronze -> --accent-text
 * - background: dark neutral surfaces -> --surface-1 / -2 / -3; dark translucent
 *   wells -> --surface-sunk (--field for form controls); light washes ->
 *   --hover (states) / --surface-2; bronze tints on selected states -> --accent-soft
 * - borders / outlines: neutral and muted bronze -> --line / --line-strong; form
 *   outlines -> --field-line; gold on selected states -> --accent-line
 * - legacy theme variables (--color-text-*, --color-border*, --color-bg-*,
 *   --color-accent*) -> their token, in every matching rule (game / status
 *   rules included); the accent by what it paints (text, line, focus, fill)
 * Left alone (done by hand): gradients, shadows, anything with more than one
 * colour, and rules whose selector names a game or status meaning (rarity, tier,
 * fractured, corrupted, warnings ...): game colours stay as in game.
 * Without --write it prints what it would change.
 */

import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import postcss from "postcss";
import { parseColor, rgbToOklch, replaceColors } from "./colour.mjs";

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const [scopeArg, ...flags] = process.argv.slice(2);
/** --files=components,views limits the sheets (default: all view sheets) */
const filesFlag = flags.find((f) => f.startsWith("--files="));
const FILES = (filesFlag ? filesFlag.slice(8).split(",") : ["layout", "components", "views", "market", "settings", "guides"])
  .map((f) => `src/styles/${f}.css`);
if (!scopeArg) {
  console.error('usage: node scripts/migrate-to-tokens.mjs "<selector regex>" [--write]');
  process.exit(1);
}
const SCOPE = new RegExp(scopeArg);
const WRITE = flags.includes("--write");

/** Game / status meaning: colours stay as they are (and as in game) */
const MEANING =
  /rarity|unique|tier|\bt[123]\b|--t[123]|fractur|desecrat|craft|corrupt|mutat|foulborn|influen|pseudo|implicit|enchant|augment|rune|veiled|scourge|synth|eldritch|sanctif|mirror|good|warn|danger|error|fail|gone|beaten|deal|delta|rise|fall|up\b|down\b|success|ok\b|dot\b|dot--|status|connect|stopp|waiting|sock|gem|divin|signal|sell|buy|backdrop|scrim|liquid|magic|rare|normal|split|unid|kalandra|desec/;
const STATE = /:hover|:focus|:active|:checked|--active|--selected|--on\b|--open|--current|--starred|\[aria-(selected|pressed|checked|current)/;
const FIELD = /(^|[\s>+~,(])(input|select|textarea)\b|[-_](input|select|field|textarea)(?![\w-])/;

const goldFamily = (c) => c.C >= 0.06 && c.h >= 40 && c.h <= 100;

function textToken(c, a) {
  if (a < 0.5) return null;
  if (c.C < 0.06) {
    if (c.L >= 0.84) return "--text-1";
    if (c.L >= 0.72) return "--text-2";
    if (c.L >= 0.5) return "--text-3";
    return null; // dark text: it sits on a fill
  }
  if (goldFamily(c) && c.L >= 0.55 && c.L <= 0.93) return "--accent-text";
  return null;
}

function bgToken(c, a, ctx) {
  if (c.C < 0.06 && c.L < 0.4) {
    if (ctx.field) return "--field";
    if (ctx.floats) return "--surface-solid";
    if (a < 0.5) return "--surface-sunk";
    return c.L < 0.17 ? "--surface-1" : c.L < 0.25 ? "--surface-2" : "--surface-3";
  }
  if (c.C < 0.06 && c.L >= 0.82 && a < 0.5) return ctx.state ? "--hover" : "--surface-2";
  if (goldFamily(c) && a < 0.4) return ctx.state ? "--accent-soft" : null;
  return null;
}

function lineToken(c, a, ctx) {
  if (ctx.field && c.C < 0.06 && c.L >= 0.42 && a >= 0.8) return "--field-line";
  if (goldFamily(c) && ctx.state && (a >= 0.5 || c.L >= 0.6)) return "--accent-line";
  if (c.C < 0.09 || goldFamily(c)) return a < 0.5 || c.L < 0.36 ? "--line" : "--line-strong";
  return null;
}

const ROLE = (prop) =>
  /^(color|-webkit-text-fill-color|caret-color)$/.test(prop) ? textToken
    : /^background(-color)?$/.test(prop) ? bgToken
    : /^(border|outline)(-(top|right|bottom|left))?(-color)?$/.test(prop) ? lineToken
    : null;

/** Legacy theme variables -> tokens (same meaning). --color-bg-dark / -elevated
    depend on the element: a form field, a menu or form (opaque), or a surface. */
const POPOVER = /results|dropdown|menu|form\b|__form|popover|kbd|tooltip/;
function legacyVar(name, ctx, selector, prop) {
  // The accent family: by what it paints
  if (/^color-accent(-text|-bright|-light)?$/.test(name)) {
    if (/^(color|caret-color|-webkit-text-fill-color)$/.test(prop)) return "--accent-text";
    if (/^(border|outline)/.test(prop)) return /:focus/.test(selector) ? "--accent" : "--accent-line";
    if (/^background/.test(prop)) return "--accent";
    if (prop === "box-shadow") return "--accent";
    return null;
  }
  // A floating panel's background is opaque, whatever it was before
  if (/^color-bg-/.test(name) && /^background/.test(prop) && ctx.floats) return "--surface-solid";
  switch (name) {
    case "color-text-primary": return "--text-1";
    case "color-text-secondary": return "--text-2";
    case "color-text-muted": return "--text-3";
    case "color-border": case "color-border-dark": return "--line";
    case "color-border-light": return "--line-strong";
    case "color-border-input": return "--field-line";
    case "color-bg-hover": return "--hover";
    case "color-bg-active": return "--surface-3";
    case "color-bg-panel": return "--surface-1";
    case "color-bg-deepest": return "--surface-sunk";
    case "color-bg-dark": return ctx.field ? "--field" : "--surface-sunk";
    case "color-bg-elevated": return POPOVER.test(selector) || ctx.floats ? "--surface-solid" : "--surface-2";
    default: return null;
  }
}

const stats = new Map();
for (const rel of FILES) {
  const file = path.join(ROOT, rel);
  const root = postcss.parse(fs.readFileSync(file, "utf8"), { from: file });
  let changed = 0;
  root.walkRules((rule) => {
    if (!SCOPE.test(rule.selector)) return;
    // Fixed colours on purpose (the theme swatches): never tokens
    if (rule.nodes.some((x) => x.type === "comment" && x.text.trim() === "same in both themes")) return;
    if (rule.parent?.type === "atrule" && /keyframes$/.test(rule.parent.name)) return;
    // A panel that floats (absolute / fixed: popovers, pills over a track) must
    // be opaque, or what's under it shows through
    const floats = rule.nodes.some((n) => n.type === "decl" && n.prop === "position" && /absolute|fixed|sticky/.test(n.value));
    const ctx = { state: STATE.test(rule.selector), field: FIELD.test(rule.selector), floats };
    // Game / status rules: only their legacy variables are renamed (below)
    const literals = !MEANING.test(rule.selector);
    rule.walkDecls((d) => {
      // Legacy variables first (any colour declaration of the rule)
      const renamed = d.value.replace(/var\(--(color-(?:text|border|bg|accent)[a-z-]*)\)/g, (m, name) => {
        const token = legacyVar(name, ctx, rule.selector, d.prop.toLowerCase());
        if (!token) return m;
        const key = `${token.padEnd(16)} var(--${name})`;
        stats.set(key, (stats.get(key) ?? 0) + 1);
        changed++;
        return `var(${token})`;
      });
      if (renamed !== d.value && WRITE) d.value = renamed;
      const fn = literals ? ROLE(d.prop.toLowerCase()) : null;
      if (!fn || d.value.includes("gradient(") || d.value.includes("var(--color-") && !/#|rgb/.test(d.value)) return;
      const tokens = [];
      replaceColors(d.value, (t) => (tokens.push(t), t));
      if (tokens.length !== 1) return;
      const p = parseColor(tokens[0]);
      if (!p) return;
      const token = fn(rgbToOklch(p.rgb), p.a, ctx);
      if (!token) return;
      const value = replaceColors(d.value, () => `var(${token})`);
      const key = `${token.padEnd(16)} ${tokens[0].replace(/\s+/g, "")}`;
      stats.set(key, (stats.get(key) ?? 0) + 1);
      if (WRITE) d.value = value;
      changed++;
    });
  });
  if (WRITE && changed) fs.writeFileSync(file, root.toString());
  console.log(`${rel}: ${changed} declaration(s)${WRITE ? " rewritten" : ""}`);
}
for (const [k, n] of [...stats].sort()) console.log(String(n).padStart(4), k);
