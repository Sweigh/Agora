/**
 * How much each trade result card shows (the switch above the results):
 * - detailed: every listing's full mod list (tiers, roll ranges) open, to
 *   compare mods across listings without expanding each one;
 * - relaxed (default): the card as before, two lines, buttons beside the price;
 * - compact: one line per listing, to scan the columns for the best value.
 * Remembered in localStorage (a display preference, like the other agora.* keys).
 */

import { createSignal } from "solid-js";

export type ResultDensity = "detailed" | "relaxed" | "compact";

export const RESULT_DENSITIES: ResultDensity[] = ["detailed", "relaxed", "compact"];

const STORAGE_KEY = "agora.results.density";

function load(): ResultDensity {
  try {
    const v = localStorage.getItem(STORAGE_KEY);
    return RESULT_DENSITIES.includes(v as ResultDensity) ? (v as ResultDensity) : "relaxed";
  } catch {
    return "relaxed";
  }
}

const [density, setDensitySignal] = createSignal<ResultDensity>(load());

export const resultDensity = density;

export function setResultDensity(d: ResultDensity) {
  setDensitySignal(d);
  try {
    localStorage.setItem(STORAGE_KEY, d);
  } catch {
    // storage unavailable: the choice lasts for the session
  }
}
