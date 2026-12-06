/**
 * ModsView - View for map/waystone mod checking
 * Shows minimal header with tier highlighting focus
 * Includes searchable list of all known area mods
 */

import { Show, For, createSignal, createMemo, createEffect, on, untrack } from "solid-js";
import type { ItemData, ModHighlightTierType, ItemModifier, AreaModEntry, TabletModEntry, TabletModList } from "../../types";
import { ModHighlightTier } from "../../types";
import { TierBadge } from "../mods";
import { pressable } from "../../utils/a11y";
import { generateStashRegex, waystoneModNotes, type RegexMode, type WaystoneModNote } from "../../utils/stashRegex";
import { InfoTip, type InfoSection } from "../InfoTip";
import { TabletModsPanel, TabletCheck, intrinsicNotes } from "./TabletModsPanel";
import { tabletNameTexts } from "../../utils/tabletMods";
import { noteGuideEvent } from "../../utils/guides";

interface ModsViewProps {
  item: ItemData | null;
  modTiers: Map<number, ModHighlightTierType>;
  onCycleTier: (index: number) => void;
  descriptiveAffixLabels?: boolean;
  /** All known area mods from RePoE (matched against filter database) */
  areaMods?: AreaModEntry[];
  /** Callback when an area mod tier is cycled */
  onCycleAreaModTier?: (statId: string, text: string, newTier: number) => void;
  /** PoE2 tablet mods (Tablets section); empty / absent for PoE1 */
  tabletMods?: TabletModList | null;
  /** Mark / unmark a tablet mod as wanted */
  onToggleTabletMod?: (mod: TabletModEntry) => void;
}

type ModsSection = "waystones" | "tablets";
const SECTION_KEY = "agora.mods.section";

/** A guide asks for a section (Maps guide); the view follows when it's open
 *  or the next time it opens */
