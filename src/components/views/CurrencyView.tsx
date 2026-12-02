/**
 * CurrencyView - Currency detail panel, pricing table, and converter
 *
 * Three sections:
 * A. Detail Panel (shown when a currency is selected) - history chart + pricing
 * B. Currency Pricing Table - all currency values from poe.ninja
 * C. Currency Converter - convert between currencies
 */

import { Show, For, createSignal, createMemo, onMount, createEffect, onCleanup, on, untrack } from "solid-js";
import { invoke } from "@tauri-apps/api/core";
import { pressable } from "../../utils/a11y";
import { createChart, LineSeries, type IChartApi, type UTCTimestamp } from "lightweight-charts";
import type { ItemData, PricingItem, CurrencyHistoryPoint, CurrencyHistoryResponse, HourlyPricePoint, ChartDataPoint } from "../../types";

// Value formatting helpers (ported from C# CurrencyRateViewModel)
function formatValue(value: number): string {
  if (value >= 1000) return value.toLocaleString('en', { maximumFractionDigits: 0 });
  if (value >= 1) return value.toFixed(1);
  if (value >= 0.01) return value.toFixed(2);
  if (value >= 0.001) return value.toFixed(3);
  if (value > 0) return value.toFixed(4);
  return "0";
}

function formatVolume(value: number): string {
  if (value >= 1_000_000) return `${(value / 1_000_000).toFixed(1)}M`;
  if (value >= 1_000) return `${(value / 1_000).toFixed(1)}K`;
  if (value >= 1) return value.toFixed(0);
  if (value > 0) return value.toFixed(1);
  return "\u2014";
}

/** Determine decimal precision based on the magnitude of values in the dataset */
function autoPrecision(values: number[]): { precision: number; minMove: number } {
  const maxVal = Math.max(...values.filter(v => v > 0), 0);
  if (maxVal >= 1)     return { precision: 2, minMove: 0.01 };
  if (maxVal >= 0.01)  return { precision: 4, minMove: 0.0001 };
  if (maxVal >= 0.001) return { precision: 5, minMove: 0.00001 };
  return { precision: 6, minMove: 0.000001 };
}

/** Convert chaos-equivalent volume to estimated unit count */
function unitVolume(chaosVolume: number, chaosPrice: number): number {
  return chaosPrice > 0 ? chaosVolume / chaosPrice : 0;
}

function capitalize(s: string): string {
  return s.charAt(0).toUpperCase() + s.slice(1);
}

/** Build a descriptive tooltip for the volume cell */
function volumeTooltip(item: PricingItem): string {
  const parts: string[] = [];
  if (item.volume != null) {
    const units = unitVolume(item.volume, item.chaos_value);
    parts.push(`~${formatVolume(units)} units/hr (${formatVolume(item.volume)} chaos-equivalent/hr)`);
  }
  if (item.max_volume_currency && item.max_volume_rate != null) {
    parts.push(`Most traded via ${capitalize(item.max_volume_currency)} at ${formatValue(item.max_volume_rate)}/${capitalize(item.max_volume_currency)}`);
  }
  return parts.length > 0 ? parts.join('\n') : '';
}

function formatChange(value: number): string {
  const sign = value > 0 ? '+' : '';
  if (Math.abs(value) >= 100) return `${sign}${value.toFixed(0)}%`;
  if (Math.abs(value) >= 10) return `${sign}${value.toFixed(1)}%`;
  return `${sign}${value.toFixed(1)}%`;
}

function formatLocalTime(isoDate: string): string {
  if (!isoDate) return "";
  const d = new Date(isoDate);
  if (isNaN(d.getTime())) return "";
  return d.toLocaleTimeString([], { hour: '2-digit', minute: '2-digit', timeZoneName: 'short' });
}

// --- Outlier Detection (Modified Z-Score with Volume Dampening) ---

function arrMedian(arr: number[]): number {
  const sorted = [...arr].sort((a, b) => a - b);
  const mid = Math.floor(sorted.length / 2);
  return sorted.length % 2 !== 0
    ? sorted[mid]
    : (sorted[mid - 1] + sorted[mid]) / 2;
}

function medianAbsoluteDeviation(arr: number[], med: number): number {
  const deviations = arr.map(v => Math.abs(v - med));
  return arrMedian(deviations) * 1.4826; // Scale constant for normal distribution equivalence
}

interface DeviationSignal {
  score: number;             // Modified z-score (negative = below average, positive = above)
  pctDeviation: number;      // % deviation from median for display
  direction: 'buy' | 'sell' | 'neutral';
  strength: 'strong' | 'moderate' | 'weak' | 'none';
  medianPrice: number;
  dataPoints: number;
  volumeConfidence: 'high' | 'low' | 'none';
}

const WINDOW_HOURS = 48;
const MIN_POINTS = 6;

function computeDeviationSignals(
  items: PricingItem[],
  history: Map<string, HourlyPricePoint[]>,
): Map<string, DeviationSignal> {
  const result = new Map<string, DeviationSignal>();
  const cutoff = Math.floor(Date.now() / 1000) - (WINDOW_HOURS * 3600);

  const noSignal = (dataPoints: number): DeviationSignal => ({
    score: 0, pctDeviation: 0, direction: 'neutral', strength: 'none',
    medianPrice: 0, dataPoints, volumeConfidence: 'none',
  });

  // Pre-compute category median volumes for dampening
  const categoryVolumes = new Map<string, number[]>();
  for (const item of items) {
    if (item.volume != null && item.volume > 0) {
      const vols = categoryVolumes.get(item.category) || [];
      vols.push(item.volume);
      categoryVolumes.set(item.category, vols);
    }
  }
  const categoryMedianVol = new Map<string, number>();
  for (const [cat, vols] of categoryVolumes) {
    categoryMedianVol.set(cat, arrMedian(vols));
  }

  for (const item of items) {
    const points = (history.get(item.name) || [])
      .filter(p => p.timestamp >= cutoff)
      .map(p => p.chaosValue);

    if (points.length < MIN_POINTS) {
      result.set(item.name, noSignal(points.length));
      continue;
    }

    const med = arrMedian(points);
    const mad = medianAbsoluteDeviation(points, med);

    if (mad === 0 || med === 0) {
      result.set(item.name, noSignal(points.length));
      continue;
    }

    let score = (item.chaos_value - med) / mad;
    const pctDeviation = ((item.chaos_value - med) / med) * 100;

    // Volume dampening: low-volume currencies get weakened signals
    const catMedVol = categoryMedianVol.get(item.category) || 0;
    let volumeConfidence: 'high' | 'low' | 'none' = 'none';
    if (item.volume != null && catMedVol > 0) {
      const volRatio = item.volume / catMedVol;
      volumeConfidence = volRatio >= 0.5 ? 'high' : 'low';
      if (volRatio < 1.0) {
        score *= Math.max(0.3, volRatio);
      }
    }

    const absScore = Math.abs(score);
    const strength: DeviationSignal['strength'] =
      absScore >= 2.5 ? 'strong' :
      absScore >= 1.8 ? 'moderate' :
      absScore >= 1.2 ? 'weak' : 'none';
    const direction: DeviationSignal['direction'] =
      score < -1.2 ? 'buy' : score > 1.2 ? 'sell' : 'neutral';

    result.set(item.name, {
      score, pctDeviation, direction, strength,
      medianPrice: med, dataPoints: points.length, volumeConfidence,
    });
  }

  return result;
}

function formatDeviation(pct: number): string {
  const sign = pct > 0 ? '+' : '';
  if (Math.abs(pct) >= 100) return `${sign}${pct.toFixed(0)}%`;
  if (Math.abs(pct) >= 10) return `${sign}${pct.toFixed(1)}%`;
  return `${sign}${pct.toFixed(1)}%`;
}

