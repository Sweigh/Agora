/**
 * PseudoModList - Displays calculated pseudo-mods (Total Life, Resistance, ES)
 */

import { Show } from "solid-js";
import type { PseudoStats, PseudoModFilters } from "../../types";
import type { PseudoField } from "../../context";

interface PseudoModListProps {
  pseudoStats: PseudoStats;
  filters: PseudoModFilters;
  onToggleFilter: (field: PseudoField) => void;
  onUpdateMin: (field: PseudoField, value: string) => void;
  onUpdateMax: (field: PseudoField, value: string) => void;
}

function PseudoModRow(props: {
  label: string;
  value: number;
  enabled: boolean;
  min: number | null;
  max: number | null;
  field: PseudoField;
  onToggle: () => void;
  onMinChange: (value: string) => void;
  onMaxChange: (value: string) => void;
}) {
  const handleWheel = (e: WheelEvent, onChange: (value: string) => void, currentValue: number | null) => {
    if (!props.enabled) return;
    e.preventDefault();
    const current = currentValue ?? props.value ?? 0;
    const delta = e.deltaY < 0 ? 1 : -1;
    const newVal = Math.min(9999, Math.max(-9999, Number(current) + delta));
    onChange(String(newVal));
  };

  return (
    <div
      class="mod-row"
      classList={{ 'mod-row--disabled': !props.enabled }}
    >
      <span class="tier-badge tier-badge--pseudo">Pseudo</span>
      <span class="mod-row__text">{props.label}</span>

      <div class="mod-row__inputs">
        <input
          type="number"
          class="mod-value-input"
          placeholder={Math.floor(props.value).toString()}
          value={props.min ?? ''}
          max={9999}
          min={-9999}
          onInput={(e) => props.onMinChange(e.currentTarget.value)}
          onWheel={(e) => handleWheel(e, props.onMinChange, props.min)}
          title={`Min ${props.label}`}
        />
        <span class="mod-row__inputs-separator">-</span>
        <input
          type="number"
          class="mod-value-input"
          placeholder=""
          value={props.max ?? ''}
          max={9999}
          min={-9999}
          onInput={(e) => props.onMaxChange(e.currentTarget.value)}
          onWheel={(e) => handleWheel(e, props.onMaxChange, props.max)}
          title={`Max ${props.label}`}
        />
      </div>

      <label class="toggle-switch">
        <input
          type="checkbox"
          checked={props.enabled}
          onChange={props.onToggle}
        />
        <span class="toggle-slider"></span>
      </label>
    </div>
  );
}

export function PseudoModList(props: PseudoModListProps) {
  return (
    <div class="mod-list">
      <div class="mod-list__header">
        <h3 class="mod-list__title">Pseudo Stats</h3>
      </div>

      <div class="mod-list__items">
        {/* Total Life */}
        <Show when={props.pseudoStats.total_life > 0}>
          <PseudoModRow
            label="Total Life"
            value={props.pseudoStats.total_life}
            enabled={props.filters.total_life_enabled}
            min={props.filters.total_life_min}
            max={props.filters.total_life_max}
            field="total_life"
            onToggle={() => props.onToggleFilter('total_life')}
            onMinChange={(v) => props.onUpdateMin('total_life', v)}
            onMaxChange={(v) => props.onUpdateMax('total_life', v)}
          />
        </Show>

        {/* Total Resistance */}
        <Show when={props.pseudoStats.total_resistance > 0}>
          <PseudoModRow
            label="Total Resistance"
            value={props.pseudoStats.total_resistance}
            enabled={props.filters.total_resistance_enabled}
            min={props.filters.total_resistance_min}
            max={props.filters.total_resistance_max}
            field="total_resistance"
            onToggle={() => props.onToggleFilter('total_resistance')}
            onMinChange={(v) => props.onUpdateMin('total_resistance', v)}
            onMaxChange={(v) => props.onUpdateMax('total_resistance', v)}
          />
        </Show>

        {/* Total Energy Shield */}
        <Show when={props.pseudoStats.total_energy_shield > 0}>
          <PseudoModRow
            label="Total Energy Shield"
            value={props.pseudoStats.total_energy_shield}
            enabled={props.filters.total_energy_shield_enabled}
            min={props.filters.total_energy_shield_min}
            max={props.filters.total_energy_shield_max}
            field="total_energy_shield"
            onToggle={() => props.onToggleFilter('total_energy_shield')}
            onMinChange={(v) => props.onUpdateMin('total_energy_shield', v)}
            onMaxChange={(v) => props.onUpdateMax('total_energy_shield', v)}
          />
        </Show>
      </div>
    </div>
  );
}
