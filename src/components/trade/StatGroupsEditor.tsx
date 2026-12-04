/**
 * StatGroupsEditor - extra stat groups below "Add Stat Filters", like the
 * in-game Market's Stat Filters group types (And / Not / If / Count /
 * Weighted Sum / Weighted Sum v2). Each group: on/off, type, Min/Max for
 * Count and Weighted groups, its stats (with weights for Weighted groups),
 * and a stat search to add more.
 */

import { For, Index, Show, createSignal, onCleanup } from "solid-js";
import type { FilterSearchResult } from "../../types";
import { categoryBadge } from "../mods/AdditionalModFilters";
import { NumberBox } from "./NumberBox";
import {
  STAT_GROUP_TYPES, hasGroupRange, isWeighted, newGroupFilter, newStatGroup,
} from "../../utils/statGroups";
import type { StatGroupFilterState, StatGroupState, StatGroupType } from "../../utils/statGroups";

interface Props {
  groups: StatGroupState[];
  onChange: (update: (groups: StatGroupState[]) => StatGroupState[]) => void;
  onSearch: (query: string) => Promise<FilterSearchResult[]>;
}

/** Stat search with a keyboard-navigable result list (↑/↓, Enter, Esc). */
function StatSearch(p: { onSearch: Props["onSearch"]; onPick: (r: FilterSearchResult) => void; label: string }) {
  const [query, setQuery] = createSignal("");
  const [results, setResults] = createSignal<FilterSearchResult[]>([]);
  const [active, setActive] = createSignal(0);
  let seq = 0;
  let timer: ReturnType<typeof setTimeout> | undefined;
  onCleanup(() => clearTimeout(timer));

  const run = (q: string) => {
    clearTimeout(timer);
    if (!q.trim()) { setResults([]); return; }
    const mine = ++seq;
    timer = setTimeout(async () => {
      try {
        const r = await p.onSearch(q);
        if (mine === seq) { setResults(r); setActive(0); } // ignore out-of-order answers
      } catch {
        if (mine === seq) setResults([]);
      }
    }, 120);
  };

  const pick = (r: FilterSearchResult) => {
    p.onPick(r);
    setQuery("");
    setResults([]);
  };

  return (
    <div class="stat-filter-search sg-search">
      <input
        class="stat-filter-search__input"
        type="text"
        placeholder="Add a stat to this group..."
        aria-label={p.label}
        value={query()}
        onInput={(e) => { setQuery(e.currentTarget.value); run(e.currentTarget.value); }}
        onKeyDown={(e) => {
          const n = results().length;
          if (e.key === "ArrowDown" && n) { e.preventDefault(); setActive((a) => (a + 1) % n); }
          else if (e.key === "ArrowUp" && n) { e.preventDefault(); setActive((a) => (a - 1 + n) % n); }
          else if (e.key === "Enter" && n) { e.preventDefault(); pick(results()[active()]); }
          else if (e.key === "Escape") { setResults([]); }
        }}
        onBlur={() => setTimeout(() => setResults([]), 150)}
      />
      <Show when={results().length > 0}>
        <div class="stat-filter-search__results" role="listbox">
          <For each={results()}>
            {(r, i) => (
              <div
                class="stat-filter-search__result-item"
                classList={{ "stat-filter-search__result-item--active": i() === active() }}
                role="option"
                aria-selected={i() === active()}
                onMouseDown={(e) => { e.preventDefault(); pick(r); }}
                onMouseEnter={() => setActive(i())}
              >
                <span class={`tier-badge ${categoryBadge(r.category).cssClass}`} data-tip={r.category}>
                  {categoryBadge(r.category).text}
                </span>
                <span class="stat-filter-search__result-text">{r.text}</span>
              </div>
            )}
          </For>
        </div>
      </Show>
    </div>
  );
}

