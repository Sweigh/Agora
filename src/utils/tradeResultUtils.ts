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

/** Format price for compact display. Whole numbers from 1,000 ("1,075"): "1.1k"
 *  hid up to 50 of the unit (1,050 and 1,149 both read "1.1k") and disagreed
 *  with the price summary. "k" only from 100,000. */
export function formatPrice(price: number): string {
  if (price >= 100000) return `${Math.round(price / 1000).toLocaleString()}k`;
  if (price >= 1000) return Math.round(price).toLocaleString();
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

/** Get tier-colored badge class from a tier label like "P1", "S2", "P4", etc. */
export function getTierBadgeClass(tierLabel: string): string {
  // "P1", "S3", or a hybrid "P4 + P2": colour by the best (lowest) tier
  const nums = [...tierLabel.matchAll(/[PS](\d+)/g)].map(m => parseInt(m[1], 10));
  const num = nums.length > 0 ? Math.min(...nums) : NaN;
  if (num === 1) return 'tier-badge--t1';
  if (num === 2) return 'tier-badge--t2';
  return 'tier-badge--t3plus';
}

/** The item's rarity as a frame code (0 normal, 1 magic, 2 rare, 3 unique):
 *  from GGG's `rarity` text when present, else `frame_type`. Some bases (PoE2
 *  Runeforged) carry a frame value Agora doesn't know; their `rarity` is right.
 *  Gem / currency checks keep using `frame_type` (4 = gem, 5 = currency). */
export function itemFrame(item: TradeResultItem): number {
  // Gems, currency and divination cards: their own frames, whatever the rarity
  // field says (GGG may send none, or a generic one)
  if (item.frame_type === 4 || item.frame_type === 5 || item.frame_type === 6) return item.frame_type;
  switch (item.rarity?.toLowerCase()) {
    case 'normal': return 0;
    case 'magic': return 1;
    case 'rare': return 2;
    case 'unique': return 3;
    default: return item.frame_type;
  }
}

/** Get frame type CSS class for item name coloring: the game's colour of each
 *  frame (GGG frameType: 0 normal, 1 magic, 2 rare, 3 unique, 4 gem,
 *  5 currency, 6 divination card, 9 foil / relic unique) */
export function getFrameTypeClass(frameType: number): string {
  switch (frameType) {
    case 3: case 9: return 'trade-result-row__name--unique';
    case 2: return 'trade-result-row__name--rare';
    case 1: return 'trade-result-row__name--magic';
    case 4: return 'trade-result-row__name--gem';
    case 5: return 'trade-result-row__name--currency';
    case 6: return 'trade-result-row__name--divination';
    default: return 'trade-result-row__name--normal';
  }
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

// ---------------------------------------------------------------------------
// Result cards: a common-unit price (card facts and columns: utils/resultColumns.ts)
// ---------------------------------------------------------------------------

/** Trade API price currency ids → currency names in Agora's pricing data. */
/** A listing's price in its game's base currency (PoE2 exalted, PoE1 chaos), to
 *  compare listings priced in different currencies; null when it can't be. A
 *  price already in the base currency is its own value: `priceInBase` returns
 *  null for it (it's for showing an equivalent), and treating that as "unknown"
 *  dropped base-priced listings from the Live feed's Max price and Cheapest
 *  sort and from "beaten" (fixed Dec 11 2026). */
export function priceValueInBase(
  item: { price_amount?: number | null; price_currency?: string | null; is_poe2?: boolean },
  priceInBase?: (amount: number, currency: string) => { value: number; unit: string } | null,
): number | null {
  if (item.price_amount == null || !item.price_currency) return null;
  const cur = item.price_currency.toLowerCase();
  if (cur === (item.is_poe2 ? "exalted" : "chaos")) return item.price_amount;
  return priceInBase?.(item.price_amount, item.price_currency)?.value ?? null;
}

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
