/**
 * Shared utility functions for trade result display.
 * Extracted from TradeResultRow and ItemPopup to avoid duplication.
 */

import type { TradeResultItem, ResultsSortMode } from "../types";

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

/** Extract quality from properties if available */
export function getQuality(item: TradeResultItem): number | null {
  if (!item.properties) return null;
  const qualityProp = item.properties.find(p => p.name === 'Quality');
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

/** Get frame type CSS class for item name coloring */
export function getFrameTypeClass(frameType: number): string {
  switch (frameType) {
    case 3: return 'trade-result-row__name--unique';
    case 2: return 'trade-result-row__name--rare';
    case 1: return 'trade-result-row__name--magic';
    default: return 'trade-result-row__name--normal';
  }
}

/** Sort trade results by the given mode */
export function sortTradeResults(results: TradeResultItem[], mode: ResultsSortMode): TradeResultItem[] {
  if (mode === 'default') return results;
  const sorted = [...results];
  switch (mode) {
    case 'price_asc':
      return sorted.sort((a, b) => (a.price_amount ?? Infinity) - (b.price_amount ?? Infinity));
    case 'price_desc':
      return sorted.sort((a, b) => (b.price_amount ?? -Infinity) - (a.price_amount ?? -Infinity));
    case 'listed_newest':
      return sorted.sort((a, b) => new Date(b.listed_time).getTime() - new Date(a.listed_time).getTime());
    case 'listed_oldest':
      return sorted.sort((a, b) => new Date(a.listed_time).getTime() - new Date(b.listed_time).getTime());
  }
  return sorted;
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
