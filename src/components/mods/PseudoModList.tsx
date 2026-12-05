/**
 * PseudoModList - Calculated pseudo totals (life, resistances, energy shield).
 *
 * Each row maps to one of GGG's server-computed pseudo stats; enabling a row sends
 * that pseudo.* stat id with the slider's minimum (see AppRefactored buildPseudoFilters).
 * The value shown/pre-filled is Agora's estimate using GGG's rules (pseudo_stats.rs).
 */

import { For, Show } from "solid-js";
import type { PseudoStats, PseudoKey, PseudoFilterState } from "../../types";
import { ModSlider } from "./ModSlider";
import { rowToggleHandlers } from "./rowToggle";

/** Row definitions: label text mirrors the trade site's pseudo filter text */
export const PSEUDO_ROWS: ReadonlyArray<{ key: PseudoKey; statId: string; label: (v: number) => string }> = [
  { key: 'total_life', statId: 'pseudo.pseudo_total_life', label: (v) => `+${formatValue(v)} total maximum Life` },
  { key: 'total_elemental_resistance', statId: 'pseudo.pseudo_total_elemental_resistance', label: (v) => `${signed(v)}% total Elemental Resistance` },
  { key: 'total_resistance', statId: 'pseudo.pseudo_total_resistance', label: (v) => `${signed(v)}% total Resistance` },
  { key: 'total_energy_shield', statId: 'pseudo.pseudo_total_energy_shield', label: (v) => `+${formatValue(v)} total maximum Energy Shield` },
];

function formatValue(v: number): string {
  return Number.isInteger(v) ? String(v) : v.toFixed(1);
}
function signed(v: number): string {
  return v >= 0 ? `+${formatValue(v)}` : formatValue(v);
}

/** Slider range for a pseudo total: 70%–100% of the item's value ("similar or better").
 *  Pseudo totals have no tier data, so this stands in for the modifier rows' tier range.
 *  The slider's value bubble stays editable for values outside the range. */
export function pseudoSliderRange(value: number): [number, number] {
  const scaled = Math.floor(value * 0.7);
  return value >= 0 ? [scaled, value] : [value, scaled];
}

interface PseudoModListProps {
  pseudoStats: PseudoStats;
  filters: Record<PseudoKey, PseudoFilterState>;
  onToggle: (key: PseudoKey) => void;
  onUpdateMin: (key: PseudoKey, value: string) => void;
}

export function PseudoModList(props: PseudoModListProps) {
  // Only rows the item actually contributes to (non-zero; resistances may be negative)
  const visibleRows = () => PSEUDO_ROWS.filter(r => (props.pseudoStats[r.key] ?? 0) !== 0);

  return (
    <Show when={visibleRows().length > 0}>
      <div class="mod-list">
        <div class="mod-list__header">
          <h3 class="mod-list__title">Pseudo Stats</h3>
        </div>

        <div class="mod-list__items">
          <For each={visibleRows()}>
            {(row) => {
              const value = () => props.pseudoStats[row.key];
              const state = () => props.filters[row.key];
              const range = () => pseudoSliderRange(value());
              // Click anywhere on the row toggles it, like modifier rows
              const rowClick = rowToggleHandlers(() => props.onToggle(row.key));
              // Same layout as modifier rows (ModRow/StatLine): slider when enabled
              // (min only), the range in brackets when disabled.
              return (
                <div
                  class="mod-row mod-row--clickable"
                  classList={{ 'mod-row--disabled': !state().enabled, 'mod-row--on': state().enabled }}
                  onMouseDown={rowClick.onMouseDown}
                  onClick={rowClick.onClick}
                >
                  <div class="mod-row__badges">
                    <span class="tier-badge tier-badge--pseudo">Pseudo</span>
                  </div>
                  <div class="mod-row__content">
                    <div class="mod-row__stat-line">
                      <span class="mod-row__text">{row.label(value())}</span>
                      <Show when={state().enabled}>
                        <div class="mod-row__slider-zone" onClick={(e) => e.stopPropagation()}>
                        <ModSlider
                          currentValue={state().min ?? value()}
                          originalValue={value()}
                          tierMin={range()[0]}
                          tierMax={range()[1]}
                          onValueChange={(v) => props.onUpdateMin(row.key, String(v))}
                        />
                        </div>
                      </Show>
                      <Show when={!state().enabled}>
                        <span class="mod-row__range">({formatValue(range()[0])}-{formatValue(range()[1])})</span>
                      </Show>
                    </div>
                  </div>
                  <label class="toggle-switch" onClick={(e) => e.stopPropagation()}>
                    <input
                      type="checkbox"
                      checked={state().enabled}
                      onChange={() => props.onToggle(row.key)}
                      aria-label={`Search ${row.label(value())}`}
                    />
                    <span class="toggle-slider"></span>
                  </label>
                </div>
              );
            }}
          </For>
        </div>
      </div>
    </Show>
  );
}
