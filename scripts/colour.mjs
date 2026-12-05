/**
 * Colour helpers for Agora's style scripts (check-colours.mjs,
 * migrate-to-tokens.mjs): sRGB <-> OKLCH, WCAG contrast, and finding colour
 * literals inside CSS values. (Moved here from the Agora Light PostCSS
 * derivation when it was removed, Dec 4 2026.)
 */

const toLinear = (c) => (c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4);
const fromLinear = (c) => (c <= 0.0031308 ? 12.92 * c : 1.055 * c ** (1 / 2.4) - 0.055);

/** [r, g, b] 0-255 -> { L, C, h } */
export function rgbToOklch([r, g, b]) {
  const [lr, lg, lb] = [r, g, b].map((v) => toLinear(v / 255));
  const l = Math.cbrt(0.4122214708 * lr + 0.5363325363 * lg + 0.0514459929 * lb);
  const m = Math.cbrt(0.2119034982 * lr + 0.6806995451 * lg + 0.1073969566 * lb);
  const s = Math.cbrt(0.0883024619 * lr + 0.2817188376 * lg + 0.6299787005 * lb);
  const L = 0.2104542553 * l + 0.793617785 * m - 0.0040720468 * s;
  const a = 1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s;
  const bb = 0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s;
  const C = Math.hypot(a, bb);
  const h = ((Math.atan2(bb, a) * 180) / Math.PI + 360) % 360;
  return { L, C, h };
}

/** { L, C, h } -> linear [r, g, b] (may be out of gamut) */
function oklchToLinear({ L, C, h }) {
  const a = C * Math.cos((h * Math.PI) / 180);
  const b = C * Math.sin((h * Math.PI) / 180);
  const l = (L + 0.3963377774 * a + 0.2158037573 * b) ** 3;
  const m = (L - 0.1055613458 * a - 0.0638541728 * b) ** 3;
  const s = (L - 0.0894841775 * a - 1.291485548 * b) ** 3;
  return [
    4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s,
    -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s,
    -0.0041960863 * l - 0.7034186147 * m + 1.707614701 * s,
  ];
}

/** { L, C, h } -> [r, g, b] 0-255, chroma reduced until it fits sRGB */
export function oklchToRgb(c) {
  let C = c.C;
  for (let i = 0; i < 40; i++) {
    const lin = oklchToLinear({ ...c, C });
    if (lin.every((v) => v >= -0.0005 && v <= 1.0005)) {
      return lin.map((v) => Math.round(fromLinear(Math.min(1, Math.max(0, v))) * 255));
    }
    C *= 0.92;
  }
  return oklchToLinear({ ...c, C: 0 }).map((v) => Math.round(fromLinear(Math.min(1, Math.max(0, v))) * 255));
}

export function luminance([r, g, b]) {
  const [lr, lg, lb] = [r, g, b].map((v) => toLinear(v / 255));
  return 0.2126 * lr + 0.7152 * lg + 0.0722 * lb;
}

export function contrast(a, b) {
  const [x, y] = [luminance(a), luminance(b)].sort((p, q) => q - p);
  return (x + 0.05) / (y + 0.05);
}

const clamp = (v, lo, hi) => Math.min(hi, Math.max(lo, v));

/* =========================================================================
   Parsing colour tokens inside declaration values
   ========================================================================= */

/** Parses "#abc", "#aabbccdd", "rgb(1, 2, 3)", "rgba(1 2 3 / 0.5)". Channels that
    aren't numbers (var()) make the token untouchable: returns null. The legacy
    --opacity-text / --opacity-background are always 1 (CLAUDE.md), so an alpha
    reading them counts as its number (calc(0.6 * var(--opacity-background)) = 0.6). */
export function parseColor(token) {
  if (token[0] === "#") {
    let hex = token.slice(1);
    if (hex.length === 3 || hex.length === 4) hex = [...hex].map((ch) => ch + ch).join("");
    if (hex.length !== 6 && hex.length !== 8) return null;
    const n = (i) => parseInt(hex.slice(i, i + 2), 16);
    return { rgb: [n(0), n(2), n(4)], a: hex.length === 8 ? n(6) / 255 : 1, hex: true };
  }
  const inner = token.slice(token.indexOf("(") + 1, -1).trim();
  // Split on top-level commas / slash / whitespace
  const parts = [];
  let depth = 0;
  let cur = "";
  for (const ch of inner) {
    if (ch === "(") depth++;
    if (ch === ")") depth--;
    if (depth === 0 && (ch === "," || ch === "/" || /\s/.test(ch))) {
      if (cur.trim()) parts.push(cur.trim());
      cur = "";
      continue;
    }
    cur += ch;
  }
  if (cur.trim()) parts.push(cur.trim());
  if (parts.length < 3) return null;
  const chan = (p) => {
    if (/^-?[\d.]+%$/.test(p)) return (parseFloat(p) / 100) * 255;
    if (/^-?[\d.]+$/.test(p)) return parseFloat(p);
    return null;
  };
  const rgb = parts.slice(0, 3).map(chan);
  if (rgb.some((v) => v === null)) return null;
  let a = 1;
  if (parts[3] !== undefined) {
    const p = parts[3];
    if (/^[\d.]+%$/.test(p)) a = parseFloat(p) / 100;
    else if (/^[\d.]+$/.test(p)) a = parseFloat(p);
    else if (p.includes("--opacity-")) {
      const num = p.match(/[\d.]+/);
      a = num ? parseFloat(num[0]) : 1;
    } else return null;
  }
  return { rgb: rgb.map((v) => clamp(Math.round(v), 0, 255)), a: clamp(a, 0, 1), hex: false };
}

const toHex = (rgb) => "#" + rgb.map((v) => v.toString(16).padStart(2, "0")).join("");

export function formatColor(rgb, a) {
  const alpha = Math.round(a * 1000) / 1000;
  if (alpha >= 1) return toHex(rgb);
  return `rgba(${rgb.join(", ")}, ${alpha})`;
}

/** Calls fn(token) for every colour token outside url(...); returns the new value. */
export function replaceColors(value, fn) {
  let out = "";
  let i = 0;
  while (i < value.length) {
    // Skip url(...) wholesale (it can contain "#" in SVG references)
    if (value.startsWith("url(", i)) {
      const end = matchParen(value, i + 3);
      out += value.slice(i, end + 1);
      i = end + 1;
      continue;
    }
    const hex = /^#[0-9a-fA-F]{3,8}\b/.exec(value.slice(i));
    if (hex && (i === 0 || !/[\w-]/.test(value[i - 1]))) {
      out += fn(hex[0]);
      i += hex[0].length;
      continue;
    }
    const fnm = /^rgba?\(/i.exec(value.slice(i));
    if (fnm && (i === 0 || !/[\w-]/.test(value[i - 1]))) {
      const end = matchParen(value, i + fnm[0].length - 1);
      out += fn(value.slice(i, end + 1));
      i = end + 1;
      continue;
    }
    out += value[i];
    i++;
  }
  return out;
}

function matchParen(s, open) {
  let depth = 0;
  for (let j = open; j < s.length; j++) {
    if (s[j] === "(") depth++;
    else if (s[j] === ")" && --depth === 0) return j;
  }
  return s.length - 1;
}
