/**
 * Listing availability, shared by every place a listing card shows (Trade tab,
 * Compare tab, Live feed): whether a re-check (Refresh on a card, the Live
 * feed's background check) or a purchase attempt found it still listed or gone.
 *
 * How a check works (backend `refresh_listings`): the listing is fetched again
 * by its id. GGG answers `null` in its slot once it is sold or delisted
 * (verified Dec 1 2026), and otherwise returns the current listing, so a
 * repriced listing shows its new price.
 */

import { createRoot, createSignal } from "solid-js";
import { invoke } from "@tauri-apps/api/core";
import type { TradeResultItem } from "../types";

export type ListingState = "checking" | "available" | "gone" | "error";

export interface ListingStatus {
  state: ListingState;
  /** When it was last checked (ms since epoch) */
  at: number;
  /** The price the card showed before a check found a different one */
  was?: { amount: number | null; currency: string | null } | null;
  /** What found it gone: a re-check or a purchase attempt */
  via?: "check" | "purchase";
  /** Why the last check failed (state "error") */
  message?: string;
}

/** Listings remembered (oldest checks dropped first) */
const MAX_TRACKED = 2000;

const store = createRoot(() => createSignal<Map<string, ListingStatus>>(new Map()));

/** A listing's availability, or undefined if it was never checked (reactive) */
export const listingStatus = (id: string): ListingStatus | undefined => store[0]().get(id);

export const isListingGone = (id: string) => listingStatus(id)?.state === "gone";

function update(entries: [string, ListingStatus][]) {
  if (entries.length === 0) return;
  store[1]((prev) => {
    const next = new Map(prev);
    for (const [id, s] of entries) {
      next.delete(id); // re-insert: the Map's order is the order of last update
      next.set(id, s);
    }
    while (next.size > MAX_TRACKED) {
      const oldest = next.keys().next().value;
      if (oldest === undefined) break;
      next.delete(oldest);
    }
    return next;
  });
}

/** A purchase attempt found the listing gone (its fetch came back null) */
export function markListingGone(id: string, via: "check" | "purchase" = "purchase") {
  update([[id, { ...listingStatus(id), state: "gone", at: Date.now(), via }]]);
}

/** Listings that just arrived fresh (a live search announced them again, e.g.
 *  relisted): any earlier "gone" no longer applies */
export function forgetListingStatus(ids: string[]) {
  const known = ids.filter((id) => store[0]().has(id));
  if (known.length === 0) return;
  store[1]((prev) => {
    const next = new Map(prev);
    for (const id of known) next.delete(id);
    return next;
  });
}

interface ListingRefresh {
  items: TradeResultItem[];
  gone: string[];
}

/** Which search the listings belong to (the backend fetches them for it) */
export interface RefreshTarget {
  isPoe2: boolean;
  /** Trade tab: the search's query id */
  queryId?: string | null;
  /** Live feed: the live search (its session, so the hideout token comes back) */
  liveSearchId?: string | null;
}

const samePrice = (a: TradeResultItem, b: TradeResultItem) =>
  a.price_amount === b.price_amount && a.price_currency === b.price_currency;

/**
 * Re-check up to 10 listings of one search. Returns fresh copies of those still
 * listed (the caller swaps them into its list: new price, new hideout token).
 * `background`: the Live feed's automatic check: idle-only priority in the
 * backend, and no "checking" / error state on the cards.
 */
export async function refreshListings(
  items: TradeResultItem[],
  target: RefreshTarget,
  opts: { background?: boolean } = {},
): Promise<TradeResultItem[]> {
  const batch = items.slice(0, 10);
  if (batch.length === 0) return [];
  const ids = batch.map((i) => i.id);
  const before = new Map(ids.map((id) => [id, listingStatus(id)]));
  if (!opts.background) {
    update(ids.map((id) => [id, { ...before.get(id), state: "checking", at: before.get(id)?.at ?? Date.now() }]));
  }
  try {
    const r = await invoke<ListingRefresh>("refresh_listings", {
      ids,
      isPoe2: target.isPoe2,
      queryId: target.queryId ?? null,
      liveSearchId: target.liveSearchId ?? null,
      background: !!opts.background,
    });
    const now = Date.now();
    const old = new Map(batch.map((i) => [i.id, i]));
    const entries: [string, ListingStatus][] = [];
    for (const fresh of r.items) {
      const prev = old.get(fresh.id);
      const changed = !!prev && !samePrice(prev, fresh);
      // Keep the first price seen ("was") across several reprices
      const was = changed
        ? before.get(fresh.id)?.was ?? { amount: prev!.price_amount, currency: prev!.price_currency }
        : before.get(fresh.id)?.was ?? null;
      entries.push([fresh.id, { state: "available", at: now, was }]);
    }
    for (const id of r.gone) entries.push([id, { ...before.get(id), state: "gone", at: now, via: "check" }]);
    // Neither returned nor gone (not expected): back to what it was
    const answered = new Set(entries.map(([id]) => id));
    for (const id of ids) {
      if (answered.has(id)) continue;
      const b = before.get(id);
      if (b) entries.push([id, b]);
    }
    update(entries);
    return r.items;
  } catch (e) {
    if (!opts.background) {
      const now = Date.now();
      update(
        ids.map((id) => {
          const b = before.get(id);
          // A listing known to be gone stays gone
          return [id, b?.state === "gone" ? b : { ...b, state: "error", at: b?.at ?? now, message: String(e) }];
        }),
      );
    }
    throw e;
  }
}
