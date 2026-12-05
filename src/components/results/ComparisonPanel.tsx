/**
 * ComparisonPanel - the Compare tab: the decision matrix of starred listings (utils/compareMatrix.ts):
 * one column per listing; rows grouped as Verdict, Listing, Searched stats,
 * Defences & properties, Affixes, Status, Other mods. The best value of a row
 * is highlighted where "best" is well defined. "Only differences" hides rows
 * where every listing is the same; group titles collapse their rows. Each
 * listing's column has Purchase Now, Show (its card in Search) and remove.
 */

import { createMemo, createSignal, For, Show } from "solid-js";
import type { ResultColumn, TradeResultItem } from "../../types";
import { buildMatrix } from "../../utils/compareMatrix";
import { lockChips } from "../../utils/resultColumns";
import { getFrameTypeClass, itemFrame } from "../../utils/tradeResultUtils";
import { PurchaseButton, purchasePending, type PurchaseState } from "./PurchaseButton";

interface ComparisonPanelProps {
  starredItems: Map<string, TradeResultItem>;
  onRemoveStar: (id: string) => void;
  onClearAll: () => void;
  /** Every searched column of the results */
  columns?: ResultColumn[];
  priceInBase?: (amount: number, currency: string) => { value: number; unit: string } | null;
  /** Show a listing's card in the Search tab */
  onShowListing?: (id: string) => void;
  /** The listing's card is in the loaded results (Show is offered only then) */
  canShowListing?: (id: string) => boolean;
  onPurchaseClick?: (result: TradeResultItem) => void;
  purchaseStates?: Map<string, PurchaseState>;
  isTradeAuthed?: boolean | null;
}