function signalTooltip(signal: DeviationSignal, currentPrice: number): string {
  if (signal.strength === 'none' && signal.dataPoints < MIN_POINTS) {
    return `Not enough data (${signal.dataPoints}/${MIN_POINTS} points).\nKeep Agora running to collect price history.`;
  }
  if (signal.strength === 'none') {
    return `Price is within normal range.\n48h median: ${formatValue(signal.medianPrice)} chaos\nData points: ${signal.dataPoints}`;
  }
  const lines = [
    `Current: ${formatValue(currentPrice)} chaos`,
    `48h median: ${formatValue(signal.medianPrice)} chaos`,
    `Deviation: ${formatDeviation(signal.pctDeviation)}`,
    `Volume: ${signal.volumeConfidence === 'high' ? 'High' : signal.volumeConfidence === 'low' ? 'Low' : 'N/A'}`,
    `Data points: ${signal.dataPoints}`,
  ];
  return lines.join('\n');
}

// --- 24h Change (computed from hourly history) ---

function compute24hChanges(
  items: PricingItem[],
  history: Map<string, HourlyPricePoint[]>,
): Map<string, number> {
  const result = new Map<string, number>();
  const now = Math.floor(Date.now() / 1000);
  const cutoff24h = now - (24 * 3600);
  // Accept data from 18h–30h ago as the "24h ago" reference point
  const windowStart = now - (30 * 3600);

  for (const item of items) {
    const points = history.get(item.name);
    if (!points || points.length === 0) continue;

    // Find the oldest point in the 18h–30h window as our baseline
    const baselinePoints = points
      .filter(p => p.timestamp >= windowStart && p.timestamp <= cutoff24h)
      .sort((a, b) => a.timestamp - b.timestamp);

    if (baselinePoints.length === 0) continue;

    // Use the point closest to 24h ago
    const target24h = cutoff24h;
    let closest = baselinePoints[0];
    let closestDist = Math.abs(closest.timestamp - target24h);
    for (const p of baselinePoints) {
      const dist = Math.abs(p.timestamp - target24h);
      if (dist < closestDist) {
        closest = p;
        closestDist = dist;
      }
    }

    if (closest.chaosValue > 0) {
      const change = ((item.chaos_value - closest.chaosValue) / closest.chaosValue) * 100;
      result.set(item.name, change);
    }
  }

  return result;
}

// --- History Chart Component ---

interface HistoryChartProps {
  data: ChartDataPoint[];
  showLocalTime: boolean; // true when "Today" or drill-down is active — show local time on x-axis
  onDataPointClick?: (timestamp: number) => void; // Called when user clicks a data point (for drill-down)
  chaosPrice?: number; // Current chaos price for converting volume to unit count
}

function HistoryChart(props: HistoryChartProps) {
  let containerRef!: HTMLDivElement;
  let tooltipRef!: HTMLDivElement;
  let chartInstance: IChartApi | null = null;

  // Detect if data has sub-day (intraday) granularity
  const hasIntradayData = (sorted: ChartDataPoint[]): boolean => {
    if (sorted.length < 2) return false;
    for (let i = 1; i < sorted.length; i++) {
      if (sorted[i].time - sorted[i - 1].time < 86400) return true;
    }
    return false;
  };

  const buildChart = () => {
    const sorted = [...props.data].sort((a, b) => a.time - b.time);
    if (sorted.length === 0) return;

    if (chartInstance) { chartInstance.remove(); chartInstance = null; }

    const showTime = props.showLocalTime || hasIntradayData(sorted);

    // Build the tick mark formatter based on display mode
    let tickMarkFormatter: ((time: any) => string) | undefined;
    if (props.showLocalTime) {
      // "Today" / drill-down mode: show local time (e.g., "2:00 PM")
      tickMarkFormatter = (time: any) => {
        const epochMs = (typeof time === 'number' ? time : 0) * 1000;
        const d = new Date(epochMs);
        return d.toLocaleTimeString([], { hour: 'numeric', minute: '2-digit' });
      };
    } else {
      // Overview mode: show dates (e.g., "Feb 20")
      tickMarkFormatter = (time: any) => {
        let epochMs: number;
        if (typeof time === 'number') {
          epochMs = time * 1000;
        } else if (typeof time === 'object' && 'year' in time) {
          epochMs = new Date(time.year, time.month - 1, time.day).getTime();
        } else if (typeof time === 'string') {
          epochMs = new Date(time + 'T00:00:00').getTime();
        } else {
          epochMs = 0;
        }
        const d = new Date(epochMs);
        return d.toLocaleDateString(undefined, { month: 'short', day: 'numeric' });
      };
    }

    const chart = createChart(containerRef, {
      autoSize: true,
      width: containerRef.clientWidth || 300,
      height: 180,
      handleScale: false,
      handleScroll: false,
      layout: {
        background: { color: 'transparent' },
        textColor: '#999',
        fontSize: 11,
        attributionLogo: false,
      },
      grid: {
        vertLines: { color: '#1a1a1a' },
        horzLines: { color: '#1a1a1a' },
      },
      timeScale: {
        borderColor: '#333',
        timeVisible: showTime,
        secondsVisible: false,
        tickMarkFormatter,
      },
      rightPriceScale: {
        borderColor: '#333',
      },
      crosshair: {
        horzLine: { color: '#555', style: 3 },
        vertLine: { color: '#555', style: 3 },
      },
      localization: {
        timeFormatter: (time: number) => {
          const d = new Date(time * 1000);
          if (props.showLocalTime) {
            return d.toLocaleString(undefined, {
              month: 'short', day: 'numeric',
              hour: 'numeric', minute: '2-digit',
            });
          }
          return d.toLocaleDateString(undefined, {
            month: 'short', day: 'numeric', year: 'numeric',
          });
        },
      },
    });

    const { precision: pricePrecision, minMove } = autoPrecision(sorted.map(p => p.value));

    const series = chart.addSeries(LineSeries, {
      color: '#af6025',
      lineWidth: 2,
      priceFormat: {
        type: 'price',
        precision: pricePrecision,
        minMove,
      },
    });

    series.setData(
      sorted.map(p => ({
        time: p.time as UTCTimestamp,
        value: p.value,
      }))
    );

    chart.timeScale().fitContent();

    // Build timestamp → ChartDataPoint lookup for tooltip volume data
    const pointsByTime = new Map<number, ChartDataPoint>();
    for (const p of sorted) {
      pointsByTime.set(p.time, p);
    }

    // Custom tooltip on crosshair hover
    chart.subscribeCrosshairMove((param) => {
      if (!tooltipRef) return;

      if (
        param.point === undefined ||
        !param.time ||
        param.point.x < 0 ||
        param.point.y < 0
      ) {
        tooltipRef.style.display = 'none';
        return;
      }

      const seriesData = param.seriesData.get(series);
      if (!seriesData || !('value' in seriesData)) {
        tooltipRef.style.display = 'none';
        return;
      }

      const price = (seriesData as { value: number }).value;
      const timestamp = param.time as number;
      const dataPoint = pointsByTime.get(timestamp);
      const volume = dataPoint?.volume;

      // Format time
      const d = new Date(timestamp * 1000);
      let timeStr: string;
      if (props.showLocalTime) {
        timeStr = d.toLocaleString(undefined, {
          month: 'short', day: 'numeric',
          hour: 'numeric', minute: '2-digit',
        });
      } else {
        timeStr = d.toLocaleDateString(undefined, {
          month: 'short', day: 'numeric', year: 'numeric',
        });
      }

      // Build tooltip content
      let html = `<div class="chart-tooltip__time">${timeStr}</div>`;
      html += `<div class="chart-tooltip__price">${price.toFixed(pricePrecision)}</div>`;
      if (volume != null && volume > 0) {
        const volDisplay = props.chaosPrice && props.chaosPrice > 0
          ? `${formatVolume(unitVolume(volume, props.chaosPrice))}/hr`
          : `${formatVolume(volume)}`;
        html += `<div class="chart-tooltip__volume">Vol: ${volDisplay}</div>`;
      }
      tooltipRef.innerHTML = html;
      tooltipRef.style.display = 'block';

      // Position tooltip near crosshair, flip if near edge
      const wrapperWidth = containerRef.parentElement?.clientWidth ?? containerRef.clientWidth;
      const tooltipWidth = tooltipRef.offsetWidth;
      const tooltipHeight = tooltipRef.offsetHeight;

      let left = param.point.x + 12;
      if (left + tooltipWidth > wrapperWidth) {
        left = param.point.x - tooltipWidth - 12;
      }
      let top = param.point.y - tooltipHeight / 2;
      top = Math.max(0, Math.min(top, (containerRef.clientHeight || 180) - tooltipHeight));

      tooltipRef.style.left = `${left}px`;
      tooltipRef.style.top = `${top}px`;
    });

    // Subscribe to click events for date drill-down
    if (props.onDataPointClick) {
      chart.subscribeClick((param) => {
        if (param.time && typeof param.time === 'number') {
          props.onDataPointClick!(param.time as number);
        }
      });
    }

    chartInstance = chart;
  };

  onMount(buildChart);

  createEffect((prev: string | undefined) => {
    const d = props.data;
    const key = `${d.length}-${d[0]?.time ?? 0}-${d[0]?.value ?? 0}-${d[d.length - 1]?.time ?? 0}-${props.showLocalTime}`;
    if (prev !== undefined && prev !== key) buildChart();
    return key;
  });

  onCleanup(() => {
    if (chartInstance) { chartInstance.remove(); chartInstance = null; }
  });

  return (
    <div class="currency-view__history-chart-wrapper">
      <div
        class="currency-view__history-chart"
        classList={{ 'currency-view__history-chart--clickable': !!props.onDataPointClick }}
        ref={containerRef}
      />
      <div class="chart-tooltip" ref={tooltipRef} />
    </div>
  );
}

