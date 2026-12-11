/**
 * TradeResultDetail - the expanded result: "does it fit my build?".
 * Top to bottom (user's layout, Dec 5 2026):
 * - the item panel across the full width ("include ALL item details so no
 *   questions are left unanswered"): base and class, the states that lock
 *   the item, every property as the game shows it (augmented values blue),
 *   weapon DPS, item level, sockets, requirements, in columns across. Values
 *   the card shows are repeated on purpose (Compact folds them);
 * - mods grouped the way players read them: enchant / implicit / augment, then
 *   Prefixes and Suffixes (with "2 of 3" so open affixes show), then mods
 *   without an affix side (uniques, crafted ...);
 * - per line: tier, text, the roll range of its tier (from the listing's own
 *   data) and a mark on the stats the search filtered on;
 * - the listing: ↻ (re-check) in the gutter left of the item panel, seller,
 *   listing date and the last check's result in its tooltip.
 */

import { For, Show, type JSX } from "solid-js";
import type { ModDetail, ResultColumn, TradeResultItem } from "../../types";
import { getTierBadgeClass, stripMarkup } from "../../utils/tradeResultUtils";
import { listingStatus } from "../../utils/listingStatus";
import { ItemArt } from "./ItemArt";
import { AFFIX_SECTIONS, affixCount, affixLines, formatAge, isCorruptionEnchant, isFracturedLine, itemNumbers, maxAffixes, mutatedLabel, lockChips } from "../../utils/resultColumns";
import type { ItemProperty } from "../../types";

/** A property value's colour, from GGG's value type: 1 augmented (changed by
 *  the item's mods: the game's blue), 4-7 fire / cold / lightning / chaos damage */
const VALUE_TYPES: Record<number, string> = { 1: "aug", 4: "fire", 5: "cold", 6: "lightning", 7: "chaos" };

interface PropRow {
  label: string;
  values: { text: string; kind?: string }[];
}

/** A property as the game writes it: "{0}" placeholders filled in (display
 *  mode 3), else "Name: values" */
function propRow(p: ItemProperty): PropRow | null {
  const name = stripMarkup(p.name);
  const vals = p.values.map(([text, type]) => ({ text: stripMarkup(text), kind: VALUE_TYPES[type] }));
  if (vals.length === 0) return null;
  if (/\{\d+\}/.test(name)) {
    return { label: name.replace(/\{(\d+)\}/g, (_, i) => vals[Number(i)]?.text ?? ""), values: [] };
  }
  return { label: name, values: vals };
}

/** Hover text of a line tag, where the word alone could mislead */
const TAG_TITLES: Record<string, string> = {
  Fractured: "Fractured: this mod is locked and can't be changed or removed",
  Corruption:
    "Added when the item was corrupted (a corruption enhancement). The trade site lists it as a plain enchant; " +
    "Agora infers the source: on corrupted PoE2 gear every enchant except anoints (\"Allocates …\") comes from corruption.",
};

interface TradeResultDetailProps {
  item: TradeResultItem;
  /** The list's columns: values shown there aren't repeated here */
  columns?: ResultColumn[];
  /** Re-check that the listing is still listed (and its current price) */
  onRefresh?: (item: TradeResultItem) => void;
  /** Add this listing's mods to the stat filters (each at its rolled value) */
  onAddMods?: (item: TradeResultItem) => void;
  checking?: boolean;
  /** Detailed density: this panel is the listing's card (user, Dec 5 2026:
   *  the summary row above it repeated what the panel shows). `title` leads
   *  the panel's first line (the name, beaten mark, "No longer listed"),
   *  `deal` sits at its right (price, Purchase), `lead` (the compare star)
   *  above ↻ in the gutter. */
  title?: JSX.Element;
  deal?: JSX.Element;
  lead?: JSX.Element;
}

interface ModGroup {
  key: string;
  title: string;
  /** "2 of 3" for prefixes / suffixes */
  count?: string;
  lines: ModDetail[];
  /** Per line: its place in a run of lines from the same affix (a hybrid
   *  affix: one prefix, two lines), null when it stands alone */
  runs: (Run | null)[];
}

interface Run {
  pos: "first" | "mid" | "last";
  /** The affix name(s) and tier(s), for the tooltip */
  names: string;
}

/** The affixes feeding a line, as a key ("" = none named) */
const affixKey = (l: ModDetail) => (l.affix_names ?? []).filter((n) => n).slice().sort().join("|");

