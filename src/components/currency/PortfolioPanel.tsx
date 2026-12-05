/**
 * Currency view → Portfolio tab: the trade ledger of the current league,
 * holdings valued at live prices, realised / unrealised profit, value and
 * profit over the league, and (PoE1) the value of a stash tab.
 */

import { For, Show, createEffect, createMemo, createSignal, on } from "solid-js";
import { invoke } from "@tauri-apps/api/core";
import type { CurrencyHistoryResponse, PricingItem } from "../../types";
import type { StashTab } from "../../types/stash";
import {
  UNIT_LABEL, UNIT_SHORT, addLedgerEntries, baseUnit, formatAmount, fromChaos, ledgerFor, marketError, newId, toChaos, unitsFor,
  type LedgerEntry, type PriceUnit,
} from "../../utils/market";
import { computeHoldings, ledgerCsv, portfolioSeries, totals } from "../../utils/portfolio";
import { LineChart, seriesColors } from "./LineChart";
import { TradeForm } from "./TradeForm";

interface PortfolioPanelProps {
  isPoe2: boolean;
  league: string;
  items: PricingItem[];
  onOpenCurrency: (name: string) => void;
}

/** poe.ninja daily history per currency, kept for an hour */
const historyCache = new Map<string, { at: number; byDay: Map<number, number> }>();

