/**
 * TradeResultDetail - the expanded result: "does it fit my build?".
 * - one meta line: seller, listing date, the re-check;
 * - the item panel (Dec 5 2026, user: "include ALL item details so no
 *   questions are left unanswered"): class and base, every property as the
 *   game shows it (augmented values blue), weapon DPS, item level,
 *   requirements, sockets, every status tag, the listing's note. Beside the
 *   mods in wide lists (the half that was empty), above them in narrow ones;
 *   values the card shows are repeated here on purpose (Compact folds them);
 * - mods grouped the way players read them: enchant / implicit / augment, then
 *   Prefixes and Suffixes (with "2 of 3" so open affixes show), then mods
 *   without an affix side (uniques, crafted ...);
 * - per line: tier, text, the roll range of its tier (from the listing's own
 *   data) and a mark on the stats the search filtered on.
 */

import { For, Show } from "solid-js";
import type { ModDetail, ResultColumn, TradeResultItem } from "../../types";
import { getTierBadgeClass, stripMarkup } from "../../utils/tradeResultUtils";
import { listingStatus } from "../../utils/listingStatus";
import { AFFIX_SECTIONS, affixCount, affixLines, formatAge, isCorruptionEnchant, isFracturedLine, itemNumbers, maxAffixes, mutatedLabel, statusChips } from "../../utils/resultColumns";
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
  checking?: boolean;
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
function withRuns(lines: ModDetail[]): { lines: ModDetail[]; runs: (Run | null)[] } {
  const order: string[] = [];
  const byKey = new Map<string, ModDetail[]>();
  lines.forEach((l, i) => {
    const k = affixKey(l) || `#${i}`;
    if (!byKey.has(k)) { byKey.set(k, []); order.push(k); }
    byKey.get(k)!.push(l);
  });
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
      if (key === "prefix" || key === "suffix") out.push({ key, title, count, ...withRuns(lines) });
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
  const states = () => statusChips(props.item);

  return (
    <div class="rd">
      <dl class="rd__meta">
        <For each={meta()}>
          {(m) => (
            <div class="rd__meta-item" data-tip={m.title}>
              <dt>{m.label}</dt>
              <dd>{m.value}</dd>
            </div>
          )}
        </For>
        {/* Was ↻ on every card; "Re-check listings" above the list does the page */}
        <Show when={props.onRefresh}>
          <div class="rd__meta-item rd__meta-item--action">
            <button
              type="button"
              class="rd__check"
              disabled={props.checking}
              title={props.checking ? "Checking…" : "Fetch the listing again: is it still for sale, and at what price? (1 trade request)"}
              onClick={(e) => { e.stopPropagation(); if (!props.checking) props.onRefresh!(props.item); }}
            >
              <span class="rd__check-icon" classList={{ "rd__check-icon--busy": props.checking }} aria-hidden="true">↻</span>
              {props.checking ? "Checking…" : "Check if still listed"}
            </button>
            {/* The last check's result (was on the card, where it took the
                item column's room: user feedback, Dec 3 2026) */}
            <Show when={checkResult()}>
              {(r) => <span class="rd__check-status" classList={{ "rd__check-status--error": r().error }} data-tip={r().tip}>{r().text}</span>}
            </Show>
          </div>
        </Show>
      </dl>

      <div class="rd__body">
      <section class="rd__item" aria-label="Item details">
        <div class="rd__item-head">
          <span class="rd__item-base">{baseType()}</span>
          <Show when={itemClass()}>{(c) => <span class="rd__item-class">{c()}</span>}</Show>
        </div>
        <Show when={properties().length > 0 || damage().length > 0}>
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
          </dl>
        </Show>
        <dl class="rd__props rd__props--more">
          <Show when={props.item.ilvl}>
            <div class="rd__prop"><dt>Item Level</dt><dd><span class="rd__pv">{props.item.ilvl}</span></dd></div>
          </Show>
          <Show when={props.item.sockets}>
            {(sk) => <div class="rd__prop"><dt>Sockets</dt><dd><span class="rd__pv rd__sockets">{sk()}</span></dd></div>}
          </Show>
          <Show when={requirements().length > 0}>
            <div class="rd__prop"><dt>Requires</dt><dd><span class="rd__pv">{requirements().join(", ")}</span></dd></div>
          </Show>
        </dl>
        <Show when={states().length > 0}>
          <div class="rd__states" aria-label="Item state">
            <For each={states()}>
              {(c) => <span class={`influence-chip ${c.cls}`} data-tip={c.title}>{c.label}</span>}
            </For>
          </div>
        </Show>
        <Show when={props.item.note}>
          {(n) => <p class="rd__note" data-tip="The seller's note on the listing"><span class="rd__note-label">Note</span> {n()}</p>}
        </Show>
      </section>

      <Show when={groups().length > 0} fallback={<div class="rd__none">No mods</div>}>
        <div class="rd__groups">
          <For each={groups()}>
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
    </div>
  );
}
