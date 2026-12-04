/**
 * "What changed" strip at the top of the Prices tab: the biggest risers and
 * fallers, strong signals, the most-traded currencies and how the player's
 * watched currencies moved since their last session. The movers and signals
 * leave out thin markets (< 1 traded per hour, or under ~1 Divine of value an
 * hour) and items whose recorded price swung > 4× in 48 h: a few trades or a
 * bad poe.ninja value move those a lot. 24h moves are median-smoothed.
 */

import { For, Show, createMemo, createSignal } from "solid-js";
import type { HourlyPricePoint, PricingItem } from "../../types";
import { THIN_UNITS_PER_HOUR, formatPct, isErratic, robustChange, unitsPerHour, type DeviationSignal } from "../../utils/marketSignals";
import { formatAmount } from "../../utils/market";

export interface LastVisit {
  /** Unix seconds */
  time: number;
  /** name → chaos price then */
  prices: Record<string, number>;
}

interface MarketSummaryProps {
  items: PricingItem[];
  /** Agora's recent snapshots per item (24h moves, erratic-data check) */
  history: Map<string, HourlyPricePoint[]>;
  isPoe2: boolean;
  signals: Map<string, DeviationSignal>;
  /** Watchlist currencies (or favourites when there are no watchlists) */
  watched: string[];
  watchedLabel: string;
  lastVisit: LastVisit | null;
  onOpen: (name: string) => void;
}

const OPEN_KEY = "agora.market.summaryOpen";
const TRADED_KEY = "agora.market.summaryTradedBy";
const PER_CARD = 4;
/** The exchange's own money: everything trades against these */
const MONEY = new Set(["Chaos Orb", "Exalted Orb", "Divine Orb"]);

function ago(secs: number): string {
  const d = Math.floor(Date.now() / 1000) - secs;
  if (d < 3600) return `${Math.max(1, Math.floor(d / 60))} min ago`;
  if (d < 86400) return `${Math.floor(d / 3600)} h ago`;
  return `${Math.floor(d / 86400)} d ago`;
}

