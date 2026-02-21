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

  // Calculate tier counts for prefix/suffix mods
  const tierCounts = () => {
    const counts: Record<number, number> = {};
    for (const mod of props.mods) {
      if (mod.tier && (mod.mod_kind === 'prefix' || mod.mod_kind === 'suffix')) {
        counts[mod.tier] = (counts[mod.tier] || 0) + 1;
      }
    }
    return counts;
  };

  // Get tier count class for coloring
  const getTierCountClass = (tier: number): string => {
    if (tier === 1) return 'tier-count--t1';
    if (tier <= 3) return 'tier-count--mid';
    return 'tier-count--low';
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
        <Show when={Object.keys(tierCounts()).length > 0}>
          <div class="tier-counts">
            <For each={Object.entries(tierCounts()).sort((a, b) => Number(a[0]) - Number(b[0]))}>
              {([tier, count]) => (
                <span class={`tier-count ${getTierCountClass(Number(tier))}`}>
                  T{tier}: {count}
                </span>
              )}
            </For>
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
