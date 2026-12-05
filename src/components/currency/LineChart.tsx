/**
 * A small multi-series line chart (lightweight-charts) with a legend and a
 * hover readout of every series. Used by the currency comparison (% change)
 * and the portfolio (value / profit over time).
 */

import { For, createEffect, onCleanup, onMount } from "solid-js";
import { createChart, LineSeries, type IChartApi, type ISeriesApi, type UTCTimestamp } from "lightweight-charts";
import { chartColors } from "../../utils/chartTheme";
import { activeThemeId } from "../../themes";

export interface LineSeriesData {
  label: string;
  color: string;
  points: { time: number; value: number }[];
}

interface LineChartProps {
  series: LineSeriesData[];
  /** Formats a value for the readout and the price axis */
  format: (v: number) => string;
  height?: number;
  /** Draw a dashed zero line (percent charts) */
  zeroLine?: boolean;
}

export function LineChart(props: LineChartProps) {
  let containerRef!: HTMLDivElement;
  let readoutRef!: HTMLDivElement;
  let chart: IChartApi | null = null;

  const build = () => {
    if (chart) { chart.remove(); chart = null; }
    const height = props.height ?? 220;
    const cc = chartColors();
    const c = createChart(containerRef, {
      autoSize: true,
      height,
      handleScale: false,
      handleScroll: false,
      layout: { background: { color: "transparent" }, textColor: cc.text, fontSize: 12, attributionLogo: false },
      grid: { vertLines: { color: cc.grid }, horzLines: { color: cc.grid } },
      timeScale: { borderColor: cc.axis, timeVisible: true, secondsVisible: false },
      rightPriceScale: { borderColor: cc.axis },
      localization: {
        priceFormatter: (v: number) => props.format(v),
        timeFormatter: (t: number) => new Date(t * 1000).toLocaleString(undefined, { month: "short", day: "numeric", hour: "numeric" }),
      },
      crosshair: { horzLine: { color: cc.crosshair, style: 3 }, vertLine: { color: cc.crosshair, style: 3 } },
    });
    const apis: { s: LineSeriesData; api: ISeriesApi<"Line"> }[] = [];
    for (const s of props.series) {
      // lightweight-charts needs strictly increasing times
      const byTime = new Map<number, number>();
      for (const p of s.points) if (Number.isFinite(p.value)) byTime.set(p.time, p.value);
      const data = [...byTime.entries()].sort((a, b) => a[0] - b[0]).map(([time, value]) => ({ time: time as UTCTimestamp, value }));
      if (data.length === 0) continue;
      const api = c.addSeries(LineSeries, { color: s.color, lineWidth: 2, priceLineVisible: false, lastValueVisible: true });
      api.setData(data);
      apis.push({ s, api });
    }
    if (props.zeroLine && apis.length > 0) {
      apis[0].api.createPriceLine({ price: 0, color: cc.zeroLine, lineWidth: 1, lineStyle: 2, axisLabelVisible: false });
    }
    c.timeScale().fitContent();

    c.subscribeCrosshairMove((param) => {
      if (!param.point || !param.time || param.point.x < 0) { readoutRef.style.visibility = "hidden"; return; }
      const when = new Date((param.time as number) * 1000).toLocaleString(undefined, { month: "short", day: "numeric", hour: "numeric", minute: "2-digit" });
      const parts: string[] = [];
      for (const { s, api } of apis) {
        const d = param.seriesData.get(api);
        if (d && "value" in d) parts.push(`<span style="color:${s.color}">${escapeHtml(s.label)}: ${props.format((d as { value: number }).value)}</span>`);
      }
      readoutRef.innerHTML = `<span class="line-chart__when">${when}</span>${parts.join("")}`;
      readoutRef.style.visibility = "visible";
    });
    chart = c;
  };

  onMount(build);
  createEffect((prev: string | undefined) => {
    const key = activeThemeId() + props.series.map((s) => `${s.label}:${s.color}:${s.points.length}:${s.points[0]?.value ?? 0}:${s.points[s.points.length - 1]?.value ?? 0}`).join("|");
    if (prev !== undefined && prev !== key) build();
    return key;
  });
  onCleanup(() => { chart?.remove(); chart = null; });

  return (
    <div class="line-chart">
      <div class="line-chart__legend">
        <For each={props.series}>
          {(s) => (
            <span class="line-chart__key">
              <span class="line-chart__swatch" style={{ background: s.color }} />
              {s.label}
            </span>
          )}
        </For>
      </div>
      <div class="line-chart__readout" ref={readoutRef} aria-live="off" />
      <div class="line-chart__canvas" style={{ height: `${props.height ?? 220}px` }} ref={containerRef} />
    </div>
  );
}

function escapeHtml(s: string): string {
  return s.replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]!));
}

/** Series colours: distinct and ≥ 4.5:1 on the panels, per theme (reactive) */
export const seriesColors = (): string[] => chartColors().series;