const [requestedSection, setRequestedSection] = createSignal<{ section: ModsSection; n: number } | null>(null);
/** The last request acted on (the view mounts anew each time it opens) */
let handledSectionRequest = 0;
export function requestModsSection(section: ModsSection): void {
  localStorage.setItem(SECTION_KEY, section);
  setRequestedSection((r) => ({ section, n: (r?.n ?? 0) + 1 }));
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

  // Waystones / Tablets (PoE2): remembered; a checked item switches to its own section
  const [sectionRaw, setSectionRaw] = createSignal<ModsSection>(localStorage.getItem(SECTION_KEY) === "tablets" ? "tablets" : "waystones");
  const setSection = (s: ModsSection) => {
    setSectionRaw(s);
    localStorage.setItem(SECTION_KEY, s);
  };
  createEffect(on(requestedSection, (r) => {
    if (r && r.n > handledSectionRequest) {
      handledSectionRequest = r.n;
      setSectionRaw(r.section);
    }
  }));
  /** The user picked a section (a guide may wait for it) */
  const pickSection = (s: ModsSection) => {
    setSection(s);
    noteGuideEvent(`mods.section.${s}`);
  };
  const hasTablets = () => (props.tabletMods?.mods.length ?? 0) > 0;
  /** The tablet list only exists in PoE2; PoE1 always shows its maps */
  const section = (): ModsSection => (hasTablets() ? sectionRaw() : "waystones");
  const checkedTablet = () => (props.item?.flag.tablet && hasTablets() ? props.item : null);
  const checkedWaystone = () => (props.item && (props.item.flag.map || props.item.flag.waystones) ? props.item : null);

  // Clear search and tier filter on new lookup
  createEffect(() => {
    const item = props.item; // track dependency
    setSearchQuery("");
    setTierFilter(new Set<number>());
    if (item?.flag.tablet) setSection("tablets");
    else if (item && (item.flag.map || item.flag.waystones)) setSection("waystones");
  });

  /** Waystone pool lines, kept out of the tablet search (they share stash tabs) */
  const waystoneLines = createMemo(() =>
    (props.areaMods ?? []).flatMap(m => (m.game_lines && m.game_lines.length > 0 ? m.game_lines.flat() : [m.text])));

  /** The tablet mods' identity: unchanged when a mark toggles, so the per-mod
   *  notes below aren't recomputed on every click */
  const tabletKey = createMemo(() => (props.tabletMods?.mods ?? []).map(m => m.id).join("|"));
  /** Text the tablet search must not match (built-in / unique tablet lines,
   *  waystone mods, tablet names) and each mod's own search notes */
  const tabletSearchData = createMemo(on([tabletKey, waystoneLines], ([, ways]) => untrack(() => {
    const list = props.tabletMods;
    if (!list) return { otherLines: [] as string[], intrinsic: new Map() };
    const otherLines = [...list.other_lines, ...ways, ...tabletNameTexts(list.mods)];
    return { otherLines, intrinsic: intrinsicNotes(list.mods, otherLines) };
  })));

  const toggleTierFilter = (tier: number) => {
    setTierFilter(prev => {
      const next = new Set(prev);
      if (next.has(tier)) next.delete(tier);
      else next.add(tier);
      return next;
    });
  };

  // Stash search mode: 0 = hide Dangerous, 1 = hide Dangerous + Warning,
  // 2 = hide Dangerous + Warning and require a Good mod. Remembered.
  const REGEX_MODE_KEY = "agora.mods.regexMode";
  const storedMode = Number(localStorage.getItem(REGEX_MODE_KEY));
  const [regexMode, setRegexModeRaw] = createSignal<RegexMode>(storedMode === 1 || storedMode === 2 ? storedMode : 0);
  const setRegexMode = (m: RegexMode) => {
    setRegexModeRaw(m);
    localStorage.setItem(REGEX_MODE_KEY, String(m));
    noteGuideEvent("mods.mode");
  };

  /** How many pool mods are marked Good (1) / Warning (2) / Dangerous (3) */
  const markCounts = createMemo(() => {
    const c = { 1: 0, 2: 0, 3: 0 } as Record<1 | 2 | 3, number>;
    for (const m of props.areaMods ?? []) if (m.tier === 1 || m.tier === 2 || m.tier === 3) c[m.tier as 1 | 2 | 3]++;
    return c;
  });
  const REGEX_MODES: { mode: RegexMode; label: string; count: () => number; title: string }[] = [
    { mode: 0, label: "Hide Dangerous", count: () => markCounts()[3],
      title: "The search hides waystones with a Dangerous mod. Warning and Good marks are ignored." },
    { mode: 1, label: "Hide Dangerous & Warning", count: () => markCounts()[3] + markCounts()[2],
      title: "The search hides waystones with a Dangerous or Warning mod. Good marks are ignored." },
    { mode: 2, label: "…and require Good", count: () => markCounts()[3] + markCounts()[2] + markCounts()[1],
      title: "The search hides waystones with a Dangerous or Warning mod, and only shows those with at least one Good mod." },
  ];
  /** Why there's no search text for the chosen mode, and what would give one */
  const regexEmptyHint = () => {
    const c = markCounts();
    if (c[1] + c[2] + c[3] === 0) return "Click mods in the list below to mark them Good / Warning / Dangerous; the search is built from your marks.";
    if (regexMode() === 0 && c[2] > 0) return "No Dangerous mods marked. Choose \"Hide Dangerous & Warning\" to use your Warning marks.";
    if (regexMode() < 2 && c[1] > 0) return "Only Good mods are marked. Choose \"…and require Good\" to use them.";
    return "Nothing to search for with this choice.";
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
  /** What the current search does wrong per marked mod (by stat_id): shown on
   *  the mod's own row, not in a block above the list */
  const regexMisses = createMemo(() => {
    const r = regexResult();
    const map = new Map<string, Miss>();
    if (!r) return map;
    for (const m of r.droppedExcluded) map.set(m.stat_id, "notHidden");
    for (const m of r.unmatchable) map.set(m.stat_id, "notHidden");
    for (const m of r.droppedGood) if (!map.has(m.stat_id)) map.set(m.stat_id, "goodDropped");
    return map;
  });
  /** Dangerous / Warning mods the search does NOT filter out: a waystone with one
   *  can kill. Always visible next to Copy, not only on the (maybe scrolled) row. */
  const notHiddenCount = () => [...regexMisses().values()].filter(v => v === "notHidden").length;
  /** Per mod, what the search would do with it marked alone (recomputed when
   *  the pool changes, not on a mark) */
  const areaKey = createMemo(() => (props.areaMods ?? []).map(m => m.stat_id).join("|"));
  const areaNotes = createMemo(on(areaKey, () => untrack(() => waystoneModNotes(props.areaMods ?? []))));

  const [copied, setCopied] = createSignal(false);

  const copyRegex = async () => {
    const text = stashRegex();
    if (!text || regexBroken()) return;
    await navigator.clipboard.writeText(text);
    noteGuideEvent("mods.copied");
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
      {/* Waystones / Tablets switch (PoE2, once the tablet list has loaded) */}
      <Show when={hasTablets()}>
        <div class="mods-view__sections" data-guide="mods.sections" role="tablist" aria-label="Mod list">
          <button
            class="mods-view__regex-mode"
            role="tab"
            aria-selected={section() === "waystones"}
            classList={{ 'mods-view__regex-mode--on': section() === "waystones" }}
            onClick={() => pickSection("waystones")}
          >Waystones</button>
          <button
            class="mods-view__regex-mode"
            role="tab"
            aria-selected={section() === "tablets"}
            classList={{ 'mods-view__regex-mode--on': section() === "tablets" }}
            onClick={() => pickSection("tablets")}
          >Tablets</button>
        </div>
      </Show>

      {/* Tablets: a checked tablet, then every tablet mod */}
      <Show when={section() === "tablets" && props.tabletMods}>
        {(list) => (
          <>
            <Show when={checkedTablet()}>
              {(item) => (
                <TabletCheck item={item()} list={list()} intrinsic={tabletSearchData().intrinsic} onToggle={(m) => props.onToggleTabletMod?.(m)} />
              )}
            </Show>
            <Show when={checkedTablet()}>
              <div class="mods-view__divider" />
            </Show>
            <TabletModsPanel
              list={list()}
              otherLines={tabletSearchData().otherLines}
              intrinsic={tabletSearchData().intrinsic}
              onToggle={(m) => props.onToggleTabletMod?.(m)}
              resetKey={props.item}
            />
          </>
        )}
      </Show>

      <Show when={section() === "waystones"}>
      {/* Item Mods Section (from current CTRL+X lookup) */}
      <Show when={checkedWaystone()}>
        {(item) => (
          <div class="mods-view__item-section" data-guide="mods.checked">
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
        <div class="mods-view__area-section" data-guide="mods.pool">
          <div class="mods-view__section-title">
            All Map/Waystone Mods ({filteredAreaMods().length})
          </div>

          {/* Tier Filters */}
          <div class="mods-view__filters" data-guide="mods.filters" role="group" aria-label="Show only these marks">
            <span class="mods-view__row-label">Show</span>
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
          </div>

          {/* Stash tab search: its own row, always shown, so every mode can be chosen
              (it was hidden whenever the chosen mode had nothing to search for) */}
          <div class="mods-view__regex" data-guide="mods.search" role="group" aria-label="Stash tab search">
            <span class="mods-view__row-label">Stash search</span>
            <div class="mods-view__regex-modes" data-guide="mods.search-mode" role="radiogroup" aria-label="What the stash search does">
              <For each={REGEX_MODES}>
                {(o) => (
                  <button
                    class="mods-view__regex-mode"
                    role="radio"
                    aria-checked={regexMode() === o.mode}
                    classList={{ 'mods-view__regex-mode--on': regexMode() === o.mode }}
                    onClick={() => setRegexMode(o.mode)}
                    data-tip={o.title}
                  >
                    {o.label} <span class="mods-view__regex-count">({o.count()})</span>
                  </button>
                )}
              </For>
            </div>
            <Show when={stashRegex()} fallback={<span class="mods-view__regex-empty">{regexEmptyHint()}</span>}>
              <code class="mods-view__regex-text" data-tip-overflow data-tip={stashRegex()}>{stashRegex()}</code>
            </Show>
            <button
              class="mods-view__regex-copy"
              data-guide="mods.copy"
              onClick={copyRegex}
              disabled={!stashRegex() || regexBroken()}
              title={regexBroken() ? "The regex failed its self-check (see below)" : "Copy the stash tab search to the clipboard"}
            >
              {copied() ? "Copied!" : "Copy"}
            </button>
            <Show when={notHiddenCount() > 0}>
              <button
                class="mods-view__regex-missing"
                role="alert"
                onClick={() => { setTierFilter(new Set([2, 3])); setSearchQuery(""); }}
                data-tip="Marked mods the search does NOT filter out: waystones with them still show. Their rows have a red details icon. Click to show the Dangerous and Warning mods."
              >
                {notHiddenCount()} not filtered
              </button>
            </Show>
          </div>
          <Show when={regexBroken()}>
            <ul class="mods-view__regex-warnings" role="alert">
              <li class="mods-view__regex-warning mods-view__regex-warning--danger">
                Self-check failed, so Copy is disabled: {regexResult()?.problems.join("; ")}
              </li>
            </ul>
          </Show>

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
                aria-label="Clear search" data-tip="Clear search"
              >
                ×
              </button>
            </Show>
          </div>

          {/* Scrollable Area Mod List */}
          <div class="mods-view__area-list" data-guide="mods.list">
            <For each={filteredAreaMods()}>
              {(mod) => (
                <AreaModRow
                  mod={mod}
                  sections={waystoneSections(mod, areaNotes().get(mod.stat_id), regexMisses().get(mod.stat_id), regexMode())}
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
      /* Colour comes only from the user's mark: a map mod's sign says nothing
         about danger (a red tint on "-7% maximum Player Resistances" read as
         Dangerous) */
      class={`mod-row mod-row--clickable ${getTierClass(props.tier)}`}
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

      {/* Mod Text: only the player's marks colour a map line; on a map every mod is a
          downside, so a negative number says nothing about danger */}
      <span class="mod-row__text">
        {props.mod.parsed_text || props.mod.raw_text}
      </span>
    </div>
  );
}

/** Single row for the area mod pool list */
type Miss = "notHidden" | "goodDropped";

/** Everything worth knowing about a waystone mod for the stash search (warnings first) */
function waystoneSections(mod: AreaModEntry, note: WaystoneModNote | undefined, miss: Miss | undefined, mode: RegexMode): InfoSection[] {
  const out: InfoSection[] = [];
  const excluded = mod.tier === 3 || (mode >= 1 && mod.tier === 2);
  if (miss === "notHidden") {
    out.push({
      title: "NOT filtered out",
      text: note?.unhideable
        ? "No part of its text can be searched for safely, so waystones with this mod still show."
        : "It doesn't fit in PoE's 250-character stash search, so waystones with this mod still show. Unmark some mods, or choose \"Hide Dangerous\".",
      warn: true,
    });
  } else if (note?.unhideable) {
    out.push({ title: "Can't be filtered out", text: "No part of its text can be searched for safely.", warn: excluded });
  }
  if (miss === "goodDropped") {
    out.push({ title: "Not required", text: "Left out of the search for length, so waystones without it may still show." });
  }
  if (note && note.alsoHides.length > 0) {
    out.push({
      title: excluded ? "Also hides" : "Marked Dangerous / Warning, it also hides",
      items: note.alsoHides,
      text: "Their text overlaps, so the stash search can't hide one without the other.",
    });
  }
  if (note?.unrequirable) {
    out.push({
      title: "Can't be required as Good",
      text: "Every part of its text also appears in other mods, so the search can't require it. A Good mark on it is ignored.",
    });
  }
  return out;
}

function AreaModRow(props: { mod: AreaModEntry; sections: InfoSection[]; onCycleTier: () => void }) {
  const tier = () => props.mod.tier as ModHighlightTierType;

  return (
    <div
      class={`mod-row mod-row--clickable ${getTierClass(tier())}`}
      data-guide="mods.row"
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

      {/* Mod Text, then its details icon (if any) right after it */}
      <span class="mod-row__text mod-row__text--fit">
        {props.mod.text}
      </span>
      <Show when={props.sections.length > 0}>
        <InfoTip sections={props.sections} label="Mod details" warn={props.sections.some(x => x.warn)} />
      </Show>
      <Show when={props.mod.kind === "delirium"}>
        <span
          class="tier-badge tier-badge--delirium"
          data-tip="Not a natural waystone roll: added by Delirium instilling, together with a &quot;Players in Area are #% Delirious&quot; line."
        >
          Delirium
        </span>
      </Show>
      <Show when={props.mod.kind === "desecrated"}>
        <span
          class="tier-badge tier-badge--desecrated"
          data-tip="Desecrated waystone mod (Preserved Vertebrae / Abyss)."
        >
          Desecrated
        </span>
      </Show>
      <Show when={props.mod.seen}>
        <span
          class="tier-badge tier-badge--seen"
          data-tip="Seen on one of your maps/waystones but not in the known mod list yet (e.g. new this league). It is replaced by the official entry once the list updates; your highlight carries over."
        >
          New
        </span>
      </Show>
    </div>
  );
}