// --- Inline Sparkline (SVG mini-chart) ---

interface SparklineProps {
  data: (number | null)[];
  width?: number;
  height?: number;
  positive?: boolean; // true = green (price rose), false = red (price fell)
}

function Sparkline(props: SparklineProps) {
  const w = props.width ?? 36;
  const h = props.height ?? 14;
  const padding = 1;

  const points = createMemo(() => {
    const valid = props.data.filter((v): v is number => v != null);
    if (valid.length < 2) return '';

    const min = Math.min(...valid);
    const max = Math.max(...valid);
    const range = max - min || 1;

    return valid.map((v, i) => {
      const x = padding + (i / (valid.length - 1)) * (w - padding * 2);
      const y = padding + (1 - (v - min) / range) * (h - padding * 2);
      return `${x.toFixed(1)},${y.toFixed(1)}`;
    }).join(' ');
  });

  return (
    <Show when={points()}>
      <svg
        class="currency-view__sparkline"
        width={w}
        height={h}
        viewBox={`0 0 ${w} ${h}`}
      >
        <polyline
          points={points()}
          fill="none"
          stroke={props.positive ? '#22c55e' : '#ef4444'}
          stroke-width="1.2"
          stroke-linejoin="round"
          stroke-linecap="round"
        />
      </svg>
    </Show>
  );
}

/** Compute synthetic 7-day sparkline from hourly history (for PoE2 or when poe.ninja has no sparkline) */
function computeSyntheticSparkline(
  itemName: string,
  history: Map<string, HourlyPricePoint[]>,
): (number | null)[] | null {
  const points = history.get(itemName);
  if (!points || points.length === 0) return null;

  const now = Math.floor(Date.now() / 1000);
  const sevenDaysAgo = now - (7 * 24 * 3600);
  const relevantPoints = points.filter(p => p.timestamp >= sevenDaysAgo);
  if (relevantPoints.length < 2) return null;

  // Aggregate into 7 daily buckets
  const buckets: number[][] = Array.from({ length: 7 }, () => []);
  for (const p of relevantPoints) {
    const dayIndex = Math.min(6, Math.floor((p.timestamp - sevenDaysAgo) / (24 * 3600)));
    buckets[dayIndex].push(p.chaosValue);
  }

  return buckets.map(b => b.length > 0 ? b.reduce((a, c) => a + c, 0) / b.length : null);
}

// --- Currency Autocomplete Component ---

interface CurrencyAutocompleteProps {
  value: string;
  onChange: (value: string) => void;
  items: PricingItem[];
  placeholder?: string;
}

function CurrencyAutocomplete(props: CurrencyAutocompleteProps) {
  const [query, setQuery] = createSignal('');
  const [isOpen, setIsOpen] = createSignal(false);
  const [selectedIndex, setSelectedIndex] = createSignal(0);
  let inputRef!: HTMLInputElement;

  // Display the actual value when not typing
  const displayValue = () => isOpen() ? query() : props.value;

  const filtered = createMemo(() => {
    const q = query().toLowerCase().trim();
    if (!q) return props.items.slice(0, 10);
    return props.items
      .filter(item => item.name.toLowerCase().includes(q))
      .slice(0, 10);
  });

  const handleInput = (e: InputEvent) => {
    const val = (e.currentTarget as HTMLInputElement).value;
    setQuery(val);
    setIsOpen(true);
    setSelectedIndex(0);
  };

  const handleFocus = () => {
    setQuery(props.value);
    setIsOpen(true);
    setSelectedIndex(0);
    // Select all text on focus for easy replacement
    setTimeout(() => inputRef.select(), 0);
  };

  const selectItem = (name: string) => {
    props.onChange(name);
    setIsOpen(false);
    setQuery('');
  };

  const handleKeyDown = (e: KeyboardEvent) => {
    const items = filtered();
    if (e.key === 'ArrowDown') {
      e.preventDefault();
      setSelectedIndex(i => Math.min(i + 1, items.length - 1));
    } else if (e.key === 'ArrowUp') {
      e.preventDefault();
      setSelectedIndex(i => Math.max(i - 1, 0));
    } else if (e.key === 'Enter') {
      e.preventDefault();
      if (items[selectedIndex()]) {
        selectItem(items[selectedIndex()].name);
      }
    } else if (e.key === 'Escape') {
      setIsOpen(false);
    }
  };

  const handleBlur = () => {
    // Delay to allow click on dropdown item to register
    setTimeout(() => setIsOpen(false), 150);
  };

  return (
    <div class="currency-view__autocomplete">
      <input
        ref={inputRef}
        type="text"
        class="currency-view__converter-currency"
        value={displayValue()}
        onInput={handleInput}
        onFocus={handleFocus}
        onBlur={handleBlur}
        onKeyDown={handleKeyDown}
        placeholder={props.placeholder}
      />
      <Show when={isOpen() && filtered().length > 0}>
        <div class="currency-view__autocomplete-dropdown">
          <For each={filtered()}>
            {(item, index) => (
              <div
                class="currency-view__autocomplete-item"
                classList={{ 'currency-view__autocomplete-item--selected': index() === selectedIndex() }}
                onMouseDown={() => selectItem(item.name)}
              >
                <Show when={item.icon}>
                  <img src={item.icon!} alt="" class="currency-view__autocomplete-icon" />
                </Show>
                <span>{item.name}</span>
              </div>
            )}
          </For>
        </div>
      </Show>
    </div>
  );
}

interface CurrencyViewProps {
  // Item lookup (from CTRL+D)
  currencyItem: ItemData | null;
  /** Bumped by each currency price check: clear the search box and scroll the
   *  highlighted currency into view */
  focusSeq?: number;

  // Pricing table (filtered by category)
  pricingItems: PricingItem[];
  // All pricing items (unfiltered — for detail panel lookup)
  allPricingItems: PricingItem[];
  pricingCategories: string[];
  selectedCategory: string;
  onCategoryChange: (category: string) => void;
  highTierName: string;
  isPricingLoading: boolean;
  pricingLoadingStatus: string;
  pricingError: string | null;
  pricingDataTimestamp: string | null;
  pricingDataSource: string | null;
  pricingFetchTime: string | null;
  onFetchPricing: () => void;
  onRefreshPricing: () => void;
  highlightedCurrency: string | null;
  onHighlightCurrency: (name: string | null) => void;

  // Hourly price history (session-only, keyed by currency name)
  hourlyPriceHistory: Map<string, HourlyPricePoint[]>;

  // Converter
  converterAmount: number;
  converterFrom: string;
  converterTo: string;
  converterResult: number | null;
  onConverterAmountChange: (amount: number) => void;
  onConverterFromChange: (currency: string) => void;
  onConverterToChange: (currency: string) => void;
  onSwapCurrencies: () => void;

