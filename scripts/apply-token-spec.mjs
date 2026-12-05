/**
 * Second step of migrating a view to the design tokens (after
 * scripts/migrate-to-tokens.mjs): apply the view's Modern rules and remove its
 * Classic dressing.
 *
 *   node scripts/apply-token-spec.mjs <spec.css> [--home=views.css] [--strip="sel1;sel2"]
 *
 * - Each rule of <spec.css> (plain selectors, token values) is merged into the
 *   base rule with the SAME selector in layout / components / views / market /
 *   settings / guides .css
 *   (declarations replaced or added, the rest kept). A selector with no base
 *   rule is appended to --home (default views.css).
 * - The spec's selectors, plus --strip, are removed from typography.css's font
 *   roles (only selectors whose spec rule sets a font) and, if they still
 *   existed, the Classic layers (theme-agora.css / theme-agora-light.css,
 *   deleted Dec 4 2026 when the last view was migrated). Only the selector is taken out of a grouped rule, so the
 *   other views in the group keep their look; an emptied rule is deleted.
 * Writes in place and prints what it did. Review with git diff.
 */

import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import postcss from "postcss";

const STYLES = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../src/styles");
const [specPath, ...flags] = process.argv.slice(2);
if (!specPath) {
  console.error('usage: node scripts/apply-token-spec.mjs <spec.css> [--home=views.css] [--strip="sel1;sel2"]');
  process.exit(1);
}
const flag = (name) => flags.find((f) => f.startsWith(`--${name}=`))?.slice(name.length + 3);
const HOME = flag("home") ?? "views.css";
const EXTRA = (flag("strip") ?? "").split(";").map((s) => s.trim()).filter(Boolean);

const norm = (s) => s.replace(/\s+/g, " ").replace(/\s*([>+~,])\s*/g, "$1").trim();
const load = (f) => postcss.parse(fs.readFileSync(path.join(STYLES, f), "utf8"), { from: f });
const save = (f, root) => fs.writeFileSync(path.join(STYLES, f), root.toString());
const log = [];

// 1. Merge into the base sheets
const BASE = ["layout.css", "components.css", "views.css", "market.css", "settings.css", "guides.css"];
if (!BASE.includes(HOME)) {
  console.error(`--home must be one of: ${BASE.join(", ")}`);
  process.exit(1);
}
const bases = Object.fromEntries(BASE.map((f) => [f, load(f)]));
const spec = postcss.parse(fs.readFileSync(specPath, "utf8"));
const specSelectors = [];
/** Spec selectors that set a font: only these leave typography.css's roles
    (a spec that only recolours an item name must not drop its Fontin) */
const fontSelectors = [];
spec.walkRules((r) => {
  const sel = norm(r.selector);
  specSelectors.push(...sel.split(","));
  if (r.nodes.some((d) => d.type === "decl" && /^(font-family|font-variant|font)$/.test(d.prop))) fontSelectors.push(...sel.split(","));
  let target = null;
  for (const f of BASE) bases[f].walkRules((b) => {
    if (b.parent.type === "atrule") return;
    if (norm(b.selector) === sel) target = { f, b };
  });
  if (target) {
    r.each((d) => {
      if (d.type !== "decl") return;
      const existing = target.b.nodes.filter((n) => n.type === "decl" && n.prop === d.prop);
      if (existing.length) {
        existing.slice(1).forEach((n) => n.remove());
        existing[0].value = d.value;
        existing[0].important = d.important;
      } else target.b.append(d.clone());
    });
    log.push(`merged   ${sel} -> ${target.f}`);
  } else {
    bases[HOME].append(r.clone({ raws: { before: "\n\n" } }));
    log.push(`added    ${sel} -> ${HOME}`);
  }
});
for (const f of BASE) save(f, bases[f]);

// 2. Strip from the Classic layers
const strip = new Set([...specSelectors, ...EXTRA].map(norm));
const stripTypography = new Set([...fontSelectors, ...EXTRA].map(norm));
const LIGHT = ':root[data-theme="agora-light"] ';
for (const f of ["theme-agora.css", "theme-agora-light.css", "typography.css"]) {
  if (!fs.existsSync(path.join(STYLES, f))) continue; // the Classic layers were deleted (Dec 4 2026)
  const root = load(f);
  root.walkRules((r) => {
    if (r.parent.type === "atrule" && /keyframes$/.test(r.parent.name)) return;
    const parts = r.selector.split(",").map((x) => x.trim());
    const keep = parts.filter((p) => {
      let s = norm(p);
      if (s.startsWith(norm(LIGHT))) s = s.slice(norm(LIGHT).length).trim();
      return !(f === "typography.css" ? stripTypography : strip).has(s);
    });
    if (keep.length === parts.length) return;
    log.push(`stripped ${parts.length - keep.length} selector(s) from ${f}: ${norm(r.selector).slice(0, 80)}`);
    if (keep.length === 0) {
      const parent = r.parent;
      r.remove();
      if (parent.type === "atrule" && parent.nodes.length === 0) parent.remove();
    } else r.selector = keep.join(",\n");
  });
  save(f, root);
}
console.log(log.join("\n"));
