/**
 * Shared utility functions for trade result display.
 * Extracted from TradeResultRow and ItemPopup to avoid duplication.
 */

import type { TradeResultItem } from "../types";

/** Map frame_type number to rarity text string for RarityChip */
export function frameTypeToRarity(frameType: number): string {
  switch (frameType) {
    case 0: return 'Normal';
    case 1: return 'Magic';
    case 2: return 'Rare';
    case 3: return 'Unique';
    case 4: return 'Gem';
    case 5: return 'Currency';
    case 6: return 'Divination Card';
    default: return 'Normal';
  }
}

/** Format price for compact display */
export function formatPrice(price: number): string {
  if (price >= 1000) return `${(price / 1000).toFixed(1)}k`;
  if (price >= 100) return price.toFixed(0);
  if (price >= 10) return price.toFixed(1);
  return price.toFixed(2);
}

/** Get currency abbreviation */
export function getCurrencyAbbrev(currency: string): string {
  const abbrevs: Record<string, string> = {
    'chaos': 'c',
    'divine': 'div',
    'exalted': 'ex',
    'mirror': 'mir',
    'vaal': 'vaal',
    'alchemy': 'alch',
    'regal': 'regal',
    'annulment': 'ann',
    'chance': 'chance',
  };
  return abbrevs[currency.toLowerCase()] || currency.slice(0, 4);
}

/** Format relative time for listing */
export function formatListedTime(time: string): string {
  try {
    const date = new Date(time);
    const now = new Date();
    const diffMs = now.getTime() - date.getTime();
    const diffMins = Math.floor(diffMs / 60000);
    const diffHours = Math.floor(diffMins / 60);
    const diffDays = Math.floor(diffHours / 24);

    if (diffMins < 1) return 'Just now';
    if (diffMins < 60) return `${diffMins}m ago`;
    if (diffHours < 24) return `${diffHours}h ago`;
    if (diffDays < 7) return `${diffDays}d ago`;
    return date.toLocaleDateString();
  } catch {
    return time;
  }
}

/** PoE2 trade API names carry markup: "[EnergyShield|Energy Shield]" -> "Energy Shield", "[Quality]" -> "Quality" */
export function stripMarkup(text: string): string {
  return text.replace(/\[(?:[^\]|]*\|)?([^\]]+)\]/g, '$1');
}

/** Extract quality from properties if available */
export function getQuality(item: TradeResultItem): number | null {
  if (!item.properties) return null;
  const qualityProp = item.properties.find(p => stripMarkup(p.name) === 'Quality');
  if (qualityProp && qualityProp.values.length > 0) {
    const val = qualityProp.values[0][0];
    const match = val.match(/\+?(\d+)/);
    return match ? parseInt(match[1], 10) : null;
  }
  return null;
}

/** Get mod badge CSS class from mod type string */
export function getModBadgeClass(modType: string): string {
  switch (modType) {
    case 'implicit': return 'tier-badge--implicit';
    case 'crafted': return 'tier-badge--crafted';
    case 'enchant': return 'tier-badge--enchant';
    case 'fractured': return 'tier-badge--fractured';
    case 'rune': return 'tier-badge--rune';
    case 'desecrated': return 'tier-badge--desecrated';
    case 'scourge': return 'tier-badge--scourge';
    default: return 'tier-badge--explicit';
  }
}

/** Get mod badge label text */
export function getModBadgeLabel(modType: string): string {
  switch (modType) {
    case 'implicit': return 'Imp';
    case 'crafted': return 'Craft';
    case 'enchant': return 'Ench';
    case 'fractured': return 'Frac';
    case 'rune': return 'Rune';
    case 'desecrated': return 'Desec';
    case 'scourge': return 'Scourge';
    default: return 'Exp';
  }
}

/** Get tier-colored badge class from a tier label like "P1", "S2", "P4", etc. */
export function getTierBadgeClass(tierLabel: string): string {
  // "P1", "S3", or a hybrid "P4 + P2": colour by the best (lowest) tier
  const nums = [...tierLabel.matchAll(/[PS](\d+)/g)].map(m => parseInt(m[1], 10));
  const num = nums.length > 0 ? Math.min(...nums) : NaN;
  if (num === 1) return 'tier-badge--t1';
  if (num === 2) return 'tier-badge--t2';
  return 'tier-badge--t3plus';
}

/** Get frame type CSS class for item name coloring */
export function getFrameTypeClass(frameType: number): string {
  switch (frameType) {
    case 3: return 'trade-result-row__name--unique';
    case 2: return 'trade-result-row__name--rare';
    case 1: return 'trade-result-row__name--magic';
    default: return 'trade-result-row__name--normal';
  }
}

/** Extract numeric property value by name (e.g., "Armour", "Evasion Rating") */
export function getPropertyValue(item: TradeResultItem, propName: string): number | null {
  if (!item.properties) return null;
  const prop = item.properties.find(p => p.name === propName);
  if (prop && prop.values.length > 0) {
    const val = prop.values[0][0];
    const match = val.match(/[\d.]+/);
    return match ? parseFloat(match[0]) : null;
  }
  return null;
}