  // Favorites
  currencyFavorites: Set<string>;
  onToggleFavorite: (name: string) => void;

  isPoe2: boolean;
  league: string;

}

type SortColumn = 'name' | 'chaos' | 'highTier' | 'volume' | 'volumeUnit' | 'change24h' | 'change' | 'signal';
type SortDirection = 'asc' | 'desc';

export function CurrencyView(props: CurrencyViewProps) {
  const [showConverter, setShowConverter] = createSignal(false);
  const [pricingLoaded, setPricingLoaded] = createSignal(false);
  const [refreshCooldown, setRefreshCooldown] = createSignal(0);
  const [currencySearch, setCurrencySearch] = createSignal("");

  // Column sorting state
  const [sortColumn, setSortColumn] = createSignal<SortColumn>('chaos');
  const [sortDirection, setSortDirection] = createSignal<SortDirection>('desc');

  const toggleSort = (col: SortColumn) => {
    const cur = sortColumn();
    const dir = sortDirection();
    // Volume column cycles: volumeUnit desc → asc → volume (chaos) desc → asc
    if (col === 'volume') {
      if (cur === 'volumeUnit' && dir === 'asc') {
        setSortColumn('volume');
        setSortDirection('desc');
      } else if (cur === 'volume' && dir === 'asc') {
        setSortColumn('volumeUnit');
        setSortDirection('desc');
      } else if (cur === 'volume' || cur === 'volumeUnit') {
        setSortDirection('asc');
      } else {
        setSortColumn('volumeUnit');
        setSortDirection('desc');
      }
      return;
    }
    if (cur === col) {
      setSortDirection(d => d === 'asc' ? 'desc' : 'asc');
    } else {
      setSortColumn(col);
      setSortDirection(col === 'name' ? 'asc' : 'desc');
    }
  };

  const sortArrow = (col: SortColumn): string => {
    const cur = sortColumn();
    // Volume header shows arrow for both volume and volumeUnit
    if (col === 'volume' && (cur === 'volume' || cur === 'volumeUnit')) {
      return sortDirection() === 'asc' ? '\u25b4' : '\u25be';
    }
    if (cur !== col) return '';
    return sortDirection() === 'asc' ? '\u25b4' : '\u25be';
  };

  // Outlier detection signals
  const signalMap = createMemo(() =>
    computeDeviationSignals(props.pricingItems, props.hourlyPriceHistory)
  );

  // 24h change computed from hourly history
  const change24hMap = createMemo(() =>
    compute24hChanges(props.pricingItems, props.hourlyPriceHistory)
  );

  const sortedPricingItems = createMemo(() => {
    const searchText = currencySearch().toLowerCase().trim();
    const searchTerms = searchText ? searchText.split(/\s+/).filter(t => t.length > 0) : [];
    const baseItems = searchTerms.length > 0
      ? props.pricingItems.filter(item =>
          searchTerms.every(term => item.name.toLowerCase().includes(term))
        )
      : props.pricingItems;
    const items = [...baseItems];
    const col = sortColumn();
    const dir = sortDirection();
    const signals = signalMap();
    const changes24h = change24hMap();
    const favs = props.currencyFavorites;

    const sortFn = (a: PricingItem, b: PricingItem) => {
      // For non-name sorts, push unpriced items (chaos_value === 0) to the bottom
      if (col !== 'name') {
        const aPriced = a.chaos_value > 0;
        const bPriced = b.chaos_value > 0;
        if (aPriced && !bPriced) return -1;
        if (!aPriced && bPriced) return 1;
        if (!aPriced && !bPriced) return a.name.localeCompare(b.name);
      }

      let cmp = 0;
      switch (col) {
        case 'name':
          cmp = a.name.localeCompare(b.name);
          break;
        case 'chaos':
          cmp = a.chaos_value - b.chaos_value;
          break;
        case 'highTier':
          cmp = a.high_tier_value - b.high_tier_value;
          break;
        case 'volume':
          cmp = (a.volume ?? -1) - (b.volume ?? -1);
          break;
        case 'volumeUnit':
          cmp = (a.volume != null ? unitVolume(a.volume, a.chaos_value) : -1)
              - (b.volume != null ? unitVolume(b.volume, b.chaos_value) : -1);
          break;
        case 'change24h':
          cmp = (changes24h.get(a.name) ?? 0) - (changes24h.get(b.name) ?? 0);
          break;
        case 'change':
          cmp = (a.change_7d ?? 0) - (b.change_7d ?? 0);
          break;
        case 'signal':
          cmp = (signals.get(a.name)?.pctDeviation ?? 0) - (signals.get(b.name)?.pctDeviation ?? 0);
          break;
      }
      return dir === 'asc' ? cmp : -cmp;
    };

    // Partition favorites to top, sort each group independently
    if (favs.size > 0) {
      const favItems = items.filter(i => favs.has(i.name));
      const nonFavItems = items.filter(i => !favs.has(i.name));
      favItems.sort(sortFn);
      nonFavItems.sort(sortFn);
      return [...favItems, ...nonFavItems];
    }

    items.sort(sortFn);
    return items;
  });

  // Cooldown ticker
  let cooldownInterval: ReturnType<typeof setInterval> | undefined;
  const startCooldown = () => {
    setRefreshCooldown(60);
    clearInterval(cooldownInterval);
    cooldownInterval = setInterval(() => {
      setRefreshCooldown(c => {
        if (c <= 1) { clearInterval(cooldownInterval); return 0; }
        return c - 1;
      });
    }, 1000);
  };
  onCleanup(() => clearInterval(cooldownInterval));

  // Auto-fetch pricing when view opens (if not already loaded)
  onMount(async () => {
    if (props.pricingItems.length === 0 && !props.isPricingLoading && !pricingLoaded()) {
      props.onFetchPricing();
      setPricingLoaded(true);
    }

    // Load default history timeframe from config
    try {
      const defaultTf = await invoke<string>("get_currency_history_timeframe");
      const validRanges = ['today', '7d', '14d', '30d', 'all'] as const;
      if ((validRanges as readonly string[]).includes(defaultTf)) {
        setDefaultHistoryRange(defaultTf as typeof validRanges[number]);
        setHistoryRange(defaultTf as typeof validRanges[number]);
      }
    } catch (_) {
      // Default to 'all' (already set)
    }
  });

  const handleRefresh = () => {
    props.onRefreshPricing();
    startCooldown();
  };

  const handleRangeContextMenu = async (range: 'today' | '7d' | '14d' | '30d' | 'all', e: MouseEvent) => {
    e.preventDefault();
    try {
      await invoke("set_currency_history_timeframe", { timeframe: range });
      setDefaultHistoryRange(range);
      // Saving a default also switches the current view to it (previously a
      // side effect of the history effect tracking defaultHistoryRange).
      setHistoryRange(range);
      setDrillDownDate(null);
      setDefaultSavedFlash(range);
      setTimeout(() => setDefaultSavedFlash(null), 1200);
    } catch (err) {
      console.error("Failed to save default timeframe:", err);
    }
  };

  // Detail panel history chart state
  const [historyData, setHistoryData] = createSignal<CurrencyHistoryResponse | null>(null);
  const [isLoadingHistory, setIsLoadingHistory] = createSignal(false);
  const [historyError, setHistoryError] = createSignal<string | null>(null);
  const [chartMode, setChartMode] = createSignal<'chaos' | 'highTier'>('chaos');
  const [historyRange, setHistoryRange] = createSignal<'today' | '7d' | '14d' | '30d' | 'all'>('7d');
  const [defaultHistoryRange, setDefaultHistoryRange] = createSignal<'today' | '7d' | '14d' | '30d' | 'all'>('7d');
  const [defaultSavedFlash, setDefaultSavedFlash] = createSignal<string | null>(null);
  const [drillDownDate, setDrillDownDate] = createSignal<number | null>(null); // UTC midnight timestamp for day drill-down
  const [drillDownHint, setDrillDownHint] = createSignal<string | null>(null); // Transient hint message

  // Track which currency we last fetched history for (to avoid redundant fetches)
  let lastHistoryFetch = "";
  // Monotonic request token: only the latest fetch may write chart state, so a
  // slow response for currency A can't land under currency B's header.
  let historyRequestId = 0;

  // Fetch history for the selected currency
  const fetchHistory = async (item: PricingItem, league: string) => {
    if (!item.ninja_api_type || !item.details_id) {
      // No history available: invalidate any in-flight request and clear the
      // previous currency's chart instead of leaving it on screen.
      historyRequestId++;
      lastHistoryFetch = "";
      setHistoryData(null);
      setHistoryError(null);
      setIsLoadingHistory(false);
      return;
    }

    const fetchKey = `${item.name}:${league}`;
    if (fetchKey === lastHistoryFetch) return;
    lastHistoryFetch = fetchKey;
    const requestId = ++historyRequestId;

    setHistoryData(null);
    setHistoryError(null);
    setIsLoadingHistory(true);

    try {
      const data = await invoke<CurrencyHistoryResponse>("fetch_currency_history", {
        league,
        apiType: item.ninja_api_type,
        detailsId: item.details_id,
      });
      if (requestId !== historyRequestId) return; // superseded
      setHistoryData(data);
      setHistoryError(null);
    } catch (err) {
      if (requestId !== historyRequestId) return; // superseded
      // Allow a retry (next selection / pricing refresh) instead of caching the failure
      lastHistoryFetch = "";
      setHistoryError(String(err));
    } finally {
      if (requestId === historyRequestId) setIsLoadingHistory(false);
    }
  };

  // Get the pair ID that matches the selected chart mode.
  // PoE1 uses "divine", PoE2 uses "exalted" as the high-tier currency.
  const highTierPairId = () =>
    props.highTierName.toLowerCase().includes('exalted') ? 'exalted' : 'divine';

  // Get native history points for the selected denomination.
  // Uses the actual pair data from poe.ninja — no conversion between currencies.
  // This shows real trade data for each denomination independently.
  const getActiveHistory = (): CurrencyHistoryPoint[] => {
    const response = historyData();
    if (!response || response.pairs.length === 0) return [];

    const targetId = chartMode() === 'chaos' ? 'chaos' : highTierPairId();
    const pair = response.pairs.find(p => p.id === targetId);

    return (pair && pair.points.length > 0) ? pair.points : [];
  };

  // Filter history points by the selected time range (excludes 'today' which is handled separately)
  const getFilteredHistory = (): CurrencyHistoryPoint[] => {
    const points = getActiveHistory();
    const range = historyRange();
    if (range === 'all' || range === 'today') return points;
    const maxDays = range === '7d' ? 7 : range === '14d' ? 14 : 30;
    return points.filter(p => p.daysAgo <= maxDays);
  };

  // Get hourly points for the highlighted currency in the selected denomination
  const getHourlyChartPoints = (): ChartDataPoint[] => {
    const currencyName = props.highlightedCurrency;
    if (!currencyName) return [];

    const hourlyPoints = props.hourlyPriceHistory.get(currencyName) || [];
    if (hourlyPoints.length === 0) return [];

    const mode = chartMode();
    const cutoff = Math.floor(Date.now() / 1000) - 86400; // 24 hours ago

    return hourlyPoints
      .filter(hp => hp.timestamp >= cutoff)
      .map(hp => ({
        time: hp.timestamp,
        value: mode === 'chaos' ? hp.chaosValue : hp.highTierValue,
        volume: hp.volume,
      }));
  };

  // Get hourly data points for a specific date (for drill-down view)
  const getHourlyPointsForDate = (dateMidnightUtc: number): ChartDataPoint[] => {
    const currencyName = props.highlightedCurrency;
    if (!currencyName) return [];

    const hourlyPoints = props.hourlyPriceHistory.get(currencyName) || [];
    if (hourlyPoints.length === 0) return [];

    const mode = chartMode();
    const dayEnd = dateMidnightUtc + 86400;

    return hourlyPoints
      .filter(hp => hp.timestamp >= dateMidnightUtc && hp.timestamp < dayEnd)
      .map(hp => ({
        time: hp.timestamp,
        value: mode === 'chaos' ? hp.chaosValue : hp.highTierValue,
        volume: hp.volume,
      }));
  };

  // Convert daily history (daysAgo-based) to timestamp-based ChartDataPoints
  const dailyToChartPoints = (daily: CurrencyHistoryPoint[]): ChartDataPoint[] => {
    const now = new Date();
    const todayMidnight = Date.UTC(now.getUTCFullYear(), now.getUTCMonth(), now.getUTCDate());
    const todayMidnightSecs = Math.floor(todayMidnight / 1000);

    return daily.map(p => ({
      time: todayMidnightSecs - (p.daysAgo * 86400),
      value: p.value,
    }));
  };

  // Get chart data based on current mode: overview (daily only), today (hourly), or drill-down (hourly for one day)
  const getMergedChartData = (): ChartDataPoint[] => {
    const range = historyRange();
    const drillDate = drillDownDate();

    // "Today" mode: only show hourly data
    if (range === 'today') {
      return getHourlyChartPoints();
    }

    // Drill-down mode: show hourly data for the selected date
    if (drillDate != null) {
      return getHourlyPointsForDate(drillDate);
    }

    // Overview mode (7d, 14d, 30d, All): only daily data from poe.ninja
    const dailyPoints = getFilteredHistory();
    return dailyToChartPoints(dailyPoints);
  };

  // Calculate % change across the selected time range using merged data
  const periodChange = (): number | null => {
    const points = getMergedChartData();
    if (points.length < 2) return null;

    // Sort ascending by time to get correct oldest → newest ordering
    // (poe.ninja data may arrive in reverse chronological order)
    const sorted = [...points].sort((a, b) => a.time - b.time);
    const oldest = sorted[0].value;
    const newest = sorted[sorted.length - 1].value;
    if (oldest === 0) return null;
    return ((newest - oldest) / oldest) * 100;
  };

  // Handle click on chart data point for drill-down into a specific date
  const handleChartClick = (timestamp: number) => {
    const range = historyRange();

    // Only allow drill-down in overview modes (not "today" and not already drilled in)
    if (range === 'today') return;
    if (drillDownDate() != null) return;

    // Compute midnight UTC for the clicked timestamp
    const d = new Date(timestamp * 1000);
    const midnightUtc = Math.floor(
      Date.UTC(d.getUTCFullYear(), d.getUTCMonth(), d.getUTCDate()) / 1000
    );

    // Check if we have hourly data for this date
    const hourlyData = getHourlyPointsForDate(midnightUtc);
    if (hourlyData.length === 0) {
      setDrillDownHint("No hourly data recorded for this date");
      setTimeout(() => setDrillDownHint(null), 3000);
      return;
    }

    setDrillDownHint(null);
    setDrillDownDate(midnightUtc);
  };

  // Format a UTC midnight timestamp as a readable date
  const formatDrillDownDate = (midnightUtc: number): string => {
    const d = new Date(midnightUtc * 1000);
    return d.toLocaleDateString(undefined, { month: 'short', day: 'numeric', year: 'numeric' });
  };

  // Check if there's any chart data available (history or hourly)
  const hasChartData = (): boolean => {
    const histData = historyData();
    const hasHistory = histData && histData.pairs.length > 0;
    const hasHourly = props.highlightedCurrency
      ? (props.hourlyPriceHistory.get(props.highlightedCurrency)?.length ?? 0) > 0
      : false;
    return !!(hasHistory || hasHourly);
  };

  // Reset range/drill-down ONLY when the highlighted currency actually changes.
  // (Must not track allPricingItems/defaultHistoryRange: a background pricing
  // refresh would otherwise wipe the user's chosen range and drill-down.)
  createEffect(on(() => props.highlightedCurrency, (name) => {
    if (!name) return;
    setHistoryRange(untrack(defaultHistoryRange)); // Reset range to saved default for new currency
    setDrillDownDate(null); // Reset drill-down for new currency
  }));

  // Auto-fetch history for the highlighted currency. Also re-runs when pricing
  // data (re)loads or the league changes; fetchHistory dedupes by name+league.
  let chartModeSetFor: string | null = null;
  createEffect(() => {
    const name = props.highlightedCurrency;
    const league = props.league;
    if (!name) return;
    // Look up in allPricingItems (unfiltered) so it works even if category filter hides the item
    const item = props.allPricingItems.find(i => i.name === name);
    if (item) {
      // Default chart to most-traded denomination, once per selected currency
      if (chartModeSetFor !== name) {
        chartModeSetFor = name;
        const mvCurrency = item.max_volume_currency;
        setChartMode(mvCurrency && mvCurrency !== 'chaos' ? 'highTier' : 'chaos');
      }
      untrack(() => fetchHistory(item, league));
    }
  });

  // Derive the selected PricingItem for the detail panel
  const selectedPricing = createMemo(() => {
    const name = props.highlightedCurrency;
    if (!name) return null;
    return props.allPricingItems.find(i => i.name === name) || null;
  });

  // Where the selected currency stands among its category (Essences, Runes, …)
  const categoryRank = createMemo(() => {
    const p = selectedPricing();
    if (!p || p.chaos_value <= 0) return null;
    const peers = props.allPricingItems.filter(i => i.category === p.category && i.chaos_value > 0);
    if (peers.length < 2) return null;
    const rank = peers.filter(i => i.chaos_value > p.chaos_value).length + 1;
    const median = arrMedian(peers.map(i => i.chaos_value));
    return { rank, total: peers.length, category: p.category, vsMedian: median > 0 ? p.chaos_value / median : null };
  });

  // Value of the checked stack ("Stack Size: 15/20")
  const stackValue = createMemo(() => {
    const item = props.currencyItem;
    const p = selectedPricing();
    const n = item?.stack_size ?? 0;
    if (!item || !p || n <= 1 || p.chaos_value <= 0) return null;
    if (item.type_line.toLowerCase() !== p.name.toLowerCase()) return null;
    return { n, chaos: n * p.chaos_value, high: n * p.high_tier_value };
  });

  // A currency price check: show the checked currency even if the search box
  // was filtering it out, and scroll its row into view once rendered
  let tableRef: HTMLDivElement | undefined;
  // Not deferred: the first check may be what mounts this view.
  createEffect(on(() => props.focusSeq, (seq) => {
    if (!seq) return;
    setCurrencySearch("");
    requestAnimationFrame(() => {
      tableRef?.querySelector('.currency-view__pricing-row--highlighted')
        ?.scrollIntoView({ block: 'nearest' });
    });
  }));

  // Handle row click in pricing table
  const handlePricingRowClick = (item: PricingItem) => {
    props.onHighlightCurrency(item.name);
    props.onConverterFromChange(item.name);
  };

  return (
    <div class="currency-view">
      {/* Section A: Currency Detail Panel */}
      <Show when={props.highlightedCurrency && (selectedPricing() || props.currencyItem)}>
        <div class="currency-view__detail-panel">
          {/* Row 1: icon + name + pricing values */}
          <div class="currency-view__detail-header">
            <Show when={selectedPricing()?.icon}>
              <img src={selectedPricing()!.icon!} alt="" class="currency-view__detail-icon" />
            </Show>
            <span class="currency-view__detail-name">
              {props.highlightedCurrency}
            </span>
            <Show when={selectedPricing()}>
              <Show when={selectedPricing()!.chaos_value > 0} fallback={
                <span class="currency-view__detail-value-label" style={{ color: "var(--color-text-muted)" }}>No pricing data available</span>
              }>
                <div class="currency-view__detail-values">
                  <span class="currency-view__detail-value">
                    {formatValue(selectedPricing()!.chaos_value)}
                    <span class="currency-view__detail-value-label"> Chaos</span>
                  </span>
                  <span class="currency-view__detail-value">
                    {formatValue(selectedPricing()!.high_tier_value)}
                    <span class="currency-view__detail-value-label"> {props.highTierName.split(' ')[0]}</span>
                  </span>
                </div>
              </Show>
            </Show>
          </div>

          {/* The checked stack's value, and where this currency stands in its category */}
          <Show when={stackValue() || categoryRank()}>
            <div class="currency-view__detail-context">
              <Show when={stackValue()}>
                <span class="currency-view__detail-stack" title="Value of the stack you checked">
                  Stack of {stackValue()!.n}: {formatValue(stackValue()!.chaos)} Chaos
                  {' · '}{formatValue(stackValue()!.high)} {props.highTierName.split(' ')[0]}
                </span>
              </Show>
              <Show when={categoryRank()}>
                <span
                  class="currency-view__detail-rank"
                  title={`Ranked by value among the ${categoryRank()!.total} priced items in ${categoryRank()!.category}. The table below lists them.`}
                >
                  #{categoryRank()!.rank} of {categoryRank()!.total} in {categoryRank()!.category}
                  <Show when={categoryRank()!.vsMedian != null}>
                    {' · '}{formatValue(categoryRank()!.vsMedian!)}× the category median
                  </Show>
                </span>
              </Show>
            </div>
          </Show>

          {/* Row 2: vol/via (left) + flip estimate (right) */}
          <Show when={selectedPricing()?.volume != null || (() => {
            const p = selectedPricing();
            if (!p) return false;
            const s = signalMap().get(p.name);
            return s && s.strength !== 'none';
          })()}>
            <div class="currency-view__detail-subheader">
              <div class="currency-view__detail-meta">
                <Show when={selectedPricing()?.volume != null}>
                  <span class="currency-view__detail-volume"
                    title={`~${formatVolume(unitVolume(selectedPricing()!.volume!, selectedPricing()!.chaos_value))} units/hr (${formatVolume(selectedPricing()!.volume!)} chaos-equivalent/hr)`}>
                    Vol: {formatVolume(unitVolume(selectedPricing()!.volume!, selectedPricing()!.chaos_value))}/hr
                  </span>
                </Show>
                <Show when={selectedPricing()?.max_volume_currency != null}>
                  <span class="currency-view__detail-traded-via"
                    title={`Most trades for this currency use ${capitalize(selectedPricing()!.max_volume_currency!)} as the exchange denomination`}>
                    via {capitalize(selectedPricing()!.max_volume_currency!)}
                    <Show when={selectedPricing()?.max_volume_rate != null}>
                      {' '}@ {formatValue(selectedPricing()!.max_volume_rate!)}
                    </Show>
                  </span>
                </Show>
              </div>
              <Show when={(() => {
                const p = selectedPricing();
                if (!p) return false;
                const s = signalMap().get(p.name);
                return s && s.strength !== 'none' ? { pricing: p, signal: s } : false;
              })()}>
                {(data) => {
                  const { pricing, signal } = data();
                  const currentPrice = pricing.chaos_value;
                  const medianPrice = signal.medianPrice;
                  const profitPerUnit = Math.abs(medianPrice - currentPrice);
                  const isBuy = signal.direction === 'buy';
                  return (
                    <div class="currency-view__flip-estimate">
                      <span class="currency-view__flip-label">Flip:</span>
                      <span class="currency-view__flip-detail">
                        {isBuy ? 'Buy' : 'Sell'} @ {formatValue(currentPrice)}c
                        {' '}&rarr;{' '}
                        {isBuy ? 'Sell' : 'Buy'} @ {formatValue(medianPrice)}c
                      </span>
                      <span
                        class="currency-view__flip-profit"
                        classList={{
                          'currency-view__signal--buy': isBuy,
                          'currency-view__signal--sell': !isBuy,
                        }}
                      >
                        {isBuy ? '+' : '+'}{formatValue(profitPerUnit)}c/unit
                        {signal.volumeConfidence === 'low' ? ' (low vol)' : ''}
                      </span>
                    </div>
                  );
                }}
              </Show>
            </div>
          </Show>

          {/* Description lines (only from CTRL+D lookups) */}
          <Show when={props.currencyItem && props.currencyItem.type_line === props.highlightedCurrency &&
            props.currencyItem.description && props.currencyItem.description!.length > 0}>
            <div class="currency-view__description">
              <For each={props.currencyItem!.description}>
                {(line) => (
                  <div class={`currency-view__desc-line currency-view__desc-line--${line.category}`}>
                    {line.text}
                  </div>
                )}
              </For>
            </div>
          </Show>

          {/* History chart */}
          <Show when={isLoadingHistory()}>
            <div class="currency-view__history-loading">
              <div class="currency-view__loading-spinner" />
              <span>Loading history...</span>
            </div>
          </Show>
          <Show when={historyError()}>
            <div class="currency-view__error">{historyError()}</div>
          </Show>
          <Show when={hasChartData()}>
            <div class="currency-view__history-controls">
              <Show when={drillDownDate() != null} fallback={
                <For each={(['today', '7d', '14d', '30d', 'all'] as const)}>
                  {(range) => (
                    <button
                      class="currency-view__range-btn"
                      classList={{
                        'currency-view__range-btn--active': historyRange() === range,
                        'currency-view__range-btn--default': defaultHistoryRange() === range,
                        'currency-view__range-btn--saved': defaultSavedFlash() === range,
                      }}
                      onClick={() => { setHistoryRange(range); setDrillDownDate(null); setDrillDownHint(null); }}
                      onContextMenu={(e) => handleRangeContextMenu(range, e)}
                      title={defaultHistoryRange() === range
                        ? `${range === 'all' ? 'All' : range === 'today' ? 'Today' : range} (default - right-click to change)`
                        : `Right-click to set as default`}
                    >
                      {range === 'all' ? 'All' : range === 'today' ? 'Today' : range}
                    </button>
                  )}
                </For>
              }>
                <button
                  class="currency-view__range-btn"
                  onClick={() => { setDrillDownDate(null); setDrillDownHint(null); }}
                >
                  &larr; Back
                </button>
                <span class="currency-view__drilldown-label">
                  {formatDrillDownDate(drillDownDate()!)}
                </span>
              </Show>
              <Show when={periodChange() != null}>
                <span
                  class="currency-view__detail-change"
                  classList={{
                    'currency-view__detail-change--positive': periodChange()! > 0,
                    'currency-view__detail-change--negative': periodChange()! < 0,
                  }}
                >
                  {formatChange(periodChange()!)}
                </span>
              </Show>
              <span class="currency-view__controls-spacer" />
              <button
                class="currency-view__range-btn"
                classList={{ 'currency-view__range-btn--active': chartMode() === 'chaos' }}
                onClick={() => { setChartMode('chaos'); setDrillDownDate(null); }}
              >
                Chaos
              </button>
              <button
                class="currency-view__range-btn"
                classList={{ 'currency-view__range-btn--active': chartMode() === 'highTier' }}
                onClick={() => { setChartMode('highTier'); setDrillDownDate(null); }}
              >
                {props.highTierName.split(' ')[0]}
              </button>
            </div>
            <Show when={drillDownHint()}>
              <div class="currency-view__drilldown-hint">{drillDownHint()}</div>
            </Show>
            <Show when={getMergedChartData().length > 0} fallback={
              <div class="currency-view__history-unavailable">
                {historyRange() === 'today'
                  ? 'No hourly data captured yet. Data is collected each time pricing refreshes.'
                  : drillDownDate() != null
                    ? 'No hourly data recorded for this date. Data is captured during active sessions.'
                    : `No ${chartMode() === 'chaos' ? 'Chaos' : props.highTierName.split(' ')[0]} history available.`}
              </div>
            }>
              <HistoryChart
                data={getMergedChartData()}
                showLocalTime={historyRange() === 'today' || drillDownDate() != null}
                onDataPointClick={drillDownDate() == null && historyRange() !== 'today' ? handleChartClick : undefined}
                chaosPrice={selectedPricing()?.chaos_value}
              />
            </Show>
          </Show>
          <Show when={!isLoadingHistory() && !historyError() && !hasChartData() &&
            selectedPricing() && !selectedPricing()!.details_id}>
            <div class="currency-view__history-unavailable">
              History not available for this currency.
            </div>
          </Show>

        </div>
      </Show>

      {/* Section B: Pricing Table */}
      <div class="currency-view__pricing">
        <div class="currency-view__pricing-header">
          <input
            class="currency-view__search-input"
            type="text"
            placeholder="Search..."
            aria-label="Search currencies"
            value={currencySearch()}
            onInput={(e) => setCurrencySearch(e.currentTarget.value)}
          />
          <select
            class="currency-view__category-select"
            aria-label="Currency category"
            value={props.selectedCategory}
            on:change={(e) => props.onCategoryChange((e.currentTarget as HTMLSelectElement).value)}
          >
            <For each={props.pricingCategories}>
              {(cat) => <option value={cat} selected={cat === props.selectedCategory}>{cat}</option>}
            </For>
          </select>
          <span class="currency-view__data-info">
            <Show when={props.pricingDataSource}>
              <span class="currency-view__data-source">{props.pricingDataSource}</span>
            </Show>
            <Show when={props.pricingFetchTime}>
              Last updated: {formatLocalTime(props.pricingFetchTime!.replace(' ', 'T'))}
            </Show>
          </span>
          <button
            class="currency-view__refresh-btn"
            onClick={handleRefresh}
            disabled={props.isPricingLoading || refreshCooldown() > 0}
            title={refreshCooldown() > 0 ? `Available in ${refreshCooldown()}s` : "Refresh pricing data"}
          >
            <Show when={refreshCooldown() > 0} fallback={<>&#x21bb;</>}>
              {refreshCooldown()}s
            </Show>
          </button>
        </div>

        <Show when={props.pricingError}>
          <div class="currency-view__error">{props.pricingError}</div>
        </Show>

        <Show when={props.pricingItems.length > 0}>
          <div class="currency-view__pricing-table" ref={tableRef}>
            <div class="currency-view__pricing-row currency-view__pricing-row--header">
              <span class="currency-view__pcol--fav" title={"Click the star on any row to pin it to the top.\nFavorites are remembered between sessions."}>&starf;</span>
              <span class="currency-view__pcol--icon"></span>
              <span
                class="currency-view__pcol--name currency-view__pcol--sortable"
                onClick={() => toggleSort('name')}
                {...pressable(() => toggleSort('name'))}
                title={"Currency name.\nClick to sort alphabetically."}
              >
                Name<Show when={sortArrow('name')}><span class="currency-view__sort-arrow currency-view__sort-arrow--active">{sortArrow('name')}</span></Show>
              </span>
              <span
                class="currency-view__pcol--value currency-view__pcol--sortable"
                onClick={() => toggleSort('chaos')}
                {...pressable(() => toggleSort('chaos'))}
                title={"Current value in Chaos Orbs from poe.ninja.\nClick to sort by chaos value."}
              >
                Chaos<Show when={sortArrow('chaos')}><span class="currency-view__sort-arrow currency-view__sort-arrow--active">{sortArrow('chaos')}</span></Show>
              </span>
              <span
                class="currency-view__pcol--value currency-view__pcol--sortable"
                onClick={() => toggleSort('highTier')}
                {...pressable(() => toggleSort('highTier'))}
                title={`Current value in ${props.highTierName}s from poe.ninja.\nClick to sort by ${props.highTierName.split(' ')[0].toLowerCase()} value.`}
              >
                {props.highTierName.split(' ')[0]}<Show when={sortArrow('highTier')}><span class="currency-view__sort-arrow currency-view__sort-arrow--active">{sortArrow('highTier')}</span></Show>
              </span>
              <span
                class="currency-view__pcol--volume currency-view__pcol--sortable"
                onClick={() => toggleSort('volume')}
                {...pressable(() => toggleSort('volume'))}
                title={sortColumn() === 'volume'
                  ? "Sorting by chaos-equivalent volume.\nClick to switch to unit volume."
                  : "Estimated units traded per hour.\nClick to sort. Cycles between unit and chaos-equivalent volume."}
              >
                Vol{sortColumn() === 'volume' ? '(c)' : ''}<Show when={sortArrow('volume')}><span class="currency-view__sort-arrow currency-view__sort-arrow--active">{sortArrow('volume')}</span></Show>
              </span>
              <span
                class="currency-view__pcol--change currency-view__pcol--sortable"
                onClick={() => toggleSort('change24h')}
                {...pressable(() => toggleSort('change24h'))}
                title={"24-hour price change computed from Agora's hourly snapshots.\nGreen = price increased, Red = price decreased.\nRequires 24h of collected data to show values.\nClick to sort by 24h change."}
              >
                24h<Show when={sortArrow('change24h')}><span class="currency-view__sort-arrow currency-view__sort-arrow--active">{sortArrow('change24h')}</span></Show>
              </span>
              <span
                class="currency-view__pcol--change currency-view__pcol--sortable"
                onClick={() => toggleSort('change')}
                {...pressable(() => toggleSort('change'))}
                title={"7-day price change percentage from poe.ninja.\nGreen = price increased, Red = price decreased.\nClick to sort by 7-day change."}
              >
                7d<Show when={sortArrow('change')}><span class="currency-view__sort-arrow currency-view__sort-arrow--active">{sortArrow('change')}</span></Show>
              </span>
              <span
                class="currency-view__pcol--signal currency-view__pcol--sortable"
                onClick={() => toggleSort('signal')}
                {...pressable(() => toggleSort('signal'))}
                title={"Price deviation from 48h median.\nGreen = below average (buy opportunity).\nAmber = above average (sell opportunity).\nUses volume-weighted statistical analysis.\nNeeds 6+ data points to activate."}
              >
                &Delta;<Show when={sortArrow('signal')}><span class="currency-view__sort-arrow currency-view__sort-arrow--active">{sortArrow('signal')}</span></Show>
              </span>
            </div>
            <For each={sortedPricingItems()}>
              {(item: PricingItem) => {
                const signal = () => signalMap().get(item.name);
                const change24h = () => change24hMap().get(item.name);
                return (
                  <div
                    class="currency-view__pricing-row"
                    classList={{
                      'currency-view__pricing-row--highlighted': props.highlightedCurrency === item.name,
                      'currency-view__pricing-row--signal-buy-strong': signal()?.direction === 'buy' && signal()?.strength === 'strong',
                      'currency-view__pricing-row--signal-buy-moderate': signal()?.direction === 'buy' && signal()?.strength === 'moderate',
                      'currency-view__pricing-row--signal-sell-strong': signal()?.direction === 'sell' && signal()?.strength === 'strong',
                      'currency-view__pricing-row--signal-sell-moderate': signal()?.direction === 'sell' && signal()?.strength === 'moderate',
                    }}
                    onClick={() => handlePricingRowClick(item)}
                    {...pressable(() => handlePricingRowClick(item))}
                  >
                    <span
                      class="currency-view__pcol--fav"
                      classList={{ 'currency-view__pcol--fav--active': props.currencyFavorites.has(item.name) }}
                      onClick={(e) => { e.stopPropagation(); props.onToggleFavorite(item.name); }}
                      {...pressable(() => props.onToggleFavorite(item.name))}
                      aria-pressed={props.currencyFavorites.has(item.name)}
                      aria-label={`Favorite ${item.name}`}
                      title={props.currencyFavorites.has(item.name) ? "Remove from favorites" : "Add to favorites"}
                    >
                      &starf;
                    </span>
                    <span class="currency-view__pcol--icon">
                      <Show when={item.icon} fallback={<span class="currency-view__icon-placeholder">?</span>}>
                        <img src={item.icon!} alt="" class="currency-view__currency-icon" loading="lazy" />
                      </Show>
                    </span>
                    <span class="currency-view__pcol--name">{item.name}</span>
                    <span class="currency-view__pcol--value">{item.chaos_value > 0 ? formatValue(item.chaos_value) : '\u2014'}</span>
                    <span class="currency-view__pcol--value">{item.high_tier_value > 0 ? formatValue(item.high_tier_value) : '\u2014'}</span>
                    <span class="currency-view__pcol--volume" title={volumeTooltip(item)}>
                      {item.volume != null
                        ? sortColumn() === 'volume'
                          ? formatVolume(item.volume)
                          : formatVolume(unitVolume(item.volume, item.chaos_value))
                        : '\u2014'}
                    </span>
                    <span
                      class="currency-view__pcol--change"
                      classList={{
                        'currency-view__change--positive': (change24h() ?? 0) > 0,
                        'currency-view__change--negative': (change24h() ?? 0) < 0,
                      }}
                    >
                      {change24h() != null ? formatChange(change24h()!) : '\u2014'}
                    </span>
                    <span
                      class="currency-view__pcol--change currency-view__pcol--sparkline-cell"
                      classList={{
                        'currency-view__change--positive': (item.change_7d ?? 0) > 0,
                        'currency-view__change--negative': (item.change_7d ?? 0) < 0,
                      }}
                      title={item.change_7d != null ? `7d: ${formatChange(item.change_7d)}` : '7-day trend'}
                    >
                      {(() => {
                        const sparkData = item.sparkline_data ?? computeSyntheticSparkline(item.name, props.hourlyPriceHistory);
                        if (sparkData && sparkData.filter(v => v != null).length >= 2) {
                          return <Sparkline data={sparkData} positive={(item.change_7d ?? 0) >= 0} />;
                        }
                        return item.change_7d != null ? formatChange(item.change_7d) : '\u2014';
                      })()}
                    </span>
                    <span
                      class="currency-view__pcol--signal"
                      classList={{
                        'currency-view__signal--buy': signal()?.direction === 'buy',
                        'currency-view__signal--sell': signal()?.direction === 'sell',
                      }}
                      title={signal() ? signalTooltip(signal()!, item.chaos_value) : ''}
                    >
                      {signal() && signal()!.strength !== 'none'
                        ? formatDeviation(signal()!.pctDeviation)
                        : '\u2014'}
                    </span>
                  </div>
                );
              }}
            </For>
          </div>
        </Show>

        <Show when={props.isPricingLoading && props.pricingItems.length === 0}>
          <div class="currency-view__loading">
            <div class="currency-view__loading-spinner" />
            <span class="currency-view__loading-text">{props.pricingLoadingStatus}</span>
          </div>
        </Show>

        <Show when={props.pricingItems.length === 0 && !props.isPricingLoading && !props.pricingError}>
          <div class="currency-view__empty">
            No pricing data available. Data refreshes automatically.
          </div>
        </Show>
      </div>

      {/* Section C: Currency Converter (collapsible) */}
      <div class="currency-view__converter">
        <button
          class="currency-view__converter-toggle"
          onClick={() => setShowConverter(!showConverter())}
        >
          {showConverter() ? '\u25be Converter' : '\u25b8 Converter'}
        </button>
        <Show when={showConverter()}>
          <div class="currency-view__converter-row">
            <input
              type="number"
              class="currency-view__converter-input"
              aria-label="Amount to convert"
              value={props.converterAmount}
              onInput={(e) => props.onConverterAmountChange(parseFloat(e.currentTarget.value) || 0)}
              min="0"
              step="1"
            />
            <CurrencyAutocomplete
              value={props.converterFrom}
              onChange={props.onConverterFromChange}
              items={props.allPricingItems}
              placeholder="From currency"
            />
          </div>
          <div class="currency-view__converter-row">
            <button class="currency-view__swap-btn" onClick={props.onSwapCurrencies} title="Swap currencies">{'\u21c4'}</button>
            <CurrencyAutocomplete
              value={props.converterTo}
              onChange={props.onConverterToChange}
              items={props.allPricingItems}
              placeholder="To currency"
            />
          </div>
          <div class="currency-view__converter-result-row">
            <Show when={props.converterResult != null}>
              <span class="currency-view__converter-result">
                = {formatValue(props.converterResult!)} {props.converterTo}
              </span>
            </Show>
            <Show when={props.converterResult === null && props.converterFrom && props.converterTo}>
              <span class="currency-view__converter-result currency-view__converter-result--empty">
                Select currencies to convert
              </span>
            </Show>
          </div>
        </Show>
      </div>
    </div>
  );
}