export function PortfolioPanel(props: PortfolioPanelProps) {
  const base = () => baseUnit(props.isPoe2);
  const [display, setDisplay] = createSignal<PriceUnit>(baseUnit(props.isPoe2));
  createEffect(on(() => props.isPoe2, (p) => setDisplay(baseUnit(p)), { defer: true }));
  const [form, setForm] = createSignal<{ entry?: LedgerEntry } | null>(null);
  const [exportNote, setExportNote] = createSignal<string | null>(null);
  const exportCsv = async () => {
    setExportNote(null);
    try {
      const csv = ledgerCsv(entries(), UNIT_LABEL[base()]);
      const saved = await invoke<string | null>("save_csv_export", {
        defaultName: `agora-trades-${props.league}`, content: csv,
      });
      if (saved) setExportNote(`Saved to ${saved}`);
    } catch (err) {
      setExportNote(`Couldn't export: ${err}`);
    }
  };

  const entries = createMemo(() => ledgerFor(props.isPoe2, props.league));
  const byName = createMemo(() => new Map(props.items.map((i) => [i.name, i])));

  /** Current price of one unit, in the base unit */
  const priceNow = (name: string): number | null => {
    const it = byName().get(name);
    return it && it.chaos_value > 0 ? fromChaos(it.chaos_value, base(), props.items) : null;
  };
  /** base-unit amount → display unit */
  const show = (amountBase: number): number | null => {
    const chaos = toChaos(amountBase, base(), props.items);
    return chaos != null ? fromChaos(chaos, display(), props.items) : null;
  };
  const fmt = (amountBase: number, signed = false) => {
    const v = show(amountBase);
    if (v == null) return "—";
    return `${signed && v > 0 ? "+" : ""}${formatAmount(v)} ${UNIT_SHORT[display()]}`;
  };

  const holdings = createMemo(() => computeHoldings(entries()));
  const sums = createMemo(() => totals(holdings(), priceNow));
  const heldRows = createMemo(() =>
    [...holdings().values()]
      .map((h) => ({ h, now: priceNow(h.currency) }))
      .sort((a, b) => (b.now ?? 0) * b.h.held - (a.now ?? 0) * a.h.held || b.h.realised - a.h.realised));

  // --- Value / profit over the league (poe.ninja daily prices) ---
  const [dailyPrices, setDailyPrices] = createSignal<Map<string, Map<number, number>>>(new Map());
  const [chartNote, setChartNote] = createSignal<string | null>(null);
  createEffect(on(() => [entries().map((e) => e.currency).join("|"), props.league, props.isPoe2] as const, async () => {
    const names = [...new Set(entries().map((e) => e.currency))].slice(0, 25);
    const pairId = props.isPoe2 ? "divine" : "chaos";
    const todayDay = Math.floor(Date.now() / 86400000);
    const result = new Map<string, Map<number, number>>();
    let failed = 0;
    await Promise.all(names.map(async (name) => {
      const key = `${props.isPoe2}:${props.league}:${name}`;
      const cached = historyCache.get(key);
      if (cached && Date.now() - cached.at < 3600_000) { result.set(name, cached.byDay); return; }
      const it = byName().get(name);
      if (!it?.ninja_api_type || !it.details_id) return;
      try {
        const h = await invoke<CurrencyHistoryResponse>("fetch_currency_history", {
          league: props.league, apiType: it.ninja_api_type, detailsId: it.details_id, isPoe2: props.isPoe2,
        });
        const pair = h.pairs.find((p) => p.id === pairId);
        const byDay = new Map<number, number>((pair?.points ?? []).map((p) => [todayDay - p.daysAgo, p.value]));
        historyCache.set(key, { at: Date.now(), byDay });
        result.set(name, byDay);
      } catch {
        failed++;
      }
    }));
    setDailyPrices(result);
    setChartNote(failed > 0 ? `Price history couldn't be loaded for ${failed} currenc${failed === 1 ? "y" : "ies"}; their last known price is used.` : null);
  }));

  const series = createMemo(() => {
    const prices = dailyPrices();
    const todayDay = Math.floor(Date.now() / 86400000);
    const pts = portfolioSeries(entries(), (name, t) => {
      const day = Math.floor(t / 86400);
      if (day >= todayDay) return priceNow(name);
      return prices.get(name)?.get(day) ?? null;
    });
    const conv = (v: number) => show(v) ?? 0;
    return [
      { label: "Holdings value", color: seriesColors()[0], points: pts.map((p) => ({ time: p.time, value: conv(p.value) })) },
      { label: "Profit", color: seriesColors()[1], points: pts.map((p) => ({ time: p.time, value: conv(p.profit) })) },
    ];
  });

  const sortedEntries = createMemo(() => [...entries()].sort((a, b) => b.time - a.time));

  return (
    <div class="market-panel" data-guide="currency.portfolio">
      <div class="market-panel__header">
        <h2 class="market-panel__title">Portfolio · {props.league}</h2>
        <label class="market-inline">
          Show in
          <select onChange={(e) => setDisplay(e.currentTarget.value as PriceUnit)}>
            <For each={unitsFor(props.isPoe2)}>{(u) => <option value={u} selected={display() === u}>{UNIT_LABEL[u]}</option>}</For>
          </select>
        </label>
        <Show when={entries().length > 0}>
          <button class="market-btn" onClick={exportCsv} data-tip="Save this league's trades as a CSV file (Excel, Google Sheets…)">Export CSV</button>
        </Show>
        <button class="market-btn market-btn--primary" onClick={() => setForm({})}>+ Log a trade</button>
      </div>
      <Show when={exportNote()}><p class="market-hint" role="status">{exportNote()}</p></Show>
      <Show when={marketError()}>
        <p class="market-error" role="alert">{marketError()}</p>
      </Show>

      <Show when={entries().length > 0} fallback={
        <p class="market-empty">
          No trades logged for {props.league} yet. Log your buys and sells (here, or with “Log trade” on a currency's chart)
          and Agora tracks what you hold, what it's worth now and your profit.
        </p>
      }>
        <div class="portfolio-totals">
          <div class="portfolio-total"><span>Holdings value</span><strong>{fmt(sums().value)}</strong></div>
          <div class="portfolio-total"><span>Cost of holdings</span><strong>{fmt(sums().cost)}</strong></div>
          <div class="portfolio-total"><span>Unrealised</span>
            <strong classList={{ "flip-calc__pos": sums().unrealised > 0, "flip-calc__neg": sums().unrealised < 0 }}>{fmt(sums().unrealised, true)}</strong></div>
          <div class="portfolio-total"><span>Realised</span>
            <strong classList={{ "flip-calc__pos": sums().realised > 0, "flip-calc__neg": sums().realised < 0 }}>{fmt(sums().realised, true)}</strong></div>
          <div class="portfolio-total portfolio-total--main"><span>Total profit</span>
            <strong classList={{ "flip-calc__pos": sums().realised + sums().unrealised > 0, "flip-calc__neg": sums().realised + sums().unrealised < 0 }}>
              {fmt(sums().realised + sums().unrealised, true)}</strong></div>
        </div>
        <Show when={sums().unpriced.length > 0}>
          <p class="market-hint">No current price for {sums().unpriced.join(", ")}: left out of the value.</p>
        </Show>

        <section class="market-section">
          <h3 class="market-section__title">Over the league</h3>
          <LineChart series={series()} format={(v) => `${formatAmount(v)} ${UNIT_SHORT[display()]}`} height={200} zeroLine />
          <Show when={chartNote()}><p class="market-hint">{chartNote()}</p></Show>
          <p class="market-hint">Each day valued at poe.ninja's price for that day; today at the live price.</p>
        </section>

        <section class="market-section">
          <h3 class="market-section__title">Holdings</h3>
          <table class="portfolio-table">
            <thead>
              <tr>
                <th scope="col">Currency</th><th scope="col">Held</th><th scope="col">Avg cost</th><th scope="col">Price now</th>
                <th scope="col">Value</th><th scope="col">Unrealised</th><th scope="col">Realised</th>
              </tr>
            </thead>
            <tbody>
              <For each={heldRows()}>
                {({ h, now }) => {
                  const avg = h.held > 0 ? h.cost / h.held : null;
                  const unreal = now != null && h.held > 0 ? h.held * now - h.cost : null;
                  return (
                    <tr>
                      <td>
                        <button class="portfolio-link" onClick={() => props.onOpenCurrency(h.currency)}>{h.currency}</button>
                        <Show when={h.unmatchedSold > 0}>
                          <span class="portfolio-warn" data-tip={`${formatAmount(h.unmatchedSold)} sold that were never logged as bought: no profit is counted for those.`}> ⚠</span>
                        </Show>
                      </td>
                      <td>{formatAmount(h.held)}</td>
                      <td>{avg != null ? fmt(avg) : "—"}</td>
                      <td>{now != null ? fmt(now) : "—"}</td>
                      <td>{now != null && h.held > 0 ? fmt(h.held * now) : "—"}</td>
                      <td classList={{ "flip-calc__pos": (unreal ?? 0) > 0, "flip-calc__neg": (unreal ?? 0) < 0 }}>{unreal != null ? fmt(unreal, true) : "—"}</td>
                      <td classList={{ "flip-calc__pos": h.realised > 0, "flip-calc__neg": h.realised < 0 }}>{h.realised !== 0 ? fmt(h.realised, true) : "—"}</td>
                    </tr>
                  );
                }}
              </For>
            </tbody>
          </table>
        </section>

        <section class="market-section">
          <h3 class="market-section__title">Trades ({entries().length})</h3>
          <table class="portfolio-table">
            <thead>
              <tr><th scope="col">When</th><th scope="col">Trade</th><th scope="col">Price each</th><th scope="col">Total</th><th scope="col">Note</th><th scope="col"><span class="sr-only">Edit</span></th></tr>
            </thead>
            <tbody>
              <For each={sortedEntries()}>
                {(e) => (
                  <tr>
                    <td data-tip={new Date(e.time * 1000).toLocaleString()}>{new Date(e.time * 1000).toLocaleDateString(undefined, { month: "short", day: "numeric" })}</td>
                    <td><span classList={{ "portfolio-buy": e.side === "buy", "portfolio-sell": e.side === "sell" }}>{e.side === "buy" ? "Bought" : "Sold"}</span> {formatAmount(e.quantity)} × {e.currency}</td>
                    <td>{formatAmount(e.price)} {UNIT_SHORT[e.unit]}</td>
                    <td>{formatAmount(e.price * e.quantity)} {UNIT_SHORT[e.unit]}</td>
                    <td class="portfolio-note">{e.note}</td>
                    <td><button class="market-btn market-btn--small" onClick={() => setForm({ entry: e })}>Edit</button></td>
                  </tr>
                )}
              </For>
            </tbody>
          </table>
        </section>
      </Show>

      <Show when={!props.isPoe2}>
        <StashTabValue league={props.league} items={props.items} />
      </Show>

      <Show when={form()}>
        {(f) => <TradeForm isPoe2={props.isPoe2} league={props.league} items={props.items} entry={f().entry} onClose={() => setForm(null)} />}
      </Show>
    </div>
  );
}

/** PoE1: value the stackables of one stash tab (one account-limited stash request) */
function StashTabValue(props: { league: string; items: PricingItem[] }) {
  const [tabs, setTabs] = createSignal<StashTab[]>([]);
  const [tabId, setTabId] = createSignal("");
  const [busy, setBusy] = createSignal(false);
  const [error, setError] = createSignal<string | null>(null);
  const [result, setResult] = createSignal<{ tab: string; rows: { name: string; count: number; chaosEach: number | null }[] } | null>(null);
  const [logged, setLogged] = createSignal(false);

  const flatten = (list: StashTab[]): StashTab[] => list.flatMap((t) => (t.children?.length ? flatten(t.children) : [t]));

  const loadTabs = async () => {
    setBusy(true); setError(null);
    try {
      const list = flatten(await invoke<StashTab[]>("fetch_stash_tabs", { league: props.league }));
      setTabs(list);
      const preferred = list.find((t) => /currency/i.test(t.tab_type)) ?? list[0];
      if (preferred) setTabId(preferred.id);
    } catch (err) {
      setError(String(err));
    } finally {
      setBusy(false);
    }
  };

  const valueTab = async () => {
    const tab = tabs().find((t) => t.id === tabId());
    if (!tab) return;
    setBusy(true); setError(null); setLogged(false);
    try {
      const stacks = await invoke<{ type_line: string; stack_size: number }[]>("fetch_stash_tab_stacks", {
        league: props.league, tabIndex: tab.index, tabId: tab.id,
      });
      const byLower = new Map(props.items.map((i) => [i.name.toLowerCase(), i]));
      setResult({
        tab: tab.name,
        rows: stacks
          .map((s) => {
            const it = byLower.get(s.type_line.toLowerCase());
            return { name: it?.name ?? s.type_line, count: s.stack_size, chaosEach: it && it.chaos_value > 0 ? it.chaos_value : null };
          })
          .sort((a, b) => (b.chaosEach ?? 0) * b.count - (a.chaosEach ?? 0) * a.count),
      });
    } catch (err) {
      setError(String(err));
    } finally {
      setBusy(false);
    }
  };

  const totalChaos = () => (result()?.rows ?? []).reduce((s, r) => s + (r.chaosEach ?? 0) * r.count, 0);
  const divine = () => fromChaos(totalChaos(), "divine", props.items);

  const logAsBought = () => {
    const r = result();
    if (!r) return;
    const now = Math.floor(Date.now() / 1000);
    addLedgerEntries(r.rows.filter((x) => x.chaosEach != null).map((x) => ({
      id: newId(), is_poe2: false, league: props.league, currency: x.name, side: "buy" as const,
      quantity: x.count, price: x.chaosEach!, unit: "chaos" as const, base_each: x.chaosEach!,
      time: now, note: `From stash tab "${r.tab}"`, source: "manual" as const,
    })));
    setLogged(true);
  };

  return (
    <section class="market-section">
      <h3 class="market-section__title">Value a stash tab</h3>
      <p class="market-hint">Prices every stack in one tab (uses your POESESSID, one stash request).</p>
      <div class="market-inline">
        <Show when={tabs().length > 0} fallback={<button class="market-btn" onClick={loadTabs} disabled={busy()}>{busy() ? "Loading…" : "Load my stash tabs"}</button>}>
          <select aria-label="Stash tab" onChange={(e) => setTabId(e.currentTarget.value)}>
            <For each={tabs()}>{(t) => <option value={t.id} selected={tabId() === t.id}>{t.name}</option>}</For>
          </select>
          <button class="market-btn market-btn--primary" onClick={valueTab} disabled={busy() || !tabId()}>{busy() ? "Valuing…" : "Value this tab"}</button>
        </Show>
      </div>
      <Show when={error()}><p class="market-error" role="alert">{error()}</p></Show>
      <Show when={result()}>
        {(r) => (
          <>
            <p class="portfolio-tab-total">
              “{r().tab}”: <strong>{formatAmount(totalChaos())} c</strong>
              <Show when={divine() != null}> · <strong>{formatAmount(divine()!)} div</strong></Show>
              <Show when={r().rows.some((x) => x.chaosEach == null)}> · {r().rows.filter((x) => x.chaosEach == null).length} unpriced</Show>
            </p>
            <table class="portfolio-table">
              <thead><tr><th scope="col">Item</th><th scope="col">Count</th><th scope="col">Each</th><th scope="col">Value</th></tr></thead>
              <tbody>
                <For each={r().rows.slice(0, 60)}>
                  {(x) => (
                    <tr>
                      <td>{x.name}</td>
                      <td>{formatAmount(x.count)}</td>
                      <td>{x.chaosEach != null ? `${formatAmount(x.chaosEach)} c` : "—"}</td>
                      <td>{x.chaosEach != null ? `${formatAmount(x.chaosEach * x.count)} c` : "—"}</td>
                    </tr>
                  )}
                </For>
              </tbody>
            </table>
            <div class="market-inline">
              <button class="market-btn" onClick={logAsBought} disabled={logged()}>
                {logged() ? "Logged" : "Log these as bought at today's prices"}
              </button>
              <span class="market-hint">Starts your portfolio from what you hold now.</span>
            </div>
          </>
        )}
      </Show>
    </section>
  );
}
