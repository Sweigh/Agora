/**
 * Several currencies on one chart as % change from the start of the range, so
 * you can see which moved first and by how much. "Today" uses Agora's own
 * snapshots; longer ranges poe.ninja's daily prices (whole league).
 */

import { Show, createEffect, createSignal, on } from "solid-js";
import { invoke } from "@tauri-apps/api/core";
import type { CurrencyHistoryResponse, HourlyPricePoint, PricingItem } from "../../types";
import { LineChart, seriesColors, type LineSeriesData } from "./LineChart";
import { activeThemeId } from "../../themes";

interface CompareChartProps {
  names: string[];
  items: PricingItem[];
  isPoe2: boolean;
  league: string;
  range: "today" | "7d" | "14d" | "30d" | "all";
  /** poe.ninja pair to compare in ("chaos" / "exalted" / "divine") */
  pairId: string;
  recentHistory: Map<string, HourlyPricePoint[]>;
}

const cache = new Map<string, { at: number; data: CurrencyHistoryResponse }>();

async function daily(item: PricingItem, league: string, isPoe2: boolean): Promise<CurrencyHistoryResponse | null> {
  if (!item.ninja_api_type || !item.details_id) return null;
  const key = `${isPoe2}:${league}:${item.name}`;
  const hit = cache.get(key);
  if (hit && Date.now() - hit.at < 3600_000) return hit.data;
  const data = await invoke<CurrencyHistoryResponse>("fetch_currency_history", {
    league, apiType: item.ninja_api_type, detailsId: item.details_id, isPoe2,
  });
  cache.set(key, { at: Date.now(), data });
  return data;
}

/** % change of each point from the first */
function toPercent(points: { time: number; value: number }[]): { time: number; value: number }[] {
  const sorted = points.filter((p) => p.value > 0).sort((a, b) => a.time - b.time);
  if (sorted.length === 0) return [];
  const first = sorted[0].value;
  return sorted.map((p) => ({ time: p.time, value: ((p.value - first) / first) * 100 }));
}

export function CompareChart(props: CompareChartProps) {
  const [series, setSeries] = createSignal<LineSeriesData[]>([]);
  const [note, setNote] = createSignal<string | null>(null);
  let request = 0;

  createEffect(on(() => [props.names.join("|"), props.range, props.pairId, props.league, props.isPoe2, props.recentHistory, activeThemeId()] as const, async () => {
    const id = ++request;
    const now = Math.floor(Date.now() / 1000);
    const missing: string[] = [];
    const out = await Promise.all(props.names.map(async (name, i): Promise<LineSeriesData> => {
      const color = seriesColors()[i % seriesColors().length];
      if (props.range === "today") {
        const pts = (props.recentHistory.get(name) ?? [])
          .filter((p) => p.timestamp >= now - 86400)
          .map((p) => ({ time: p.timestamp, value: props.pairId === "chaos" ? p.chaosValue : p.highTierValue }));
        if (pts.length < 2) missing.push(name);
        return { label: name, color, points: toPercent(pts) };
      }
      const item = props.items.find((x) => x.name === name);
      let data: CurrencyHistoryResponse | null = null;
      try { data = item ? await daily(item, props.league, props.isPoe2) : null; } catch { data = null; }
      const pair = data?.pairs.find((p) => p.id === props.pairId) ?? data?.pairs.find((p) => p.points.length > 0);
      const days = props.range === "7d" ? 7 : props.range === "14d" ? 14 : props.range === "30d" ? 30 : Infinity;
      const todayMidnight = Math.floor(Date.UTC(new Date().getUTCFullYear(), new Date().getUTCMonth(), new Date().getUTCDate()) / 1000);
      const pts = (pair?.points ?? [])
        .filter((p) => p.daysAgo <= days)
        .map((p) => ({ time: todayMidnight - p.daysAgo * 86400, value: p.value }));
      if (pts.length < 2) missing.push(name);
      return { label: name, color, points: toPercent(pts) };
    }));
    if (id !== request) return;
    setSeries(out.filter((s) => s.points.length >= 2));
    setNote(missing.length > 0 ? `No ${props.range === "today" ? "price record from today" : "price history"} for ${missing.join(", ")}.` : null);
  }));

  return (
    <div class="compare-chart">
      <Show when={series().length > 0} fallback={<Show when={!note()}><p class="market-hint">Loading the comparison…</p></Show>}>
        <LineChart series={series()} format={(v) => `${v > 0 ? "+" : ""}${v.toFixed(1)}%`} height={220} zeroLine />
      </Show>
      <Show when={note()}><p class="market-hint">{note()}</p></Show>
    </div>
  );
}
