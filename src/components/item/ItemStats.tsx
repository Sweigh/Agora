/**
 * ItemStats - Interactive display panel for item properties with toggle filters
 */

import { Show } from "solid-js";
import type { ItemData, StatFilters } from "../../types";

interface ItemStatsProps {
  item: ItemData;
  statFilters?: StatFilters;
  onToggleStatFilter?: (field: keyof StatFilters) => void;
  onUpdateStatMin?: (field: keyof StatFilters, value: string) => void;
  onUpdateStatMax?: (field: keyof StatFilters, value: string) => void;
}

export function ItemStats(props: ItemStatsProps) {
  const item = () => props.item;

  // Helper for positive/negative coloring
  const getValueClass = (value: number | null) => {
    if (value === null) return '';
    return value >= 0 ? 'text-green-400' : 'text-red-400';
  };

  const formatValue = (value: number | null, prefix = '') => {
    if (value === null) return '';
    return `${value >= 0 ? prefix : ''}${value}%`;
  };

  // Handle scroll wheel for adjusting values
  const handleStatWheel = (e: WheelEvent, field: keyof StatFilters, baseValue: number | null, step?: number) => {
    if (!props.statFilters?.[field]?.enabled) return;
    e.preventDefault();
    const increment = step ?? 1;
    const delta = e.deltaY < 0 ? increment : -increment;
    const current = props.statFilters[field].min ?? baseValue ?? 0;
    // Round to avoid floating point drift
    const newValue = Math.round((Number(current) + delta) * 100) / 100;
    props.onUpdateStatMin?.(field, String(newValue));
  };

  // Interactive stat row component
  const StatRow = (rowProps: {
    label: string;
    value: number | null | string;
    field: keyof StatFilters;
    suffix?: string;
    valueClass?: string;
    step?: number;
  }) => {
    const filter = () => props.statFilters?.[rowProps.field];
    const isEnabled = () => filter()?.enabled ?? false;
    const displayValue = () => {
      if (rowProps.value === null) return '';
      return `${rowProps.value}${rowProps.suffix || ''}`;
    };

    return (
      <div class={`item-stats__row ${!isEnabled() ? 'item-stats__row--disabled' : ''}`}>
        <span class={`item-stats__label ${rowProps.valueClass || ''}`}>{rowProps.label}</span>
        <div class="item-stats__controls">
          <Show when={props.statFilters}>
            <input
              type="number"
              step={rowProps.step ?? 1}
              class="item-stats__input"
              placeholder={String(rowProps.value ?? '')}
              value={filter()?.min ?? ''}
              onInput={(e) => props.onUpdateStatMin?.(rowProps.field, e.currentTarget.value)}
              onWheel={(e) => handleStatWheel(e, rowProps.field, typeof rowProps.value === 'number' ? rowProps.value : null, rowProps.step)}
              disabled={!isEnabled()}
            />
            <label class="toggle-switch toggle-switch--small">
              <input
                type="checkbox"
                checked={isEnabled()}
                onChange={() => props.onToggleStatFilter?.(rowProps.field)}
              />
              <span class="toggle-slider"></span>
            </label>
          </Show>
          <Show when={!props.statFilters}>
            <span class={`item-stats__value ${rowProps.valueClass || ''}`}>{displayValue()}</span>
          </Show>
        </div>
      </div>
    );
  };

  return (
    <div class="item-stats">
      {/* Basic Stats */}
      <Show when={item().item_level}>
        <StatRow label="Item Level" value={item().item_level} field="item_level" />
      </Show>

      <Show when={item().quality}>
        <StatRow label="Quality" value={item().quality} field="quality" suffix="%" />
      </Show>

      {/* Defensive Stats */}
      <Show when={item().armour}>
        <StatRow label="Armour" value={item().armour} field="armour" />
      </Show>

      <Show when={item().energy_shield}>
        <StatRow label="Energy Shield" value={item().energy_shield} field="energy_shield" />
      </Show>

      <Show when={item().evasion}>
        <StatRow label="Evasion" value={item().evasion} field="evasion" />
      </Show>

      <Show when={item().spirit}>
        <StatRow label="Spirit" value={item().spirit} field="spirit" />
      </Show>

      <Show when={item().block}>
        <StatRow label="Block" value={item().block} field="block" suffix="%" />
      </Show>

      {/* Weapon Stats */}
      <Show when={item().physical_damage}>
        <div class={`item-stats__row ${!props.statFilters?.physical_dps?.enabled ? 'item-stats__row--disabled' : ''}`}>
          <span class="item-stats__label">Physical Damage</span>
          <div class="item-stats__controls">
            <Show when={props.statFilters}>
              <input
                type="number"
                class="item-stats__input"
                placeholder={(() => {
                  const phys = item().physical_damage;
                  const aps = item().attack_speed;
                  if (phys && aps) {
                    const avgPhys = (phys[0] + phys[1]) / 2;
                    return String(Math.round(avgPhys * aps));
                  }
                  return '';
                })()}
                value={props.statFilters?.physical_dps?.min ?? ''}
                onInput={(e) => props.onUpdateStatMin?.('physical_dps', e.currentTarget.value)}
                onWheel={(e) => handleStatWheel(e, 'physical_dps', (() => {
                  const phys = item().physical_damage;
                  const aps = item().attack_speed;
                  if (phys && aps) {
                    const avgPhys = (phys[0] + phys[1]) / 2;
                    return Math.round(avgPhys * aps);
                  }
                  return null;
                })())}
                disabled={!props.statFilters?.physical_dps?.enabled}
              />
              <label class="toggle-switch toggle-switch--small">
                <input
                  type="checkbox"
                  checked={props.statFilters?.physical_dps?.enabled ?? false}
                  onChange={() => props.onToggleStatFilter?.('physical_dps')}
                />
                <span class="toggle-slider"></span>
              </label>
            </Show>
            <Show when={!props.statFilters}>
              <span class="item-stats__value">{item().physical_damage![0]}-{item().physical_damage![1]}</span>
            </Show>
          </div>
        </div>
      </Show>

      <Show when={item().crit_chance}>
        <StatRow label="Critical Strike Chance" value={item().crit_chance} field="crit_chance" suffix="%" step={0.01} />
      </Show>

      <Show when={item().attack_speed}>
        <StatRow label="Attacks per Second" value={item().attack_speed} field="attack_speed" step={0.01} />
      </Show>

      <Show when={item().reload_time}>
        <div class="item-stats__row">
          <span class="item-stats__label">Reload Time</span>
          <span class="item-stats__value">{item().reload_time}s</span>
        </div>
      </Show>

      <Show when={item().granted_skill}>
        <div class="item-stats__row">
          <span class="item-stats__label">Grants Skill</span>
          <span class="item-stats__value item-stats__value--accent">{item().granted_skill}</span>
        </div>
      </Show>

      {/* Map/Waystone Stats */}
      <Show when={item().map_tier}>
        <StatRow
          label={item().is_poe2 ? 'Waystone Tier' : 'Map Tier'}
          value={item().map_tier}
          field="map_tier"
        />
      </Show>

      <Show when={item().area_level}>
        <StatRow label="Area Level" value={item().area_level} field="area_level" />
      </Show>

      {/* Waystone-specific Stats (no toggles - display only) */}
      <Show when={item().flag.waystones}>
        <Show when={item().waystone_drop_chance !== null}>
          <div class="item-stats__row">
            <span class="item-stats__label">Drop Chance</span>
            <span class={`item-stats__value ${getValueClass(item().waystone_drop_chance)}`}>
              {formatValue(item().waystone_drop_chance, '+')}
            </span>
          </div>
        </Show>

        <Show when={item().monster_pack_size !== null}>
          <div class="item-stats__row">
            <span class="item-stats__label">Pack Size</span>
            <span class={`item-stats__value ${getValueClass(item().monster_pack_size)}`}>
              {formatValue(item().monster_pack_size, '+')}
            </span>
          </div>
        </Show>

        <Show when={item().magic_monsters !== null}>
          <div class="item-stats__row">
            <span class="item-stats__label">Magic Monsters</span>
            <span class={`item-stats__value ${getValueClass(item().magic_monsters)}`}>
              {formatValue(item().magic_monsters, '+')}
            </span>
          </div>
        </Show>

        <Show when={item().rare_monsters !== null}>
          <div class="item-stats__row">
            <span class="item-stats__label">Rare Monsters</span>
            <span class={`item-stats__value ${getValueClass(item().rare_monsters)}`}>
              {formatValue(item().rare_monsters, '+')}
            </span>
          </div>
        </Show>

        <Show when={item().item_rarity_bonus !== null}>
          <div class="item-stats__row">
            <span class="item-stats__label">Item Rarity</span>
            <span class={`item-stats__value ${getValueClass(item().item_rarity_bonus)}`}>
              {formatValue(item().item_rarity_bonus, '+')}
            </span>
          </div>
        </Show>
      </Show>
    </div>
  );
}
