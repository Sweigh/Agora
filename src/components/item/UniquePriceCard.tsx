/**
 * UniquePriceCard - poe.ninja's price for a price-checked unique, shown at once
 * under the item header (no trade search needed). Data and matching:
 * services/unique_pricing_service.rs.
 */

import { Show, For, createSignal } from "solid-js";
import type { UniquePrice, UniquePriceLookup } from "../../types";

interface UniquePriceCardProps {
  lookup: UniquePriceLookup | null;
  loading: boolean;
  error: string | null;
  isPoe2: boolean;
}

/** 24954 → "24,954", 12.34 → "12.3", 1.234 → "1.23" */
function fmt(v: number): string {
  if (v >= 100) return Math.round(v).toLocaleString('en');
  if (v >= 10) return v.toFixed(1).replace(/\.0$/, '');
  return v.toFixed(2).replace(/\.?0+$/, '');
}

/** Value in the game's base unit (PoE2 exalted, PoE1 chaos) */
function baseValue(p: UniquePrice, isPoe2: boolean): string {
  return isPoe2 ? `${fmt(p.exalted ?? 0)} ex` : `${fmt(p.chaos)} c`;
}

/** Headline: divines once it's worth one, else the base unit (also the price
 *  summary above the results) */
export function headline(p: UniquePrice, isPoe2: boolean): string {
  return p.divine >= 1 ? `${fmt(p.divine)} div` : baseValue(p, isPoe2);
}

function age(fetchedAt: number): string {
  const mins = Math.max(0, Math.round((Date.now() / 1000 - fetchedAt) / 60));
  if (mins < 1) return 'just now';
  if (mins < 60) return `${mins} min ago`;
  const h = Math.round(mins / 60);
  if (h < 48) return `${h} h ago`;
  return `${Math.round(h / 24)} d ago`;
}

/** What tells this entry apart from the unique's other entries */
function label(p: UniquePrice): string {
  const parts: string[] = [];
  if (p.foulborn) parts.push('Foulborn');
  if (p.relic) parts.push('Relic');
  if (p.variant) parts.push(p.variant);
  if (p.links) parts.push(`${p.links}-link`);
  if (p.corrupted) parts.push('Corrupted');
  return parts.join(' · ');
}

function ChangeBadge(props: { change: number | null }) {
  return (
    <Show when={props.change != null && Math.abs(props.change!) >= 0.05}>
      <span
        class="unique-price__change"
        classList={{
          'unique-price__change--up': props.change! > 0,
          'unique-price__change--down': props.change! < 0,
        }}
        data-tip="Price change over the last 7 days (poe.ninja)"
      >
        {props.change! > 0 ? '▲' : '▼'} {Math.abs(props.change!).toFixed(1)}% 7d
      </span>
    </Show>
  );
}

function PriceRow(props: { p: UniquePrice; isPoe2: boolean; showName: boolean }) {
  return (
    <div class="unique-price__row">
      <span class="unique-price__row-label">
        {props.showName ? props.p.name : (label(props.p) || props.p.base_type)}
        <Show when={props.showName && label(props.p)}>
          <span class="unique-price__row-variant"> · {label(props.p)}</span>
        </Show>
      </span>
      <span class="unique-price__row-listings" data-tip="Listings poe.ninja's price is based on">
        {props.p.listings} listed
      </span>
      <span class="unique-price__row-value" data-tip={props.p.divine >= 1 ? baseValue(props.p, props.isPoe2) : undefined}>
        {headline(props.p, props.isPoe2)}
      </span>
    </div>
  );
}

export function UniquePriceCard(props: UniquePriceCardProps) {
  const [showOthers, setShowOthers] = createSignal(false);
  const best = () => props.lookup?.best ?? null;
  /** Prices from few listings are easy to manipulate */
  const thin = () => (best()?.listings ?? 99) < 10;

  return (
    <section class="unique-price" aria-label="poe.ninja price">
      <div class="unique-price__head">
        <span class="unique-price__title">poe.ninja price</span>
        <Show when={props.lookup}>
          <span
            class="unique-price__age"
            classList={{ 'unique-price__age--stale': Date.now() / 1000 - props.lookup!.fetched_at > 3 * 3600 }}
            data-tip={`${props.lookup!.league}: poe.ninja's listing prices. Refreshed in the background about hourly.`}
          >
            {props.lookup!.league} · updated {age(props.lookup!.fetched_at)}
          </span>
        </Show>
      </div>

      <Show when={props.loading && !props.lookup}>
        <div class="unique-price__status">
          <span class="trade-tabs__spinner" /> Checking poe.ninja…
        </div>
      </Show>
      <Show when={props.error && !props.loading}>
        <div class="unique-price__status unique-price__status--error">
          No price available: {props.error}
        </div>
      </Show>
      <Show when={props.lookup?.status === 'not_found'}>
        <div class="unique-price__status">
          poe.ninja doesn't list this unique in {props.lookup!.league}. Use Search for live listings.
        </div>
      </Show>

      {/* Priced match */}
      <Show when={best()}>
        <div class="unique-price__main">
          <Show when={best()!.icon}>
            <img class="unique-price__icon" src={best()!.icon!} alt="" />
          </Show>
          <div class="unique-price__values">
            <span class="unique-price__value">{headline(best()!, props.isPoe2)}</span>
            <Show when={best()!.divine >= 1}>
              <span class="unique-price__secondary">≈ {baseValue(best()!, props.isPoe2)}</span>
            </Show>
          </div>
          <div class="unique-price__meta">
            <span
              class="unique-price__listings"
              classList={{ 'unique-price__listings--thin': thin() }}
              data-tip={thin()
                ? 'Few listings: this price is easy to skew. Check Search before selling.'
                : 'Listings poe.ninja\'s price is based on'}
            >
              {best()!.listings} listed{thin() ? ' · low confidence' : ''}
            </span>
            <ChangeBadge change={best()!.change_7d} />
          </div>
        </div>
        <Show when={label(best()!)}>
          <div class="unique-price__variant">
            {props.lookup!.status === 'ambiguous' ? 'Closest variant: ' : 'Variant: '}
            {label(best()!)}
          </div>
        </Show>
      </Show>

      {/* Unidentified: the uniques this base can be */}
      <Show when={props.lookup?.status === 'candidates'}>
        <div class="unique-price__variant">Unidentified: the uniques on this base</div>
        <div class="unique-price__list">
          <For each={props.lookup!.alternatives}>
            {(p) => <PriceRow p={p} isPoe2={props.isPoe2} showName={true} />}
          </For>
        </div>
      </Show>

      <Show when={props.lookup && props.lookup.notes.length > 0}>
        <For each={props.lookup!.notes}>
          {(n) => <div class="unique-price__note">{n}</div>}
        </For>
      </Show>

      {/* Other variants / links / bases of the same unique */}
      <Show when={best() && props.lookup!.alternatives.length > 0}>
        <button
          class="unique-price__toggle"
          aria-expanded={showOthers()}
          onClick={() => setShowOthers(v => !v)}
        >
          {showOthers() ? '▾' : '▸'} {props.lookup!.alternatives.length} other
          {props.lookup!.alternatives.length === 1 ? ' version' : ' versions'}
        </button>
        <Show when={showOthers()}>
          <div class="unique-price__list">
            <For each={props.lookup!.alternatives}>
              {(p) => <PriceRow p={p} isPoe2={props.isPoe2} showName={false} />}
            </For>
          </div>
        </Show>
      </Show>
    </section>
  );
}
