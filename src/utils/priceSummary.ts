/**
 * The price summary above trade results: what the item is worth at a glance
 * (cheapest listing, typical price of the cheapest few, how many are listed).
 * Pure: results must be sorted cheapest first (the default; see isCheapestFirst).
 */

import type { TradeResultItem } from "../types";

/** How many of the cheapest listings the typical price is taken from */
export const SUMMARY_SAMPLE = 10;
/** Fewer listings than this: the price is a rough guess (easy to skew) */
export const FEW_LISTINGS = 5;

export interface Price {
  amount: number;
  /** Trade currency id ("exalted", "divine", "chaos") */
  currency: string;
}

export interface PriceSummary {
  cheapest: Price;
  /** Median of the cheapest `sample` listings; null with fewer than 3 or no common unit */
  typical: Price | null;
  /** Listings the typical price was taken from */
  sample: number;
}

/**
 * @param valueInBase a listing price in the game's base unit (PoE2 ex, PoE1 c)
 *   from the live rates; null when the rate is unknown. For the base currency
 *   itself it returns the amount.
 */
export function summarizePrices(
  results: TradeResultItem[],
  valueInBase: (amount: number, currency: string) => number | null,
  sampleSize = SUMMARY_SAMPLE,
): PriceSummary | null {
  const priced = results
    .filter((r) => r.price_amount != null && r.price_amount > 0 && !!r.price_currency)
    .slice(0, sampleSize)
    .map((r) => ({ amount: r.price_amount as number, currency: (r.price_currency as string).toLowerCase() }));
  if (priced.length === 0) return null;

  const cheapest = priced[0];
  const sample = priced.length;
  if (sample < 3) return { cheapest, typical: null, sample };

  // One currency: no conversion needed
  const currencies = new Set(priced.map((p) => p.currency));
  if (currencies.size === 1) {
    return { cheapest, typical: { amount: median(priced.map((p) => p.amount)), currency: cheapest.currency }, sample };
  }

  // Mixed: compare in the base unit, then say it in the currency most of them use
  const inBase = priced.map((p) => valueInBase(p.amount, p.currency));
  if (inBase.some((v) => v == null || !(v > 0))) return { cheapest, typical: null, sample };
  const mid = median(inBase as number[]);
  const unit = dominantCurrency(priced);
  const perUnit = valueInBase(1, unit);
  if (perUnit == null || !(perUnit > 0)) return { cheapest, typical: null, sample };
  return { cheapest, typical: { amount: mid / perUnit, currency: unit }, sample };
}

export function median(values: number[]): number {
  const v = [...values].sort((a, b) => a - b);
  const m = Math.floor(v.length / 2);
  return v.length % 2 ? v[m] : (v[m - 1] + v[m]) / 2;
}

/** The currency most listings use; on a tie, the one used more by the cheaper listings */
function dominantCurrency(priced: Price[]): string {
  const counts = new Map<string, number>();
  for (const p of priced) counts.set(p.currency, (counts.get(p.currency) ?? 0) + 1);
  let best = priced[0].currency;
  for (const p of priced) {
    if ((counts.get(p.currency) ?? 0) > (counts.get(best) ?? 0)) best = p.currency;
  }
  return best;
}

/** "12", "1.5", "0.25", "1,250": no trailing zeros */
export function formatSummaryAmount(v: number): string {
  if (v >= 100) return Math.round(v).toLocaleString();
  const fixed = v >= 10 ? v.toFixed(1) : v.toFixed(2);
  return fixed.replace(/\.?0+$/, "");
}

/** "just now", "2 min ago", "1 h ago" (age of a reused search) */
export function formatSearchAge(searchedAt: number, now: number): string {
  const secs = Math.max(0, Math.round(now - searchedAt));
  if (secs < 60) return "just now";
  const mins = Math.round(secs / 60);
  return mins < 60 ? `${mins} min ago` : `${Math.round(mins / 60)} h ago`;
}