/** Count mods on an item by type */
export function countMods(item: TradeResultItem, type: 'explicit' | 'implicit' | 'all'): number {
  if (type === 'explicit') return item.explicit_mods?.length ?? 0;
  if (type === 'implicit') return item.implicit_mods?.length ?? 0;
  return (
    (item.explicit_mods?.length ?? 0) +
    (item.implicit_mods?.length ?? 0) +
    (item.crafted_mods?.length ?? 0) +
    (item.enchant_mods?.length ?? 0) +
    (item.fractured_mods?.length ?? 0) +
    (item.rune_mods?.length ?? 0) +
    (item.desecrated_mods?.length ?? 0) +
    (item.scourge_mods?.length ?? 0)
  );
}

/** Format price for comparison table display */
export function formatPriceForCompare(item: TradeResultItem): string {
  if (item.price_amount === null) return '-';
  return `${formatPrice(item.price_amount)} ${getCurrencyAbbrev(item.price_currency!)}`;
}

// ---------------------------------------------------------------------------
// Result cards: key properties and a common-unit price
// ---------------------------------------------------------------------------

export interface KeyFact {
  label: string;
  value: string;
  title: string;
}

/** Average of every "a-b" range (or plain number) in a property value string. */
function rangeAvgSum(values: [string, number][]): number {
  let sum = 0;
  for (const [v] of values) {
    for (const part of v.split(",")) {
      const nums = part.match(/\d+(?:\.\d+)?/g)?.map(Number) ?? [];
      if (nums.length >= 2) sum += (nums[0] + nums[1]) / 2;
      else if (nums.length === 1) sum += nums[0];
    }
  }
  return sum;
}

/** The properties that decide a purchase, from the listing's own properties:
 *  defences / Spirit, weapon DPS (total + physical), quality, item level. */
export function keyFacts(item: TradeResultItem): KeyFact[] {
  const props = new Map<string, [string, number][]>();
  for (const p of item.properties ?? []) props.set(stripMarkup(p.name).toLowerCase(), p.values);
  const first = (name: string) => props.get(name)?.[0]?.[0];
  const facts: KeyFact[] = [];

  const aps = parseFloat(first("attacks per second") ?? "");
  if (Number.isFinite(aps) && aps > 0) {
    const phys = rangeAvgSum(props.get("physical damage") ?? []);
    const ele = rangeAvgSum(props.get("elemental damage") ?? []) + rangeAvgSum(props.get("fire damage") ?? [])
      + rangeAvgSum(props.get("cold damage") ?? []) + rangeAvgSum(props.get("lightning damage") ?? []);
    const chaos = rangeAvgSum(props.get("chaos damage") ?? []);
    const total = (phys + ele + chaos) * aps;
    if (total > 0) facts.push({ label: "DPS", value: String(Math.round(total)), title: "Total damage per second" });
    if (phys > 0) facts.push({ label: "pDPS", value: String(Math.round(phys * aps)), title: "Physical damage per second" });
    if (ele > 0) facts.push({ label: "eDPS", value: String(Math.round(ele * aps)), title: "Elemental damage per second" });
  }
  const defences: [string, string, string][] = [
    ["armour", "AR", "Armour"], ["evasion rating", "EV", "Evasion"], ["evasion", "EV", "Evasion"],
    ["energy shield", "ES", "Energy Shield"], ["ward", "Ward", "Ward"], ["runic ward", "Ward", "Runic Ward"],
    ["block chance", "Block", "Block chance"], ["chance to block", "Block", "Block chance"], ["spirit", "Spirit", "Spirit"],
  ];
  for (const [name, label, title] of defences) {
    const v = first(name);
    if (v && !facts.some(f => f.label === label)) facts.push({ label, value: v, title });
  }
  const q = getQuality(item);
  if (q) facts.push({ label: "Q", value: `${q}%`, title: "Quality" });
  if (item.ilvl) facts.push({ label: "iLvl", value: String(item.ilvl), title: "Item level" });
  return facts;
}

/** Trade API price currency ids → currency names in Agora's pricing data. */
export const CURRENCY_NAMES: Record<string, string> = {
  chaos: "Chaos Orb", divine: "Divine Orb", exalted: "Exalted Orb", mirror: "Mirror of Kalandra",
  alch: "Orb of Alchemy", alchemy: "Orb of Alchemy", annul: "Orb of Annulment", annulment: "Orb of Annulment",
  regal: "Regal Orb", vaal: "Vaal Orb", aug: "Orb of Augmentation", transmute: "Orb of Transmutation",
  chance: "Orb of Chance", fusing: "Orb of Fusing", jewellers: "Jeweller's Orb", chrome: "Chromatic Orb",
  alt: "Orb of Alteration", gcp: "Gemcutter's Prism", scour: "Orb of Scouring", blessed: "Blessed Orb",
  chisel: "Cartographer's Chisel", regret: "Orb of Regret",
};

/** "812", "32.4", "0.53" */
export function formatAmount(v: number): string {
  if (v >= 100) return Math.round(v).toLocaleString();
  if (v >= 10) return v.toFixed(1);
  return v.toFixed(2);
}
