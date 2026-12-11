/**
 * StatGroupsEditor - extra stat groups below "Add Stat Filters", like the
 * in-game Market's Stat Filters group types (And / Not / If / Count /
 * Weighted Sum / Weighted Sum v2). Each group is laid out exactly as the main
 * Stat Filters list (AdditionalModFilters): header with ON / OFF, a Match row
 * (type, Min / Max for Count and Weighted groups), stat rows (weights for
 * Weighted groups), and the stat search.
 */

import { For, Index, Show, createSignal } from "solid-js";
import type { FilterSearchResult } from "../../types";
import { categoryBadge } from "../mods/AdditionalModFilters";
import { pressable } from "../../utils/a11y";
import { NumberBox } from "./NumberBox";
import { StatSearchInput } from "./StatSearchInput";
import {
  STAT_GROUP_TYPES, hasGroupRange, isWeighted, newGroupFilter, newStatGroup,
} from "../../utils/statGroups";
import type { StatGroupFilterState, StatGroupState, StatGroupType } from "../../utils/statGroups";

interface Props {
  groups: StatGroupState[];
  onChange: (update: (groups: StatGroupState[]) => StatGroupState[]) => void;
  onSearch: (query: string) => Promise<FilterSearchResult[]>;
}

export function StatGroupsEditor(props: Props) {
  /** The stat being changed: "group key:index" (its text became a search) */
  const [changing, setChanging] = createSignal<string | null>(null);
  const wordsOf = (text: string) => text.replace(/[#+%]/g, " ").replace(/\s+/g, " ").trim();

  const updateGroup = (key: number, patch: (g: StatGroupState) => StatGroupState) =>
    props.onChange((gs) => gs.map((g) => (g.key === key ? patch(g) : g)));

  const updateFilter = (key: number, index: number, patch: Partial<StatGroupFilterState>) =>
    updateGroup(key, (g) => ({ ...g, filters: g.filters.map((f, i) => (i === index ? { ...f, ...patch } : f)) }));

  const typeInfo = (t: StatGroupType) => STAT_GROUP_TYPES.find((x) => x.id === t)!;

  /** The ON / OFF switch of the main Stat Filters list (search-mode-toggle) */
  const OnOff = (p: { on: boolean; label: string; onToggle: () => void }) => (
    <div
      class="search-mode-toggle"
      onClick={() => p.onToggle()}
      {...pressable(() => p.onToggle(), "switch")}
      aria-checked={p.on}
      aria-label={p.label}
      data-tip={p.on ? "Turn this stat group off (it stays, unused)" : "Use this stat group"}
    >
      <span class="search-mode-toggle__option" classList={{ "search-mode-toggle__option--active": p.on }}>On</span>
      <span class="search-mode-toggle__option" classList={{ "search-mode-toggle__option--active": !p.on }}>Off</span>
      <span class="search-mode-toggle__indicator" classList={{ "search-mode-toggle__indicator--right": !p.on }} />
    </div>
  );

  return (
    <div class="sg" data-guide="trade.stat-groups">
      {/* Each group is laid out as the main Stat Filters list: a header with its
          count and ON / OFF, a Match row, stat rows (badge, text: click to
          change, min – max, switch, ×), and the stat search */}
      <Index each={props.groups}>
        {(g, gi) => (
          <div class="mod-list sg-list" classList={{ "sg-list--off": !g().enabled }}>
            <div class="mod-list__header">
              <div class="mod-list__header-left">
                <span class="mod-list__title">
                  Stat Group {gi + 1} ({g().filters.filter((f) => f.enabled).length}/{g().filters.length})
                </span>
              </div>
              <div class="mod-list__header-right">
                <OnOff
                  on={g().enabled}
                  label={`Use stat group ${gi + 1}`}
                  onToggle={() => updateGroup(g().key, (x) => ({ ...x, enabled: !x.enabled }))}
                />
                <button
                  class="stat-filter-search__remove-btn"
                  aria-label={`Remove stat group ${gi + 1}`}
                  data-tip="Remove this stat group"
                  onClick={() => props.onChange((gs) => gs.filter((x) => x.key !== g().key))}
                >
                  ×
                </button>
              </div>
            </div>

            {/* Match: the group's type, as the main list's Match row */}
            <div class="main-group">
              <span class="main-group__label">Match</span>
              <select
                class="tf-input tf-input--select main-group__type"
                aria-label={`How stat group ${gi + 1} matches`}
                value={g().type}
                onChange={(e) => {
                  const type = e.currentTarget.value as StatGroupType;
                  updateGroup(g().key, (x) => ({ ...x, type }));
                }}
              >
                <For each={STAT_GROUP_TYPES}>{(t) => <option value={t.id} selected={t.id === g().type}>{t.label}</option>}</For>
              </select>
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
              <span class="main-group__hint">{typeInfo(g().type).hint}</span>
            </div>

            <div class="mod-list__items">
              <Index each={g().filters}>
                {(f, i) => (
                  <div class="mod-row" classList={{ "mod-row--disabled": !f().enabled }}>
                    <span class={`tier-badge ${categoryBadge(f().category).cssClass}`} data-tip={f().category}>
                      {categoryBadge(f().category).text}
                    </span>
                    <Show
                      when={changing() === `${g().key}:${i}`}
                      fallback={
                        <button
                          class="mod-row__text mod-row__text--change"
                          data-tip="Click to change this stat"
                          aria-label={`${f().text} (change)`}
                          onClick={() => setChanging(`${g().key}:${i}`)}
                        >
                          {f().text}
                        </button>
                      }
                    >
                      <StatSearchInput
                        class="mod-row__change"
                        placeholder="Search for another stat..."
                        label={`Change ${f().text}`}
                        initialQuery={wordsOf(f().text)}
                        autoFocus
                        onSearch={props.onSearch}
                        onPick={(r) => {
                          setChanging(null);
                          // Another stat in its place (its own min / max; a weight stays)
                          updateGroup(g().key, (x) => x.filters.some((o, j) => j !== i && o.id === r.id)
                            ? { ...x, filters: x.filters.filter((_, j) => j !== i) }
                            : { ...x, filters: x.filters.map((o, j) => (j === i ? { ...newGroupFilter(r), enabled: o.enabled, weight: o.weight } : o)) });
                        }}
                        onCancel={() => setChanging(null)}
                      />
                    </Show>

                    <div class="mod-row__inputs">
                      <Show when={isWeighted(g().type)}>
                        <span class="mod-row__inputs-separator" aria-hidden="true">×</span>
                        <NumberBox
                          class="mod-value-input"
                          value={f().weight}
                          placeholder="1"
                          label={`Weight of ${f().text}`}
                          step={0.1}
                          allowNegative
                          onChange={(v) => updateFilter(g().key, i, { weight: v })}
                        />
                      </Show>
                      <NumberBox class="mod-value-input" value={f().min} placeholder="min" label={`${f().text} minimum`} step={1} allowNegative onChange={(v) => updateFilter(g().key, i, { min: v })} />
                      <span class="mod-row__inputs-separator">-</span>
                      <NumberBox class="mod-value-input" value={f().max} placeholder="max" label={`${f().text} maximum`} step={1} allowNegative onChange={(v) => updateFilter(g().key, i, { max: v })} />
                    </div>

                    <label class="toggle-switch">
                      <input
                        type="checkbox"
                        checked={f().enabled}
                        aria-label={`Use ${f().text}`}
                        onChange={(e) => updateFilter(g().key, i, { enabled: e.currentTarget.checked })}
                      />
                      <span class="toggle-slider"></span>
                    </label>

                    <button
                      class="stat-filter-search__remove-btn"
                      aria-label={`Remove ${f().text}`}
                      data-tip="Remove filter"
                      onClick={() => updateGroup(g().key, (x) => ({ ...x, filters: x.filters.filter((_, j) => j !== i) }))}
                    >
                      ×
                    </button>
                  </div>
                )}
              </Index>
            </div>

            <StatSearchInput
              placeholder="Search for a stat filter..."
              label={`Add a stat to stat group ${gi + 1}`}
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
