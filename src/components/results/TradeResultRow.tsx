/**
 * TradeResultRow - one trade result as a compact card, built for comparison:
 *
 *   [v *] Name  Base                 | 22%   37%   31%  (one cell per column) |  1.00 div
 *         EV 180 · chips · beaten · 75d                                       |  [Buy]
 *
 * - Cells: the listing's value for each column (what the search filtered on),
 *   aligned with the list's header (ResultColumnsHeader). Without columns
 *   (e.g. a live feed mixing searches) the searched lines are listed as text.
 * - Status tags are on every card (critical ones first). A stat value that
 *   comes from a mechanic (fractured, desecrated, crafted, mutated) is coloured
 *   like its tag with the tag's letter beside it ("24–37 D", SourceBadges) and
 *   the tag in its tooltip; that tag then leaves the name column (Cell.sources).
 *   "≈ value" only when the list mixes currencies.
 * - Tiers, roll ranges, item level and the full mod list are in the expanded view
 *   (always open in the Detailed density; see utils/resultDensity.ts).
 * - Price and Purchase form one "deal" panel at the right of every card
 *   (.rc__deal: divider + its own tint, full card height), so the stat columns
 *   never run under them (Dec 3 2026). Re-checking a listing (↻) is in its
 *   expanded details, and for the whole page above the list.
 * - Availability (utils/listingStatus): ↻ re-checks the listing; a listing found
 *   gone (re-check or purchase attempt) is crossed out, a repriced one shows
 *   its old price.
 * Click to expand: no arrow any more (Dec 3 2026); hovering the card shows a
 * small tab on its bottom edge (.rc__expand), which is also the keyboard
 * control (visible on focus). The compare star has the left column to itself.
 */

import { For, Show, createEffect, createSignal, on, onCleanup } from "solid-js";
import type { JSX } from "solid-js";
import type { ResultColumn, TradeResultItem } from "../../types";
import { TradeResultDetail } from "./TradeResultDetail";
import { PurchaseButton } from "./PurchaseButton";
import { listingStatus } from "../../utils/listingStatus";
import type { ResultDensity } from "../../utils/resultDensity";
import {
  formatAmount,
  formatPrice,
  getCurrencyAbbrev,
  getFrameTypeClass,
  getTierBadgeClass,
  itemFrame,
} from "../../utils/tradeResultUtils";
import {
  cardFacts,
  cellFor,
  itemNumbers,
  categoryTag,
  filledLabel,
  labelsWithin,
  statusChips,
  lockChips,
  sourceLabel,
  sourceShort,
  SOURCE_CHIP,
  type ModSource,
  type FactColumn,
  type ResultSort,
  rollQuality,
  withSourceBadge,
  formatAge,
  listedTitle,
} from "../../utils/resultColumns";

interface TradeResultRowProps {
  result: TradeResultItem;
  isExpanded: boolean;
  onToggleExpand: (id: string) => void;
  /** Comparison star; omitted where there's no comparison panel (live feed) */
  isStarred?: boolean;
  onToggleStar?: (id: string) => void;
  onPurchaseClick?: (result: TradeResultItem) => void;
  purchaseState?: 'idle' | 'loading' | 'success' | 'error';
  /** True while a purchase for ANOTHER listing is pending (single shared trade webview) */
  purchaseBlocked?: boolean;
  isTradeAuthed?: boolean | null;
  /** Price in the game's base unit (PoE2 ex, PoE1 c) from live rates, or null */
  priceInBase?: (amount: number, currency: string) => { value: number; unit: string } | null;
  /** The list's columns (visible ones); undefined = no column layout */
  columns?: ResultColumn[];
  /** Searched stats that don't fit as columns: listed under the values as filled-in text */
  extraColumns?: ResultColumn[];
  /** Every searched column (labels are unique across all of them) */
  allColumns?: ResultColumn[];
  /** A listing that costs the same or less and is at least as good on every column */
  beatenBy?: TradeResultItem | null;
  /** Scroll to / highlight another listing (the "beaten by" link) */
  onShowListing?: (id: string) => void;
  /** Show "≈ value in base unit" (only useful when the list mixes currencies); default true */
  showEquiv?: boolean;
  /** Re-check whether the listing is still listed (↻); omitted = no button */
  onRefresh?: (result: TradeResultItem) => void;
  /** The unique the search names: an unidentified listing of it shows this name */
  searchedUnique?: string | null;
  /** Add the listing's mods to the stat filters; omitted = no button */
  onAddMods?: (result: TradeResultItem) => void;
  /** Detail level of the list (default relaxed); detailed = the mod list always open */
  density?: ResultDensity;
  /** Shown first on the card's meta line (Live feed, Compact, a mixed feed: the
   *  search's name, which otherwise sits on a line above the card) */
  metaLead?: JSX.Element;
  /** First line of the Purchase button's tip (Live feed: the listing's age) */
  purchaseNote?: string;
  /** The item-stat column (pDPS / eDPS / DPS or AR / EV / ES; Relaxed and
   *  Detailed): each value sorts the whole search by it */
  facts?: FactColumn[];
  sort?: ResultSort;
  onSort?: (col: ResultColumn) => void;
  /** Sort key of a re-sort in progress (the buttons wait) */
  sortingKey?: string | null;
}


