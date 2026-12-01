/**
 * ModsView - View for map/waystone mod checking
 * Shows minimal header with tier highlighting focus
 * Includes searchable list of all known area mods
 */

import { Show, For, createSignal, createMemo, createEffect } from "solid-js";
import type { ItemData, ModHighlightTierType, ItemModifier, AreaModEntry } from "../../types";
import { ModHighlightTier } from "../../types";
import { TierBadge } from "../mods";
import { pressable } from "../../utils/a11y";
import { generateStashRegex, type RegexMode } from "../../utils/stashRegex";

interface ModsViewProps {
  item: ItemData | null;
  modTiers: Map<number, ModHighlightTierType>;
  onCycleTier: (index: number) => void;
  descriptiveAffixLabels?: boolean;
  /** All known area mods from RePoE (matched against filter database) */
  areaMods?: AreaModEntry[];
  /** Callback when an area mod tier is cycled */
  onCycleAreaModTier?: (statId: string, text: string, newTier: number) => void;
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
  const [searchQuery, setSearchQuery] = createSignal("");
  const [tierFilter, setTierFilter] = createSignal<Set<number>>(new Set());

  // Clear search and tier filter on new lookup
  createEffect(() => {
    props.item; // track dependency
    setSearchQuery("");
    setTierFilter(new Set<number>());
  });

  const toggleTierFilter = (tier: number) => {
    setTierFilter(prev => {
      const next = new Set(prev);
      if (next.has(tier)) next.delete(tier);
      else next.add(tier);
      return next;
    });
  };

  // Regex mode: 0=dangerous only, 1=dangerous+warning, 2=dangerous+warning+include good
  const [regexMode, setRegexMode] = createSignal<RegexMode>(0);
  const cycleRegexMode = () => setRegexMode(m => ((m + 1) % 3) as RegexMode);

  const regexModeLabel = () => {
    switch (regexMode()) {
      case 0: return "Dangerous";
      case 1: return "Dangerous & Warning";
      case 2: return "Good, Warning & Dangerous";
    }
  };

  const regexModeTooltip = () => {
    switch (regexMode()) {
      case 0: return "Excludes Dangerous mods only — highlights all maps without dangerous mods";
      case 1: return "Excludes Dangerous and Warning mods — highlights only maps with safe mods";
      case 2: return "Excludes Dangerous and Warning mods, requires at least one Good mod";
    }
  };

  // Generate stash tab regex from categorized mods (self-checked; see stashRegex.ts)
  const regexResult = createMemo(() => {
    const mods = props.areaMods ?? [];
    if (!mods.some(m => m.tier === 1 || m.tier === 2 || m.tier === 3)) return null;
    return generateStashRegex(mods, regexMode());
  });
  const stashRegex = () => regexResult()?.regex ?? "";
  /** A self-check failure: the regex would miss a marked mod. Never let it be copied. */
  const regexBroken = () => (regexResult()?.problems.length ?? 0) > 0;
  const names = (ms: { text: string }[]) => ms.map(m => `"${m.text}"`).join(", ");
  /** Everything the user must know before relying on the regex */
  const regexWarnings = () => {
    const r = regexResult();
    if (!r) return [];
    const w: { level: "danger" | "info"; text: string }[] = [];
    if (r.problems.length > 0) {
      w.push({ level: "danger", text: `Self-check failed, so Copy is disabled: ${r.problems.join("; ")}` });
    }
    if (r.droppedExcluded.length > 0) {
      w.push({ level: "danger", text: `${r.droppedExcluded.length} marked mod(s) don't fit in PoE's 250-character search and are NOT filtered out: ${names(r.droppedExcluded)}. Unmark some, or use "Dangerous" mode.` });
    }
    if (r.unmatchable.length > 0) {
      w.push({ level: "danger", text: `No safe search text exists for ${names(r.unmatchable)}: NOT filtered.` });
    }
    if (r.unrequirable.length > 0) {
      w.push({ level: "info", text: `Can't be required as a Good mod (its text also appears in other mods): ${names(r.unrequirable)}` });
    }
    if (r.droppedGood.length > 0) {
      w.push({ level: "info", text: `Good mods left out for length (maps may still be shown): ${names(r.droppedGood)}` });
    }
    for (const o of r.overlaps) {
      if (o.alsoMatches.length > 0) {
        w.push({ level: "info", text: `${names([o.mod])} shares its wording with ${names(o.alsoMatches.map(t => ({ text: t })))}, which is filtered out too.` });
      }
    }
    return w;
  };

  const [copied, setCopied] = createSignal(false);

  const copyRegex = async () => {
    const text = stashRegex();
    if (!text || regexBroken()) return;
    await navigator.clipboard.writeText(text);
    setCopied(true);
    setTimeout(() => setCopied(false), 1500);
  };

  const filteredAreaMods = createMemo(() => {
    let mods = props.areaMods ?? [];

    // Tier filter
    const tiers = tierFilter();
    if (tiers.size > 0) {
      mods = mods.filter(m => tiers.has(m.tier));
    }

    // Fuzzy word-based search
    const query = searchQuery().toLowerCase().trim();
    if (query) {
      const words = query.split(/\s+/);
      mods = mods.filter(m => {
        const text = m.text.toLowerCase();
        return words.every(w => text.includes(w));
      });
    }

    return mods;
  });

