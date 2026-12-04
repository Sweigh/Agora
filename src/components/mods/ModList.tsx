/**
 * ModList - Container for all item modifiers
 */

import { For, Show } from "solid-js";
import type { ItemModifier, ModHighlightTierType } from "../../types";
import { pressable } from "../../utils/a11y";
import { ModRow } from "./ModRow";

interface ModListProps {
  mods: ItemModifier[];
  enabledMods: Set<number>;
  modAdjustments: Map<number, { min?: number; max?: number }>;
  modTiers: Map<number, ModHighlightTierType>;
  showTierHighlight: boolean;
  fracturedAsExplicit?: Set<number>;
  modSearchability?: boolean[];
  /** Per mod: false = its trade stat has no number (yes/no) */
  modValued?: boolean[];
  uniqueKindMods?: boolean[];
  descriptiveAffixLabels?: boolean;
  /** Mutated mods: "Mutated" (PoE2 corruption) or "Foulborn" (PoE1) */
  isPoe2?: boolean;
  isJewel?: boolean;
  searchByTier?: boolean;
  /** Set the enabled state of several mod indices at once (a hybrid mod's lines move together) */
  onSetModsEnabled: (indices: number[], enabled: boolean) => void;
  onToggleAllMods: () => void;
  onUpdateAdjustment: (index: number, field: 'min' | 'max', value: string) => void;
  onCycleTier: (index: number) => void;
  onToggleFracturedAsExplicit?: (index: number) => void;
  onToggleSearchByTier?: () => void;
}

/** Group of a primary mod + its continuation lines (multi-line mods from one descriptor) */
interface ModGroup {
  primary: number;
  continuations: number[];
}

