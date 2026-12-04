/**
 * Mods view → Tablets: every PoE2 Precursor Tablet mod, tagged with the
 * tablet type it rolls on. The user marks the wanted (valuable) ones; the
 * stash search highlights tablets that have one. TabletCheck shows a tablet
 * checked with the map-check hotkey, its wanted mods highlighted.
 */

import { Show, For, createSignal, createMemo, createEffect } from "solid-js";
import type { ItemData, ItemModifier, TabletModEntry, TabletModList } from "../../types";
import { pressable } from "../../utils/a11y";
import { noteGuideEvent } from "../../utils/guides";
import { InfoTip, type InfoSection } from "../InfoTip";
import { generateTabletRegex } from "../../utils/stashRegex";
import { matchTabletLine, tabletBadge, tabletGroup, tabletTypeClass, tabletTypeLabel } from "../../utils/tabletMods";

/** What the stash search would do with a mod marked on its own: other mods'
 *  text it can't be told apart from, or no searchable text at all. A property
 *  of the mod (shown whether or not it's marked). */
export interface IntrinsicNote {
  alsoMatches: string[];
  unsearchable: boolean;
}

/** IntrinsicNote for every mod that has one (~60 ms for the 90 PoE2 mods) */
export function intrinsicNotes(mods: TabletModEntry[], otherLines: string[]): Map<string, IntrinsicNote> {
  const map = new Map<string, IntrinsicNote>();
  for (const m of mods) {
    const r = generateTabletRegex(mods, x => x.id === m.id, otherLines);
    const alsoMatches = [...new Set(r.overlaps.flatMap(o => o.alsoMatches))];
    const unsearchable = r.unmatchable.length > 0;
    if (alsoMatches.length > 0 || unsearchable) map.set(m.id, { alsoMatches, unsearchable });
  }
  return map;
}

interface TabletModsPanelProps {
  list: TabletModList;
  /** Text the search must not match: unique tablets' and built-in lines,
   *  waystone mods (they share tabs) and tablet names */
  otherLines: string[];
  /** Per mod, see IntrinsicNote */
  intrinsic: Map<string, IntrinsicNote>;
  onToggle: (mod: TabletModEntry) => void;
  /** Changes on every new lookup: clears the search and filters */
  resetKey?: unknown;
}