/** DOM id of a result card (the "beaten by" link scrolls to it) */
export const resultCardId = (id: string) => `rc-${id}`;

/** One clock for every card's listing age ("3h"), started by the first card:
 *  the ages stay current while a list is open */
const [ageNow, setAgeNow] = createSignal(Date.now());
let ageTimer: number | undefined;
function startAgeClock() {
  if (ageTimer === undefined) ageTimer = window.setInterval(() => setAgeNow(Date.now()), 60_000);
}

/** A listing's name, shown up to this many characters (then "…") */
const NAME_MAX = 20;

export function TradeResultRow(props: TradeResultRowProps) {
  // An unidentified unique comes without a name: when the search was for one
  // unique by name, it is that unique (user, Dec 11 2026: "Armoured Cap" didn't
  // say it was the Alpha's Howl searched for); its "Unidentified" tag stays
  const displayName = () =>
    props.result.name
    || (props.searchedUnique && props.result.identified === false && itemFrame(props.result) === 3 ? props.searchedUnique : "")
    || props.result.type_line;

  /** The name as shown: at most NAME_MAX characters, then "…" (user, Dec 11
   *  2026: a magic item's long name still stretched the item column; the
   *  stats matter, the name rarely). The full name is in its tooltip. */
  const shortName = () => {
    const n = displayName();
    return n.length > NAME_MAX ? `${n.slice(0, NAME_MAX).trimEnd()}…` : n;
  };
  const nameCut = () => shortName() !== displayName();
  /** The name's content: the short form, the full one for screen readers */
  const nameText = () => (
    <Show when={nameCut()} fallback={displayName()}>
      <span aria-hidden="true">{shortName()}</span>
      <span class="rc-sr">{displayName()}</span>
    </Show>
  );

  const detailed = () => props.density === "detailed";
  const compact = () => props.density === "compact";

  /** How long ago it was listed ("now", "12m", "3h", "5d"; "" if unknown):
   *  beside Purchase on every card (user, Dec 13 2026: how fast items like it
   *  sell). Before, it was only in the details. */
  startAgeClock();
  const age = () => formatAge(props.result.listed_time, ageNow());
  const ageWords = (a: string) => (a === "now" ? "Listed just now" : `Listed ${a} ago`);

  const handleRowClick = (e: MouseEvent) => {
    if (detailed()) return; // every listing's details are open already
    // Buttons inside the card do their own thing
    const target = e.target as HTMLElement;
    if (
      target.closest('.trade-result-row__star-btn') ||
      target.closest('.trade-result-row__purchase-btn') ||
      target.closest('.rc__beaten') ||
      target.closest('.rc__expand') ||
      target.closest('.rc__actions')
    ) {
      return;
    }
    props.onToggleExpand(props.result.id);
  };

  const hasColumns = () => (props.columns?.length ?? 0) > 0;
  const nums = () => itemNumbers(props.result);
  const cells = () => {
    const cols = props.columns ?? [];
    const labels = labelsWithin(cols, props.allColumns);
    return cols.map((c, i) => {
      const cell = cellFor(props.result, c, nums());
      // A unique's roll in its own range (0..1), drawn as a bar under the value
      const q = cell.value == null ? null : rollQuality(props.result, c);
      const roll = q == null ? "" : `\nRoll: ${Math.round(q * 100)}% of its range`;
      return { label: labels[i], tag: categoryTag(c, props.result.is_poe2), cell: { ...cell, title: cell.title + roll }, q };
    });
  };
  /** The stats that aren't columns, as "+40% Fire Res" (only those the listing has) */
  const extras = () => {
    const cols = props.extraColumns ?? [];
    const labels = labelsWithin(cols, props.allColumns);
    return cols
      .map((c, i) => ({ cell: cellFor(props.result, c, nums()), label: labels[i], tag: categoryTag(c, props.result.is_poe2) }))
      .filter((x) => x.cell.value != null)
      .map((x) => ({ ...x, pieces: filledLabel(x.label, x.cell) }));
  };
  // Item stats (ES, AR, DPS ...) the search didn't filter on (those are
  // columns, first) aren't on the card any more: in the name's tooltip and the
  // expanded item panel (user, Dec 5 2026: in Compact they folded into a "+1"
  // that hid them). Gems keep level / quality on the card: they identify the gem.
  const allFacts = () => cardFacts(props.result, props.columns);
  const isGem = () => props.result.frame_type === 4;
  const facts = () => (isGem() ? allFacts() : []);
  // (values in the item-stat column aren't repeated in the tooltip)
  const tipFacts = () => (isGem() ? [] : allFacts().filter((f) => !(props.facts ?? []).some((x) => x.col.key === f.key)));
  const hasFacts = () => (props.facts?.length ?? 0) > 0;
  // A mechanic chip (Fractured, Desecrated, Mutated) leaves the name column when
  // a value on the card already carries its badge (user, Dec 5 2026); the
  // states that lock the item (Corrupted, Mirrored, Sanctified ...) and the
  // rest stay. Compact's overflow stats are behind "+N", so they don't count.
  const shownSources = () => {
    const set = new Set<ModSource>();
    for (const { cell } of cells()) cell.sources.forEach((x) => set.add(x));
    if (!compact()) for (const x of extras()) x.cell.sources.forEach((y) => set.add(y));
    return set;
  };
  const chips = () => {
    const shown = new Set(Array.from(shownSources(), (x) => SOURCE_CHIP[x]).filter(Boolean));
    return statusChips(props.result).filter((c) => c.critical || !shown.has(c.key));
  };

  // Compact (one line): what fits beside the name's minimum width. In priority
  // order: critical tags (never folded), the mechanics, influences, then the
  // facts (ES ...); the rest fold into "+N" (tooltip). If even the critical
  // tags don't fit, the name may get shorter than its minimum (rc--tight).
  // Widths are measured while shown (everything is, before the first fit).
  let idEl: HTMLDivElement | undefined;
  let titleEl: HTMLDivElement | undefined;
  let metaEl: HTMLDivElement | undefined;
  const [folded, setFolded] = createSignal<Set<string>>(new Set());
  const [tight, setTight] = createSignal(false);
  const foldWidths = new Map<string, number>();
  /** Everything that may fold, by priority (first kept longest) */
  const foldables = () => [
    ...chips().map((c) => ({ key: c.key, label: c.label, tip: foldTip(c), critical: !!c.critical })),
    ...facts().map((f) => ({ key: `fact:${f.key}`, label: `${f.label} ${f.display}`, tip: `${f.label} ${f.display}`, critical: false })),
  ];
  /** A folded tag in the "+N" tooltip: mechanics as their coloured badge
   *  (TooltipLayer), the others as "Label: what it means" */
  const foldTip = (c: { key: string; label: string; title?: string }) => {
    const badge = c.key === "fractured" || c.key === "desecrated"
      ? c.key
      : c.key === "foulborn" ? (props.result.is_poe2 === false ? "foulborn" : "mutated") : null;
    if (badge) return `⟦${badge}⟧ ${c.title ?? ""}`.trimEnd();
    return c.title && c.title !== c.label ? `${c.label}: ${c.title}` : c.label;
  };
  const fitLine = () => {
    const items = foldables();
    const none = new Set<string>();
    // (Also with nothing to fold: "Beaten" never folds, and with a narrow item
    // column only a shorter name leaves it room; it was clipped, Dec 5 2026)
    if (!compact() || !idEl || !titleEl || !metaEl) { setFolded(none); setTight(false); return; }
    const idCs = getComputedStyle(idEl);
    if (idCs.flexWrap === "wrap") { setFolded(none); setTight(false); return; } // stacked Compact wraps instead
    const gap = parseFloat(getComputedStyle(metaEl).columnGap) || 0;
    metaEl.querySelectorAll<HTMLElement>("[data-fold]").forEach((el) => foldWidths.set(el.dataset.fold!, el.getBoundingClientRect().width));
    // What never folds (Beaten, the check status, a live label)
    let fixed = 0;
    for (const el of Array.from(metaEl.children) as HTMLElement[]) {
      if (el.dataset.fold || el.classList.contains("rc__tags-more")) continue;
      const w = el.getBoundingClientRect().width;
      if (w > 0) fixed += w + gap;
    }
    const content = idEl.clientWidth - (parseFloat(idCs.paddingLeft) || 0) - (parseFloat(idCs.paddingRight) || 0);
    // The name's minimum: 6em (CSS .rc__title), 2.5em when tight; from the font
    // size, not the live min-width (which the tight class itself changes)
    const em = parseFloat(getComputedStyle(titleEl).fontSize) || 13;
    const room = (nameMin: number) => content - nameMin - (parseFloat(idCs.columnGap) || 0) - fixed;
    const w = items.map((it) => (foldWidths.get(it.key) ?? 24) + gap);
    // What the whole line needs unfolded (the name in full + every tag, from
    // their widths when shown): listFit.ts sizes Compact's item column from
    // it. Not from the visible line: folding would shrink that, shrinking the
    // column, folding more.
    const name = titleEl.querySelector<HTMLElement>(".rc__name");
    const need = (name?.scrollWidth ?? 0) + (parseFloat(idCs.columnGap) || 0) + fixed + w.reduce((a, b) => a + b, 0);
    idEl.dataset.need = String(Math.ceil(need));
    if (w.reduce((a, b) => a + b, 0) <= room(6 * em)) { setFolded(none); setTight(false); return; }
    const scale = parseFloat(getComputedStyle(document.documentElement).getPropertyValue("--text-scale")) || 1;
    const marker = 30 * scale + gap;
    const out = new Set<string>();
    let used = items.reduce((a, it, i) => a + (it.critical ? w[i] : 0), 0);
    // "+N" only when something will fold
    const foldsSome = items.some((it) => !it.critical);
    // Last resort: what can't fold (+ "+N") only fits with a shorter name
    const isTight = used + (foldsSome ? marker : 0) > room(6 * em);
    setTight(isTight);
    const avail = room((isTight ? 2.5 : 6) * em);
    items.forEach((it, i) => {
      if (it.critical) return;
      if (out.size === 0 && used + w[i] + marker <= avail) used += w[i];
      else out.add(it.key);
    });
    setFolded(out);
  };
  const observeId = (el: HTMLDivElement) => {
    idEl = el;
    const ro = new ResizeObserver(() => requestAnimationFrame(fitLine));
    ro.observe(el);
    onCleanup(() => ro.disconnect());
  };
  // A new detail level: show everything again, measure, fit
  createEffect(on(() => props.density, () => {
    setFolded(new Set<string>());
    setTight(false);
    requestAnimationFrame(fitLine);
  }, { defer: true }));
  const foldedItems = () => foldables().filter((it) => folded().has(it.key));
  const matched = () => props.result.matched_mods ?? [];
  const equiv = () =>
    props.showEquiv !== false && props.result.price_amount != null && props.result.price_currency
      ? props.priceInBase?.(props.result.price_amount, props.result.price_currency) ?? null
      : null;
  const showBase = () => !!props.result.name && props.result.type_line !== props.result.name;
  /** The compare star (the card's lead; Detailed: above ↻ in the panel's gutter) */
  const starButton = () => (
    <Show when={props.onToggleStar}>
      <button
        data-guide="trade.star"
        class="trade-result-row__star-btn"
        classList={{ 'trade-result-row__star-btn--starred': props.isStarred }}
        onClick={(e) => { e.stopPropagation(); props.onToggleStar!(props.result.id); }}
        aria-pressed={!!props.isStarred}
        aria-label={props.isStarred ? 'Remove from comparison' : 'Add to comparison'}
        data-tip={props.isStarred ? 'Remove from comparison' : 'Add to comparison (Compare tab)'}
      >
        <svg class="rc__star" viewBox="0 0 24 24" aria-hidden="true">
          <path d="M12 2.8l2.7 5.6 6.1.9-4.4 4.3 1 6.1L12 16.8l-5.4 2.9 1-6.1-4.4-4.3 6.1-.9z" stroke-linejoin="round" />
        </svg>
      </button>
    </Show>
  );
  /** Price over / beside Purchase (the card's deal panel; Detailed: the right
   *  of the detail panel) */
  const dealContent = () => (
    <>
    <div class="rc__price-col">
      <Show
        when={props.result.price_amount !== null}
        fallback={<span class="trade-result-row__price--none">No price</span>}
      >
        <div class="rc__price" data-tip={priceTip()}>
          <span class="rc__price-amount">{formatPrice(props.result.price_amount!)}</span>
          <span class="rc__price-currency">{getCurrencyAbbrev(props.result.price_currency!)}</span>
        </div>
        <Show when={wasPrice()}>
          {(w) => <div class="rc__was" data-tip="The seller changed the price since the listing was loaded">was {w()}</div>}
        </Show>
        <Show when={equiv()}>
          {(e) => <div class="rc__equiv" data-tip="Value in one currency, from Agora's live rates">≈ {formatAmount(e().value)} {e().unit}</div>}
        </Show>
      </Show>
    </div>

    <Show when={props.onPurchaseClick || age()}>
      <div class="rc__actions">
      <Show when={props.onPurchaseClick}>
        <PurchaseButton
          result={props.result}
          onPurchase={props.onPurchaseClick!}
          state={props.purchaseState}
          blocked={props.purchaseBlocked}
          isTradeAuthed={props.isTradeAuthed}
          note={props.purchaseNote}
        />
      </Show>
      {/* The listing's age, right of Purchase: beside the price on one line
          (Compact, wide lists), so the ages line up down the list */}
      <Show when={age()}>
        {(a) => (
          <span class="rc__age" data-tip={`${ageWords(a())}\n${listedTitle(props.result.listed_time)}`}>
            <span aria-hidden="true">{a()}</span>
            <span class="rc-sr">{ageWords(a())}</span>
          </span>
        )}
      </Show>
      </div>
    </Show>
    </>
  );
  /** The beaten mark (BeatenIcon): on the name's row in Relaxed / Detailed,
   *  on the one line in Compact; right-aligned in both (user, Dec 5 2026: on
   *  the line under the name it pushed the name off-centre beside the art) */
  const beatenMark = () => (
    <Show when={props.beatenBy}>
      {(b) => (
        <button
          class="rc__beaten"
          onClick={(e) => { e.stopPropagation(); props.onShowListing?.(b().id); }}
          aria-label={`Beaten by ${b().name || b().type_line}: show it`}
          data-tip={`Beaten by ${b().name || b().type_line} (${beatenPrice()}): it costs the same or less and is at least as good on every searched column and on the defences / DPS shown on the cards. Unsearched mods aren't compared. Click to show it.`}
        >
          {/* A symbol, not "Beaten (by …)" (user, Dec 5 2026: the
              word widened the item column); the tooltip says it */}
          <BeatenIcon />
        </button>
      )}
    </Show>
  );
  const nameTip = () => [
    displayName(),
    // The base type is only here (not on the card since Dec 5 2026: rare
    // names are random, the base rarely decides; the expanded view has it)
    ...(showBase() ? [props.result.type_line] : []),
    ...tipFacts().map((f) => `${f.title}: ${f.display}`),
  ];
  const status =() => listingStatus(props.result.id);
  const gone = () => status()?.state === "gone";
  const checking = () => status()?.state === "checking";
  /** "was 5 ex" when a re-check found another price */
  const wasPrice = () => {
    const w = status()?.was;
    if (!w || gone()) return null;
    return w.amount != null && w.currency ? `${formatPrice(w.amount)} ${getCurrencyAbbrev(w.currency)}` : "no price";
  };
  /** Compact hides the "≈" and "was" lines: the price's tooltip says them */
  const priceTip = () => {
    const parts: string[] = [];
    const e = equiv();
    if (e) parts.push(`≈ ${formatAmount(e.value)} ${e.unit}`);
    const w = wasPrice();
    if (w) parts.push(`was ${w}`);
    return parts.length > 0 ? parts.join("\n") : undefined;
  };
  const beatenPrice = () => {
    const b = props.beatenBy;
    return b && b.price_amount != null && b.price_currency ? `${formatPrice(b.price_amount)} ${getCurrencyAbbrev(b.price_currency)}` : "";
  };

  return (
    <div class="rc-wrap" classList={{ "rc-wrap--detailed": detailed(), "rc-wrap--gone": gone(), "rc-wrap--starred": detailed() && !!props.isStarred }} id={resultCardId(props.result.id)}>
      {/* Detailed: no summary row; the detail panel is the card (below) */}
      <Show when={!detailed()}>
      <div
        class="rc"
        classList={{ 'rc--expanded': props.isExpanded && !detailed(), 'rc--gone': gone(), 'rc--static': detailed(), 'rc--starred': !!props.isStarred, 'rc--tight': tight(), 'rc--facts': hasFacts() }}
        onClick={handleRowClick}
      >
        <div class="rc__lead">
          {starButton()}
          {/* The item's art (not in Compact: one-line rows) */}
          <Show when={props.result.icon && !compact()}>
            <img class="rc__art" src={props.result.icon!} alt="" loading="lazy" decoding="async" />
          </Show>
        </div>

        {/* The column grid also with only the item-stat column (AR / EV / ES, DPS):
            the header always uses it, so without it a search with no stat
            filters (a unique by name) put the value under the name, centred,
            far from its header (user, Dec 10 2026) */}
        <div class="rc__body" classList={{ 'rc__body--cols': hasColumns() || hasFacts(), 'rc__body--facts': hasFacts() }}>
          <div class="rc__id" ref={observeId}>
            <div class="rc__title" ref={(el) => (titleEl = el)}>
              {/* The name's tooltip: the name, the base (Compact hides it) and
                  the item stats that aren't columns. With only the name, it
                  shows when the name is cut off */}
              <span
                class={`rc__name ${getFrameTypeClass(itemFrame(props.result))}`}
                data-tip-overflow={nameTip().length === 1 && !nameCut() ? "" : undefined}
                data-tip={nameTip().join("\n")}
              >
                {nameText()}
              </span>
              <Show when={tipFacts().length > 0}>
                <span class="rc-sr">, {tipFacts().map((f) => `${f.title} ${f.display}`).join(", ")}</span>
              </Show>
              <Show when={!compact()}>{beatenMark()}</Show>
            </div>
            <div class="rc__meta" ref={(el) => (metaEl = el)}>
              {props.metaLead}
              <For each={facts()}>
                {(f) => (
                  <Show when={!folded().has(`fact:${f.key}`)}>
                    <span class="rc__fact" data-fold={`fact:${f.key}`} data-tip={f.title}>
                      <span class="rc__fact-label">{f.label}</span> {f.display}
                    </span>
                  </Show>
                )}
              </For>
              <For each={chips()}>
                {(c) => (
                  <Show when={!folded().has(c.key)}>
                    <span class={`influence-chip ${c.cls}`} data-fold={c.key} data-tip={c.title}>
                      {/* Compact shows the short label ("Corr.", "F"), the tooltip the full one */}
                      <span class="rc__chip-long">{c.label}</span>
                      <Show when={c.short}><span class="rc__chip-short" aria-hidden="true">{c.short}</span></Show>
                    </span>
                  </Show>
                )}
              </For>
              <Show when={foldedItems().length > 0}>
                <span class="rc__tags-more" data-tip={foldedItems().map((it) => it.tip).join("\n")}>
                  <span aria-hidden="true">+{foldedItems().length}</span>
                  <span class="rc-sr">, also: {foldedItems().map((it) => it.label).join(", ")}</span>
                </span>
              </Show>
              {/* Compact: the mark on the one line (fitLine counts it) */}
              <Show when={compact()}>{beatenMark()}</Show>
              {/* Only "No longer listed" is on the card (it decides whether you
                  can buy); "still listed at 14:32" is in the details */}
              <Show when={status()?.state === "gone" ? status() : null}>
                {(st) => (
                  <span
                    class="rc__gone"
                    data-tip={st().via === "purchase"
                      ? `Found gone when buying, at ${new Date(st().at).toLocaleTimeString()}: sold or taken down`
                      : `Gone when checked at ${new Date(st().at).toLocaleTimeString()}: sold or taken down`}
                  >
                    No longer listed
                  </span>
                )}
              </Show>
              {/* The listing's age is beside Purchase (the deal panel), since
                  Dec 13 2026; it was only in the details (Dec 3) */}
            </div>
          </div>

          {/* The item-stat column: DPS or defences, each value a sort button */}
          <Show when={hasFacts()}>
            <div class="rc__facts">
              <For each={props.facts}>
                {(f) => {
                  const n = () => nums().get(f.col.key);
                  const active = () => props.sort?.key === f.col.key;
                  // Total DPS alone (Compact): its tooltip breaks it down into
                  // physical / elemental (/ chaos) when those aren't shown beside it
                  const breakdown = () => {
                    if (f.col.key !== "dps" || !n()) return "";
                    const shown = new Set((props.facts ?? []).map((x) => x.col.key));
                    if (shown.has("pdps") && shown.has("edps")) return "";
                    const p = nums().get("pdps")?.value ?? 0;
                    const e = nums().get("edps")?.value ?? 0;
                    const c = n()!.value - p - e;
                    const parts = [`Physical: ${Math.round(p)}`, `Elemental: ${Math.round(e)}`];
                    if (c >= 0.5) parts.push(`Chaos: ${Math.round(c)}`);
                    return `\n${parts.join(" · ")}`;
                  };
                  return (
                    <button
                      type="button"
                      class="rc__fact-btn"
                      classList={{ "rc__fact-btn--active": active(), "rc__fact-btn--none": !n() }}
                      disabled={!props.onSort || !!props.sortingKey}
                      data-tip={`${f.col.text}${n() ? `: ${n()!.display}` : ": none"}${breakdown()}${!props.onSort ? "" : `
${active() ? "Click to reverse the order" : "Click: sort all listings by this, highest first"}`}`}
                      aria-label={`${f.col.text} ${n()?.display ?? "none"}${breakdown().replace(/\n/, ", ").replace(/ · /g, ", ")}${props.onSort ? `. Sort all listings by ${f.col.text}` : ""}`}
                      aria-pressed={active()}
                      onClick={(e) => { e.stopPropagation(); props.onSort?.(f.col); }}
                    >
                      <span class="rc__fact-btn-label">{f.short}</span>
                      <span class="rc__fact-btn-value">
                        {n()?.display ?? "—"}
                        <Show when={active()}>
                          <span class="rc__fact-btn-arrow" aria-hidden="true">{props.sortingKey === f.col.key ? " …" : props.sort?.dir === "desc" ? " ▼" : " ▲"}</span>
                        </Show>
                      </span>
                    </button>
                  );
                }}
              </For>
            </div>
          </Show>

          <Show
            when={hasColumns()}
            fallback={
              <Show when={matched().length > 0}>
                <div class="rc__matched-text" aria-label="Searched stats on this listing">
                  <For each={matched()}>
                    {(m, i) => <><Show when={i() > 0}><span class="rc__sep" aria-hidden="true"> · </span></Show><span data-tip={m.tier || undefined}>{m.text}</span></>}
                  </For>
                </div>
              </Show>
            }
          >
            <div class="rc__values">
            <div class="rc__cells" style={{ "--rc-ncols": String(cells().length) }}>
              <For each={cells()}>
                {({ label, tag, cell, q }) => (
                  <div
                    class="rc__cell"
                    classList={{ 'rc__cell--none': cell.value == null, 'rc__cell--multi': cell.multi, 'rc__cell--q': q != null }}
                    style={q != null ? { "--q": String(q) } : undefined}
                    data-tip={cell.title}
                  >
                    <span class="rc-sr">{tag ? `${tag} ` : ""}{label}: </span>
                    {/* A value from a mechanic: coloured like its tag + underlined.
                        One class string (no classList beside a changing class) */}
                    {/* The badge before the value: the numbers stay right-aligned
                        down the column */}
                    <SourceBadges sources={cell.sources} isPoe2={props.result.is_poe2} before />
                    <span class={cell.source ? `rc__val rc__val--src rc__val--${cell.source}` : "rc__val"}>{cell.display}</span>
                    {/* The line's tier, coloured as in the item details */}
                    <Show when={cell.tier}>
                      {(t) => <span class={`tier-badge rc__tier ${getTierBadgeClass(t())}`}>{t()}</span>}
                    </Show>
                    <Show when={cell.multi}><span class="rc__cell-mark" aria-hidden="true">Σ</span></Show>
                  </div>
                )}
              </For>
              {/* Compact (one line): the stats that aren't columns as "+N", listed in
                  its tooltip, in the padding Compact reserves after the last column */}
              <Show when={extras().length > 0}>
                <span
                  class="rc__more"
                  data-tip={extras().map((x) => withSourceBadge(`${x.pieces.join("")}${x.tag ? ` (${x.tag})` : ""}`, x.cell.source, props.result.is_poe2)).join("\n")}
                  aria-hidden="true"
                >
                  +{extras().length}
                </span>
              </Show>
            </div>
            <Show when={extras().length > 0}>
              <div class="rc__extras" aria-label="Other searched stats on this listing">
                <For each={extras()}>
                  {(x) => (
                    <span class="rc__extra" data-tip={x.cell.title}>
                      {/* The text wraps (Compact: cut with "…", the tooltip has
                          it all); the tag never goes */}
                      <span class="rc__extra-text">
                        <For each={x.pieces}>
                          {(piece, i) => (i() % 2 === 1
                            ? <strong class={x.cell.source ? `rc__val--src rc__val--${x.cell.source}` : undefined}>{piece}</strong>
                            : piece)}
                        </For>
                      </span>
                      <SourceBadges sources={x.cell.sources} isPoe2={props.result.is_poe2} />
                      <Show when={x.tag}>{(t) => <span class="rc-tag">{t()}</span>}</Show>
                    </span>
                  )}
                </For>
              </div>
            </Show>
            </div>
          </Show>
        </div>

        {/* The deal: price, re-check and buy, set apart from the stats */}
        <div class="rc__deal" data-guide="trade.deal">
        {dealContent()}
        </div>

        {/* Expand / collapse: shown on hover (and keyboard focus), always while open */}
        <Show when={!detailed()}>
          <button
            type="button"
            class="rc__expand"
            aria-expanded={props.isExpanded}
            aria-label={props.isExpanded ? 'Collapse details' : 'Show details'}
            onClick={(e) => { e.stopPropagation(); props.onToggleExpand(props.result.id); }}
          >
            <svg viewBox="0 0 12 8" width="12" height="8" aria-hidden="true">
              <path d="M1.5 1.5 L6 6 L10.5 1.5" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" />
            </svg>
          </button>
        </Show>
      </div>

      </Show>

      {/* Expanded detail view (always open in the Detailed density, where it
          is the card: the name, star and price move into it) */}
      <Show when={props.isExpanded || detailed()}>
        <TradeResultDetail
          item={props.result}
          columns={props.columns}
          onRefresh={props.onRefresh}
          onAddMods={props.onAddMods}
          checking={checking()}
          lead={detailed() ? starButton() : undefined}
          deal={detailed() ? dealContent() : undefined}
          title={detailed() ? (
            <>
              <span
                class={`rd__name ${getFrameTypeClass(itemFrame(props.result))}`}
                data-tip-overflow={nameTip().length === 1 && !nameCut() ? "" : undefined}
                data-tip={nameTip().join("\n")}
              >
                {nameText()}
              </span>
              {/* The states that lock the item, right after the name (user) */}
              <For each={lockChips(props.result)}>
                {(c) => <span class={`influence-chip ${c.cls}`} data-tip={c.title}>{c.label}</span>}
              </For>
              <Show when={gone()}>
                <span class="rc__gone">No longer listed</span>
              </Show>
              {beatenMark()}
            </>
          ) : undefined}
        />
      </Show>
    </div>
  );
}