export function ModList(props: ModListProps) {
  const enabledCount = () => groupedMods().filter(g =>
    [g.primary, ...g.continuations].some(i => props.enabledMods.has(i))
  ).length;
  const totalCount = () => groupedMods().length;
  // "All enabled" considers only mods that can be bulk-enabled (not unsearchable)
  const allEnabled = () => {
    let enableable = 0;
    let enabled = 0;
    for (let i = 0; i < props.mods.length; i++) {
      if (props.modSearchability?.[i] ?? true) {
        enableable++;
        if (props.enabledMods.has(i)) enabled++;
      }
    }
    return enableable > 0 && enabled === enableable;
  };

  // Group mods: primary + continuation lines become one visual unit
  const groupedMods = (): ModGroup[] => {
    const groups: ModGroup[] = [];
    for (let i = 0; i < props.mods.length; i++) {
      if (props.mods[i].is_continuation && groups.length > 0) {
        groups[groups.length - 1].continuations.push(i);
      } else {
        groups.push({ primary: i, continuations: [] });
      }
    }
    return groups;
  };

  // Calculate tier counts for prefix/suffix mods, bucketed as T1, T2, T3+
  // Exclude continuation lines (they share the parent's tier)
  const tierBuckets = () => {
    let t1 = 0, t2 = 0, t3plus = 0;
    for (const mod of props.mods) {
      if (mod.is_continuation) continue;
      if (mod.tier && (mod.mod_kind === 'prefix' || mod.mod_kind === 'suffix')) {
        if (mod.tier === 1) t1++;
        else if (mod.tier === 2) t2++;
        else t3plus++;
      }
    }
    return { t1, t2, t3plus };
  };

  const hasTierCounts = () => {
    const b = tierBuckets();
    return b.t1 > 0 || b.t2 > 0 || b.t3plus > 0;
  };

  // Count mods where tier data validation failed
  const dataIssueCount = () => {
    let count = 0;
    for (const mod of props.mods) {
      if (mod.is_continuation) continue;
      if (mod.tier_data_failed && !mod.all_tier_min && (mod.mod_kind === 'prefix' || mod.mod_kind === 'suffix')) {
        count++;
      }
    }
    return count;
  };

  return (
    <div class="mod-list" data-guide="trade.mods">
      <div class="mod-list__header">
        <div class="mod-list__header-top">
          {/* LEFT: Modifiers count */}
          <span class="mod-list__title">
            Modifiers ({enabledCount()}/{totalCount()})
          </span>

          {/* CENTER: Tier counts + hint */}
          <div class="mod-list__header-center">
            <Show when={hasTierCounts() && !props.isJewel}>
              <div class="tier-counts">
                <Show when={tierBuckets().t1 > 0}>
                  <span class="tier-count tier-count--t1">T1: {tierBuckets().t1}</span>
                </Show>
                <Show when={tierBuckets().t2 > 0}>
                  <span class="tier-count tier-count--t2">T2: {tierBuckets().t2}</span>
                </Show>
                <Show when={tierBuckets().t3plus > 0}>
                  <span class="tier-count tier-count--t3plus">T3+: {tierBuckets().t3plus}</span>
                </Show>
                <Show when={dataIssueCount() > 0}>
                  <span
                    class="tier-count tier-count--data-issue"
                    data-tip={`${dataIssueCount()} mod(s) had tier data discarded due to validation failure. Check tier_validation_log.txt for details.`}
                  >
                    ?: {dataIssueCount()}
                  </span>
                </Show>
              </div>
            </Show>
            <Show when={props.showTierHighlight}>
              <span class="mod-list__hint"> (click to cycle tier)</span>
            </Show>
          </div>

          {/* RIGHT: Toggles */}
          <div class="mod-list__header-right">
            <Show when={props.onToggleSearchByTier}>
              <div
                class="search-mode-toggle"
                onClick={() => props.onToggleSearchByTier?.()}
                {...pressable(() => props.onToggleSearchByTier?.(), "switch")}
                aria-checked={props.searchByTier === true}
                aria-label="Search by tier instead of value"
                data-tip={props.searchByTier ? "Searching by tier (click for value mode)" : "Searching by value (click for tier mode)"}
              >
                <span
                  class="search-mode-toggle__option"
                  classList={{ 'search-mode-toggle__option--active': !props.searchByTier }}
                >
                  Value
                </span>
                <span
                  class="search-mode-toggle__option"
                  classList={{ 'search-mode-toggle__option--active': props.searchByTier === true }}
                >
                  Tier
                </span>
                <span
                  class="search-mode-toggle__indicator"
                  classList={{ 'search-mode-toggle__indicator--right': props.searchByTier === true }}
                />
              </div>
            </Show>
            <div
              class="search-mode-toggle"
              onClick={props.onToggleAllMods}
              {...pressable(props.onToggleAllMods, "switch")}
              aria-checked={allEnabled()}
              aria-label="Enable all mods"
              data-tip={allEnabled() ? "Disable all mods" : "Enable all mods"}
            >
              <span
                class="search-mode-toggle__option"
                classList={{ 'search-mode-toggle__option--active': allEnabled() }}
              >
                On
              </span>
              <span
                class="search-mode-toggle__option"
                classList={{ 'search-mode-toggle__option--active': !allEnabled() }}
              >
                Off
              </span>
              <span
                class="search-mode-toggle__indicator"
                classList={{ 'search-mode-toggle__indicator--right': !allEnabled() }}
              />
            </div>
          </div>
        </div>
      </div>

      <div class="mod-list__items">
        <For each={groupedMods()}>
          {(group) => {
            const allIndices = () => [group.primary, ...group.continuations];
            const isEnabled = () => allIndices().some(i => props.enabledMods.has(i));
            return (
              <ModRow
                mod={props.mods[group.primary]}
                index={group.primary}
                continuationMods={group.continuations.map(i => ({
                  mod: props.mods[i],
                  index: i,
                  adjustment: props.modAdjustments.get(i),
                  enabled: props.enabledMods.has(i),
                }))}
                enabled={isEnabled()}
                adjustment={props.modAdjustments.get(group.primary)}
                tier={props.modTiers.get(group.primary)}
                showTierHighlight={props.showTierHighlight}
                isFracturedAsExplicit={props.fracturedAsExplicit?.has(group.primary)}
                isSearchable={props.modSearchability?.[group.primary] ?? true}
                valued={props.modValued?.[group.primary] ?? true}
                isUniqueKind={props.uniqueKindMods?.[group.primary] ?? false}
                descriptiveAffixLabels={props.descriptiveAffixLabels}
                isPoe2={props.isPoe2}
                isJewel={props.isJewel}
                searchByTier={props.searchByTier}
                // Set every line of the group to the same target state. Toggling each
                // index individually got stuck when lines differed (isEnabled uses some()).
                onToggle={() => props.onSetModsEnabled(allIndices(), !isEnabled())}
                onAdjustmentChange={(field, value) => props.onUpdateAdjustment(group.primary, field, value)}
                onContinuationAdjustmentChange={(index, field, value) => props.onUpdateAdjustment(index, field, value)}
                onTierCycle={() => props.onCycleTier(group.primary)}
                onToggleFracturedAsExplicit={() => props.onToggleFracturedAsExplicit?.(group.primary)}
              />
            );
          }}
        </For>
      </div>
    </div>
  );
}
