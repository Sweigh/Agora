/**
 * ModList - Container for all item modifiers
 */

import { For, Show } from "solid-js";
import type { ItemModifier, ModHighlightTierType } from "../../types";
import { ModRow } from "./ModRow";

interface ModListProps {
  mods: ItemModifier[];
  enabledMods: Set<number>;
  modAdjustments: Map<number, { min?: number; max?: number }>;
  modTiers: Map<number, ModHighlightTierType>;
  showTierHighlight: boolean;
  fracturedAsExplicit?: Set<number>;
  modSearchability?: boolean[];
  descriptiveAffixLabels?: boolean;
  onToggleMod: (index: number) => void;
  onToggleAllMods: () => void;
  onUpdateAdjustment: (index: number, field: 'min' | 'max', value: string) => void;
  onCycleTier: (index: number) => void;
  onToggleFracturedAsExplicit?: (index: number) => void;
}

export function ModList(props: ModListProps) {
  const enabledCount = () => props.enabledMods.size;
  const totalCount = () => props.mods.length;
  const allEnabled = () => enabledCount() === totalCount();

  // Calculate tier counts for prefix/suffix mods, bucketed as T1, T2, T3+
  const tierBuckets = () => {
    let t1 = 0, t2 = 0, t3plus = 0;
    for (const mod of props.mods) {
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

  return (
    <div class="mod-list">
      <div class="mod-list__header">
        <div class="mod-list__header-top">
          <h3 class="mod-list__title">
            Modifiers ({enabledCount()}/{totalCount()} enabled)
            <Show when={props.showTierHighlight}>
              <span class="mod-list__hint">(Click to cycle tier)</span>
            </Show>
          </h3>
          <button
            class="mod-list__toggle-all"
            onClick={props.onToggleAllMods}
            title={allEnabled() ? "Disable all mods" : "Enable all mods"}
          >
            {allEnabled() ? 'Disable All' : 'Enable All'}
          </button>
        </div>
        {/* Tier counts summary */}
        <Show when={hasTierCounts()}>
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
          </div>
        </Show>
      </div>

      <div class="mod-list__items">
        <For each={props.mods}>
          {(mod, index) => (
            <ModRow
              mod={mod}
              index={index()}
              enabled={props.enabledMods.has(index())}
              adjustment={props.modAdjustments.get(index())}
              tier={props.modTiers.get(index())}
              showTierHighlight={props.showTierHighlight}
              isFracturedAsExplicit={props.fracturedAsExplicit?.has(index())}
              isSearchable={props.modSearchability?.[index()] ?? true}
              descriptiveAffixLabels={props.descriptiveAffixLabels}
              onToggle={() => props.onToggleMod(index())}
              onAdjustmentChange={(field, value) => props.onUpdateAdjustment(index(), field, value)}
              onTierCycle={() => props.onCycleTier(index())}
              onToggleFracturedAsExplicit={() => props.onToggleFracturedAsExplicit?.(index())}
            />
          )}
        </For>
      </div>
    </div>
  );
}
