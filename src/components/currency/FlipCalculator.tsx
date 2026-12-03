/**
 * Flip calculator for the selected currency: profit per unit and in total, in
 * every unit, and a liquidity check (how much of the whole market's hourly
 * trading the quantity is). Prefilled with today's price and the 7-day median.
 */

import { For, Show, createEffect, createMemo, createSignal, on } from "solid-js";
import type { PricingItem } from "../../types";
import { UNIT_LABEL, UNIT_SHORT, formatAmount, fromChaos, toChaos, unitsFor, type PriceUnit } from "../../utils/market";
import { unitsPerHour, type DeviationSignal } from "../../utils/marketSignals";

interface FlipCalculatorProps {
  item: PricingItem;
  items: PricingItem[];
  isPoe2: boolean;
  signal: DeviationSignal | undefined;
}

/** A unit that reads well for this price: Divines from 1 div, else the base trade unit */
function naturalUnit(item: PricingItem, items: PricingItem[], isPoe2: boolean): PriceUnit {
  const div = fromChaos(item.chaos_value, "divine", items);
  if (div != null && div >= 1) return "divine";
  return isPoe2 ? "exalted" : "chaos";
}

const round = (v: number) => Number(formatAmount(v).replace(/,/g, ""));

export function FlipCalculator(props: FlipCalculatorProps) {
  const [unit, setUnit] = createSignal<PriceUnit>(naturalUnit(props.item, props.items, props.isPoe2));
  const [buy, setBuy] = createSignal(0);
  const [sell, setSell] = createSignal(0);
  const [qty, setQty] = createSignal(10);

  const prefill = () => {
    const u = unit();
    const now = fromChaos(props.item.chaos_value, u, props.items) ?? 0;
    const med = props.signal && props.signal.medianPrice > 0 ? fromChaos(props.signal.medianPrice, u, props.items) : null;
    // Buy now, sell at the usual price; if it's above its usual price, the reverse
    if (med != null && med < now) { setBuy(round(med)); setSell(round(now)); }
    else { setBuy(round(now)); setSell(round(med ?? now)); }
  };
  createEffect(on(() => props.item.name, () => { setUnit(naturalUnit(props.item, props.items, props.isPoe2)); prefill(); }));

  const changeUnit = (u: PriceUnit) => {
    // Keep the same prices, expressed in the new unit
    const b = toChaos(buy(), unit(), props.items);
    const s = toChaos(sell(), unit(), props.items);
    setUnit(u);
    if (b != null) setBuy(round(fromChaos(b, u, props.items) ?? 0));
    if (s != null) setSell(round(fromChaos(s, u, props.items) ?? 0));
  };

  const result = createMemo(() => {
    const perUnit = sell() - buy();
    const total = perUnit * qty();
    const roi = buy() > 0 ? (perUnit / buy()) * 100 : null;
    const totalChaos = toChaos(total, unit(), props.items);
    const others = unitsFor(props.isPoe2)
      .filter((u) => u !== unit())
      .map((u) => ({ u, v: totalChaos != null ? fromChaos(totalChaos, u, props.items) : null }))
      .filter((x): x is { u: PriceUnit; v: number } => x.v != null);
    return { perUnit, total, roi, others };
  });

  const liquidity = createMemo(() => {
    const perHour = unitsPerHour(props.item);
    if (perHour == null || perHour <= 0) return null;
    const hours = qty() / perHour;
    const level = hours <= 0.25 ? "ok" : hours <= 2 ? "slow" : "hard";
    return { perHour, hours, level };
  });

  const fmtHours = (h: number) => (h < 1 ? `${Math.max(1, Math.round(h * 60))} min` : `${h < 10 ? h.toFixed(1) : Math.round(h)} h`);

  return (
    <div class="flip-calc">
      <div class="flip-calc__inputs">
        <label class="market-field">
          <span>Buy at</span>
          <input type="number" min="0" step="any" value={buy()} onInput={(e) => setBuy(parseFloat(e.currentTarget.value) || 0)} />
        </label>
        <label class="market-field">
          <span>Sell at</span>
          <input type="number" min="0" step="any" value={sell()} onInput={(e) => setSell(parseFloat(e.currentTarget.value) || 0)} />
        </label>
        <label class="market-field">
          <span>Unit</span>
          <select onChange={(e) => changeUnit(e.currentTarget.value as PriceUnit)}>
            <For each={unitsFor(props.isPoe2)}>{(u) => <option value={u} selected={unit() === u}>{UNIT_LABEL[u]}</option>}</For>
          </select>
        </label>
        <label class="market-field">
          <span>Quantity</span>
          <input type="number" min="1" step="1" value={qty()} onInput={(e) => setQty(Math.max(0, Math.floor(parseFloat(e.currentTarget.value) || 0)))} />
        </label>
        <button class="market-btn market-btn--small flip-calc__reset" onClick={prefill}
          data-tip="Buy at today's price, sell at the 7-day median (or the reverse if it's above its median)">
          Reset
        </button>
      </div>

      <div class="flip-calc__result">
        <div class="flip-calc__figure">
          <span class="flip-calc__label">Per unit</span>
          <span classList={{ "flip-calc__pos": result().perUnit > 0, "flip-calc__neg": result().perUnit < 0 }}>
            {result().perUnit > 0 ? "+" : ""}{formatAmount(result().perUnit)} {UNIT_SHORT[unit()]}
          </span>
        </div>
        <div class="flip-calc__figure">
          <span class="flip-calc__label">Total ({qty()})</span>
          <span classList={{ "flip-calc__pos": result().total > 0, "flip-calc__neg": result().total < 0 }}>
            {result().total > 0 ? "+" : ""}{formatAmount(result().total)} {UNIT_SHORT[unit()]}
          </span>
          <For each={result().others}>
            {(o) => <span class="flip-calc__alt">{formatAmount(o.v)} {UNIT_SHORT[o.u]}</span>}
          </For>
        </div>
        <Show when={result().roi != null}>
          <div class="flip-calc__figure">
            <span class="flip-calc__label">Return</span>
            <span classList={{ "flip-calc__pos": result().roi! > 0, "flip-calc__neg": result().roi! < 0 }}>
              {result().roi! > 0 ? "+" : ""}{result().roi!.toFixed(1)}%
            </span>
          </div>
        </Show>
      </div>

      <Show when={liquidity()} fallback={<p class="market-hint">No trading volume known for this item, so there's no way to tell how fast it sells.</p>}>
        {(l) => (
          <p class={`flip-calc__liquidity flip-calc__liquidity--${l().level}`}>
            The whole market trades about {formatAmount(l().perHour)} an hour, so {qty()} is {fmtHours(l().hours)} of all its trading.{" "}
            {l().level === "ok" ? "Small next to the market."
              : l().level === "slow" ? "Expect it to take a while to fill at these prices."
              : "Large for this market: you'd likely have to move the price to fill it."}
          </p>
        )}
      </Show>
      <p class="market-hint">Exchange fees (gold) aren't included.</p>
    </div>
  );
}
