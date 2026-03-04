/**
 * ComparisonPanel - Inline comparison table for starred trade results.
 * Shows starred items as columns with stats as rows, highlighting best values.
 */

import { createSignal, Show, For } from "solid-js";
import type { TradeResultItem } from "../../types";
import { formatPriceForCompare, getPropertyValue, getFrameTypeClass } from "../../utils/tradeResultUtils";

interface ComparisonPanelProps {
  starredItems: Map<string, TradeResultItem>;
  onRemoveStar: (id: string) => void;
  onClearAll: () => void;
}

interface ComparisonRow {
  label: string;
  values: string[];
  bestIndex: number;
}

function findLowestPriceIndex(items: TradeResultItem[]): number {
  let bestIdx = -1;
  let bestVal = Infinity;
  for (let i = 0; i < items.length; i++) {
    const amt = items[i].price_amount;
    if (amt !== null && amt < bestVal) {
      bestVal = amt;
      bestIdx = i;
    }
  }
  return bestIdx;
}

function findHighestNumericIndex(values: (number | null)[]): number {
  let bestIdx = -1;
  let bestVal = -Infinity;
  for (let i = 0; i < values.length; i++) {
    if (values[i] !== null && values[i]! > bestVal) {
      bestVal = values[i]!;
      bestIdx = i;
    }
  }
  return bestIdx;
}

export function ComparisonPanel(props: ComparisonPanelProps) {
  const [collapsed, setCollapsed] = createSignal(false);
  const items = () => Array.from(props.starredItems.values());

  const buildRows = (): ComparisonRow[] => {
    const itemList = items();
    if (itemList.length === 0) return [];

    const rows: ComparisonRow[] = [];

    // Price row
    rows.push({
      label: 'Price',
      values: itemList.map(i => formatPriceForCompare(i)),
      bestIndex: findLowestPriceIndex(itemList),
    });

    // iLvl row
    const ilvls = itemList.map(i => i.ilvl ?? null);
    rows.push({
      label: 'iLvl',
      values: itemList.map(i => i.ilvl != null ? String(i.ilvl) : '-'),
      bestIndex: findHighestNumericIndex(ilvls),
    });

    // Property rows (only if at least one item has the property)
    const propNames = ['Armour', 'Evasion Rating', 'Energy Shield', 'Ward', 'Spirit'];
    for (const propName of propNames) {
      const vals = itemList.map(i => getPropertyValue(i, propName));
      if (vals.some(v => v !== null)) {
        rows.push({
          label: propName === 'Evasion Rating' ? 'Evasion' : propName,
          values: vals.map(v => v !== null ? String(Math.round(v)) : '-'),
          bestIndex: findHighestNumericIndex(vals),
        });
      }
    }

    // Corrupted row
    rows.push({
      label: 'Corrupted',
      values: itemList.map(i => i.corrupted ? 'Yes' : 'No'),
      bestIndex: -1,
    });

    // Mod count rows
    const explicitCounts = itemList.map(i => i.explicit_mods?.length ?? 0);
    rows.push({
      label: '# Explicit',
      values: explicitCounts.map(String),
      bestIndex: findHighestNumericIndex(explicitCounts),
    });

    const implicitCounts = itemList.map(i => i.implicit_mods?.length ?? 0);
    if (implicitCounts.some(c => c > 0)) {
      rows.push({
        label: '# Implicit',
        values: implicitCounts.map(String),
        bestIndex: findHighestNumericIndex(implicitCounts),
      });
    }

    return rows;
  };

  const displayName = (item: TradeResultItem) => {
    if (item.name && item.name.length > 0) return item.name;
    return item.type_line;
  };

  return (
    <Show when={props.starredItems.size > 0}>
      <div class="comparison-panel">
        <div class="comparison-panel__header">
          <span class="comparison-panel__title">
            Comparing {props.starredItems.size} item{props.starredItems.size > 1 ? 's' : ''}
          </span>
          <div class="comparison-panel__actions">
            <button
              class="comparison-panel__btn"
              onClick={() => setCollapsed(prev => !prev)}
            >
              {collapsed() ? 'Expand' : 'Collapse'}
            </button>
            <button
              class="comparison-panel__btn comparison-panel__btn--clear"
              onClick={props.onClearAll}
            >
              Clear All
            </button>
          </div>
        </div>
        <Show when={!collapsed()}>
          <div class="comparison-panel__table-wrap">
            <table class="comparison-panel__table">
              <thead>
                <tr>
                  <th class="comparison-panel__label-col"></th>
                  <For each={items()}>
                    {(item) => (
                      <th class="comparison-panel__item-col">
                        <div class="comparison-panel__item-header">
                          <span class={`comparison-panel__item-name ${getFrameTypeClass(item.frame_type)}`}>
                            {displayName(item)}
                          </span>
                          <button
                            class="comparison-panel__remove-btn"
                            onClick={() => props.onRemoveStar(item.id)}
                            title="Remove from comparison"
                          >
                            x
                          </button>
                        </div>
                      </th>
                    )}
                  </For>
                </tr>
              </thead>
              <tbody>
                <For each={buildRows()}>
                  {(row) => (
                    <tr>
                      <td class="comparison-panel__row-label">{row.label}</td>
                      <For each={row.values}>
                        {(value, idx) => (
                          <td
                            classList={{
                              'comparison-panel__cell': true,
                              'comparison-panel__best': idx() === row.bestIndex,
                            }}
                          >
                            {value}
                          </td>
                        )}
                      </For>
                    </tr>
                  )}
                </For>
              </tbody>
            </table>
          </div>
        </Show>
      </div>
    </Show>
  );
}
