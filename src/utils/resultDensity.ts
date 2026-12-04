/**
 * How much each trade result card shows (the switch above the results):
 * - detailed: every listing's full mod list (tiers, roll ranges) open, to
 *   compare mods across listings without expanding each one;
 * - relaxed (default): the card as before, two lines, buttons beside the price;
 * - compact: one line per listing, to scan the columns for the best value.
 * Remembered in localStorage (a display preference, like the other agora.* keys),
 * separately for the Trade results and the Live feed (a stream to scan often
 * suits Compact while searched results are read closely).
 */

import { createSignal } from "solid-js";

export type ResultDensity = "detailed" | "relaxed" | "compact";

export const RESULT_DENSITIES: ResultDensity[] = ["detailed", "relaxed", "compact"];

/** Which list a choice belongs to */
export type DensityList = "trade" | "live";

const STORAGE_KEYS: Record<DensityList, string> = {
  trade: "agora.results.density",
  live: "agora.live.density",
};

function load(list: DensityList): ResultDensity {
  try {
    const v = localStorage.getItem(STORAGE_KEYS[list]);
    return RESULT_DENSITIES.includes(v as ResultDensity) ? (v as ResultDensity) : "relaxed";
  } catch {
    return "relaxed";
  }
}

const signals = {
  trade: createSignal<ResultDensity>(load("trade")),
  live: createSignal<ResultDensity>(load("live")),
};

export function resultDensity(list: DensityList = "trade"): ResultDensity {
  return signals[list][0]();
}

export function setResultDensity(d: ResultDensity, list: DensityList = "trade") {
  signals[list][1](d);
  try {
    localStorage.setItem(STORAGE_KEYS[list], d);
  } catch {
    // storage unavailable: the choice lasts for the session
  }
}
