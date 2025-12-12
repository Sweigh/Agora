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
  onToggleMod: (index: number) => void;
  onToggleAllMods: () => void;
  onUpdateAdjustment: (index: number, field: 'min' | 'max', value: string) => void;
  onCycleTier: (index: number) => void;
}

export function ModList(props: ModListProps) {
  const enabledCount = () => props.enabledMods.size;
  const totalCount = () => props.mods.length;
  const allEnabled = () => enabledCount() === totalCount();

  return (
    <div class="mod-list">
      <div class="mod-list__header">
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
              onToggle={() => props.onToggleMod(index())}
              onAdjustmentChange={(field, value) => props.onUpdateAdjustment(index(), field, value)}
              onTierCycle={() => props.onCycleTier(index())}
            />
          )}
        </For>
      </div>
    </div>
  );
}
