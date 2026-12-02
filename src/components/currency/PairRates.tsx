/**
 * Cross-rate check for the selected currency: its latest daily rate in each
 * currency it trades against (poe.ninja), converted to one unit. A gap means
 * buying it with one currency and selling it for another was cheaper on
 * average that day. Daily averages, not live prices: worth checking in game,
 * not a guaranteed profit.
 */

import { For, Show, createMemo } from "solid-js";
import type { PairRate, PricingItem } from "../../types";
import { UNIT_LABEL, UNIT_SHORT, baseUnit, formatAmount, fromChaos, toChaos, type PriceUnit } from "../../utils/market";

interface PairRatesProps {
  rates: PairRate[];
  item: PricingItem;
  items: PricingItem[];
  isPoe2: boolean;
}

/** A gap at least this large (with volume on both sides) is flagged */
const GAP_PCT = 5;

export function PairRates(props: PairRatesProps) {
  const unit = (): PriceUnit => baseUnit(props.isPoe2);

  const rows = createMemo(() => {
    const ref = fromChaos(props.item.chaos_value, unit(), props.items);
    const totalVol = props.rates.reduce((s, r) => s + Math.max(0, r.volume), 0);
    return props.rates
      .map((r) => {
        const pairUnit = (r.id === "chaos" || r.id === "divine" || r.id === "exalted") ? (r.id as PriceUnit) : null;
        if (!pairUnit) return null;
        const chaos = toChaos(r.rate, pairUnit, props.items);
        const inBase = chaos != null ? fromChaos(chaos, unit(), props.items) : null;
        const gap = inBase != null && ref ? ((inBase - ref) / ref) * 100 : null;
        return { r, pairUnit, inBase, gap, share: totalVol > 0 ? r.volume / totalVol : null };
      })
      .filter((x): x is NonNullable<typeof x> => x != null && x.inBase != null);
  });

  // The cheapest and dearest pairs that both traded: the possible spread
  const spread = createMemo(() => {
    const traded = rows().filter((x) => x.r.volume > 0 && x.inBase != null);
    if (traded.length < 2) return null;
    const lo = traded.reduce((a, b) => (a.inBase! <= b.inBase! ? a : b));
    const hi = traded.reduce((a, b) => (a.inBase! >= b.inBase! ? a : b));
    const pct = ((hi.inBase! - lo.inBase!) / lo.inBase!) * 100;
    return pct >= GAP_PCT ? { lo, hi, pct } : null;
  });

  return (
    <Show when={rows().length >= 2} fallback={<p class="market-hint">poe.ninja lists only one trading currency for this item, so there's nothing to compare.</p>}>
      <table class="pair-rates">
        <thead>
          <tr>
            <th scope="col">Traded for</th>
            <th scope="col">Rate</th>
            <th scope="col">In {UNIT_LABEL[unit()]}</th>
            <th scope="col">vs. price</th>
            <th scope="col">Share of volume</th>
          </tr>
        </thead>
        <tbody>
          <For each={rows()}>
            {(x) => (
              <tr classList={{ "pair-rates__row--flag": x.gap != null && Math.abs(x.gap) >= GAP_PCT && x.r.volume > 0 }}>
                <td>{UNIT_LABEL[x.pairUnit]}</td>
                <td>{formatAmount(x.r.rate)} {UNIT_SHORT[x.pairUnit]}</td>
                <td>{formatAmount(x.inBase!)} {UNIT_SHORT[unit()]}</td>
                <td>{x.gap == null ? "—" : `${x.gap > 0 ? "+" : ""}${x.gap.toFixed(1)}%`}</td>
                <td>
                  {x.share == null ? "—" : x.r.volume <= 0 ? "none" : `${Math.round(x.share * 100)}%`}
                  <Show when={x.r.daysAgo > 0}><span class="pair-rates__age"> ({x.r.daysAgo}d ago)</span></Show>
                </td>
              </tr>
            )}
          </For>
        </tbody>
      </table>
      <Show when={spread()} fallback={<p class="market-hint">The rates agree within {GAP_PCT}%: no cross-rate gap today.</p>}>
        {(sp) => (
          <p class="pair-rates__flag">
            Buying it with {UNIT_LABEL[sp().lo.pairUnit]} and selling it for {UNIT_LABEL[sp().hi.pairUnit]} was {sp().pct.toFixed(1)}% apart
            on average today. Worth checking on the in-game exchange: these are daily averages, and the gap may already be gone.
          </p>
        )}
      </Show>
    </Show>
  );
}