export function StatGroupsEditor(props: Props) {
  const updateGroup = (key: number, patch: (g: StatGroupState) => StatGroupState) =>
    props.onChange((gs) => gs.map((g) => (g.key === key ? patch(g) : g)));

  const updateFilter = (key: number, index: number, patch: Partial<StatGroupFilterState>) =>
    updateGroup(key, (g) => ({ ...g, filters: g.filters.map((f, i) => (i === index ? { ...f, ...patch } : f)) }));

  const typeInfo = (t: StatGroupType) => STAT_GROUP_TYPES.find((x) => x.id === t)!;

  return (
    <div class="sg" data-guide="trade.stat-groups">
      <Index each={props.groups}>
        {(g) => (
          <div class="sg-card" classList={{ "sg-card--off": !g().enabled }}>
            <div class="sg-card__header">
              <input
                type="checkbox"
                class="tf-row__check"
                checked={g().enabled}
                aria-label="Use this stat group"
                onChange={(e) => updateGroup(g().key, (x) => ({ ...x, enabled: e.currentTarget.checked }))}
              />
              <select
                class="tf-input tf-input--select sg-card__type"
                aria-label="Stat group type"
                value={g().type}
                onChange={(e) => {
                  const type = e.currentTarget.value as StatGroupType;
                  updateGroup(g().key, (x) => ({ ...x, type }));
                }}
              >
                <For each={STAT_GROUP_TYPES}>{(t) => <option value={t.id} selected={t.id === g().type}>{t.label}</option>}</For>
              </select>
              <span class="sg-card__hint">{typeInfo(g().type).hint}</span>
              <Show when={hasGroupRange(g().type)}>
                <div class="tf-row__controls">
                  <NumberBox
                    value={g().min}
                    placeholder="min"
                    label={g().type === "count" ? "Minimum number of matching stats" : "Minimum weighted sum"}
                    step={1}
                    allowNegative={g().type !== "count"}
                    onChange={(v) => updateGroup(g().key, (x) => ({ ...x, min: v }))}
                  />
                  <NumberBox
                    value={g().max}
                    placeholder="max"
                    label={g().type === "count" ? "Maximum number of matching stats" : "Maximum weighted sum"}
                    step={1}
                    allowNegative={g().type !== "count"}
                    onChange={(v) => updateGroup(g().key, (x) => ({ ...x, max: v }))}
                  />
                </div>
              </Show>
              <button
                class="sg-card__remove"
                aria-label="Remove this stat group"
                data-tip="Remove this stat group"
                onClick={() => props.onChange((gs) => gs.filter((x) => x.key !== g().key))}
              >
                ×
              </button>
            </div>

            <Index each={g().filters}>
              {(f, i) => (
                <div class="sg-stat" classList={{ "sg-stat--off": !f().enabled }}>
                  <input
                    type="checkbox"
                    class="tf-row__check"
                    checked={f().enabled}
                    aria-label={`Use ${f().text}`}
                    onChange={(e) => updateFilter(g().key, i, { enabled: e.currentTarget.checked })}
                  />
                  <span class={`tier-badge ${categoryBadge(f().category).cssClass}`} data-tip={f().category}>
                    {categoryBadge(f().category).text}
                  </span>
                  <span class="sg-stat__text" data-tip-overflow data-tip={f().text}>{f().text}</span>
                  <div class="tf-row__controls">
                    <Show when={isWeighted(g().type)}>
                      <span class="sg-stat__weight-label">×</span>
                      <NumberBox
                        value={f().weight}
                        placeholder="1"
                        label={`Weight of ${f().text}`}
                        step={0.1}
                        allowNegative
                        onChange={(v) => updateFilter(g().key, i, { weight: v })}
                      />
                    </Show>
                    <NumberBox value={f().min} placeholder="min" label={`${f().text} minimum`} step={1} allowNegative onChange={(v) => updateFilter(g().key, i, { min: v })} />
                    <NumberBox value={f().max} placeholder="max" label={`${f().text} maximum`} step={1} allowNegative onChange={(v) => updateFilter(g().key, i, { max: v })} />
                    <button
                      class="sg-card__remove"
                      aria-label={`Remove ${f().text}`}
                      data-tip="Remove stat"
                      onClick={() => updateGroup(g().key, (x) => ({ ...x, filters: x.filters.filter((_, j) => j !== i) }))}
                    >
                      ×
                    </button>
                  </div>
                </div>
              )}
            </Index>

            <StatSearch
              label={`Add a stat to the ${typeInfo(g().type).label} group`}
              onSearch={props.onSearch}
              onPick={(r) => updateGroup(g().key, (x) =>
                x.filters.some((f) => f.id === r.id) ? x : { ...x, filters: [...x.filters, newGroupFilter(r)] })}
            />
          </div>
        )}
      </Index>

      <div class="sg-add">
        <span class="sg-add__label">Add stat group</span>
        <select
          class="tf-input tf-input--select"
          aria-label="Add a stat group of type"
          value=""
          onChange={(e) => {
            const t = e.currentTarget.value as StatGroupType;
            e.currentTarget.value = "";
            if (t) props.onChange((gs) => [...gs, newStatGroup(t)]);
          }}
        >
          <option value="" selected>Choose a type…</option>
          <For each={STAT_GROUP_TYPES}>{(t) => <option value={t.id} title={t.hint}>{t.label}</option>}</For>
        </select>
      </div>
    </div>
  );
}
