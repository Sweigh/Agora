/**
 * ItemHeader - Complete item header with name, rarity, influences, and stats
 */

import { Show } from "solid-js";
import type { ItemData, StatFilters } from "../../types";
import { RarityChip } from "./RarityChip";
import { InfluenceChip } from "./InfluenceChip";
import { ItemStats } from "./ItemStats";

interface ItemHeaderProps {
  item: ItemData;
  mapCheckMode?: boolean;
  // Stat filter props
  statFilters?: StatFilters;
  onToggleStatFilter?: (field: keyof StatFilters) => void;
  onUpdateStatMin?: (field: keyof StatFilters, value: string) => void;
  onUpdateStatMax?: (field: keyof StatFilters, value: string) => void;
}

export function ItemHeader(props: ItemHeaderProps) {
  const item = () => props.item;

  const getRarityClass = (rarity: string): string => {
    switch (rarity.toLowerCase()) {
      case 'unique': return 'rarity-unique';
      case 'rare': return 'rarity-rare';
      case 'magic': return 'rarity-magic';
      case 'currency': return 'rarity-currency';
      case 'gem': return 'rarity-gem';
      default: return 'rarity-normal';
    }
  };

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
    <>
      {/* Normal header (hidden in mapcheck mode) */}
      <Show when={!props.mapCheckMode}>
        <div class="item-header">
          {/* Row 1: Rarity + Name + Influences on same line */}
          <div class="item-header__main-row">
            <RarityChip rarity={item().rarity} />
            <h2 class={`item-header__name ${getRarityClass(item().rarity)}`}>
              {item().name || item().type_line}
            </h2>
            <InfluenceChip flag={item().flag} />
          </div>
          {/* Row 2: Item Class - Base Type */}
          <Show when={item().item_class}>
            <p class="item-header__type-row">
              <span class="item-header__class">{item().item_class}</span>
              <Show when={item().name && item().type_line && item().type_line !== item().name}>
                <span class="item-header__separator"> - </span>
                <span class="item-header__base">{item().type_line}</span>
              </Show>
            </p>
          </Show>
        </div>

        <ItemStats
          item={item()}
          statFilters={props.statFilters}
          onToggleStatFilter={props.onToggleStatFilter}
          onUpdateStatMin={props.onUpdateStatMin}
          onUpdateStatMax={props.onUpdateStatMax}
        />
      </Show>

      {/* Mapcheck mode header */}
      <Show when={props.mapCheckMode}>
        <div class="item-header item-header--mapcheck">
          <div class="flex items-center gap-2 mb-2">
            <span class="text-poe-accent font-bold">Mapcheck:</span>
            <span class="text-poe-text">{item().name || item().type_line}</span>
            <Show when={item().map_tier}>
              <span class="text-poe-muted">(T{item().map_tier})</span>
            </Show>
          </div>

          {/* Waystone stats in compact form */}
          <Show when={item().flag.waystones}>
            <div class="flex flex-wrap gap-3 text-xs">
              <Show when={item().waystone_drop_chance !== null}>
                <span class={getValueClass(item().waystone_drop_chance)}>
                  Drop: {formatValue(item().waystone_drop_chance, '+')}
                </span>
              </Show>
              <Show when={item().monster_pack_size !== null}>
                <span class={getValueClass(item().monster_pack_size)}>
                  Pack: {formatValue(item().monster_pack_size, '+')}
                </span>
              </Show>
              <Show when={item().magic_monsters !== null}>
                <span class={getValueClass(item().magic_monsters)}>
                  Magic: {formatValue(item().magic_monsters, '+')}
                </span>
              </Show>
              <Show when={item().rare_monsters !== null}>
                <span class={getValueClass(item().rare_monsters)}>
                  Rare: {formatValue(item().rare_monsters, '+')}
                </span>
              </Show>
              <Show when={item().item_rarity_bonus !== null}>
                <span class={getValueClass(item().item_rarity_bonus)}>
                  Rarity: {formatValue(item().item_rarity_bonus, '+')}
                </span>
              </Show>
            </div>
          </Show>
        </div>
      </Show>
    </>
  );
}
