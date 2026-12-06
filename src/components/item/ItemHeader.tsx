/**
 * ItemHeader - Item name, rarity, influences, class/base type, and display-only stats
 * Searchable stat filters are now rendered as chips in TradeView
 */

import { Show } from "solid-js";
import type { ItemData } from "../../types";
import { InfoTip } from "../InfoTip";
import { RarityChip } from "./RarityChip";
import { InfluenceChip } from "./InfluenceChip";

interface ItemHeaderProps {
  item: ItemData;
  mapCheckMode?: boolean;
  /** Lore behind an "i" by the name (TradeView: a unique's description, any
   *  item's flavour lines; user, Dec 5 2026) */
  lore?: string;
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
    return value >= 0 ? 'item-header__info-chip--positive' : 'item-header__info-chip--negative';
  };

  const formatValue = (value: number | null, prefix = '') => {
    if (value === null) return '';
    return `${value >= 0 ? prefix : ''}${value}%`;
  };

  // Check if there are any display-only stats to show
  const hasDisplayStats = () => {
    const i = item();
    return i.reload_time !== null ||
           i.granted_skill !== null ||
           ((i.flag.waystones || i.flag.map) && (
             i.waystone_drop_chance !== null ||
             i.monster_pack_size !== null ||
             i.magic_monsters !== null ||
             i.rare_monsters !== null ||
             i.item_rarity_bonus !== null ||
             i.item_quantity_bonus !== null
           ));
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
            <Show when={props.lore}>
              {(l) => <InfoTip label={`${item().name || item().type_line}: lore`} sections={[{ text: l() }]} />}
            </Show>
            <InfluenceChip flag={item().flag} />
          </div>
          {/* Row 2: Item Class - Base Type - Sockets */}
          <Show when={item().item_class}>
            <p class="item-header__type-row">
              <span class="item-header__class">{item().item_class}</span>
              <Show when={item().name && item().type_line && item().type_line !== item().name}>
                <span class="item-header__separator"> - </span>
                <span class="item-header__base">{item().type_line}</span>
              </Show>
              <Show when={item().sockets}>
                <span class="item-header__separator"> - </span>
                <span class="item-header__sockets">Sockets: {
                  ...item().sockets!.split('').map(ch => {
                    const upper = ch.toUpperCase();
                    if ('GRBW'.includes(upper)) return <span class={`item-header__socket item-header__socket--${upper.toLowerCase()}`}>{ch}</span>;
                    return ch;
                  })
                }</span>
              </Show>
            </p>
          </Show>

          {/* Row 3: Display-only stats (non-filterable) */}
          <Show when={hasDisplayStats()}>
            <div class="item-header__info-row">
              <Show when={item().reload_time !== null}>
                <span class="item-header__info-chip">
                  Reload: {item().reload_time}s
                </span>
              </Show>
              <Show when={item().granted_skill !== null}>
                <span class="item-header__info-chip item-header__info-chip--accent">
                  Skill: {item().granted_skill}
                </span>
              </Show>
              <Show when={item().flag.waystones || item().flag.map}>
                <Show when={item().waystone_drop_chance !== null}>
                  <span class={`item-header__info-chip ${getValueClass(item().waystone_drop_chance)}`}>
                    Drop: {formatValue(item().waystone_drop_chance, '+')}
                  </span>
                </Show>
                <Show when={item().monster_pack_size !== null}>
                  <span class={`item-header__info-chip ${getValueClass(item().monster_pack_size)}`}>
                    Pack: {formatValue(item().monster_pack_size, '+')}
                  </span>
                </Show>
                <Show when={item().magic_monsters !== null}>
                  <span class={`item-header__info-chip ${getValueClass(item().magic_monsters)}`}>
                    Magic: {formatValue(item().magic_monsters, '+')}
                  </span>
                </Show>
                <Show when={item().rare_monsters !== null}>
                  <span class={`item-header__info-chip ${getValueClass(item().rare_monsters)}`}>
                    Rare: {formatValue(item().rare_monsters, '+')}
                  </span>
                </Show>
                <Show when={item().item_rarity_bonus !== null}>
                  <span class={`item-header__info-chip ${getValueClass(item().item_rarity_bonus)}`}>
                    Rarity: {formatValue(item().item_rarity_bonus, '+')}
                  </span>
                </Show>
                <Show when={item().item_quantity_bonus !== null}>
                  <span class={`item-header__info-chip ${getValueClass(item().item_quantity_bonus)}`}>
                    Quant: {formatValue(item().item_quantity_bonus, '+')}
                  </span>
                </Show>
              </Show>
            </div>
          </Show>
        </div>
      </Show>

      {/* Mapcheck mode header */}
      <Show when={props.mapCheckMode}>
        <div class="item-header item-header--mapcheck">
          <div class="flex items-center gap-2 mb-2">
            <span class="text-poe-accent-text font-bold">Mapcheck:</span>
            <span class="text-poe-text">{item().name || item().type_line}</span>
            <Show when={item().map_tier}>
              <span class="text-poe-muted">(T{item().map_tier})</span>
            </Show>
          </div>

          {/* Waystone/Map stats in compact form */}
          <Show when={item().flag.waystones || item().flag.map}>
            <div class="flex flex-wrap gap-3 text-xs">
              <Show when={item().waystone_drop_chance !== null}>
                <span class={item().waystone_drop_chance! >= 0 ? 'text-green-400' : 'text-red-400'}>
                  Drop: {formatValue(item().waystone_drop_chance, '+')}
                </span>
              </Show>
              <Show when={item().monster_pack_size !== null}>
                <span class={item().monster_pack_size! >= 0 ? 'text-green-400' : 'text-red-400'}>
                  Pack: {formatValue(item().monster_pack_size, '+')}
                </span>
              </Show>
              <Show when={item().magic_monsters !== null}>
                <span class={item().magic_monsters! >= 0 ? 'text-green-400' : 'text-red-400'}>
                  Magic: {formatValue(item().magic_monsters, '+')}
                </span>
              </Show>
              <Show when={item().rare_monsters !== null}>
                <span class={item().rare_monsters! >= 0 ? 'text-green-400' : 'text-red-400'}>
                  Rare: {formatValue(item().rare_monsters, '+')}
                </span>
              </Show>
              <Show when={item().item_rarity_bonus !== null}>
                <span class={item().item_rarity_bonus! >= 0 ? 'text-green-400' : 'text-red-400'}>
                  Rarity: {formatValue(item().item_rarity_bonus, '+')}
                </span>
              </Show>
              <Show when={item().item_quantity_bonus !== null}>
                <span class={item().item_quantity_bonus! >= 0 ? 'text-green-400' : 'text-red-400'}>
                  Quant: {formatValue(item().item_quantity_bonus, '+')}
                </span>
              </Show>
            </div>
          </Show>
        </div>
      </Show>
    </>
  );
}