/** The mechanics a value comes from, as letter badges beside it ("24–37 D"),
 *  their names for screen readers. The cell's tooltip explains each line. */
function SourceBadges(props: { sources: ModSource[]; isPoe2?: boolean; before?: boolean }) {
  return (
    <Show when={props.sources.length > 0}>
      <span class="rc-sr"> ({props.sources.map((x) => sourceLabel(x, props.isPoe2)).join(", ")}) </span>
      <For each={props.sources}>
        {(src) => <span class={`rc__src rc__src--${src}${props.before ? " rc__src--before" : ""}`} aria-hidden="true">{sourceShort(src, props.isPoe2)}</span>}
      </For>
    </Show>
  );
}

/** "A listing at least as good costs the same or less": a falling trend
 *  line (this one is the worse deal). The first symbol, an arrow out of a
 *  box, read as a browser's "open in a new tab" (user, Dec 5 2026). On a
 *  beaten card (click: show the better one) and in the guides' tips, so
 *  the symbol explains itself. */
export function BeatenIcon() {
  return (
    <svg class="rc__beaten-icon" viewBox="0 0 16 16" aria-hidden="true" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round">
      <path d="M1.5 4.5L6 9l3-3 5.5 5.5" />
      <path d="M10.5 11.5h4v-4" />
    </svg>
  );
}

