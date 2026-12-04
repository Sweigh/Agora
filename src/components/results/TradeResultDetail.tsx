/**
 * TradeResultDetail - the expanded result: "does it fit my build?".
 * Nothing the card already shows is repeated:
 * - one meta line: seller, listing date, item level / quality (unless on the
 *   card), the properties that aren't card facts or columns;
 * - mods grouped the way players read them: enchant / implicit / augment, then
 *   Prefixes and Suffixes (with "2 of 3" so open affixes show), then mods
 *   without an affix side (uniques, crafted ...);
 * - per line: tier, text, the roll range of its tier (from the listing's own
 *   data) and a mark on the stats the search filtered on.
 */

import { For, Show } from "solid-js";
import type { ModDetail, ResultColumn, TradeResultItem } from "../../types";
import { getQuality, getTierBadgeClass, stripMarkup } from "../../utils/tradeResultUtils";
import { listingStatus } from "../../utils/listingStatus";
import { AFFIX_SECTIONS, affixCount, affixLines, cardFacts, formatAge, isCorruptionEnchant, isFracturedLine, itemNumbers, maxAffixes, mutatedLabel } from "../../utils/resultColumns";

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
      if (lines.length > 0) out.push({ key, title, lines, count });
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

  // ---- Meta: only what the card doesn't show ----
  const meta = () => {
    const item = props.item;
    const cols = props.columns ?? [];
    const propCols = new Set(cols.filter((c) => c.kind === "prop").map((c) => c.key));
    const facts = cardFacts(item, props.columns);
    const nums = itemNumbers(item);
    const shown = new Set<string>();
    for (const key of [...facts.map((f) => f.key), ...propCols]) for (const p of nums.get(key)?.props ?? []) shown.add(p);

    const rows: { label: string; value: string; title?: string }[] = [];
    rows.push({ label: "Seller", value: item.seller });
    const d = new Date(item.listed_time);
    if (Number.isFinite(d.getTime())) {
      const age = formatAge(item.listed_time);
      rows.push({ label: "Listed", value: `${d.toLocaleDateString()} (${age === "now" ? "just now" : `${age} ago`})`, title: d.toLocaleString() });
    }
    if (item.ilvl && !propCols.has("ilvl")) rows.push({ label: "iLvl", value: String(item.ilvl) });
    const q = getQuality(item);
    if (q && !propCols.has("quality") && !facts.some((f) => f.key === "quality")) rows.push({ label: "Quality", value: `${q}%` });
    for (const p of item.properties ?? []) {
      const name = stripMarkup(p.name);
      const lower = name.toLowerCase();
      if (p.values.length === 0 || lower === "quality" || shown.has(lower) || name.includes("{")) continue;
      rows.push({ label: name, value: p.values.map((v) => stripMarkup(v[0])).join(", ") });
    }
    return rows;
  };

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
                    {(l) => (
                      <li
                        class={`rd__line rd__line--${l.section}`}
                        classList={{ 'rd__line--searched': l.searched }}
                        data-tip={l.searched ? "A stat your search filtered on" : undefined}
                      >
                        <span class="rd__tier">
                          <Show when={l.tier}>
                            <span class={`tier-badge ${getTierBadgeClass(l.tier)}`}>{l.tier}</span>
                          </Show>
                        </span>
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
                      </li>
                    )}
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
