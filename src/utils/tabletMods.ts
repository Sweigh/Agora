/**
 * PoE2 Precursor Tablet mods: labels, and matching a checked tablet's mod lines
 * to the known tablet mods (Mods view → Tablets).
 */

import type { TabletModEntry } from "../types";

/** RePoE spawn tag (without "tower_augment_") → the tablet's in-game base name */
export const TABLET_TYPE_LABELS: Record<string, string> = {
  abyss: "Abyss",
  breach: "Breach",
  delirium: "Delirium",
  expedition: "Expedition",
  ritual: "Ritual",
  incursion: "Temple",
  map_boss: "Overseer",
  generic: "Irradiated",
};

/** "map_boss" → "Overseer"; unknown future types get a readable name */
export function tabletTypeLabel(type: string): string {
  return TABLET_TYPE_LABELS[type]
    ?? type.split("_").map(w => w.charAt(0).toUpperCase() + w.slice(1)).join(" ");
}

/** CSS class carrying the mechanic's colour ("" = every tablet → "any") */
export function tabletTypeClass(group: string): string {
  return `tablet-type--${group === "" ? "any" : group.replace(/[^a-z0-9_]/g, "")}`;
}

/** Badge text: "Any tablet" for mods that roll on every tablet, else "Abyss Tablet" */
export function tabletBadge(m: TabletModEntry): string {
  return m.types.length === 0 ? "Any tablet" : m.types.map(t => `${tabletTypeLabel(t)} Tablet`).join(" / ");
}

/** The filter group a mod belongs to: "" = every tablet, else its (first) type */
export function tabletGroup(m: TabletModEntry): string {
  return m.types[0] ?? "";
}

/**
 * A tooltip line as the tablet list stores its wordings: numbers (and an
 * advanced copy's "(10-20)" roll range) → "#", sign before a number dropped,
 * whitespace collapsed, lowercase.
 */
export function normalizeTabletLine(line: string): string {
  return line
    .replace(/(-?\d+(?:\.\d+)?)\s*\(-?\d+(?:\.\d+)?\s*[-–—]\s*-?\d+(?:\.\d+)?\)/g, "$1")
    .replace(/\d+(?:\.\d+)?/g, "#")
    .replace(/[+-]#/g, "#")
    .replace(/\s+/g, " ")
    .trim()
    .toLowerCase();
}

/**
 * The known tablet mods a checked tablet's line can be. Usually one; two when
 * two mods read the same at some roll ("Map contains an additional Essence" is
 * a prefix and, rolled at 1, an Overseer suffix). The advanced copy's affix
 * name ("of Crystals") then decides.
 */
export function matchTabletLine(line: string, mods: TabletModEntry[], affixName?: string): TabletModEntry[] {
  const key = normalizeTabletLine(line);
  if (!key) return [];
  const hits = mods.filter(m => m.game_lines.some(parts => parts.some(p => normalizeTabletLine(p) === key)));
  if (hits.length > 1 && affixName) {
    const byName = hits.filter(m => m.name.toLowerCase() === affixName.toLowerCase());
    if (byName.length > 0) return byName;
  }
  return hits;
}

/**
 * Text in tablet names that a stash search must not match: base names
 * ("Abyss Tablet"), affix names ("of Schisms") and where they meet
 * ("Abyss Tablet of", "Azmeri's Abyss Tablet"); a magic tablet is named
 * "<prefix> <base> <suffix>".
 */
export function tabletNameTexts(mods: TabletModEntry[]): string[] {
  const types = new Set<string>(Object.keys(TABLET_TYPE_LABELS));
  for (const m of mods) for (const t of m.types) types.add(t);
  const bases = [...types].map(t => `${tabletTypeLabel(t)} Tablet`).concat("Precursor Tablet");
  const prefixes = [...new Set(mods.filter(m => m.affix === "prefix" && m.name).map(m => m.name))];
  const suffixes = [...new Set(mods.filter(m => m.affix === "suffix" && m.name).map(m => m.name))];
  const out: string[] = [];
  for (const b of bases) {
    out.push(`${b} of`);
    for (const p of prefixes) out.push(`${p} ${b}`);
  }
  out.push(...suffixes);
  return out;
}
