/**
 * TradeFilterSections - the trade filter sections, rendered from GGG's own
 * filter definitions (see utils/tradeFilters.ts). Layout follows the in-game
 * Market: titled sections with an on/off checkbox, "Label | Min | Max" rows in
 * two columns (one when narrow), dropdowns for option filters.
 *
 * Agora additions: values pre-filled from the item (item value as the Min
 * hint), a row checkbox to switch a range on/off without losing its values,
 * scroll-wheel adjustment, active-filter counts, and only the sections and
 * filters relevant to the item unless "Show all filters" is on.
 */

import { For, Show, createMemo, createSignal, createEffect, on, untrack } from "solid-js";
import { NumberBox } from "./NumberBox";
import type { JSX } from "solid-js";
import type { ItemData, StatFilters } from "../../types";
import {
  bindingFor, emptyGenericValue, isFilterRelevant, isGenericActive, isGroupOpenByDefault,
  isGroupRelevant, itemValueFor, rarityToOption, SOCKET_COLOURS,
} from "../../utils/tradeFilters";
import type {
  FilterDef, FilterGroupDef, FilterSelectionState, GenericFilterValue, FilterBinding,
} from "../../utils/tradeFilters";

interface Props {
  defs: FilterGroupDef[] | null;
  isPoe2: boolean;
  item: ItemData | null;

  statFilters: StatFilters;
  onToggleStatFilter: (key: keyof StatFilters) => void;
  onUpdateStatMin: (key: keyof StatFilters, value: string) => void;
  onUpdateStatMax: (key: keyof StatFilters, value: string) => void;

  /** SearchToggles (tri-states, rarity, category) */
  toggles: Record<string, string>;
  onSetToggle: (key: string, value: string) => void;
  onSetRarity: (value: string) => void;
  onSetCategory: (value: string) => void;

  selections: FilterSelectionState;
  onSelectionsChange: (update: (s: FilterSelectionState) => FilterSelectionState) => void;

  showAll: boolean;
  onShowAllChange: (v: boolean) => void;

  /** Rendered at the top of Type Filters (Agora's base type / category search) */
  typeExtras?: JSX.Element;
  /** Agora's Item Category field: a cell beside Item Rarity (which then isn't full width) */
  typeCategory?: JSX.Element;
  /** Active filters inside typeExtras, added to the Type Filters count */
  typeExtrasActive?: number;
}

const COLOUR_NAMES = { r: "red", g: "green", b: "blue", w: "white" } as const;

/** Finer scroll-wheel steps for fractional values */
const WHEEL_STEP: Record<string, number> = { aps: 0.01, crit: 0.1, reload_time: 0.01 };