export function MarketSummary(props: MarketSummaryProps) {
  const [open, setOpen] = createSignal(localStorage.getItem(OPEN_KEY) !== "0");
  const toggle = () => { const v = !open(); setOpen(v); localStorage.setItem(OPEN_KEY, v ? "1" : "0"); };

  const [tradedBy, setTradedBy] = createSignal<"value" | "count">(localStorage.getItem(TRADED_KEY) === "count" ? "count" : "value");
  const setTraded = (v: "value" | "count") => { setTradedBy(v); localStorage.setItem(TRADED_KEY, v); };

  const divineChaos = createMemo(() => props.items.find((i) => i.name === "Divine Orb")?.chaos_value ?? 0);
  const now = () => Math.floor(Date.now() / 1000);

  // Worth listing: some volume, about a Divine of value traded an hour, and a
  // price record that doesn't jump around (poe.ninja's thin PoE2 items do)
  const liquid = createMemo(() => {
    const minValue = divineChaos() > 0 ? divineChaos() : 0;
    const t = now();
    return props.items.filter((i) =>
      i.chaos_value > 0
      && (unitsPerHour(i) ?? 0) >= THIN_UNITS_PER_HOUR
      && (i.volume ?? 0) >= minValue
      && !isErratic(props.history.get(i.name) ?? [], t));
  });

  // 24h moves (median-smoothed) once Agora has a day of records for enough items, else poe.ninja's 7-day change
  const movers = createMemo(() => {
    const t = now();
    const changes = new Map<string, number>();
    for (const i of liquid()) {
      const c = robustChange(props.history.get(i.name) ?? [], t, 86400);
      if (c != null) changes.set(i.name, c);
    }
    const use24h = changes.size >= 20;
    const rows = (use24h ? liquid().filter((i) => changes.has(i.name)) : liquid().filter((i) => i.change_7d != null))
      .map((i) => ({ item: i, pct: use24h ? changes.get(i.name)! : i.change_7d! }));
    const up = rows.filter((r) => r.pct > 0).sort((a, b) => b.pct - a.pct).slice(0, PER_CARD);
    const down = rows.filter((r) => r.pct < 0).sort((a, b) => a.pct - b.pct).slice(0, PER_CARD);
    return { label: use24h ? "24h" : "7 days", up, down };
  });

  const strongSignals = createMemo(() =>
    liquid()
      .map((i) => ({ item: i, s: props.signals.get(i.name) }))
      .filter((x): x is { item: PricingItem; s: DeviationSignal } => !!x.s && x.s.strength === "strong" && !x.s.thin)
      .sort((a, b) => Math.abs(b.s.pctDeviation) - Math.abs(a.s.pctDeviation))
      .slice(0, PER_CARD));

  // By value traded (chaos-equivalent) or by count; the exchange's money left out
  const mostTraded = createMemo(() => {
    const key = (i: PricingItem) => (tradedBy() === "value" ? (i.volume ?? 0) : (unitsPerHour(i) ?? 0));
    return props.items.filter((i) => (i.volume ?? 0) > 0 && !MONEY.has(i.name))
      .sort((a, b) => key(b) - key(a))
      .slice(0, PER_CARD);
  });
  /** Value traded per hour, in Divines when that reads well, else chaos (PoE1) / exalted (PoE2) */
  const valueText = (i: PricingItem): string => {
    const chaos = i.volume ?? 0;
    const div = divineChaos() > 0 ? chaos / divineChaos() : 0;
    if (div >= 1) return `${formatAmount(div)} div/hr`;
    if (props.isPoe2) {
      const exChaos = props.items.find((x) => x.name === "Exalted Orb")?.chaos_value ?? 0;
      if (exChaos > 0) return `${formatAmount(chaos / exChaos)} ex/hr`;
    }
    return `${formatAmount(chaos)} c/hr`;
  };

  const watchedMoves = createMemo(() => {
    const lv = props.lastVisit;
    if (!lv) return [];
    const byName = new Map(props.items.map((i) => [i.name, i]));
    return props.watched
      .map((n) => {
        const item = byName.get(n);
        const then = lv.prices[n];
        return item && then > 0 && item.chaos_value > 0 ? { item, pct: ((item.chaos_value - then) / then) * 100 } : null;
      })
      .filter((x): x is { item: PricingItem; pct: number } => x != null)
      .sort((a, b) => Math.abs(b.pct) - Math.abs(a.pct))
      .slice(0, 6);
  });

  const Row = (p: { item: PricingItem; right: string; cls?: string; title?: string }) => (
    <li>
      <button class="market-summary__row" onClick={() => props.onOpen(p.item.name)} title={p.title}>
        <Show when={p.item.icon}><img src={p.item.icon!} alt="" class="market-summary__icon" /></Show>
        <span class="market-summary__name">{p.item.name}</span>
        <span class={`market-summary__value ${p.cls ?? ""}`}>{p.right}</span>
      </button>
    </li>
  );

  return (
    <section class="market-summary" data-guide="currency.summary" aria-label="What changed">
      <button class="currency-tools__toggle" aria-expanded={open()} onClick={toggle}>
        {open() ? "▾" : "▸"} What changed
      </button>
      <Show when={open()}>
        <div class="market-summary__cards">
          <div class="market-summary__card">
            <h3>Rising ({movers().label})</h3>
            <ul><For each={movers().up}>{(r) => <Row item={r.item} right={formatPct(r.pct)} cls="flip-calc__pos" />}</For></ul>
          </div>
          <div class="market-summary__card">
            <h3>Falling ({movers().label})</h3>
            <ul><For each={movers().down}>{(r) => <Row item={r.item} right={formatPct(r.pct)} cls="flip-calc__neg" />}</For></ul>
          </div>
          <div class="market-summary__card">
            <h3>Strong signals</h3>
            <Show when={strongSignals().length > 0} fallback={<p class="market-hint">None right now.</p>}>
              <ul>
                <For each={strongSignals()}>
                  {(x) => <Row item={x.item} right={`${x.s.direction === "buy" ? "Buy" : "Sell"} ${formatPct(x.s.pctDeviation)}`}
                    cls={x.s.direction === "buy" ? "currency-view__signal--buy" : "currency-view__signal--sell"}
                    title={`vs. its 7-day median`} />}
                </For>
              </ul>
            </Show>
          </div>
          <div class="market-summary__card">
            <h3 class="market-summary__head">
              Most traded
              <span class="market-summary__switch" role="radiogroup" aria-label="Rank most traded by">
                <button role="radio" aria-checked={tradedBy() === "value"} classList={{ "market-summary__switch--on": tradedBy() === "value" }} onClick={() => setTraded("value")}>by value</button>
                <button role="radio" aria-checked={tradedBy() === "count"} classList={{ "market-summary__switch--on": tradedBy() === "count" }} onClick={() => setTraded("count")}>by count</button>
              </span>
            </h3>
            <ul>
              <For each={mostTraded()}>
                {(i) => (
                  <Row item={i}
                    right={tradedBy() === "value" ? valueText(i) : `${formatAmount(unitsPerHour(i) ?? 0)}/hr`}
                    title={`About ${formatAmount(unitsPerHour(i) ?? 0)} traded per hour (${valueText(i)} of value)`} />
                )}
              </For>
            </ul>
          </div>
          <Show when={props.watched.length > 0}>
            <div class="market-summary__card">
              <h3>{props.watchedLabel}{props.lastVisit ? ` since ${ago(props.lastVisit.time)}` : ""}</h3>
              <Show when={watchedMoves().length > 0} fallback={<p class="market-hint">{props.lastVisit ? "No prices to compare yet." : "Shown from your next visit on."}</p>}>
                <ul>
                  <For each={watchedMoves()}>
                    {(x) => <Row item={x.item} right={formatPct(x.pct)} cls={x.pct > 0 ? "flip-calc__pos" : x.pct < 0 ? "flip-calc__neg" : ""} />}
                  </For>
                </ul>
              </Show>
            </div>
          </Show>
        </div>
      </Show>
    </section>
  );
}
