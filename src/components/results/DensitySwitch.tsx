/**
 * DensitySwitch - three icon buttons above the trade results: Detailed /
 * Relaxed / Compact (utils/resultDensity.ts). A radio group: arrow keys move
 * between the choices, the chosen one is the tab stop.
 */

import { For } from "solid-js";
import type { JSX } from "solid-js";
import { RESULT_DENSITIES, resultDensity, setResultDensity, type DensityList, type ResultDensity } from "../../utils/resultDensity";

const LABELS: Record<ResultDensity, { name: string; tip: string }> = {
  detailed: { name: "Detailed", tip: "Detailed: every listing's mods, tiers and roll ranges, open for comparing" },
  relaxed: { name: "Relaxed", tip: "Relaxed: two lines per listing (default)" },
  compact: { name: "Compact", tip: "Compact: one line per listing, to scan the columns" },
};

/** 16 px line icons in currentColor: more lines = more listings on screen */
const ICONS: Record<ResultDensity, () => JSX.Element> = {
  // A row with indented detail lines under it, twice
  detailed: () => (
    <svg viewBox="0 0 16 16" width="16" height="16" aria-hidden="true">
      <rect x="1" y="1.5" width="14" height="2" rx="0.5" fill="currentColor" />
      <rect x="4" y="5" width="11" height="1.2" rx="0.4" fill="currentColor" opacity="0.75" />
      <rect x="4" y="7.2" width="9" height="1.2" rx="0.4" fill="currentColor" opacity="0.75" />
      <rect x="1" y="10" width="14" height="2" rx="0.5" fill="currentColor" />
      <rect x="4" y="13.5" width="11" height="1.2" rx="0.4" fill="currentColor" opacity="0.75" />
    </svg>
  ),
  // Three well-spaced rows
  relaxed: () => (
    <svg viewBox="0 0 16 16" width="16" height="16" aria-hidden="true">
      <rect x="1" y="1.5" width="14" height="3" rx="0.8" fill="currentColor" />
      <rect x="1" y="6.5" width="14" height="3" rx="0.8" fill="currentColor" />
      <rect x="1" y="11.5" width="14" height="3" rx="0.8" fill="currentColor" />
    </svg>
  ),
  // Five tight rows
  compact: () => (
    <svg viewBox="0 0 16 16" width="16" height="16" aria-hidden="true">
      <rect x="1" y="1.5" width="14" height="1.6" rx="0.4" fill="currentColor" />
      <rect x="1" y="4.4" width="14" height="1.6" rx="0.4" fill="currentColor" />
      <rect x="1" y="7.3" width="14" height="1.6" rx="0.4" fill="currentColor" />
      <rect x="1" y="10.2" width="14" height="1.6" rx="0.4" fill="currentColor" />
      <rect x="1" y="13.1" width="14" height="1.6" rx="0.4" fill="currentColor" />
    </svg>
  ),
};

/** `list`: whose choice it is (Trade results by default, or the Live feed) */
export function DensitySwitch(props: { list?: DensityList; /** data-guide id for the guides */ guide?: string }) {
  const list = () => props.list ?? "trade";
  const current = () => resultDensity(list());
  const choose = (d: ResultDensity) => setResultDensity(d, list());
  const move = (e: KeyboardEvent, from: ResultDensity) => {
    const i = RESULT_DENSITIES.indexOf(from);
    const step = e.key === "ArrowRight" || e.key === "ArrowDown" ? 1 : e.key === "ArrowLeft" || e.key === "ArrowUp" ? -1 : 0;
    if (!step) return;
    e.preventDefault();
    const next = RESULT_DENSITIES[(i + step + RESULT_DENSITIES.length) % RESULT_DENSITIES.length];
    choose(next);
    (e.currentTarget as HTMLElement).parentElement?.querySelector<HTMLElement>(`[data-density="${next}"]`)?.focus();
  };
  return (
    <div class="density-switch" role="radiogroup" aria-label="Listing detail" data-guide={props.guide}>
      <For each={RESULT_DENSITIES}>
        {(d) => (
          <button
            type="button"
            role="radio"
            class="density-switch__btn"
            classList={{ "density-switch__btn--on": current() === d }}
            data-density={d}
            aria-checked={current() === d}
            aria-label={LABELS[d].name}
            data-tip={LABELS[d].tip}
            tabIndex={current() === d ? 0 : -1}
            onClick={() => choose(d)}
            onKeyDown={(e) => move(e, d)}
          >
            {ICONS[d]()}
          </button>
        )}
      </For>
    </div>
  );
}