  return (
    <div class="mods-view">
      {/* Item Mods Section (from current CTRL+X lookup) */}
      <Show when={props.item && (props.item.flag.map || props.item.flag.waystones) ? props.item : null}>
        {(item) => (
          <div class="mods-view__item-section">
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
                  <span class="mod-list__hint"> (click to cycle tier)</span>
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
          </div>
        )}
      </Show>

      {/* Divider (only when both sections are visible) */}
      <Show when={props.item && (props.item.flag.map || props.item.flag.waystones) && (props.areaMods?.length ?? 0) > 0}>
        <div class="mods-view__divider" />
      </Show>

      {/* All Area Mods Section (always visible when data loaded) */}
      <Show when={(props.areaMods?.length ?? 0) > 0}>
        <div class="mods-view__area-section">
          <div class="mods-view__section-title">
            All Map/Waystone Mods ({filteredAreaMods().length})
          </div>

          {/* Tier Filters */}
          <div class="mods-view__filters">
            <button
              class="mods-view__filter-chip mods-view__filter-chip--good"
              classList={{ 'mods-view__filter-chip--active': tierFilter().has(1) }}
              onClick={() => toggleTierFilter(1)}
            >&#10003; Good</button>
            <button
              class="mods-view__filter-chip mods-view__filter-chip--warning"
              classList={{ 'mods-view__filter-chip--active': tierFilter().has(2) }}
              onClick={() => toggleTierFilter(2)}
            >! Warning</button>
            <button
              class="mods-view__filter-chip mods-view__filter-chip--dangerous"
              classList={{ 'mods-view__filter-chip--active': tierFilter().has(3) }}
              onClick={() => toggleTierFilter(3)}
            >&#10007; Dangerous</button>

            {/* Stash tab regex pattern */}
            <Show when={stashRegex()}>
              <div class="mods-view__regex-group">
                <button
                  class="mods-view__regex-toggle"
                  classList={{ 'mods-view__regex-toggle--active': regexMode() > 0 }}
                  onClick={cycleRegexMode}
                  title={regexModeTooltip()}
                >
                  {regexModeLabel()}
                </button>
                <span class="mods-view__regex-text" title={stashRegex()}>
                  {stashRegex()}
                </span>
                <button
                  class="mods-view__regex-copy"
                  onClick={copyRegex}
                  disabled={regexBroken()}
                  title={regexBroken() ? "The regex failed its self-check (see below)" : "Copy stash tab regex to clipboard"}
                >
                  {copied() ? "Copied!" : "Copy"}
                </button>
              </div>
            </Show>
            <Show when={regexWarnings().length > 0}>
              <ul class="mods-view__regex-warnings" role="alert">
                <For each={regexWarnings()}>
                  {(w) => <li class={`mods-view__regex-warning mods-view__regex-warning--${w.level}`}>{w.text}</li>}
                </For>
              </ul>
            </Show>
          </div>

          {/* Search */}
          <div class="mods-view__search">
            <input
              class="mods-view__search-input"
              type="text"
              placeholder="Search mods... (e.g. fire res)"
              value={searchQuery()}
              onInput={(e) => setSearchQuery(e.currentTarget.value)}
            />
            <Show when={searchQuery()}>
              <button
                class="mods-view__search-clear"
                onClick={() => setSearchQuery("")}
                title="Clear search"
              >
                ×
              </button>
            </Show>
          </div>

          {/* Scrollable Area Mod List */}
          <div class="mods-view__area-list">
            <For each={filteredAreaMods()}>
              {(mod) => (
                <AreaModRow
                  mod={mod}
                  onCycleTier={() => {
                    if (props.onCycleAreaModTier) {
                      const nextTier = ((mod.tier + 1) % 4);
                      props.onCycleAreaModTier(mod.stat_id, mod.text, nextTier);
                    }
                  }}
                />
              )}
            </For>
          </div>
        </div>
      </Show>

      {/* Empty State (no item and no area mods) */}
      <Show when={!props.item && (props.areaMods?.length ?? 0) === 0}>
        <div class="mods-view__empty">
          <p class="mods-view__empty-title">No map/waystone loaded</p>
          <p class="mods-view__empty-hint">Press CTRL+X in PoE to check map mods</p>
        </div>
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
  return (
    <div
      class={`mod-row mod-row--clickable ${getTierClass(props.tier)}`}
      classList={{
        'mod-row--negative': props.mod.is_negative,
      }}
      onClick={props.onCycleTier}
      {...pressable(props.onCycleTier)}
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

/** Single row for the area mod pool list */
function AreaModRow(props: { mod: AreaModEntry; onCycleTier: () => void }) {
  const tier = () => props.mod.tier as ModHighlightTierType;

  return (
    <div
      class={`mod-row mod-row--clickable ${getTierClass(tier())}`}
      onClick={props.onCycleTier}
      {...pressable(props.onCycleTier)}
      title="Click to cycle highlight tier"
    >
      {/* Tier Icon */}
      <Show when={tier() !== ModHighlightTier.None}>
        <span class={`tier-icon tier-icon--${tier()}`}>
          {getTierIcon(tier())}
        </span>
      </Show>

      {/* Mod Text */}
      <span class="mod-row__text">
        {props.mod.text}
      </span>
      <Show when={props.mod.kind === "delirium"}>
        <span
          class="tier-badge tier-badge--delirium"
          title="Not a natural waystone roll: added by Delirium instilling, together with a &quot;Players in Area are #% Delirious&quot; line."
        >
          Delirium
        </span>
      </Show>
      <Show when={props.mod.kind === "desecrated"}>
        <span
          class="tier-badge tier-badge--desecrated"
          title="Desecrated waystone mod (Preserved Vertebrae / Abyss)."
        >
          Desecrated
        </span>
      </Show>
      <Show when={props.mod.seen}>
        <span
          class="tier-badge tier-badge--seen"
          title="Seen on one of your maps/waystones but not in the known mod list yet (e.g. new this league). It is replaced by the official entry once the list updates; your highlight carries over."
        >
          New
        </span>
      </Show>
    </div>
  );
}