/**
 * Hybrid affixes (Dec 5 2026, user: "Heavenly" = 35% increased ES + 32 max
 * Mana showed as two P2 rows, which read as two mods; the count "3 of 3" was
 * right): lines fed by the same named affix(es) are put next to each other
 * (in the order the first appears) and marked as a run, so the row shows the
 * tier once and a connector joins its lines.
 */
function withRuns(lines: ModDetail[], side: "prefix" | "suffix"): { lines: ModDetail[]; runs: (Run | null)[] } {
  const order: string[] = [];
  const byKey = new Map<string, ModDetail[]>();
  lines.forEach((l, i) => {
    const k = affixKey(l) || `#${i}`;
    if (!byKey.has(k)) { byKey.set(k, []); order.push(k); }
    byKey.get(k)!.push(l);
  });
  // Best tier first (user, Dec 5 2026): T1 is the best; a run (hybrid) by
  // its best line; lines without a tier (or the essences' "P0") last; ties
  // keep the listing's order
  const best = (k: string) => Math.min(...byKey.get(k)!.map((l) => sideTier(l, side)));
  order.sort((a, b) => best(a) - best(b));
  const out: ModDetail[] = [];
  const runs: (Run | null)[] = [];
  for (const k of order) {
    const group = byKey.get(k)!;
    group.forEach((l, i) => {
      out.push(l);
      if (group.length < 2) { runs.push(null); return; }
      const names = (l.affix_names ?? []).map((n, j) => `"${n}"${l.affix_tiers?.[j] ? ` (${l.affix_tiers[j]})` : ""}`).join(" + ");
      runs.push({ pos: i === 0 ? "first" : i === group.length - 1 ? "last" : "mid", names });
    });
  }
  return { lines: out, runs };
}

/** A line's best tier number on one side ("P4 + P2" on the prefix side: 2);
 *  Infinity without one (0 = no tier: essence / crafted mods carry "P0") */
function sideTier(l: ModDetail, side: "prefix" | "suffix"): number {
  const letter = side === "prefix" ? "P" : "S";
  const labels = l.affix_tiers && l.affix_tiers.length > 0 ? l.affix_tiers : l.tier.split("+").map((t) => t.trim());
  const nums = labels
    .filter((t) => t.toUpperCase().startsWith(letter) || !/^[PS]/i.test(t))
    .map((t) => parseInt(t.replace(/^\D+/, ""), 10))
    .filter((n) => Number.isFinite(n) && n > 0);
  return nums.length > 0 ? Math.min(...nums) : Number.POSITIVE_INFINITY;
}

/** Groups of a few lines with no tier (enchant, implicit, augment ...): one
 *  row each, the label beside its lines flowing across (user, Dec 5 2026:
 *  a heading row + indented lines wasted the width) */
const INLINE_GROUPS = new Set(["enchant", "implicit", "rune", "utility", "scourge"]);

const SECTION_TITLES: Record<string, string> = {
  enchant: "Enchant",
  implicit: "Implicit",
  explicit: "Explicit",
  fractured: "Fractured",
  crafted: "Crafted",
  desecrated: "Desecrated",
  scourge: "Scourge",
  utility: "Utility",
};


function fmt(v: number): string {
  return Number.isInteger(v) ? String(v) : v.toFixed(2).replace(/\.?0+$/, "");
}

function rangeText(ranges: [number, number][] | undefined): string {
  if (!ranges || ranges.length === 0) return "";
  return ranges.map(([lo, hi]) => (lo === hi ? fmt(lo) : `${fmt(lo)}–${fmt(hi)}`)).join(" to ");
}