export function TabletModsPanel(props: TabletModsPanelProps) {
  const [searchQuery, setSearchQuery] = createSignal("");
  const [wantedOnly, setWantedOnly] = createSignal(false);
  /** null = every type; "" = mods every tablet can roll; else a tablet type */
  const [typeFilter, setTypeFilter] = createSignal<string | null>(null);

  createEffect(() => {
    props.resetKey; // track
    setSearchQuery("");
    setWantedOnly(false);
    setTypeFilter(null);
  });

  const mods = () => props.list.mods;
  const markedCount = createMemo(() => mods().filter(m => m.marked).length);

  /** Filter chips: "Any tablet" first, then the tablet types A-Z */
  const groups = createMemo(() => {
    const set = new Set(mods().map(tabletGroup));
    const typed = [...set].filter(g => g !== "").sort((a, b) => tabletTypeLabel(a).localeCompare(tabletTypeLabel(b)));
    return (set.has("") ? [""] : []).concat(typed);
  });
  const groupLabel = (g: string) => (g === "" ? "Any tablet" : tabletTypeLabel(g));
  const groupOrder = createMemo(() => new Map(groups().map((g, i) => [g, i])));

  const filtered = createMemo(() => {
    let list = mods();
    if (wantedOnly()) list = list.filter(m => m.marked);
    const t = typeFilter();
    if (t !== null) list = list.filter(m => tabletGroup(m) === t);
    const words = searchQuery().toLowerCase().trim().split(/\s+/).filter(Boolean);
    if (words.length > 0) {
      list = list.filter(m => {
        const hay = `${m.text} ${m.name} ${tabletBadge(m)}`.toLowerCase();
        return words.every(w => hay.includes(w));
      });
    }
    const order = groupOrder();
    return [...list].sort((a, b) =>
      (order.get(tabletGroup(a)) ?? 99) - (order.get(tabletGroup(b)) ?? 99) || a.text.localeCompare(b.text));
  });

  // Stash search: highlights tablets with at least one wanted mod (self-checked)
  const regexResult = createMemo(() => {
    if (markedCount() === 0) return null;
    return generateTabletRegex(mods(), m => m.marked, props.otherLines);
  });
  const regex = () => regexResult()?.regex ?? "";
  const regexBroken = () => (regexResult()?.problems.length ?? 0) > 0;
  /** Wanted mods the current search leaves out (250-character limit / no usable text) */
  const missing = createMemo(() => {
    const r = regexResult();
    const map = new Map<string, Missing>();
    if (!r) return map;
    for (const m of r.dropped) map.set(m.id, "length");
    for (const m of r.unmatchable) map.set(m.id, "text");
    return map;
  });
  /** Also counted next to Copy, so it's seen without scrolling */
  const missingCount = () => missing().size;

  const [copied, setCopied] = createSignal(false);
  const copyRegex = async () => {
    const text = regex();
    if (!text || regexBroken()) return;
    await navigator.clipboard.writeText(text);
    noteGuideEvent("tablets.copied");
    setCopied(true);
    setTimeout(() => setCopied(false), 1500);
  };

  return (
    <div class="mods-view__area-section" data-guide="tablets.panel">
      <div class="mods-view__section-title">
        All Tablet Mods ({filtered().length})
      </div>

      <div class="mods-view__filters" data-guide="tablets.filters" role="group" aria-label="Show only these tablet mods">
        <span class="mods-view__row-label">Show</span>
        <button
          class="mods-view__filter-chip mods-view__filter-chip--good"
          classList={{ 'mods-view__filter-chip--active': wantedOnly() }}
          aria-pressed={wantedOnly()}
          onClick={() => setWantedOnly(v => !v)}
        >&#9733; Wanted ({markedCount()})</button>
        <For each={groups()}>
          {(g) => (
            <button
              class={`mods-view__filter-chip mods-view__filter-chip--type ${tabletTypeClass(g)}`}
              classList={{ 'mods-view__filter-chip--active': typeFilter() === g }}
              aria-pressed={typeFilter() === g}
              onClick={() => setTypeFilter(cur => (cur === g ? null : g))}
              data-tip={g === "" ? "Mods every tablet type can roll" : `Mods only ${tabletTypeLabel(g)} Tablets roll`}
            >{groupLabel(g)}</button>
          )}
        </For>
      </div>

      <div class="mods-view__regex" data-guide="tablets.search" role="group" aria-label="Stash tab search for tablets">
        <span class="mods-view__row-label">Stash search</span>
        <span class="mods-view__regex-what" data-tip="Paste it into the stash search: tablets with at least one wanted mod light up.">
          Highlight tablets with a wanted mod ({markedCount()})
        </span>
        <Show
          when={regex()}
          fallback={<span class="mods-view__regex-empty">Click mods below to mark them wanted (&#9733;); the search finds tablets that have any of them.</span>}
        >
          <code class="mods-view__regex-text" data-tip-overflow data-tip={regex()}>{regex()}</code>
        </Show>
        <button
          class="mods-view__regex-copy"
          data-guide="tablets.copy"
          onClick={copyRegex}
          disabled={!regex() || regexBroken()}
          title={regexBroken() ? "The search failed its self-check (see below)" : "Copy the stash tab search to the clipboard"}
        >
          {copied() ? "Copied!" : "Copy"}
        </button>
        <Show when={missingCount() > 0}>
          <button
            class="mods-view__regex-missing"
            onClick={() => { setWantedOnly(true); setTypeFilter(null); setSearchQuery(""); }}
            data-tip="These wanted mods are marked &quot;Not in search&quot; in the list: tablets with only those won't light up. Click to show the wanted mods."
          >
            {missingCount()} not in search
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

      <div class="mods-view__search">
        <input
          class="mods-view__search-input"
          type="text"
          placeholder="Search tablet mods... (e.g. omen, abyss)"
          aria-label="Search tablet mods"
          value={searchQuery()}
          onInput={(e) => setSearchQuery(e.currentTarget.value)}
        />
        <Show when={searchQuery()}>
          <button class="mods-view__search-clear" onClick={() => setSearchQuery("")} data-tip="Clear search" aria-label="Clear search">
            ×
          </button>
        </Show>
      </div>

      <div class="mods-view__area-list" data-guide="tablets.list">
        <For each={filtered()}>
          {(mod) => (
            <TabletModRow
              mod={mod}
              intrinsic={props.intrinsic.get(mod.id)}
              missing={missing().get(mod.id)}
              onToggle={() => props.onToggle(mod)}
            />
          )}
        </For>
      </div>
    </div>
  );
}

type Missing = "length" | "text";

/** Everything worth knowing about a mod beyond its text, as tooltip sections (warnings first) */
function infoSections(mod: TabletModEntry, intrinsic?: IntrinsicNote, missing?: Missing): InfoSection[] {
  const out: InfoSection[] = [];
  if (missing === "length") {
    out.push({
      title: "Not in the stash search",
      text: "It doesn't fit in PoE's 250-character limit, so tablets with this mod are NOT highlighted. Unmark other mods to make room.",
      warn: true,
    });
  } else if (missing === "text" || intrinsic?.unsearchable) {
    out.push({ title: "Can't be searched for", text: "None of its text is unique enough for the stash search.", warn: true });
  }
  if (intrinsic && intrinsic.alsoMatches.length > 0) {
    out.push({
      title: "At some rolls, reads the same as",
      items: intrinsic.alsoMatches,
      text: "The stash search can't tell them apart, so marking this mod also highlights tablets (or waystones) with those.",
    });
  }
  if (mod.legacy) {
    out.push({
      title: "Legacy",
      text: "No longer rolls on new tablets (the game data gives it no spawn weight). Older tablets can still have it.",
    });
  }
  return out;
}

/** The details icon after a mod's text, when there's something to say */
function ModInfo(props: { sections: InfoSection[] }) {
  return (
    <Show when={props.sections.length > 0}>
      <InfoTip sections={props.sections} label="Mod details" warn={props.sections.some(x => x.warn)} />
    </Show>
  );
}

function TabletModRow(props: { mod: TabletModEntry; intrinsic?: IntrinsicNote; missing?: Missing; onToggle: () => void }) {
  const title = () =>
    `${props.mod.affix === "prefix" ? "Prefix" : "Suffix"}${props.mod.name ? ` "${props.mod.name}"` : ""}. ` +
    (props.mod.marked ? "Wanted: click to unmark." : "Click to mark as wanted.");
  return (
    <div
      class="mod-row mod-row--clickable"
      data-guide="tablets.row"
      classList={{ 'mod-row--good': props.mod.marked }}
      onClick={props.onToggle}
      {...pressable(props.onToggle)}
      aria-pressed={props.mod.marked}
      title={title()}
    >
      <Show when={props.mod.marked}>
        <span class="tier-icon tier-icon--1" aria-label="Wanted">&#9733;</span>
      </Show>
      <span class="mod-row__text mod-row__text--fit">{props.mod.text}</span>
      <ModInfo sections={infoSections(props.mod, props.intrinsic, props.missing)} />
      <TabletBadges mod={props.mod} />
    </div>
  );
}

/** The tablet type badge: always the last thing on a row, at its right edge */
function TabletBadges(props: { mod: TabletModEntry }) {
  return (
      <span
        class={`tier-badge tier-badge--tablet ${tabletTypeClass(tabletGroup(props.mod))}`}
        data-tip={props.mod.types.length === 0 ? "Rolls on every tablet type" : `Rolls only on ${tabletBadge(props.mod)}s`}
      >
        {tabletBadge(props.mod)}
      </span>
  );
}

/** A tablet checked with the map-check hotkey: its mods, wanted ones highlighted */
export function TabletCheck(props: { item: ItemData; list: TabletModList; intrinsic: Map<string, IntrinsicNote>; onToggle: (mod: TabletModEntry) => void }) {
  /** Implicit / built-in lines ("Adds Abysses to a Map", "10 uses remaining") aren't mods to mark */
  const rows = createMemo(() =>
    props.item.all_mods
      .filter(m => !m.affix_flag.implicit && !m.affix_flag.enchant)
      .map(m => ({ mod: m, matches: matchTabletLine(m.parsed_text || m.raw_text, props.list.mods, m.descriptor_name) })));
  const wantedCount = () => rows().filter(r => r.matches.some(x => x.marked)).length;

  return (
    <div class="mods-view__item-section" data-guide="tablets.checked">
      <div class="mods-view__header">
        <div class="mods-view__title-row">
          <span class="mods-view__label">Tablet:</span>
          <span class="mods-view__name">{props.item.name || props.item.type_line}</span>
          <Show when={wantedCount() > 0}>
            <span class="mods-view__wanted">&#9733; {wantedCount()} wanted</span>
          </Show>
        </div>
      </div>
      <div class="mods-view__mods">
        <div class="mod-list__header">
          <h3 class="mod-list__title">
            Modifiers
            <span class="mod-list__hint"> (click to mark as wanted)</span>
          </h3>
        </div>
        <div class="mod-list__items">
          <For each={rows()}>
            {(row) => <TabletCheckRow mod={row.mod} matches={row.matches} intrinsic={props.intrinsic} onToggle={props.onToggle} />}
          </For>
        </div>
      </div>
    </div>
  );
}

function TabletCheckRow(props: { mod: ItemModifier; matches: TabletModEntry[]; intrinsic: Map<string, IntrinsicNote>; onToggle: (mod: TabletModEntry) => void }) {
  const marked = () => props.matches.some(m => m.marked);
  /** Clicking marks / unmarks every known mod the line can be (usually one) */
  const toggle = () => {
    if (props.matches.length === 0) return;
    const target = !marked();
    for (const m of props.matches) if (m.marked !== target) props.onToggle(m);
  };
  const known = () => props.matches.length > 0;
  return (
    <div
      class="mod-row"
      classList={{ 'mod-row--clickable': known(), 'mod-row--good': marked() }}
      onClick={toggle}
      {...(known() ? pressable(toggle) : {})}
      title={known() ? (marked() ? "Wanted: click to unmark" : "Click to mark as wanted") : "Not in the known tablet mod list"}
    >
      <Show when={marked()}>
        <span class="tier-icon tier-icon--1" aria-label="Wanted">&#9733;</span>
      </Show>
      <span class="mod-row__text mod-row__text--fit">{props.mod.parsed_text || props.mod.raw_text}</span>
      <Show when={props.matches[0]}>
        {(m) => (
          <>
            <ModInfo sections={infoSections(m(), props.intrinsic.get(m().id))} />
            <TabletBadges mod={m()} />
          </>
        )}
      </Show>
    </div>
  );
}