export function ComparisonPanel(props: ComparisonPanelProps) {
  const [onlyDiff, setOnlyDiff] = createSignal(false);
  const [closedGroups, setClosedGroups] = createSignal(new Set<string>());
  const items = () => Array.from(props.starredItems.values());
  const groups = createMemo(() => buildMatrix(items(), props.columns ?? [], props.priceInBase));
  const visibleRows = (rows: ReturnType<typeof groups>[number]["rows"]) =>
    // A lock (Corrupted ...) stays listed even when every listing has it
    onlyDiff() && items().length > 1 ? rows.filter((r) => r.differs || r.lock) : rows;
  const toggleGroup = (key: string) =>
    setClosedGroups((s) => {
      const n = new Set(s);
      n.has(key) ? n.delete(key) : n.add(key);
      return n;
    });

  return (
    <Show
      when={props.starredItems.size > 0}
      fallback={<div class="trade-results__empty">Star listings (☆ on a result card) to compare them here.</div>}
    >
      <section class="comparison-panel comparison-panel--tab" data-guide="compare.panel" aria-label="Comparison of starred listings">
        <div class="comparison-panel__header">
          <span class="comparison-panel__title">
            Comparing {props.starredItems.size} listing{props.starredItems.size > 1 ? 's' : ''}
          </span>
          <div class="comparison-panel__actions">
            <Show when={items().length > 1}>
              <label class="comparison-panel__toggle" data-guide="compare.diff">
                <input type="checkbox" checked={onlyDiff()} onChange={(e) => setOnlyDiff(e.currentTarget.checked)} />
                Only differences
              </label>
            </Show>
            <button class="comparison-panel__btn comparison-panel__btn--clear" onClick={props.onClearAll}>
              Clear All
            </button>
          </div>
        </div>
          <Show when={items().length === 1}>
            <p class="comparison-panel__hint">Star another listing (☆ on its card) to compare them side by side.</p>
          </Show>
          <div class="comparison-panel__table-wrap">
            <table class="comparison-panel__table cmp" style={{ "--cmp-n": String(items().length) }}>
              <thead>
                <tr>
                  <th class="cmp__corner" scope="col"><span class="rc-sr">Row</span></th>
                  <For each={items()}>
                    {(item) => (
                      <th class="cmp__item" scope="col">
                        <div class="cmp__item-head">
                          <span class={`cmp__item-name ${getFrameTypeClass(itemFrame(item))}`} data-tip-overflow data-tip={item.name || item.type_line}>
                            {item.name || item.type_line}
                          </span>
                          <span class="cmp__item-actions">
                            <Show when={props.onShowListing && (props.canShowListing?.(item.id) ?? true)}>
                              <button class="comparison-panel__remove-btn" onClick={() => props.onShowListing!(item.id)} data-tip="Show this listing in Search" aria-label={`Show ${item.name || item.type_line} in Search`}>
                                ↧
                              </button>
                            </Show>
                            <button class="comparison-panel__remove-btn" onClick={() => props.onRemoveStar(item.id)} data-tip="Remove from comparison" aria-label={`Remove ${item.name || item.type_line} from comparison`}>
                              ×
                            </button>
                          </span>
                        </div>
                        <Show when={item.name && item.type_line !== item.name}>
                          <div class="cmp__item-base">{item.type_line}</div>
                        </Show>
                        {/* A locked item can't be modified: said in the column's
                            head, where it can't be missed (user, Dec 5 2026) */}
                        <Show when={lockChips(item).length > 0}>
                          <div
                            class="cmp__lock"
                            role="note"
                            data-tip={[...lockChips(item).map((c) => `${c.label}: ${c.title}`), "Crafting or other currency can't change this item."].join("\n")}
                          >
                            <svg class="cmp__lock-icon" viewBox="0 0 16 16" aria-hidden="true" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round">
                              <rect x="3" y="7" width="10" height="7" rx="1.5" />
                              <path d="M5.5 7V5a2.5 2.5 0 0 1 5 0v2" />
                            </svg>
                            <span class="cmp__lock-text">
                              <span class="cmp__lock-states">{lockChips(item).map((c) => c.label).join(" · ")}</span>
                              <span class="cmp__lock-note">Can't be modified</span>
                            </span>
                          </div>
                        </Show>
                        <Show when={props.onPurchaseClick}>
                          <div class="cmp__item-buy">
                            <PurchaseButton
                              result={item}
                              onPurchase={props.onPurchaseClick!}
                              state={props.purchaseStates?.get(item.id) ?? 'idle'}
                              blocked={purchasePending(props.purchaseStates) && props.purchaseStates?.get(item.id) !== 'loading'}
                              isTradeAuthed={props.isTradeAuthed}
                            />
                          </div>
                        </Show>
                      </th>
                    )}
                  </For>
                </tr>
              </thead>
              <For each={groups()}>
                {(group) => (
                  <tbody>
                    <tr class="cmp__group">
                      <th colSpan={items().length + 1} scope="colgroup">
                        {/* The whole row is the button: a section header, set apart
                            from the data rows (user, Dec 5 2026) */}
                        <button class="cmp__group-btn" onClick={() => toggleGroup(group.key)} aria-expanded={!closedGroups().has(group.key)}>
                          <span class="cmp__group-label">
                            <svg class="cmp__group-chevron" viewBox="0 0 16 16" aria-hidden="true" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">
                              <path d="M4 6l4 4 4-4" />
                            </svg>
                            {group.title}
                            <span class="cmp__group-count"> ({visibleRows(group.rows).length})</span>
                          </span>
                        </button>
                      </th>
                    </tr>
                    <Show when={!closedGroups().has(group.key)}>
                      <For each={visibleRows(group.rows)}>
                        {(r) => (
                          <tr classList={{ 'cmp__row--same': !r.differs && items().length > 1, 'cmp__row--lock': !!r.lock }}>
                            <th class="cmp__label" scope="row" data-tip={r.title}>
                              <Show when={r.tag}>{(t) => <span class="rc-tag cmp__tag">{t()}</span>}</Show>
                              {r.label}
                            </th>
                            <For each={r.cells}>
                              {(c, i) => (
                                <td
                                  class="cmp__cell"
                                  classList={{ 'cmp__cell--best': r.best.includes(i()), 'cmp__cell--none': c.text === '—', 'cmp__cell--locked': !!r.lock && c.text !== '—' }}
                                  data-tip={c.title}
                                >
                                  {c.text}
                                  <Show when={r.best.includes(i())}><span class="rc-sr"> (best)</span></Show>
                                  <Show when={c.sub || c.desecrated || c.fractured || c.mutated}>
                                    <span class="cmp__sub">
                                      {c.sub}
                                      <Show when={c.desecrated}><span class="cmp__desec">desecrated</span></Show>
                                      <Show when={c.fractured}><span class="cmp__frac">fractured</span></Show>
                                      <Show when={c.mutated}>{(m) => <span class="cmp__mut">{m().toLowerCase()}</span>}</Show>
                                    </span>
                                  </Show>
                                </td>
                              )}
                            </For>
                          </tr>
                        )}
                      </For>
                    </Show>
                  </tbody>
                )}
              </For>
            </table>
          </div>
      </section>
    </Show>
  );
}
