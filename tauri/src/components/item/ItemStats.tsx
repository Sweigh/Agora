/**
 * ItemStats - Display panel for item properties
 */

import { Show } from "solid-js";
import type { ItemData } from "../../types";

interface ItemStatsProps {
  item: ItemData;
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

  return (
    <div class="item-stats">
      {/* Basic Stats */}
      <Show when={item().item_level}>
        <div class="stat-row">
          <span class="stat-row__label">Item Level</span>
          <span class="stat-row__value">{item().item_level}</span>
        </div>
      </Show>

      <Show when={item().quality}>
        <div class="stat-row">
          <span class="stat-row__label">Quality</span>
          <span class="stat-row__value">+{item().quality}%</span>
        </div>
      </Show>

      {/* Defensive Stats */}
      <Show when={item().armour}>
        <div class="stat-row">
          <span class="stat-row__label">Armour</span>
          <span class="stat-row__value">{item().armour}</span>
        </div>
      </Show>

      <Show when={item().energy_shield}>
        <div class="stat-row">
          <span class="stat-row__label">Energy Shield</span>
          <span class="stat-row__value">{item().energy_shield}</span>
        </div>
      </Show>

      <Show when={item().evasion}>
        <div class="stat-row">
          <span class="stat-row__label">Evasion</span>
          <span class="stat-row__value">{item().evasion}</span>
        </div>
      </Show>

      <Show when={item().spirit}>
        <div class="stat-row">
          <span class="stat-row__label">Spirit</span>
          <span class="stat-row__value">{item().spirit}</span>
        </div>
      </Show>

      <Show when={item().block}>
        <div class="stat-row">
          <span class="stat-row__label">Block</span>
          <span class="stat-row__value">{item().block}%</span>
        </div>
      </Show>

      {/* Weapon Stats */}
      <Show when={item().physical_damage}>
        <div class="stat-row">
          <span class="stat-row__label">Physical Damage</span>
          <span class="stat-row__value">{item().physical_damage![0]}-{item().physical_damage![1]}</span>
        </div>
      </Show>

      <Show when={item().crit_chance}>
        <div class="stat-row">
          <span class="stat-row__label">Critical Strike Chance</span>
          <span class="stat-row__value">{item().crit_chance}%</span>
        </div>
      </Show>

      <Show when={item().attack_speed}>
        <div class="stat-row">
          <span class="stat-row__label">Attacks per Second</span>
          <span class="stat-row__value">{item().attack_speed}</span>
        </div>
      </Show>

      <Show when={item().reload_time}>
        <div class="stat-row">
          <span class="stat-row__label">Reload Time</span>
          <span class="stat-row__value">{item().reload_time}s</span>
        </div>
      </Show>

      <Show when={item().granted_skill}>
        <div class="stat-row">
          <span class="stat-row__label">Grants Skill</span>
          <span class="stat-row__value stat-row__value--accent">{item().granted_skill}</span>
        </div>
      </Show>

      {/* Map/Waystone Stats */}
      <Show when={item().map_tier}>
        <div class="stat-row">
          <span class="stat-row__label">{item().is_poe2 ? 'Waystone' : 'Map'} Tier</span>
          <span class="stat-row__value">{item().map_tier}</span>
        </div>
      </Show>

      <Show when={item().area_level}>
        <div class="stat-row">
          <span class="stat-row__label">Area Level</span>
          <span class="stat-row__value">{item().area_level}</span>
        </div>
      </Show>

      {/* Waystone-specific Stats */}
      <Show when={item().flag.waystones}>
        <Show when={item().waystone_drop_chance !== null}>
          <div class="stat-row">
            <span class="stat-row__label">Drop Chance</span>
            <span class={`stat-row__value ${getValueClass(item().waystone_drop_chance)}`}>
              {formatValue(item().waystone_drop_chance, '+')}
            </span>
          </div>
        </Show>

        <Show when={item().monster_pack_size !== null}>
          <div class="stat-row">
            <span class="stat-row__label">Pack Size</span>
            <span class={`stat-row__value ${getValueClass(item().monster_pack_size)}`}>
              {formatValue(item().monster_pack_size, '+')}
            </span>
          </div>
        </Show>

        <Show when={item().magic_monsters !== null}>
          <div class="stat-row">
            <span class="stat-row__label">Magic Monsters</span>
            <span class={`stat-row__value ${getValueClass(item().magic_monsters)}`}>
              {formatValue(item().magic_monsters, '+')}
            </span>
          </div>
        </Show>

        <Show when={item().rare_monsters !== null}>
          <div class="stat-row">
            <span class="stat-row__label">Rare Monsters</span>
            <span class={`stat-row__value ${getValueClass(item().rare_monsters)}`}>
              {formatValue(item().rare_monsters, '+')}
            </span>
          </div>
        </Show>

        <Show when={item().item_rarity_bonus !== null}>
          <div class="stat-row">
            <span class="stat-row__label">Item Rarity</span>
            <span class={`stat-row__value ${getValueClass(item().item_rarity_bonus)}`}>
              {formatValue(item().item_rarity_bonus, '+')}
            </span>
          </div>
        </Show>
      </Show>
    </div>
  );
}
