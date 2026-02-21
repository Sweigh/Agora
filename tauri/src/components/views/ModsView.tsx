/**
 * ModsView - View for map/waystone mod checking
 * Shows minimal header with tier highlighting focus
 */

import { Show, For } from "solid-js";
import type { ItemData, ModHighlightTierType, ItemModifier } from "../../types";
import { ModHighlightTier } from "../../types";
import { TierBadge, getModTypeBadge } from "../mods";

interface ModsViewProps {
  item: ItemData | null;
  modTiers: Map<number, ModHighlightTierType>;
  onCycleTier: (index: number) => void;
  descriptiveAffixLabels?: boolean;
}

/** Get tier icon for display */
function getTierIcon(tier: ModHighlightTierType): string {
  switch (tier) {
    case ModHighlightTier.Good: return "✓";
    case ModHighlightTier.Warning: return "!";
    case ModHighlightTier.Dangerous: return "✗";
    default: return "";
  }
}

/** Get tier CSS class */
function getTierClass(tier: ModHighlightTierType): string {
  switch (tier) {
    case ModHighlightTier.Good: return "mod-row--good";
    case ModHighlightTier.Warning: return "mod-row--warning";
    case ModHighlightTier.Dangerous: return "mod-row--dangerous";
    default: return "";
  }
}

export function ModsView(props: ModsViewProps) {
  return (
    <div class="mods-view">
      {/* Empty State */}
      <Show when={!props.item}>
        <div class="mods-view__empty">
          <p class="mods-view__empty-title">No map/waystone loaded</p>
          <p class="mods-view__empty-hint">Press CTRL+X in PoE to check map mods</p>
        </div>
      </Show>

      {/* Map/Waystone Content */}
      <Show when={props.item}>
        {(item) => (
          <>
            {/* Minimal Header */}
            <div class="mods-view__header">
              <div class="mods-view__title-row">
                <span class="mods-view__label">Mapcheck:</span>
                <span class="mods-view__name">{item().name || item().type_line}</span>
                <Show when={item().map_tier}>
                  <span class="mods-view__tier">(T{item().map_tier})</span>
                </Show>
              </div>

              {/* Waystone Stats */}
              <Show when={item().flag.waystones}>
                <WaystoneStats item={item()} />
              </Show>
            </div>

            {/* Mod List with Tier Highlighting */}
            <div class="mods-view__mods">
              <div class="mod-list__header">
                <h3 class="mod-list__title">
                  Modifiers
                  <span class="mod-list__hint">(Click to cycle tier)</span>
                </h3>
              </div>

              <div class="mod-list__items">
                <For each={item().all_mods}>
                  {(mod, index) => (
                    <ModsViewRow
                      mod={mod}
                      index={index()}
                      tier={props.modTiers.get(index()) ?? ModHighlightTier.None}
                      onCycleTier={() => props.onCycleTier(index())}
                      descriptiveAffixLabels={props.descriptiveAffixLabels}
                    />
                  )}
                </For>
              </div>
            </div>
          </>
        )}
      </Show>
    </div>
  );
}

/** Waystone-specific stats display */
function WaystoneStats(props: { item: ItemData }) {
  const getStatClass = (value: number | null) => {
    if (value === null) return '';
    return value >= 0 ? 'mods-view__stat--positive' : 'mods-view__stat--negative';
  };

  const formatValue = (value: number | null) => {
    if (value === null) return '';
    return value >= 0 ? `+${value}%` : `${value}%`;
  };

  return (
    <div class="mods-view__stats">
      <Show when={props.item.waystone_drop_chance !== null}>
        <span class={`mods-view__stat ${getStatClass(props.item.waystone_drop_chance)}`}>
          Drop: {formatValue(props.item.waystone_drop_chance)}
        </span>
      </Show>
      <Show when={props.item.monster_pack_size !== null}>
        <span class={`mods-view__stat ${getStatClass(props.item.monster_pack_size)}`}>
          Pack: {formatValue(props.item.monster_pack_size)}
        </span>
      </Show>
      <Show when={props.item.magic_monsters !== null}>
        <span class={`mods-view__stat ${getStatClass(props.item.magic_monsters)}`}>
          Magic: {formatValue(props.item.magic_monsters)}
        </span>
      </Show>
      <Show when={props.item.rare_monsters !== null}>
        <span class={`mods-view__stat ${getStatClass(props.item.rare_monsters)}`}>
          Rare: {formatValue(props.item.rare_monsters)}
        </span>
      </Show>
      <Show when={props.item.item_rarity_bonus !== null}>
        <span class={`mods-view__stat ${getStatClass(props.item.item_rarity_bonus)}`}>
          Rarity: {formatValue(props.item.item_rarity_bonus)}
        </span>
      </Show>
    </div>
  );
}

/** Single mod row for mods view (always shows tier highlighting) */
interface ModsViewRowProps {
  mod: ItemModifier;
  index: number;
  tier: ModHighlightTierType;
  onCycleTier: () => void;
  descriptiveAffixLabels?: boolean;
}

function ModsViewRow(props: ModsViewRowProps) {
  const badge = () => getModTypeBadge(props.mod, props.descriptiveAffixLabels);

  return (
    <div
      class={`mod-row mod-row--clickable ${getTierClass(props.tier)}`}
      classList={{
        'mod-row--negative': props.mod.is_negative,
      }}
      onClick={props.onCycleTier}
      title="Click to cycle highlight tier"
    >
      {/* Tier Icon */}
      <Show when={props.tier !== ModHighlightTier.None}>
        <span class={`tier-icon tier-icon--${props.tier}`}>
          {getTierIcon(props.tier)}
        </span>
      </Show>

      {/* Mod Type Badge */}
      <TierBadge mod={props.mod} descriptive={props.descriptiveAffixLabels} />

      {/* Mod Text */}
      <span class="mod-row__text" classList={{ 'mod-row__text--negative': props.mod.is_negative }}>
        {props.mod.parsed_text || props.mod.raw_text}
      </span>
    </div>
  );
}
