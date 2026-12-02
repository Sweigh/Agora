/**
 * Portfolio maths for the trade ledger (utils/market.ts LedgerEntry).
 *
 * Everything is in the game's base unit (PoE1 chaos, PoE2 Divine: poe.ninja's
 * primary), recorded per trade as `base_each`, so a later change in the
 * chaos/divine rate doesn't rewrite past profits. Average-cost method: a sale
 * realises (sell price − average cost) per unit; selling more than you hold
 * (e.g. coins you had before you started logging) realises nothing for the
 * extra units.
 */

import type { LedgerEntry } from "./market";

/** One CSV field: quoted when it holds a separator, quote or line break; a
 *  leading = + - @ is prefixed with ' so spreadsheets don't run it as a formula */
function csvField(v: string | number): string {
  let s = String(v);
  if (typeof v === "string" && /^[=+\-@\t\r]/.test(s)) s = `'${s}`;
  return /[",\r\n]/.test(s) ? `"${s.replace(/"/g, '""')}"` : s;
}

/** "2026-12-01 21:45" in local time (the time the player logged it in) */
function localStamp(secs: number): string {
  const d = new Date(secs * 1000);
  const p = (n: number) => String(n).padStart(2, "0");
  return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())} ${p(d.getHours())}:${p(d.getMinutes())}`;
}

/** The ledger as CSV (oldest first); `baseLabel` names the base-unit column */
export function ledgerCsv(entries: LedgerEntry[], baseLabel: string): string {
  const header = ["Date", "League", "Side", "Currency", "Quantity", "Price each", "Unit", "Total", `Price each (${baseLabel})`, `Total (${baseLabel})`, "Note"];
  const rows = [...entries]
    .sort((a, b) => a.time - b.time)
    .map((e) => [
      localStamp(e.time),
      e.league, e.side, e.currency, e.quantity, e.price, e.unit, e.price * e.quantity,
      Number(e.base_each.toPrecision(8)), Number((e.base_each * e.quantity).toPrecision(8)), e.note,
    ].map(csvField).join(","));
  return [header.map(csvField).join(","), ...rows].join("\r\n") + "\r\n";
}

export interface Holding {
  currency: string;
  /** Units held now */
  held: number;
  /** What the units held cost (base unit) */
  cost: number;
  /** Realised profit from sales (base unit) */
  realised: number;
  bought: number;
  sold: number;
  /** Units sold that were never logged as bought */
  unmatchedSold: number;
}

/** Holdings and realised profit after the given entries (any order) */
export function computeHoldings(entries: LedgerEntry[], until = Infinity): Map<string, Holding> {
  const sorted = entries.filter((e) => e.time <= until).sort((a, b) => a.time - b.time || a.id.localeCompare(b.id));
  const out = new Map<string, Holding>();
  for (const e of sorted) {
    if (!(e.quantity > 0) || !(e.base_each >= 0)) continue;
    const h = out.get(e.currency) ?? { currency: e.currency, held: 0, cost: 0, realised: 0, bought: 0, sold: 0, unmatchedSold: 0 };
    if (e.side === "buy") {
      h.held += e.quantity;
      h.cost += e.quantity * e.base_each;
      h.bought += e.quantity;
    } else {
      const matched = Math.min(e.quantity, h.held);
      const avg = h.held > 0 ? h.cost / h.held : 0;
      h.realised += matched * (e.base_each - avg);
      h.cost -= matched * avg;
      h.held -= matched;
      h.sold += e.quantity;
      h.unmatchedSold += e.quantity - matched;
      if (h.held < 1e-9) { h.held = 0; h.cost = 0; }
    }
    out.set(e.currency, h);
  }
  return out;
}

export interface PortfolioTotals {
  /** Current value of what's held (base unit); items without a price count 0 */
  value: number;
  cost: number;
  unrealised: number;
  realised: number;
  /** Held currencies without a current price */
  unpriced: string[];
}

export function totals(holdings: Map<string, Holding>, priceNow: (currency: string) => number | null): PortfolioTotals {
  let value = 0, cost = 0, realised = 0, pricedCost = 0;
  const unpriced: string[] = [];
  for (const h of holdings.values()) {
    realised += h.realised;
    cost += h.cost;
    if (h.held <= 0) continue;
    const p = priceNow(h.currency);
    if (p == null) { unpriced.push(h.currency); continue; }
    value += h.held * p;
    pricedCost += h.cost;
  }
  return { value, cost, unrealised: value - pricedCost, realised, unpriced };
}

export interface PortfolioPoint {
  time: number;
  /** Holdings value at that day's prices */
  value: number;
  /** Realised + unrealised profit at that day's prices */
  profit: number;
}

/**
 * Value and profit at the end of each day from the first trade to today.
 * `priceOn(currency, dayEndSecs)` = that day's price in the base unit (null =
 * unknown: the day uses the last known price, else the currency is left out).
 */
export function portfolioSeries(
  entries: LedgerEntry[],
  priceOn: (currency: string, dayEnd: number) => number | null,
  now = Math.floor(Date.now() / 1000),
): PortfolioPoint[] {
  if (entries.length === 0) return [];
  const first = Math.min(...entries.map((e) => e.time));
  const DAY = 86400;
  const lastKnown = new Map<string, number>();
  const points: PortfolioPoint[] = [];
  for (let dayEnd = Math.floor(first / DAY) * DAY + DAY - 1; ; dayEnd += DAY) {
    const t = Math.min(dayEnd, now);
    const holdings = computeHoldings(entries, t);
    let value = 0, pricedCost = 0, realised = 0;
    for (const h of holdings.values()) {
      realised += h.realised;
      if (h.held <= 0) continue;
      const p = priceOn(h.currency, t) ?? lastKnown.get(h.currency) ?? null;
      if (p == null) continue;
      lastKnown.set(h.currency, p);
      value += h.held * p;
      pricedCost += h.cost;
    }
    points.push({ time: t, value, profit: realised + value - pricedCost });
    if (dayEnd >= now) break;
  }
  return points;
}