export function TradeFilterSections(props: Props) {
  // ---- generic selection helpers ----
  const gv = (gid: string, fid: string): GenericFilterValue =>
    props.selections.groups[gid]?.filters[fid] ?? emptyGenericValue();

  const setGv = (gid: string, fid: string, patch: Partial<GenericFilterValue>) =>
    props.onSelectionsChange((s) => {
      const prev = s.groups[gid] ?? { disabled: false, filters: {} };
      const cur = prev.filters[fid] ?? emptyGenericValue();
      return {
        ...s,
        groups: { ...s.groups, [gid]: { ...prev, filters: { ...prev.filters, [fid]: { ...cur, ...patch } } } },
      };
    });

  const groupDisabled = (gid: string) => !!props.selections.groups[gid]?.disabled;
  const setGroupDisabled = (gid: string, disabled: boolean) =>
    props.onSelectionsChange((s) => {
      const prev = s.groups[gid] ?? { disabled: false, filters: {} };
      return { ...s, groups: { ...s.groups, [gid]: { ...prev, disabled } } };
    });

  // ---- per-filter state through its binding ----
  const binding = (gid: string, f: FilterDef): FilterBinding => bindingFor(gid, f.id, props.isPoe2);

  const isActive = (gid: string, f: FilterDef): boolean => {
    const b = binding(gid, f);
    switch (b.kind) {
      case "stat": return props.statFilters[b.key].enabled;
      case "toggle": return (props.toggles[b.key] ?? "any") !== "any";
      case "rarity": return rarityToOption(props.toggles.rarity_value ?? "any") !== null;
      case "category": return !!props.toggles.category_value;
      case "generic": return isGenericActive(gv(gid, f.id));
    }
  };

  const groupActiveCount = (g: FilterGroupDef) =>
    g.filters.filter((f) => isActive(g.id, f)).length + (g.id === "type_filters" ? props.typeExtrasActive ?? 0 : 0);

  // ---- visibility ----
  const listingDef = createMemo(() =>
    props.defs?.find((g) => g.id === "status_filters")?.filters.find((f) => f.id === "status") ?? null,
  );

  const visibleGroups = createMemo(() =>
    (props.defs ?? []).filter(
      (g) => g.id !== "status_filters" && (props.showAll || isGroupRelevant(g.id, props.item) || groupActiveCount(g) > 0),
    ),
  );

  const visibleFilters = (g: FilterGroupDef) =>
    g.filters.filter((f) => {
      if (g.id === "type_filters" && f.id === "category" && props.typeExtras) return false; // in typeExtras
      return props.showAll || isFilterRelevant(g.id, f.id, props.item, isActive(g.id, f));
    });

  const hiddenCount = createMemo(() => {
    if (props.showAll) return 0;
    let n = 0;
    for (const g of props.defs ?? []) {
      if (g.id === "status_filters") continue;
      const groupShown = visibleGroups().includes(g);
      for (const f of g.filters) {
        if (g.id === "type_filters" && f.id === "category" && props.typeExtras) continue;
        if (!groupShown || !isFilterRelevant(g.id, f.id, props.item, isActive(g.id, f))) n++;
      }
    }
    return n;
  });

  // ---- open / collapsed (user choice resets when a new item loads) ----
  // A section opens by itself only when it has an active filter (user, Dec 5
  // 2026: Armour Filters opened for every armour with nothing ticked, pushing
  // the mods out of view). Once open it stays open for this item, so unticking
  // its last filter doesn't fold it away under the mouse.
  const [openOverride, setOpenOverride] = createSignal<Record<string, boolean>>({});
  const [autoOpened, setAutoOpened] = createSignal<Set<string>>(new Set());
  createEffect(on(() => props.item, () => { setOpenOverride({}); setAutoOpened(new Set<string>()); }, { defer: true }));
  createEffect(() => {
    const now = (props.defs ?? []).filter((g) => groupActiveCount(g) > 0).map((g) => g.id);
    const seen = untrack(autoOpened);
    if (now.some((id) => !seen.has(id))) setAutoOpened(new Set([...seen, ...now]));
  });
  const isOpen = (g: FilterGroupDef) =>
    openOverride()[g.id] ??
    (autoOpened().has(g.id) || groupActiveCount(g) > 0 || isGroupOpenByDefault(g.id, props.item));
  const toggleOpen = (g: FilterGroupDef) => setOpenOverride((o) => ({ ...o, [g.id]: !isOpen(g) }));

  // ---- rows ----
  const Row = (rp: { g: FilterGroupDef; f: FilterDef }) => {
    const gid = rp.g.id;
    const f = rp.f;
    const label = f.text ?? f.id;
    const b = binding(gid, f);
    const step = WHEEL_STEP[f.id] ?? 1;
    // Reactive: rows outlive item changes (same definitions), so re-read the item
    const itemVal = () => itemValueFor(f.id, props.item);
    const options = f.option?.options ?? [];

    const OptionSelect = (sp: { value: string | null; onChange: (id: string | null) => void; ariaLabel: string }) => (
      <select
        class="tf-input tf-input--select"
        aria-label={sp.ariaLabel}
        value={sp.value ?? ""}
        onChange={(e) => sp.onChange(e.currentTarget.value === "" ? null : e.currentTarget.value)}
      >
        {/* `selected` per option: <select value> is applied before the options exist */}
        <For each={options}>{(o) => <option value={o.id ?? ""} selected={(o.id ?? "") === (sp.value ?? "")}>{o.text}</option>}</For>
      </select>
    );

    const rangeRow = (r: {
      enabled: boolean; min: number | null; max: number | null;
      onEnabled: (v: boolean) => void; onMin: (v: number | null) => void; onMax: (v: number | null) => void;
      extra?: JSX.Element;
    }) => (
      <>
        <input
          type="checkbox"
          class="tf-row__check"
          checked={r.enabled}
          aria-label={`Use ${label}`}
          onChange={(e) => r.onEnabled(e.currentTarget.checked)}
        />
        <span class="tf-row__label" data-tip={f.tip}>{label}</span>
        <div class="tf-row__controls">
          <NumberBox value={r.min} placeholder={itemVal() != null ? String(itemVal()) : "min"} label={`${label} minimum`} step={step} onChange={r.onMin} />
          <NumberBox value={r.max} placeholder="max" label={`${label} maximum`} step={step} onChange={r.onMax} />
          {r.extra}
        </div>
      </>
    );

    const body = (): JSX.Element => {
      if (b.kind === "stat") {
        const sf = () => props.statFilters[b.key];
        // Typing a value switches the row on (as on the trade site, a value = a filter)
        const ensureOn = (v: number | null) => { if (v != null && !sf().enabled) props.onToggleStatFilter(b.key); };
        return rangeRow({
          get enabled() { return sf().enabled; },
          get min() { return sf().min; },
          get max() { return sf().max; },
          onEnabled: (v) => { if (v !== sf().enabled) props.onToggleStatFilter(b.key); },
          onMin: (v) => { props.onUpdateStatMin(b.key, v == null ? "" : String(v)); ensureOn(v); },
          onMax: (v) => { props.onUpdateStatMax(b.key, v == null ? "" : String(v)); ensureOn(v); },
        });
      }
      if (b.kind === "toggle") {
        return (
          <>
            <span class="tf-row__label" data-tip={f.tip}>{label}</span>
            <div class="tf-row__controls">
              <OptionSelect
                ariaLabel={label}
                value={(props.toggles[b.key] ?? "any") === "any" ? null : props.toggles[b.key]}
                onChange={(id) => props.onSetToggle(b.key, id ?? "any")}
              />
            </div>
          </>
        );
      }
      if (b.kind === "rarity") {
        return (
          <>
            <span class="tf-row__label">{label}</span>
            <div class="tf-row__controls">
              <OptionSelect ariaLabel={label} value={rarityToOption(props.toggles.rarity_value ?? "any")} onChange={(id) => props.onSetRarity(id ?? "any")} />
            </div>
          </>
        );
      }
      if (b.kind === "category") {
        return (
          <>
            <span class="tf-row__label">{label}</span>
            <div class="tf-row__controls">
              <OptionSelect ariaLabel={label} value={props.toggles.category_value || null} onChange={(id) => props.onSetCategory(id ?? "")} />
            </div>
          </>
        );
      }
      // generic
      const v = () => gv(gid, f.id);
      if (f.input) {
        return (
          <>
            <span class="tf-row__label">{label}</span>
            <div class="tf-row__controls">
              <input
                type="text"
                class="tf-input tf-input--text"
                aria-label={label}
                placeholder={f.input.placeholder ?? ""}
                value={v().input ?? ""}
                onInput={(e) => setGv(gid, f.id, { input: e.currentTarget.value || null })}
              />
            </div>
          </>
        );
      }
      if (f.minMax) {
        const setRange = (patch: Partial<GenericFilterValue>) => {
          const next = { ...v(), ...patch };
          // a value switches the row on; clearing both switches it off
          if ("min" in patch || "max" in patch) next.enabled = next.min != null || next.max != null;
          setGv(gid, f.id, next);
        };
        return rangeRow({
          get enabled() { return v().enabled; },
          get min() { return v().min; },
          get max() { return v().max; },
          onEnabled: (e) => setGv(gid, f.id, { enabled: e }),
          onMin: (n) => setRange({ min: n }),
          onMax: (n) => setRange({ max: n }),
          // Price: currency next to the range; PoE1 sockets: R/G/B/W colour counts
          extra: options.length > 0
            ? <OptionSelect ariaLabel={`${label} currency`} value={v().option} onChange={(id) => setGv(gid, f.id, { option: id })} />
            : f.sockets
              ? (
                <span class="tf-sockets">
                  <For each={SOCKET_COLOURS}>
                    {(c) => (
                      <span class={`tf-sockets__colour tf-sockets__colour--${c}`}>
                        <NumberBox
                          value={v()[c] ?? null}
                          placeholder={c.toUpperCase()}
                          label={`${label}: ${COLOUR_NAMES[c]} sockets`}
                          step={1}
                          onChange={(n) => {
                            const next = { ...v(), [c]: n };
                            next.enabled = next.min != null || next.max != null || SOCKET_COLOURS.some((k) => next[k] != null);
                            setGv(gid, f.id, next);
                          }}
                        />
                      </span>
                    )}
                  </For>
                </span>
              )
              : undefined,
        });
      }
      if (options.length > 0) {
        return (
          <>
            <span class="tf-row__label" data-tip={f.tip}>{label}</span>
            <div class="tf-row__controls">
              <OptionSelect ariaLabel={label} value={v().option} onChange={(id) => setGv(gid, f.id, { option: id })} />
            </div>
          </>
        );
      }
      return <span class="tf-row__label">{label}</span>;
    };

    return (
      <div
        class="tf-row"
        classList={{
          "tf-row--full": (!!f.fullSpan && !(gid === "type_filters" && f.id === "rarity" && props.typeCategory))
            || (b.kind === "generic" && !!f.minMax && options.length > 0),
          "tf-row--active": isActive(gid, f),
          "tf-row--check": b.kind === "stat" || (b.kind === "generic" && !!f.minMax),
        }}
      >
        {body()}
      </div>
    );
  };

  return (
    <div class="tf-sections" data-guide="trade.filters">
      {/* Top bar: listing type (in-game "Instant Buyout" dropdown) + Show all */}
      <div class="tf-topbar">
        <Show when={listingDef()}>
          {(def) => (
            <label class="tf-topbar__listing" data-guide="trade.listing">
              <span class="tf-topbar__label">Listing</span>
              <select
                class="tf-input tf-input--select"
                value={props.selections.status}
                onChange={(e) => {
                  const status = e.currentTarget.value;
                  props.onSelectionsChange((s) => ({ ...s, status }));
                }}
              >
                <For each={def().option?.options ?? []}>
                  {(o) => <option value={o.id ?? ""} selected={(o.id ?? "") === props.selections.status}>{o.text}</option>}
                </For>
              </select>
            </label>
          )}
        </Show>
        <label class="tf-topbar__showall" data-guide="trade.showall" data-tip="Show every section and filter the trade site offers">
          <input type="checkbox" checked={props.showAll} onChange={(e) => props.onShowAllChange(e.currentTarget.checked)} />
          <span>Show all filters</span>
          <Show when={!props.showAll && hiddenCount() > 0}>
            <span class="tf-topbar__hidden">({hiddenCount()} hidden)</span>
          </Show>
        </label>
      </div>

      <Show when={props.defs} fallback={<div class="tf-loading">Loading filters…</div>}>
        <For each={visibleGroups()}>
          {(g) => {
            const count = () => groupActiveCount(g);
            const off = () => groupDisabled(g.id);
            // Nothing set in it: shown unticked and muted, so the eye goes to the
            // sections in use (user, Dec 5 2026). Not a stored state: setting one
            // of its filters makes it a used section again by itself.
            const idle = () => !off() && count() === 0;
            const onToggle = (checked: boolean) => {
              if (idle()) {
                // Nothing to switch on yet: open it to pick a filter
                if (checked) setOpenOverride((o) => ({ ...o, [g.id]: true }));
                return;
              }
              setGroupDisabled(g.id, !checked);
            };
            return (
              <section class="tf-section" classList={{ "tf-section--open": isOpen(g), "tf-section--off": off(), "tf-section--idle": idle() }}>
                <div
                  class="tf-section__header"
                  role="button"
                  tabIndex={0}
                  aria-expanded={isOpen(g)}
                  onClick={() => toggleOpen(g)}
                  onKeyDown={(e) => {
                    if (e.target !== e.currentTarget) return;
                    if (e.key === "Enter" || e.key === " ") { e.preventDefault(); toggleOpen(g); }
                  }}
                >
                  <span class="tf-section__title">{g.title ?? g.id}</span>
                  <Show when={count() > 0}>
                    <span class="tf-section__badge" data-tip={`${count()} active`}>{count()}</span>
                  </Show>
                  <label
                    class="tf-section__enable"
                    data-tip={
                      off() ? "Section off: its filters are kept but not searched"
                        : idle() ? "Not used: no filter is set in this section. Set one to use it."
                        : "Section on"
                    }
                    onClick={(e) => e.stopPropagation()}
                  >
                    <input
                      type="checkbox"
                      checked={!off() && !idle()}
                      aria-label={`Use ${g.title ?? g.id}`}
                      onChange={(e) => {
                        onToggle(e.currentTarget.checked);
                        // An idle section stays unticked until a filter is set
                        e.currentTarget.checked = !off() && !idle();
                      }}
                    />
                  </label>
                  <span class="tf-section__chevron" aria-hidden="true">›</span>
                </div>
                <Show when={isOpen(g)}>
                  <div class="tf-grid">
                    <Show when={off()}>
                      <p class="tf-section__off-note">Section off: these filters are kept but not searched. Tick the box above to use them.</p>
                    </Show>
                    <Show when={g.id === "type_filters" && props.typeExtras}>
                      <div class="tf-row tf-row--full tf-row--extras">{props.typeExtras}</div>
                    </Show>
                    {/* Item Category, then Item Rarity (the next row) beside it */}
                    <Show when={g.id === "type_filters" && props.typeCategory}>
                      <div class="tf-row tf-row--extras tf-row--category">{props.typeCategory}</div>
                    </Show>
                    <For each={visibleFilters(g)}>{(f) => <Row g={g} f={f} />}</For>
                  </div>
                </Show>
              </section>
            );
          }}
        </For>
      </Show>
    </div>
  );
}