export function TradeResultDetail(props: TradeResultDetailProps) {
  const details = () => props.item.mod_details ?? [];

  const groups = (): ModGroup[] => {
    const all = details();
    const out: ModGroup[] = [];
    const push = (key: string, title: string, lines: ModDetail[], count?: string) => {
      if (lines.length === 0) return;
      // Prefixes / suffixes: a hybrid affix's lines together (withRuns)
      if (key === "prefix" || key === "suffix") out.push({ key, title, count, ...withRuns(lines, key) });
      else out.push({ key, title, lines, count, runs: lines.map(() => null) });
    };
    push("enchant", "Enchant", all.filter((l) => l.section === "enchant"));
    push("implicit", "Implicit", all.filter((l) => l.section === "implicit"));
    push("rune", props.item.is_poe2 ? "Augment" : "Rune", all.filter((l) => l.section === "rune"));
    const max = maxAffixes(props.item);
    for (const [side, title] of [["prefix", "Prefixes"], ["suffix", "Suffixes"]] as const) {
      const lines = affixLines(props.item, side);
      const n = affixCount(lines, side);
      push(side, title, lines, max != null ? `${n} of ${max}` : String(n));
    }
    for (const section of ["explicit", "fractured", "crafted", "desecrated", "scourge", "utility"]) {
      push(section, SECTION_TITLES[section], all.filter((l) => l.section === section && !(AFFIX_SECTIONS.has(l.section) && l.affix)));
    }
    return out;
  };

  const inlineGroups = () => groups().filter((g) => INLINE_GROUPS.has(g.key));
  const listedGroups = () => groups().filter((g) => !INLINE_GROUPS.has(g.key));

  /** Tags of a line: where it came from, when the group title doesn't say it.
   *  Desecrated is tagged on every desecrated line (also when the whole item is
   *  desecrated): the trade site marks each one, and players need to see which. */
  const lineTags = (l: ModDetail, groupKey: string): string[] => {
    const tags: string[] = [];
    // PoE2 fractured mods sit in the explicit list (domain "fractured"), like
    // desecrated ones: tagged by domain too (only the PoE1 section was before)
    if (isFracturedLine(l) && groupKey !== "fractured") tags.push("Fractured");
    if (groupKey === "prefix" || groupKey === "suffix") {
      if (l.section === "crafted") tags.push("Crafted");
    }
    if (isCorruptionEnchant(props.item, l)) tags.push("Corruption");
    if (l.section === "veiled") tags.push("Unrevealed");
    else if ((l.domain === "desecrated" || l.section === "desecrated") && groupKey !== "desecrated") tags.push("Desecrated");
    // Essence mods are crafted (PoE2: domain "crafted" inside the explicit list)
    if (l.domain === "crafted" && l.section !== "crafted") tags.push("Crafted");
    if (l.mutated) tags.push(mutatedLabel(props.item.is_poe2));
    return tags;
  };

  /** "✓ Still listed · 14:32" / "Couldn't check" after a check */
  const checkResult = () => {
    const st = listingStatus(props.item.id);
    if (!st || (st.state !== "available" && st.state !== "error")) return null;
    const time = new Date(st.at).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });
    return st.state === "error"
      ? { text: "Couldn't check", tip: `Couldn't check this listing: ${st.message ?? "unknown error"}`, error: true }
      : { text: `✓ Still listed · ${time}`, tip: `Checked at ${new Date(st.at).toLocaleTimeString()}: still for sale`, error: false };
  };

  // ---- Meta: the listing ----
  const meta = () => {
    const item = props.item;
    const rows: { label: string; value: string; title?: string }[] = [];
    rows.push({ label: "Seller", value: item.seller });
    const d = new Date(item.listed_time);
    if (Number.isFinite(d.getTime())) {
      const age = formatAge(item.listed_time);
      rows.push({ label: "Listed", value: `${d.toLocaleDateString()} (${age === "now" ? "just now" : `${age} ago`})`, title: d.toLocaleString() });
    }
    return rows;
  };

  /** The listing's tooltip (on ↻): seller, listing date, the last check's
   *  result, then what the button does (user, Dec 5 2026: they were a line at
   *  the bottom, the least important data) */
  const listingTip = () => {
    const lines = meta().map((m) => `${m.label}: ${m.value}`);
    const r = checkResult();
    if (r) lines.push(r.error ? r.tip : r.text);
    if (props.onRefresh) {
      lines.push("", props.checking
        ? "Checking…"
        : "Click to check if it's still listed: fetches the listing again, to see if it's still for sale and at what price (1 trade request)");
    }
    return lines.join("\n");
  };

  // ---- The item panel: every detail of the item ----
  /** The item class: GGG's first property without values ("Body Armour", "Bow") */
  const itemClass = () => {
    const p = (props.item.properties ?? []).find((x) => x.values.length === 0 && !/\{\d+\}/.test(x.name));
    return p ? stripMarkup(p.name) : null;
  };
  const baseType = () => props.item.base_type || props.item.type_line;
  const properties = () => (props.item.properties ?? []).map(propRow).filter((r): r is PropRow => r != null);
  /** Weapon damage per second (computed like the card's DPS facts) */
  const damage = () => {
    const nums = itemNumbers(props.item);
    return (["dps", "pdps", "edps"] as const)
      .map((k) => ({ label: k === "dps" ? "DPS" : k === "pdps" ? "Physical DPS" : "Elemental DPS", n: nums.get(k) }))
      .filter((d) => d.n)
      .map((d) => ({ label: d.label, value: d.n!.display }));
  };
  const requirements = () => (props.item.requirements ?? [])
    .map(propRow)
    .filter((r): r is PropRow => r != null)
    .map((r) => (r.values.length === 0 ? r.label : `${r.label} ${r.values.map((v) => v.text).join(", ")}`));
  /** Only the states that lock the item (Corrupted, Mirrored ...): the other
   *  tags belong to a mod and are shown on it */
  const locks = () => lockChips(props.item);

  return (
    <div class="rd">
      {/* Layout (user, Dec 5 2026): the item's own stats across the top, then
          the mods, then the listing (seller, date, re-check) small at the
          bottom right: the least important. Only the states that lock the
          item are tagged here (the mechanics are on their mods); no note
          (it only repeats the price). */}
      {/* The listing: ↻ in the gutter left of the item panel (under the
          card's star), with seller, listing date and the last check's result
          in its tooltip; its ring turns green / amber after a check. Never
          `disabled` (a disabled button gets no hover, so no tooltip): a second
          click while checking is ignored. Without a re-check (no onRefresh),
          an "i" carries the same tooltip. */}
      <Show when={props.lead}>
        <div class="rd__lead">{props.lead}</div>
      </Show>
      <Show
        when={props.onRefresh}
        fallback={<span class="rd__check rd__check--info" tabindex="0" role="note" aria-label={meta().map((m) => `${m.label} ${m.value}`).join(", ")} data-tip={listingTip()}>i</span>}
      >
        <button
          type="button"
          class={`rd__check${checkResult() ? (checkResult()!.error ? " rd__check--error" : " rd__check--ok") : ""}`}
          aria-busy={props.checking}
          aria-label={`Check if still listed. ${meta().map((m) => `${m.label} ${m.value}`).join(", ")}${checkResult() ? `. ${checkResult()!.text}` : ""}`}
          data-tip={listingTip()}
          onClick={(e) => { e.stopPropagation(); if (!props.checking) props.onRefresh!(props.item); }}
        >
          <span class="rd__check-icon" classList={{ "rd__check-icon--busy": props.checking }} aria-hidden="true">↻</span>
        </button>
      </Show>
      {/* Under ↻: this listing's mods into the stat filters, to narrow a broad search */}
      <Show when={props.onAddMods && ((props.item.mod_details ?? []).some((m) => m.stat_id) || (props.item.states ?? []).length > 0)}>
        <button
          type="button"
          class="rd__check rd__add-mods"
          aria-label="Add this listing's mods and item states to the filters"
          data-tip="Add this listing's mods to the search's stat filters (each with its rolled value as the minimum) and its item states (Corrupted, Mirrored, …) as Yes, to narrow it"
          onClick={(e) => { e.stopPropagation(); props.onAddMods!(props.item); }}
        >
          <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2"
            stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
            <path d="M3.5 5h17l-6.5 7.5v6l-4 2v-8z" />
          </svg>
        </button>
      </Show>

      <section class="rd__item" classList={{ "rd__item--art": !!props.item.icon, "rd__item--deal": !!props.deal }} aria-label="Item details">
        {/* The item's art with its sockets (and what's in them), left of its stats */}
        <Show when={props.item.icon}>
          <ItemArt item={props.item} />
        </Show>
        <div class="rd__item-main">
        <Show when={props.title}>
          <div class="rd__item-title">{props.title}</div>
        </Show>
        <div class="rd__item-head">
          <span class="rd__item-base">{baseType()}</span>
          <Show when={itemClass()}>{(c) => <span class="rd__item-class">{c()}</span>}</Show>
          {/* (Detailed: on the name's line instead, from the title) */}
          <Show when={locks().length > 0 && !props.title}>
            <span class="rd__states" aria-label="Item state">
              <For each={locks()}>
                {(c) => <span class={`influence-chip ${c.cls}`} data-tip={c.title}>{c.label}</span>}
              </For>
            </span>
          </Show>
        </div>
        <Show when={properties().length > 0 || damage().length > 0 || props.item.ilvl || props.item.sockets || requirements().length > 0}>
          <dl class="rd__props">
            <For each={properties()}>
              {(r) => (
                <div class="rd__prop">
                  <dt>{r.label}</dt>
                  <Show when={r.values.length > 0}>
                    <dd>
                      <For each={r.values}>
                        {(v, i) => <><Show when={i() > 0}>, </Show><span class={v.kind ? `rd__pv rd__pv--${v.kind}` : "rd__pv"}>{v.text}</span></>}
                      </For>
                    </dd>
                  </Show>
                </div>
              )}
            </For>
            <For each={damage()}>
              {(d) => (
                <div class="rd__prop rd__prop--calc" data-tip="Calculated from the damage and attack speed above">
                  <dt>{d.label}</dt>
                  <dd><span class="rd__pv">{d.value}</span></dd>
                </div>
              )}
            </For>
            <Show when={props.item.ilvl}>
              <div class="rd__prop"><dt>Item Level</dt><dd><span class="rd__pv">{props.item.ilvl}</span></dd></div>
            </Show>
            <Show when={props.item.sockets}>
              {(sk) => <div class="rd__prop"><dt>Sockets</dt><dd><span class="rd__pv rd__sockets">{sk()}</span></dd></div>}
            </Show>
            <Show when={requirements().length > 0}>
              <div class="rd__prop rd__prop--wide"><dt>Requires</dt><dd><span class="rd__pv">{requirements().join(", ")}</span></dd></div>
            </Show>
          </dl>
        </Show>
        </div>
        {/* Detailed: the price and Purchase at the panel's right */}
        <Show when={props.deal}>
          <div class="rd__deal" data-guide="trade.deal">{props.deal}</div>
        </Show>
      </section>

      <Show when={groups().length > 0} fallback={<div class="rd__none">No mods</div>}>
        {/* Short groups without tiers (enchant, implicit, augment ...): one
            row each, the label beside its lines */}
        <Show when={inlineGroups().length > 0}>
          <dl class="rd__inline-groups">
            <For each={inlineGroups()}>
              {(g) => (
                <div class={`rd__inline-group rd__group--${g.key}`}>
                  <dt class="rd__group-title">{g.title}</dt>
                  <dd class="rd__inline-lines">
                    <For each={g.lines}>
                      {(l) => (
                        <span
                          class={`rd__inline rd__line--${l.section}${l.searched ? " rd__inline--searched" : ""}`}
                          data-tip={l.searched ? "A stat your search filtered on" : undefined}
                        >
                          <span class="rd__text">
                            {l.text}
                            <Show when={rangeText(l.ranges)}>
                              {(r) => <span class="rd__range" data-tip="Roll range of this tier"> [{r()}]</span>}
                            </Show>
                            <For each={lineTags(l, g.key)}>
                              {(t) => <span class={`rd__tag rd__tag--${t.toLowerCase()}`} data-tip={TAG_TITLES[t]}>{t}</span>}
                            </For>
                            <Show when={l.searched}><span class="rc-sr"> (searched)</span></Show>
                          </span>
                        </span>
                      )}
                    </For>
                  </dd>
                </div>
              )}
            </For>
          </dl>
        </Show>
        <div class="rd__groups">
          <For each={listedGroups()}>
            {(g) => (
              <section class={`rd__group rd__group--${g.key}`} aria-label={g.title}>
                <h4 class="rd__group-title">
                  {g.title}
                  <Show when={g.count}><span class="rd__group-count"> · {g.count}</span></Show>
                </h4>
                <ul class="rd__lines">
                  <For each={g.lines}>
                    {(l, i) => {
                      const run = () => g.runs[i()];
                      const runTip = () => {
                        const r = run();
                        return r ? `One affix, ${r.names}, gives several lines: it counts once` : undefined;
                      };
                      return (
                      <li
                        class={`rd__line rd__line--${l.section}${run() ? ` rd__line--run rd__line--run-${run()!.pos}` : ""}${l.searched ? " rd__line--searched" : ""}`}
                        data-tip={[l.searched ? "A stat your search filtered on" : null, runTip()].filter(Boolean).join("\n") || undefined}
                      >
                        {/* A hybrid's tier shows once, on its first line; a
                            connector in this column joins the rest */}
                        <span class="rd__tier">
                          <Show when={l.tier && (!run() || run()!.pos === "first")}>
                            <span class={`tier-badge ${getTierBadgeClass(l.tier)}`}>{l.tier}</span>
                          </Show>
                        </span>
                        <span class="rd__text">
                          <Show when={run() && run()!.pos !== "first"}><span class="rc-sr">(same affix) </span></Show>
                          {l.text}
                          <Show when={rangeText(l.ranges)}>
                            {(r) => <span class="rd__range" data-tip="Roll range of this tier"> [{r()}]</span>}
                          </Show>
                          <For each={lineTags(l, g.key)}>
                            {(t) => <span class={`rd__tag rd__tag--${t.toLowerCase()}`} data-tip={TAG_TITLES[t]}>{t}</span>}
                          </For>
                          <Show when={run()?.pos === "first"}>
                            <span class="rd__tag rd__tag--hybrid">Hybrid</span>
                          </Show>
                          <Show when={l.searched}><span class="rc-sr"> (searched)</span></Show>
                        </span>
                      </li>
                      );
                    }}
                  </For>
                </ul>
              </section>
            )}
          </For>
        </div>
      </Show>

    </div>
  );
}
