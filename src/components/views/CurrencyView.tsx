/**
 * CurrencyView - Currency detail panel, pricing table, and converter
 *
 * Three sections:
 * A. Detail Panel (shown when a currency is selected) - history chart + pricing
 * B. Currency Pricing Table - all currency values from poe.ninja
 * C. Currency Converter - convert between currencies
 */

import { Show, For, createSignal, createMemo, onMount, createEffect, onCleanup, on, untrack } from "solid-js";
import { Portal } from "solid-js/web";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { pressable } from "../../utils/a11y";
import { noteGuideEvent } from "../../utils/guides";
import { createChart, HistogramSeries, LineSeries, TickMarkType, type IChartApi, type UTCTimestamp } from "lightweight-charts";
import type { ItemData, PricingItem, CurrencyHistoryPoint, CurrencyHistoryResponse, HourlyPricePoint, ChartDataPoint, ItemDescription } from "../../types";
import { computeSignals, median, robustChange, signalReading, TREND_ARROW, THIN_UNITS_PER_HOUR, type DeviationSignal } from "../../utils/marketSignals";
import { alertsFor, defaultAlert, loadMarket, toggleInWatchlist, saveWatchlist, newId, unseenAlertCount, watchlistsFor, describeAlert, type PriceAlert } from "../../utils/market";
import { AlertEditor } from "../currency/AlertEditor";
import { AlertsPanel } from "../currency/AlertsPanel";
import { PortfolioPanel } from "../currency/PortfolioPanel";
import { TradeForm } from "../currency/TradeForm";
import { FlipCalculator } from "../currency/FlipCalculator";
import { PairRates } from "../currency/PairRates";
import { CompareChart } from "../currency/CompareChart";
import { InfoTip, type InfoSection } from "../InfoTip";
import { MarketSummary, type LastVisit } from "../currency/MarketSummary";
import { chartColors } from "../../utils/chartTheme";
import { activeThemeId } from "../../themes";

/** Why an item has no price (row note and detail panel) */
const NO_NINJA_DATA_TIP = "poe.ninja has no prices for this item: it isn't traded on the in-game Currency Exchange, or not yet this league. Agora lists it because the trade site does, and doesn't take prices from other sources.";

/** Prices at the start of the previous session, per game + league (read once per
 *  session, then replaced by this session's first prices) */
const visitBaselines = new Map<string, LastVisit | null>();

/** Chart / price denomination. 'highTier' = Divine in PoE1, Exalted in PoE2;
 *  'divine' exists only in PoE2 (derived from the Divine Orb's chaos price). */
type ChartMode = 'chaos' | 'highTier' | 'divine';

/** Divine values: tiny fractions are noise in a price list */
function formatDivine(value: number): string {
  if (value <= 0) return "—";
  if (value < 0.01) return "<0.01";
  return formatValue(value);
}

/** RePoE item classes as the game names them */
const ITEM_CLASS_LABELS: Record<string, string> = {
  StackableCurrency: "Stackable Currency",
  SoulCore: "Augment",
  MapFragment: "Map Fragment",
  UncutSkillGemStackable: "Uncut Skill Gem",
  UncutReservationGemStackable: "Uncut Spirit Gem",
  UncutSupportGemStackable: "Uncut Support Gem",
  IncubatorStackable: "Incubator",
  DelveSocketableCurrency: "Resonator",
  DelveStackableSocketableCurrency: "Resonator",
  Expedition2Logbooks: "Logbook",
  ConventionTreasure: "Currency",
};

function itemClassLabel(cls: string): string {
  return ITEM_CLASS_LABELS[cls] ?? cls.replace(/([a-z])([A-Z])/g, "$1 $2");
}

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
  if (maxVal >= 1000)  return { precision: 0, minMove: 1 };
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

// --- Signals (utils/marketSignals.ts) ---

function formatDeviation(pct: number): string {
  const sign = pct > 0 ? '+' : '';
  if (Math.abs(pct) >= 100) return `${sign}${pct.toFixed(0)}%`;
  return `${sign}${pct.toFixed(1)}%`;
}

const TREND_TEXT = { up: 'up', down: 'down', flat: 'flat' } as const;

function signalTooltip(signal: DeviationSignal, currentPrice: number): string {
  const base = signal.baseline === '7d' ? '7-day median' : '48h median';
  if (signal.erratic) {
    return `Noisy price data: poe.ninja's value for this item swung more than 4× within 48 hours (a few trades, or a bad reading), so no signal is given.
Current: ${formatValue(currentPrice)} chaos`;
  }
  if (signal.baseline === 'none') {
    return `Not enough data: no poe.ninja sparkline and fewer than 6 of Agora's own price records in 48 h.`;
  }
  const lines = [
    `Current: ${formatValue(currentPrice)} chaos`,
    `${base}: ${formatValue(signal.medianPrice)} chaos (${formatDeviation(signal.pctDeviation)})`,
  ];
  if (signal.trend) lines.push(`7-day trend: ${TREND_TEXT[signal.trend]}`);
  const reading = signal.strength !== 'none' ? signalReading(signal) : null;
  if (reading) lines.push(`${signal.strength[0].toUpperCase()}${signal.strength.slice(1)} ${signal.direction} signal: ${reading}`);
  else lines.push('Within its normal range');
  if (signal.thin) lines.push(`Thin market: under ${THIN_UNITS_PER_HOUR} traded per hour, so the price is easy to move and the signal is weakened.`);
  else if (signal.volumeConfidence === 'low') lines.push('Low volume for its category: the signal is weakened.');
  return lines.join('\n');
}

// --- 24h Change (computed from hourly history) ---

function compute24hChanges(
  items: PricingItem[],
  history: Map<string, HourlyPricePoint[]>,
): Map<string, number> {
  // Median-smoothed (robustChange): one bad poe.ninja value on either end used
  // to show moves like -99.6% / +2369% (Dec 1 2026). Today's price counts as
  // the newest reading.
  const result = new Map<string, number>();
  const now = Math.floor(Date.now() / 1000);
  for (const item of items) {
    const points = history.get(item.name);
    if (!points || points.length === 0 || item.chaos_value <= 0) continue;
    const last = points[points.length - 1];
    const series = last.timestamp >= now - 300
      ? points
      : [...points, { timestamp: now, chaosValue: item.chaos_value, highTierValue: item.high_tier_value }];
    const change = robustChange(series, now, 24 * 3600);
    if (change != null) result.set(item.name, change);
  }
  return result;
}

// --- History Chart Component ---

interface HistoryChartProps {
  data: ChartDataPoint[];
  showLocalTime: boolean; // true when "Today" or drill-down is active — show local time on x-axis
  onDataPointClick?: (timestamp: number) => void; // Called when user clicks a data point (for drill-down)
  chaosPrice?: number; // Current chaos price for converting volume to unit count
  /** Short unit of the plotted values ("c", "ex", "div"), shown in the tooltip */
  unit?: string;
}

const CHART_HEIGHT = 220;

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
    let tickMarkFormatter: ((time: any, tickMarkType?: TickMarkType) => string) | undefined;
    if (props.showLocalTime) {
      // "Today" / drill-down mode: show local time (e.g., "2:00 PM")
      tickMarkFormatter = (time: any) => {
        const epochMs = (typeof time === 'number' ? time : 0) * 1000;
        const d = new Date(epochMs);
        return d.toLocaleTimeString([], { hour: 'numeric', minute: '2-digit' });
      };
    } else {
      // Overview mode: dates (e.g., "Feb 20"). Hourly data (PoE2 ranges) gets
      // time ticks between the day ticks: those show the hour, not the same
      // date again ("Nov 30 · Nov 30 · Nov 30").
      tickMarkFormatter = (time: any, tickMarkType?: TickMarkType) => {
        if (typeof time === 'number' && (tickMarkType === TickMarkType.Time || tickMarkType === TickMarkType.TimeWithSeconds)) {
          return new Date(time * 1000).toLocaleTimeString([], { hour: 'numeric' });
        }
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

    const cc = chartColors();
    const chart = createChart(containerRef, {
      autoSize: true,
      width: containerRef.clientWidth || 300,
      height: CHART_HEIGHT,
      handleScale: false,
      handleScroll: false,
      layout: {
        background: { color: 'transparent' },
        textColor: cc.text,
        fontSize: 12,
        attributionLogo: false,
      },
      grid: {
        vertLines: { color: cc.grid },
        horzLines: { color: cc.grid },
      },
      timeScale: {
        borderColor: cc.axis,
        timeVisible: showTime,
        secondsVisible: false,
        tickMarkFormatter,
      },
      rightPriceScale: {
        borderColor: cc.axis,
      },
      crosshair: {
        horzLine: { color: cc.crosshair, style: 3 },
        vertLine: { color: cc.crosshair, style: 3 },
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
      color: cc.price,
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

    // Volume (units traded) as bars along the bottom fifth, on their own scale.
    // Shows whether a move came on real trading or on a handful of trades.
    const withVolume = sorted.filter(p => p.volume != null && p.volume > 0);
    if (withVolume.length >= 2) {
      const volumeSeries = chart.addSeries(HistogramSeries, {
        color: cc.volume,
        priceScaleId: 'volume',
        priceFormat: { type: 'volume' },
        priceLineVisible: false,
        lastValueVisible: false,
      });
      chart.priceScale('volume').applyOptions({ scaleMargins: { top: 0.8, bottom: 0 }, visible: false });
      // Keep the price line clear of the bars
      series.priceScale().applyOptions({ scaleMargins: { top: 0.08, bottom: 0.25 } });
      volumeSeries.setData(withVolume.map(p => ({ time: p.time as UTCTimestamp, value: p.volume! })));
    }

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
      // Values are numbers and fixed labels (no item text), so innerHTML is safe
      const unit = props.unit ? ` ${props.unit}` : '';
      let html = `<div class="chart-tooltip__time">${timeStr}</div>`;
      html += `<div class="chart-tooltip__price">${formatValue(price)}${unit}</div>`;
      for (const alt of dataPoint?.alt ?? []) {
        if (alt.value > 0) {
          const v = alt.label === 'div' ? formatDivine(alt.value) : formatValue(alt.value);
          html += `<div class="chart-tooltip__alt">${v} ${alt.label}</div>`;
        }
      }
      // Chart volumes are units traded (per hour, the table's Vol scale)
      if (volume != null && volume > 0) {
        html += `<div class="chart-tooltip__volume">Vol: ${formatVolume(volume)}/hr</div>`;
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
      top = Math.max(0, Math.min(top, (containerRef.clientHeight || CHART_HEIGHT) - tooltipHeight));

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
    const key = `${d.length}-${d[0]?.time ?? 0}-${d[0]?.value ?? 0}-${d[d.length - 1]?.time ?? 0}-${props.showLocalTime}-${activeThemeId()}`;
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
  const w = props.width ?? 52;
  const h = props.height ?? 18;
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
          stroke={props.positive ? chartColors().rise : chartColors().fall}
          stroke-width="1.4"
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
  /** The detail panel unfolded (its chart, actions, tools); folded it's one line.
      Folded by default, unfolded by choosing a currency (AppRefactored). */
  detailOpen: boolean;
  onDetailOpenChange: (open: boolean) => void;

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

type SortColumn = 'name' | 'chaos' | 'highTier' | 'divine' | 'volume' | 'volumeUnit' | 'change24h' | 'change' | 'signal';
type SortDirection = 'asc' | 'desc';


type CurrencyTab = 'prices' | 'alerts' | 'portfolio';
/** A guide asks for a tab (Currency guide); the view follows when it's open or
 *  as it mounts */
const [requestedTab, setRequestedTab] = createSignal<{ tab: CurrencyTab; n: number } | null>(null);
/** The last request acted on: one made before the view first mounted is taken then */
let handledTabRequest = 0;
export function requestCurrencyTab(tab: CurrencyTab): void {
  setRequestedTab((r) => ({ tab, n: (r?.n ?? 0) + 1 }));
}

export function CurrencyView(props: CurrencyViewProps) {
  const [showConverter, setShowConverter] = createSignal(false);
  const [pricingLoaded, setPricingLoaded] = createSignal(false);
  const [refreshCooldown, setRefreshCooldown] = createSignal(0);
  const [currencySearch, setCurrencySearch] = createSignal("");

  // Market tools
  const [tab, setTab] = createSignal<CurrencyTab>('prices');
  /** The user picked a tab (a guide may wait for it) */
  const pickTab = (t: CurrencyTab) => {
    setTab(t);
    noteGuideEvent(`currency.tab.${t}`);
  };
  createEffect(on(requestedTab, (r) => {
    if (r && r.n > handledTabRequest) {
      handledTabRequest = r.n;
      setTab(r.tab);
    }
  }));
  const [watchlistFilter, setWatchlistFilter] = createSignal<string>(""); // "" = no filter
  const [alertEditing, setAlertEditing] = createSignal<{ alert: PriceAlert; existing: boolean } | null>(null);
  const [tradeForm, setTradeForm] = createSignal<{ currency: string; side: 'buy' | 'sell' } | null>(null);
  const [compareWith, setCompareWith] = createSignal<string[]>([]);
  const [comparePicking, setComparePicking] = createSignal(false);
  const [showFlip, setShowFlip] = createSignal(false);
  const [showRates, setShowRates] = createSignal(false);
  const [watchMenu, setWatchMenu] = createSignal(false);
  // Right-click menu on a table row (also the keyboard's Menu key / Shift+F10)
  const [ctxMenu, setCtxMenu] = createSignal<{ name: string; x: number; y: number } | null>(null);
  let ctxRef: HTMLDivElement | undefined;
  const openCtxMenu = (e: MouseEvent, name: string) => {
    e.preventDefault();
    let { clientX: x, clientY: y } = e;
    if (x === 0 && y === 0) {
      // Keyboard-opened: next to the row
      const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
      x = r.left + 40; y = r.bottom;
    }
    setCtxMenu({ name, x, y });
    noteGuideEvent("currency.ctxmenu");
    requestAnimationFrame(() => {
      if (!ctxRef) return;
      const w = ctxRef.offsetWidth, h = ctxRef.offsetHeight;
      ctxRef.style.left = `${Math.max(4, Math.min(x, window.innerWidth - w - 4))}px`;
      ctxRef.style.top = `${Math.max(4, Math.min(y, window.innerHeight - h - 4))}px`;
      ctxRef.querySelector('button')?.focus();
    });
  };
  const closeCtx = () => setCtxMenu(null);
  const onDocDown = (e: MouseEvent) => { if (ctxMenu() && ctxRef && !ctxRef.contains(e.target as Node)) closeCtx(); };
  const onDocKey = (e: KeyboardEvent) => { if (e.key === 'Escape' && ctxMenu()) closeCtx(); };
  document.addEventListener('mousedown', onDocDown, true);
  document.addEventListener('keydown', onDocKey);
  window.addEventListener('blur', closeCtx);
  onCleanup(() => {
    document.removeEventListener('mousedown', onDocDown, true);
    document.removeEventListener('keydown', onDocKey);
    window.removeEventListener('blur', closeCtx);
  });
  void loadMarket();
  const watchlists = createMemo(() => watchlistsFor(props.isPoe2));
  createEffect(on(() => props.isPoe2, () => { setWatchlistFilter(""); setCompareWith([]); }, { defer: true }));
  createEffect(on(() => props.highlightedCurrency, () => { setCompareWith([]); setComparePicking(false); setWatchMenu(false); }, { defer: true }));
  const openAlertFor = (name: string) => {
    const existing = alertsFor(props.isPoe2, name);
    setAlertEditing(existing.length === 1
      ? { alert: existing[0], existing: true }
      : { alert: defaultAlert(props.isPoe2, name), existing: false });
  };
  const [newListName, setNewListName] = createSignal("");
  const newWatchlistWith = (name: string) => {
    const title = newListName().trim();
    if (!title) return;
    saveWatchlist({ id: newId(), name: title.slice(0, 60), is_poe2: props.isPoe2, items: [name] });
    setNewListName("");
  };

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
  // Over the whole table (category medians don't depend on the filter)
  const signalMap = createMemo(() =>
    computeSignals(props.allPricingItems, props.hourlyPriceHistory)
  );

  // 24h change computed from hourly history
  const change24hMap = createMemo(() =>
    compute24hChanges(props.allPricingItems, props.hourlyPriceHistory)
  );

  // "What changed": the previous session's prices for this game + league
  const [lastVisit, setLastVisit] = createSignal<LastVisit | null>(null);
  createEffect(() => {
    const items = props.allPricingItems;
    if (items.length === 0 || !props.league) return;
    const key = `agora.market.lastVisit.${props.isPoe2 ? 'poe2' : 'poe1'}.${props.league}`;
    if (!visitBaselines.has(key)) {
      let prev: LastVisit | null = null;
      try { prev = JSON.parse(localStorage.getItem(key) ?? 'null'); } catch { prev = null; }
      visitBaselines.set(key, prev && typeof prev.time === 'number' && prev.prices ? prev : null);
      try {
        localStorage.setItem(key, JSON.stringify({
          time: Math.floor(Date.now() / 1000),
          prices: Object.fromEntries(items.filter(i => i.chaos_value > 0).map(i => [i.name, i.chaos_value])),
        }));
      } catch { /* storage full: no comparison next time */ }
    }
    setLastVisit(visitBaselines.get(key) ?? null);
  });
  const watchedNames = createMemo(() => {
    const fromLists = [...new Set(watchlists().flatMap(w => w.items))];
    return fromLists.length > 0
      ? { names: fromLists, label: 'Your watchlists' }
      : { names: [...props.currencyFavorites], label: 'Your favourites' };
  });

  const sortedPricingItems = createMemo(() => {
    const searchText = currencySearch().toLowerCase().trim();
    const searchTerms = searchText ? searchText.split(/\s+/).filter(t => t.length > 0) : [];
    const baseItems = searchTerms.length > 0
      ? props.pricingItems.filter(item =>
          searchTerms.every(term => item.name.toLowerCase().includes(term))
        )
      : props.pricingItems;
    const wl = watchlistFilter() ? watchlists().find(w => w.id === watchlistFilter()) : null;
    const items = wl ? baseItems.filter(i => wl.items.includes(i.name)) : [...baseItems];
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
        case 'divine':
          // Same order as Chaos (one rate converts every row)
          cmp = a.chaos_value - b.chaos_value;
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
  const [chartMode, setChartMode] = createSignal<ChartMode>('chaos');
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

    const isPoe2 = props.isPoe2;
    const fetchKey = `${item.name}:${league}:${isPoe2}`;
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
        isPoe2,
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

  /** The chart's denominations: PoE1 chaos / divine; PoE2 chaos / exalted / divine */
  const denominations = createMemo<{ mode: ChartMode; label: string; short: string }[]>(() =>
    props.isPoe2
      ? [
          { mode: 'chaos', label: 'Chaos', short: 'c' },
          { mode: 'highTier', label: 'Exalted', short: 'ex' },
          { mode: 'divine', label: 'Divine', short: 'div' },
        ]
      : [
          { mode: 'chaos', label: 'Chaos', short: 'c' },
          { mode: 'highTier', label: props.highTierName.split(' ')[0], short: 'div' },
        ]
  );
  const modeInfo = (mode: ChartMode) => denominations().find(d => d.mode === mode) ?? denominations()[0];

  // Chaos per Divine now (PoE2 Divine values are derived from it)
  const divineChaos = createMemo(() =>
    props.allPricingItems.find(i => i.name === 'Divine Orb')?.chaos_value ?? 0
  );
  /** An item's value in Divine Orbs (PoE2; PoE1's high_tier_value already is) */
  const divineValue = (item: PricingItem): number => {
    if (!props.isPoe2) return item.high_tier_value;
    const rate = divineChaos();
    return rate > 0 ? item.chaos_value / rate : 0;
  };

  // Local snapshots: the app keeps only the last ~50 h of every currency
  // (props.hourlyPriceHistory: signals, 24h change); the selected currency's
  // full stored series (up to 150 days, thinned with age) is loaded here.
  // PoE2 also loads the Divine Orb's, to convert old points to Divines.
  const [longHistory, setLongHistory] = createSignal<Map<string, HourlyPricePoint[]>>(new Map());
  let longHistoryRequest = 0;
  createEffect(() => {
    const name = props.highlightedCurrency;
    const league = props.league;
    const isPoe2 = props.isPoe2;
    const request = ++longHistoryRequest;
    if (!name) { setLongHistory(new Map()); return; }
    const names = isPoe2 && name !== 'Divine Orb' ? [name, 'Divine Orb'] : [name];
    invoke<Record<string, HourlyPricePoint[]>>("load_price_history_items", { league, isPoe2, names })
      .then((r) => { if (request === longHistoryRequest) setLongHistory(new Map(Object.entries(r))); })
      .catch((err) => console.warn("Price history unavailable:", err));
  });

  /** A currency's local snapshots: the stored series, then the live recent ones */
  const localSeries = (name: string): HourlyPricePoint[] => {
    const recent = props.hourlyPriceHistory.get(name) ?? [];
    const stored = longHistory().get(name) ?? [];
    if (stored.length === 0) return recent;
    const firstRecent = recent.length > 0 ? recent[0].timestamp : Infinity;
    return [...stored.filter(p => p.timestamp < firstRecent), ...recent];
  };

  // The Divine Orb's snapshots, oldest first, for divineChaosAt
  const divineSeries = createMemo(() =>
    props.isPoe2 ? localSeries('Divine Orb').filter(p => p.chaosValue > 0) : []
  );

  /** Chaos per Divine at a past moment: the Divine Orb's own snapshot nearest
   *  to it (within 3 h; a day for the daily tier), else today's rate */
  const divineChaosAt = (timestamp: number): number => {
    const points = divineSeries();
    if (points.length > 0) {
      // Binary search for the first point at or after the timestamp
      let lo = 0, hi = points.length;
      while (lo < hi) {
        const mid = (lo + hi) >> 1;
        if (points[mid].timestamp < timestamp) lo = mid + 1; else hi = mid;
      }
      const candidates = [points[lo - 1], points[lo]].filter((p): p is HourlyPricePoint => !!p);
      const best = candidates.reduce((a, b) =>
        Math.abs(a.timestamp - timestamp) <= Math.abs(b.timestamp - timestamp) ? a : b);
      const maxGap = Date.now() / 1000 - timestamp > 14 * 86400 ? 86400 : 3 * 3600;
      if (Math.abs(best.timestamp - timestamp) <= maxGap) return best.chaosValue;
    }
    return divineChaos();
  };

  /** One hourly snapshot in the selected denomination, with the others for the tooltip */
  const hourlyToChartPoint = (hp: HourlyPricePoint, mode: ChartMode): ChartDataPoint => {
    const values: Partial<Record<ChartMode, number>> = { chaos: hp.chaosValue, highTier: hp.highTierValue };
    if (props.isPoe2) {
      const rate = divineChaosAt(hp.timestamp);
      values.divine = rate > 0 ? hp.chaosValue / rate : 0;
    }
    return {
      time: hp.timestamp,
      value: values[mode] ?? 0,
      // Units traded: the snapshot's chaos-equivalent volume at its own price
      volume: hp.volume != null && hp.chaosValue > 0 ? hp.volume / hp.chaosValue : null,
      alt: denominations()
        .filter(d => d.mode !== mode)
        .map(d => ({ label: d.short, value: values[d.mode] ?? 0 })),
    };
  };

  // poe.ninja's daily history in a denomination. PoE1: the real pair data.
  // PoE2: three complete series the backend derived from the most-traded pair
  // of each day (fetch_poe2_history), so Divine has its own pair too.
  const getPairHistory = (mode: ChartMode): CurrencyHistoryPoint[] => {
    const response = historyData();
    if (!response || response.pairs.length === 0) return [];

    const targetId = mode === 'chaos' ? 'chaos' : mode === 'divine' ? 'divine' : highTierPairId();
    const pair = response.pairs.find(p => p.id === targetId);

    return (pair && pair.points.length > 0) ? pair.points : [];
  };
  const getActiveHistory = (): CurrencyHistoryPoint[] => getPairHistory(chartMode());

  /** Days covered by an overview range (null = all) */
  const rangeDays = (): number | null => {
    const range = historyRange();
    return range === '7d' ? 7 : range === '14d' ? 14 : range === '30d' ? 30 : null;
  };

  // Filter history points by the selected time range (excludes 'today' which is handled separately)
  const getFilteredHistory = (): CurrencyHistoryPoint[] => {
    const points = getActiveHistory();
    const range = historyRange();
    if (range === 'all' || range === 'today') return points;
    const maxDays = rangeDays() ?? 30;
    return points.filter(p => p.daysAgo <= maxDays);
  };

  // Hourly points of the highlighted currency since a moment, in the selected denomination
  const getHourlyPointsSince = (cutoff: number): ChartDataPoint[] => {
    const currencyName = props.highlightedCurrency;
    if (!currencyName) return [];
    const mode = chartMode();
    return localSeries(currencyName)
      .filter(hp => hp.timestamp >= cutoff)
      .map(hp => hourlyToChartPoint(hp, mode))
      .filter(p => p.value > 0);
  };

  // Get hourly points for the highlighted currency in the selected denomination
  const getHourlyChartPoints = (): ChartDataPoint[] =>
    getHourlyPointsSince(Math.floor(Date.now() / 1000) - 86400); // 24 hours ago

  // Get hourly data points for a specific date (for drill-down view)
  const getHourlyPointsForDate = (dateMidnightUtc: number): ChartDataPoint[] => {
    const dayEnd = dateMidnightUtc + 86400;
    return getHourlyPointsSince(dateMidnightUtc).filter(p => p.time < dayEnd);
  };

  // Convert daily history (daysAgo-based) to timestamp-based ChartDataPoints,
  // with the other denominations' value of the same day for the tooltip
  const dailyToChartPoints = (daily: CurrencyHistoryPoint[]): ChartDataPoint[] => {
    const now = new Date();
    const todayMidnight = Date.UTC(now.getUTCFullYear(), now.getUTCMonth(), now.getUTCDate());
    const todayMidnightSecs = Math.floor(todayMidnight / 1000);

    const mode = chartMode();
    const others = denominations()
      .filter(d => d.mode !== mode)
      .map(d => ({ short: d.short, byDay: new Map(getPairHistory(d.mode).map(p => [p.daysAgo, p.value])) }));

    const volumeByDay = new Map((historyData()?.daily_volume ?? []).map(v => [v.daysAgo, v.units]));

    return daily.map(p => ({
      time: todayMidnightSecs - (p.daysAgo * 86400),
      value: p.value,
      volume: volumeByDay.get(p.daysAgo) ?? null,
      alt: others
        .map(o => ({ label: o.short, value: o.byDay.get(p.daysAgo) ?? 0 }))
        .filter(a => a.value > 0),
    }));
  };

  // Get chart data based on current mode: overview (daily + local detail), today (local), or drill-down (local, one day)
  const mergedChartData = createMemo((): ChartDataPoint[] => {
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

    // Overview mode (7d, 14d, 30d, All): poe.ninja's daily prices (the whole
    // league, no gaps) with Agora's own snapshots wherever it has them (more
    // detail for the recent days). A daily point is used only where no local
    // snapshot lies within a day of it, so the two never overlap.
    const days = rangeDays();
    const local = getHourlyPointsSince(days != null ? Math.floor(Date.now() / 1000) - days * 86400 : 0);
    const daily = dailyToChartPoints(getFilteredHistory());
    if (daily.length === 0) return local;
    const localTimes = local.map(p => p.time).sort((a, b) => a - b);
    const nearLocal = (t: number) => {
      let lo = 0, hi = localTimes.length;
      while (lo < hi) {
        const mid = (lo + hi) >> 1;
        if (localTimes[mid] < t - 86400) lo = mid + 1; else hi = mid;
      }
      return lo < localTimes.length && localTimes[lo] <= t + 86400;
    };
    return [...daily.filter(p => !nearLocal(p.time)), ...local].sort((a, b) => a.time - b.time);
  });
  const getMergedChartData = () => mergedChartData();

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
    if (hourlyData.length < 2) {
      setDrillDownHint(hourlyData.length === 0
        ? "No hourly data recorded for this date"
        : "Only the day's closing price is kept for this date");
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
      ? localSeries(props.highlightedCurrency).length > 0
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
      // Default denomination, once per selected currency: PoE2 items worth a
      // Divine or more in Divines (six-digit exalted prices are hard to read),
      // otherwise the most-traded denomination
      const key = `${props.isPoe2}:${name}`;
      if (chartModeSetFor !== key) {
        chartModeSetFor = key;
        const mvCurrency = item.max_volume_currency;
        setChartMode(
          props.isPoe2 && divineValue(item) >= 1 ? 'divine'
            : mvCurrency && mvCurrency !== 'chaos' ? 'highTier' : 'chaos'
        );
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
    const categoryMedian = median(peers.map(i => i.chaos_value));
    return { rank, total: peers.length, category: p.category, vsMedian: categoryMedian > 0 ? p.chaos_value / categoryMedian : null };
  });

  // Value of the checked stack ("Stack Size: 15/20")
  /** Chaos and the second unit (PoE2: Divine first when worth a Divine or more;
      PoE1's second value already is Divines) */
  const PriceValues = (v: { chaos: number; high: number; divine: number }) => (
    <>
      <Show when={props.isPoe2 && v.divine >= 1}>
        <span class="currency-view__detail-value" data-tip={`At ${formatValue(divineChaos())} Chaos per Divine`}>
          {formatDivine(v.divine)}
          <span class="currency-view__detail-value-label"> Divine</span>
        </span>
      </Show>
      <span class="currency-view__detail-value">
        {formatValue(v.chaos)}
        <span class="currency-view__detail-value-label"> Chaos</span>
      </span>
      <span class="currency-view__detail-value">
        {formatValue(v.high)}
        <span class="currency-view__detail-value-label"> {props.highTierName.split(' ')[0]}</span>
      </span>
    </>
  );

  const stackValue = createMemo(() => {
    const item = props.currencyItem;
    const p = selectedPricing();
    const n = item?.stack_size ?? 0;
    if (!item || !p || n <= 1 || p.chaos_value <= 0) return null;
    if (item.type_line.toLowerCase() !== p.name.toLowerCase()) return null;
    return { n, chaos: n * p.chaos_value, high: n * p.high_tier_value, divine: n * divineValue(p) };
  });

  // --- In-game descriptions (icon tooltips) ---
  const [descriptions, setDescriptions] = createSignal<Map<string, ItemDescription>>(new Map());
  let descriptionsGen = 0;
  const loadDescriptions = async (isPoe2: boolean) => {
    const gen = ++descriptionsGen;
    try {
      const table = await invoke<Record<string, ItemDescription>>("get_item_descriptions", { isPoe2 });
      if (gen === descriptionsGen) setDescriptions(new Map(Object.entries(table)));
    } catch (err) {
      console.warn("Item descriptions unavailable:", err);
    }
  };
  createEffect(on(() => props.isPoe2, (isPoe2) => {
    setDescriptions(new Map());
    loadDescriptions(isPoe2);
  }));
  let unlistenDescriptions: (() => void) | undefined;
  let disposed = false;
  onMount(async () => {
    const unlisten = await listen<boolean>("item-descriptions-updated", (e) => {
      if (e.payload === props.isPoe2) loadDescriptions(props.isPoe2);
    });
    if (disposed) unlisten(); else unlistenDescriptions = unlisten;
  });
  onCleanup(() => { disposed = true; unlistenDescriptions?.(); });

  /** What the tooltip shows for a currency: RePoE's text, else the copied item's */
  /** The Ctrl+D-copied item's description lines, when it's the currency shown */
  const copiedDescription = () => {
    const item = props.currencyItem;
    return item && item.type_line === props.highlightedCurrency ? item.description ?? [] : [];
  };
  /** Its info tip: the text, then how to use it */
  const descriptionSections = (): InfoSection[] => {
    const lines = copiedDescription();
    const text = lines.filter((l) => l.category !== "usage").map((l) => l.text).join("\n");
    const use = lines.filter((l) => l.category === "usage").map((l) => l.text).join("\n");
    return [...(text ? [{ text }] : []), ...(use ? [{ title: "Use", text: use }] : [])];
  };

  const tooltipFor = (name: string): { desc: ItemDescription | null; copied: ItemData['description'] | null } | null => {
    const desc = descriptions().get(name) ?? null;
    const item = props.currencyItem;
    const copied = !desc && item && item.type_line === name && item.description?.length ? item.description : null;
    return desc || copied ? { desc, copied } : null;
  };

  // One floating tooltip, positioned next to the hovered / focused icon
  const [tip, setTip] = createSignal<{ name: string; rect: DOMRect } | null>(null);
  let tipRef: HTMLDivElement | undefined;
  const showTip = (name: string, anchor: Element | null | undefined) => {
    if (!anchor || !tooltipFor(name)) { setTip(null); return; }
    setTip({ name, rect: anchor.getBoundingClientRect() });
  };
  const hideTip = () => setTip(null);
  // Keep it inside the window: right of the icon, else left; shifted up near the bottom
  createEffect(() => {
    const t = tip();
    if (!t || !tipRef) return;
    const el = tipRef;
    const gap = 10;
    const w = el.offsetWidth;
    const h = el.offsetHeight;
    let left = t.rect.right + gap;
    if (left + w > window.innerWidth - 4) left = Math.max(4, t.rect.left - w - gap);
    let top = t.rect.top + t.rect.height / 2 - h / 2;
    top = Math.max(4, Math.min(top, window.innerHeight - h - 4));
    el.style.left = `${left}px`;
    el.style.top = `${top}px`;
    el.style.visibility = 'visible';
  });
  // A scroll moves the icon away from the tooltip
  const onScrollHide = () => { if (tip()) hideTip(); if (ctxMenu()) closeCtx(); };

  // A currency price check: show the checked currency even if the search box
  // was filtering it out, and scroll its row into view once rendered
  let tableRef: HTMLDivElement | undefined;
  // Not deferred: the first check may be what mounts this view.
  createEffect(on(() => props.focusSeq, (seq) => {
    if (!seq) return;
    setTab('prices');
    setWatchlistFilter("");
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
    noteGuideEvent("currency.selected");
  };

  return (
    <div class="currency-view" onScroll={onScrollHide}>
      {/* In-game style description, next to the hovered / focused icon */}
      <Show when={tip()}>
        {(t) => {
          const info = () => tooltipFor(t().name);
          return (
            <Portal>
              <div class="currency-tip" id="currency-item-tooltip" role="tooltip" ref={tipRef}>
                <div class="currency-tip__name">{t().name}</div>
                <div class="currency-tip__body">
                  <Show when={info()?.desc}>
                    {(d) => (
                      <>
                        <div class="currency-tip__props">
                          <Show when={d().item_class}>
                            <div class="currency-tip__class">{itemClassLabel(d().item_class)}</div>
                          </Show>
                          <Show when={d().tags.length > 0}>
                            <div class="currency-tip__tags">{d().tags.join(', ')}</div>
                          </Show>
                          <Show when={d().stack_size}>
                            <div class="currency-tip__prop">Stack Size: <span class="currency-tip__value">{d().stack_size}</span></div>
                          </Show>
                          <Show when={d().limit}>
                            <div class="currency-tip__prop">Limit: <span class="currency-tip__value">{d().limit}</span></div>
                          </Show>
                          <Show when={d().required_level}>
                            <div class="currency-tip__prop">Requires: Level <span class="currency-tip__value">{d().required_level}</span></div>
                          </Show>
                        </div>
                        <Show when={d().description.length > 0}>
                          <div class="currency-tip__section">
                            <For each={d().description}>{(line) => <div class="currency-tip__desc">{line}</div>}</For>
                          </div>
                        </Show>
                        <Show when={d().effects.length > 0}>
                          <div class="currency-tip__section">
                            <For each={d().effects}>
                              {(eff) => (
                                <For each={eff.lines}>
                                  {(line, i) => (
                                    <div class="currency-tip__effect">
                                      <Show when={i() === 0}>
                                        <span class="currency-tip__effect-target">{eff.target}: </span>
                                      </Show>
                                      {line}
                                    </div>
                                  )}
                                </For>
                              )}
                            </For>
                          </div>
                        </Show>
                        <Show when={d().directions}>
                          <div class="currency-tip__section currency-tip__directions">{d().directions}</div>
                        </Show>
                      </>
                    )}
                  </Show>
                  <Show when={info()?.copied}>
                    {(lines) => (
                      <div class="currency-tip__section">
                        <For each={lines()}>
                          {(line) => (
                            <div class={`currency-view__desc-line currency-view__desc-line--${line.category}`}>{line.text}</div>
                          )}
                        </For>
                      </div>
                    )}
                  </Show>
                </div>
              </div>
            </Portal>
          );
        }}
      </Show>

      {/* Prices | Alerts | Portfolio */}
      <div class="currency-tabs" data-guide="currency.tabs" role="tablist" aria-label="Currency tools">
        <button role="tab" class="currency-tabs__tab" aria-selected={tab() === 'prices'} classList={{ 'currency-tabs__tab--on': tab() === 'prices' }} onClick={() => pickTab('prices')}>Prices</button>
        <button role="tab" class="currency-tabs__tab" data-guide="currency.tab.alerts" aria-selected={tab() === 'alerts'} classList={{ 'currency-tabs__tab--on': tab() === 'alerts' }} onClick={() => pickTab('alerts')}>
          Alerts
          <Show when={unseenAlertCount() > 0 && tab() !== 'alerts'}>
            <span class="currency-tabs__badge" aria-label={`${unseenAlertCount()} new`}>{unseenAlertCount()}</span>
          </Show>
        </button>
        <button role="tab" class="currency-tabs__tab" data-guide="currency.tab.portfolio" aria-selected={tab() === 'portfolio'} classList={{ 'currency-tabs__tab--on': tab() === 'portfolio' }} onClick={() => pickTab('portfolio')}>Portfolio</button>
      </div>

      <Show when={tab() === 'alerts'}>
        <AlertsPanel isPoe2={props.isPoe2} items={props.allPricingItems}
          onOpenCurrency={(n) => { props.onHighlightCurrency(n); setTab('prices'); }} />
      </Show>
      <Show when={tab() === 'portfolio'}>
        <PortfolioPanel isPoe2={props.isPoe2} league={props.league} items={props.allPricingItems}
          onOpenCurrency={(n) => { props.onHighlightCurrency(n); setTab('prices'); }} />
      </Show>

      {/* The Prices tab stays mounted while hidden (the table is large) */}
      <div class="currency-view__tab" classList={{ 'currency-view__tab--hidden': tab() !== 'prices' }}>
      <Show when={props.allPricingItems.length > 0}>
        <MarketSummary
          items={props.allPricingItems}
          history={props.hourlyPriceHistory}
          isPoe2={props.isPoe2}
          signals={signalMap()}
          watched={watchedNames().names}
          watchedLabel={watchedNames().label}
          lastVisit={lastVisit()}
          onOpen={(n) => props.onHighlightCurrency(n)}
        />
      </Show>

      {/* Section A: Currency Detail Panel */}
      <Show when={props.highlightedCurrency && (selectedPricing() || props.currencyItem)}>
        <div class="currency-view__detail-panel" data-guide="currency.detail">
          {/* Row 1: fold toggle + icon + name + pricing values. Folded, this
              row is the whole panel, so the table below keeps its room (user,
              Dec 6 2026: in a short window the open panel left one row). */}
          <div class="currency-view__detail-header">
            <button
              class="currency-tools__toggle currency-view__detail-toggle"
              aria-expanded={props.detailOpen}
              aria-label={props.detailOpen ? `Fold ${props.highlightedCurrency}'s details` : `Show ${props.highlightedCurrency}'s details`}
              data-tip={props.detailOpen ? "Fold the details (the table gets the room)" : "Show the price history, actions and tools"}
              onClick={() => props.onDetailOpenChange(!props.detailOpen)}
            >
              {props.detailOpen ? '▾' : '▸'}
            </button>
            <Show when={selectedPricing()?.icon}>
              <span
                class="currency-view__detail-icon-wrap"
                tabIndex={tooltipFor(props.highlightedCurrency!) ? 0 : -1}
                aria-label={`${props.highlightedCurrency}: item description`}
                aria-describedby={tip()?.name === props.highlightedCurrency ? "currency-item-tooltip" : undefined}
                onMouseEnter={(e) => showTip(props.highlightedCurrency!, e.currentTarget)}
                onMouseLeave={hideTip}
                onFocus={(e) => showTip(props.highlightedCurrency!, e.currentTarget)}
                onBlur={hideTip}
              >
                <img src={selectedPricing()!.icon!} alt="" class="currency-view__detail-icon" />
              </span>
            </Show>
            {/* The name and, right after it, the copied item's description
                (lore, what it does, how to use it) behind an "i" (user,
                Dec 5 2026: lore took far more room than it's worth). The copy
                doesn't mark lore apart from effect text, so all of it. The
                pair takes the free width, so the "i" stays by the name. */}
            <span class="currency-view__detail-title">
              <span class="currency-view__detail-name">
                {props.highlightedCurrency}
              </span>
              <Show when={copiedDescription().length > 0}>
                <InfoTip label={`${props.highlightedCurrency}: description`} sections={descriptionSections()} />
              </Show>
            </span>
            <Show when={selectedPricing()}>
              <Show when={selectedPricing()!.chaos_value > 0} fallback={
                <span class="currency-view__detail-value-label" style={{ color: "var(--color-text-muted)" }} data-tip={NO_NINJA_DATA_TIP}>No poe.ninja data</span>
              }>
                {/* One unit, and (a checked stack: lifeforce, cards …) the
                    stack's worth right under it, as prominent (user, Dec 5 2026:
                    it was easy to miss in the line under the title) */}
                <div class="currency-view__detail-prices">
                  <div class="currency-view__detail-values">
                    <Show when={stackValue()}>
                      <span class="currency-view__detail-row-label">Each</span>
                    </Show>
                    <PriceValues chaos={selectedPricing()!.chaos_value} high={selectedPricing()!.high_tier_value} divine={divineValue(selectedPricing()!)} />
                  </div>
                  <Show when={stackValue()}>
                    <div class="currency-view__detail-values currency-view__detail-values--stack" data-tip="What the stack you checked is worth">
                      <span class="currency-view__detail-row-label">Stack of {stackValue()!.n.toLocaleString()}</span>
                      <PriceValues chaos={stackValue()!.chaos} high={stackValue()!.high} divine={stackValue()!.divine} />
                    </div>
                  </Show>
                </div>
              </Show>
            </Show>
          </div>

          <Show when={props.detailOpen}>
          {/* Where this currency stands in its category */}
          <Show when={categoryRank()}>
            <div class="currency-view__detail-context">
              <Show when={categoryRank()}>
                <span
                  class="currency-view__detail-rank"
                  data-tip={`Ranked by value among the ${categoryRank()!.total} priced items in ${categoryRank()!.category}. The table below lists them.`}
                >
                  #{categoryRank()!.rank} of {categoryRank()!.total} in {categoryRank()!.category}
                  <Show when={categoryRank()!.vsMedian != null}>
                    {' · '}{formatValue(categoryRank()!.vsMedian!)}× the category median
                  </Show>
                </span>
              </Show>
            </div>
          </Show>

          {/* Market tools for this currency */}
          <Show when={selectedPricing()}>
            <div class="currency-actions" data-guide="currency.actions">
              <button class="market-btn market-btn--small" data-guide="currency.alert-btn" onClick={() => openAlertFor(props.highlightedCurrency!)}
                data-tip={alertsFor(props.isPoe2, props.highlightedCurrency!).map(a => describeAlert(a)).join('\n') || 'Get notified about this currency'}>
                🔔 {alertsFor(props.isPoe2, props.highlightedCurrency!).length > 0 ? `Alerts (${alertsFor(props.isPoe2, props.highlightedCurrency!).length})` : 'Set alert'}
              </button>
              <Show when={alertsFor(props.isPoe2, props.highlightedCurrency!).length > 1}>
                <button class="market-btn market-btn--small" onClick={() => setAlertEditing({ alert: defaultAlert(props.isPoe2, props.highlightedCurrency!), existing: false })}>+ Alert</button>
              </Show>
              <button class="market-btn market-btn--small" onClick={() => setTradeForm({ currency: props.highlightedCurrency!, side: 'buy' })}>Log trade</button>
              <span class="currency-actions__menu" data-guide="currency.watchlist">
                <button class="market-btn market-btn--small" aria-expanded={watchMenu()} onClick={() => setWatchMenu(v => !v)}>
                  ☆ Watchlist{watchlists().filter(w => w.items.includes(props.highlightedCurrency!)).length > 0 ? ` (${watchlists().filter(w => w.items.includes(props.highlightedCurrency!)).length})` : ''} ▾
                </button>
                <Show when={watchMenu()}>
                  <div class="currency-actions__dropdown" data-guide="currency.watchlist-menu" role="menu">
                    <For each={watchlists()}>
                      {(w) => (
                        <label class="market-check" role="menuitemcheckbox" aria-checked={w.items.includes(props.highlightedCurrency!)}>
                          <input type="checkbox" checked={w.items.includes(props.highlightedCurrency!)}
                            onChange={() => toggleInWatchlist(w.id, props.highlightedCurrency!)} />
                          {w.name}
                        </label>
                      )}
                    </For>
                    <div class="currency-actions__new">
                      <input
                        value={newListName()}
                        maxLength={60}
                        placeholder="New watchlist, e.g. My flips"
                        aria-label="New watchlist name"
                        onInput={(e) => setNewListName(e.currentTarget.value)}
                        onKeyDown={(e) => { if (e.key === 'Enter') newWatchlistWith(props.highlightedCurrency!); if (e.key === 'Escape') setWatchMenu(false); }}
                      />
                      <button class="market-btn market-btn--small" disabled={!newListName().trim()}
                        onClick={() => newWatchlistWith(props.highlightedCurrency!)}>Add</button>
                    </div>
                  </div>
                </Show>
              </span>
              <button class="market-btn market-btn--small" aria-pressed={comparePicking() || compareWith().length > 0}
                disabled={compareWith().length >= 2}
                onClick={() => setComparePicking(v => !v)}
                title="Overlay up to two other currencies on the chart, as % change">
                ⇄ Compare
              </button>
              <Show when={comparePicking()}>
                <span class="currency-actions__picker">
                  <CurrencyAutocomplete
                    value=""
                    items={props.allPricingItems.filter(i => i.name !== props.highlightedCurrency && !compareWith().includes(i.name))}
                    placeholder="Compare with…"
                    onChange={(n) => { setCompareWith(c => [...c, n].slice(0, 2)); setComparePicking(false); }}
                  />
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
                    data-tip={`~${formatVolume(unitVolume(selectedPricing()!.volume!, selectedPricing()!.chaos_value))} units/hr (${formatVolume(selectedPricing()!.volume!)} chaos-equivalent/hr)`}>
                    Vol: {formatVolume(unitVolume(selectedPricing()!.volume!, selectedPricing()!.chaos_value))}/hr
                  </span>
                </Show>
                <Show when={selectedPricing()?.max_volume_currency != null}>
                  <span class="currency-view__detail-traded-via"
                    data-tip={`Most trades for this currency use ${capitalize(selectedPricing()!.max_volume_currency!)} as the exchange denomination`}>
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
            <div class="currency-view__history-controls" data-guide="currency.chart-controls">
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
                      data-tip={defaultHistoryRange() === range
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
              <For each={denominations()}>
                {(d) => (
                  <button
                    class="currency-view__range-btn"
                    classList={{ 'currency-view__range-btn--active': chartMode() === d.mode }}
                    aria-pressed={chartMode() === d.mode}
                    onClick={() => { setChartMode(d.mode); setDrillDownDate(null); }}
                    data-tip={d.mode === 'divine'
                      ? "Prices in Divine Orbs, converted at the Divine Orb's Chaos price at each moment"
                      : `Prices in ${d.label} Orbs`}
                  >
                    {d.label}
                  </button>
                )}
              </For>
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
                    : `No ${modeInfo(chartMode()).label} history available.`}
              </div>
            }>
              <Show when={compareWith().length > 0} fallback={
                <HistoryChart
                  data={getMergedChartData()}
                  showLocalTime={historyRange() === 'today' || drillDownDate() != null}
                  onDataPointClick={drillDownDate() == null && historyRange() !== 'today' ? handleChartClick : undefined}
                  chaosPrice={selectedPricing()?.chaos_value}
                  unit={modeInfo(chartMode()).short}
                />
              }>
                <div class="compare-chips">
                  <span class="market-hint">% change since the start of the range:</span>
                  <For each={compareWith()}>
                    {(n) => (
                      <span class="compare-chip">
                        {n}
                        <button class="compare-chip__x" aria-label={`Stop comparing ${n}`} onClick={() => setCompareWith(c => c.filter(x => x !== n))}>×</button>
                      </span>
                    )}
                  </For>
                </div>
                <CompareChart
                  names={[props.highlightedCurrency!, ...compareWith()]}
                  items={props.allPricingItems}
                  isPoe2={props.isPoe2}
                  league={props.league}
                  range={historyRange()}
                  pairId={chartMode() === 'chaos' ? 'chaos' : chartMode() === 'divine' ? 'divine' : highTierPairId()}
                  recentHistory={props.hourlyPriceHistory}
                />
              </Show>
            </Show>
          </Show>
          <Show when={!isLoadingHistory() && !historyError() && !hasChartData() &&
            selectedPricing() && !selectedPricing()!.details_id}>
            <div class="currency-view__history-unavailable">
              History not available for this currency.
            </div>
          </Show>

          <Show when={selectedPricing() && selectedPricing()!.chaos_value > 0}>
            <div class="currency-tools" data-guide="currency.tools">
              <button class="currency-tools__toggle" aria-expanded={showFlip()} onClick={() => { if (!showFlip()) noteGuideEvent("currency.flip"); setShowFlip(v => !v); }}>
                {showFlip() ? '\u25be' : '\u25b8'} Flip calculator
              </button>
              <Show when={showFlip()}>
                <FlipCalculator item={selectedPricing()!} items={props.allPricingItems} isPoe2={props.isPoe2}
                  signal={signalMap().get(selectedPricing()!.name)} />
              </Show>
              <Show when={(historyData()?.latest_rates?.length ?? 0) > 0}>
                <button class="currency-tools__toggle" aria-expanded={showRates()} onClick={() => setShowRates(v => !v)}>
                  {showRates() ? '\u25be' : '\u25b8'} Rates by currency (cross-rate check)
                </button>
                <Show when={showRates()}>
                  <PairRates rates={historyData()!.latest_rates!} item={selectedPricing()!} items={props.allPricingItems} isPoe2={props.isPoe2} />
                </Show>
              </Show>
            </div>
          </Show>
          </Show>

        </div>
      </Show>

      {/* Section B: Pricing Table */}
      <div class="currency-view__pricing">
        <div class="currency-view__pricing-header" data-guide="currency.toolbar">
          <input
            class="currency-view__search-input"
            type="text"
            placeholder="Search currencies..."
            aria-label="Search currencies"
            value={currencySearch()}
            onInput={(e) => setCurrencySearch(e.currentTarget.value)}
          />
          <select
            class="currency-view__category-select"
            data-guide="currency.category"
            aria-label="Currency category"
            value={props.selectedCategory}
            on:change={(e) => props.onCategoryChange((e.currentTarget as HTMLSelectElement).value)}
          >
            <For each={props.pricingCategories}>
              {(cat) => <option value={cat} selected={cat === props.selectedCategory}>{cat}</option>}
            </For>
          </select>
          <Show when={watchlists().length > 0}>
            <select
              class="currency-view__category-select"
              aria-label="Watchlist"
              onChange={(e) => setWatchlistFilter(e.currentTarget.value)}
            >
              <option value="" selected={watchlistFilter() === ""}>All currencies</option>
              <For each={watchlists()}>
                {(w) => <option value={w.id} selected={watchlistFilter() === w.id}>☆ {w.name} ({w.items.length})</option>}
              </For>
            </select>
          </Show>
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
          <div
            class="currency-view__pricing-table"
            data-guide="currency.table"
            classList={{ 'currency-view__pricing-table--divine': props.isPoe2 }}
            ref={tableRef}
            onScroll={onScrollHide}
          >
            <div class="currency-view__pricing-row currency-view__pricing-row--header">
              <span class="currency-view__pcol--fav" data-tip={"Click the star on any row to pin it to the top.\nFavorites are remembered between sessions."}>&starf;</span>
              <span class="currency-view__pcol--icon"></span>
              <span
                class="currency-view__pcol--name currency-view__pcol--sortable"
                onClick={() => toggleSort('name')}
                {...pressable(() => toggleSort('name'))}
                data-tip={"Currency name.\nClick to sort alphabetically."}
              >
                Name<Show when={sortArrow('name')}><span class="currency-view__sort-arrow currency-view__sort-arrow--active">{sortArrow('name')}</span></Show>
              </span>
              <span
                class="currency-view__pcol--value currency-view__pcol--sortable"
                onClick={() => toggleSort('chaos')}
                {...pressable(() => toggleSort('chaos'))}
                data-tip={"Current value in Chaos Orbs from poe.ninja.\nClick to sort by chaos value."}
              >
                Chaos<Show when={sortArrow('chaos')}><span class="currency-view__sort-arrow currency-view__sort-arrow--active">{sortArrow('chaos')}</span></Show>
              </span>
              <span
                class="currency-view__pcol--value currency-view__pcol--sortable"
                onClick={() => toggleSort('highTier')}
                {...pressable(() => toggleSort('highTier'))}
                data-tip={`Current value in ${props.highTierName}s from poe.ninja.\nClick to sort by ${props.highTierName.split(' ')[0].toLowerCase()} value.`}
              >
                {props.highTierName.split(' ')[0]}<Show when={sortArrow('highTier')}><span class="currency-view__sort-arrow currency-view__sort-arrow--active">{sortArrow('highTier')}</span></Show>
              </span>
              <Show when={props.isPoe2}>
                <span
                  class="currency-view__pcol--value currency-view__pcol--sortable"
                  onClick={() => toggleSort('divine')}
                  {...pressable(() => toggleSort('divine'))}
                  data-tip={`Current value in Divine Orbs (at ${formatValue(divineChaos())} Chaos per Divine).\nClick to sort by value.`}
                >
                  Divine<Show when={sortArrow('divine')}><span class="currency-view__sort-arrow currency-view__sort-arrow--active">{sortArrow('divine')}</span></Show>
                </span>
              </Show>
              <span
                class="currency-view__pcol--volume currency-view__pcol--sortable"
                onClick={() => toggleSort('volume')}
                {...pressable(() => toggleSort('volume'))}
                data-tip={sortColumn() === 'volume'
                  ? "Sorting by chaos-equivalent volume.\nClick to switch to unit volume."
                  : "Estimated units traded per hour.\nClick to sort. Cycles between unit and chaos-equivalent volume."}
              >
                Vol{sortColumn() === 'volume' ? '(c)' : ''}<Show when={sortArrow('volume')}><span class="currency-view__sort-arrow currency-view__sort-arrow--active">{sortArrow('volume')}</span></Show>
              </span>
              <span
                class="currency-view__pcol--change currency-view__pcol--sortable"
                onClick={() => toggleSort('change24h')}
                {...pressable(() => toggleSort('change24h'))}
                data-tip={"24-hour price change computed from Agora's hourly snapshots.\nGreen = price increased, Red = price decreased.\nRequires 24h of collected data to show values.\nClick to sort by 24h change."}
              >
                24h<Show when={sortArrow('change24h')}><span class="currency-view__sort-arrow currency-view__sort-arrow--active">{sortArrow('change24h')}</span></Show>
              </span>
              <span
                class="currency-view__pcol--change currency-view__pcol--sortable"
                onClick={() => toggleSort('change')}
                {...pressable(() => toggleSort('change'))}
                data-tip={"7-day price change percentage from poe.ninja.\nGreen = price increased, Red = price decreased.\nClick to sort by 7-day change."}
              >
                7d<Show when={sortArrow('change')}><span class="currency-view__sort-arrow currency-view__sort-arrow--active">{sortArrow('change')}</span></Show>
              </span>
              <span
                class="currency-view__pcol--signal currency-view__pcol--sortable"
                data-guide="currency.signal"
                onClick={() => toggleSort('signal')}
                {...pressable(() => toggleSort('signal'))}
                data-tip={"Price vs. its 7-day median (poe.ninja; Agora's 48h record when there's no sparkline).\nGreen = below average (buy opportunity).\nAmber = above average (sell opportunity).\n↗ / ↘ = the 7-day trend. Muted = thin market (under 1 traded per hour).\nWeakened for low-volume items. Hover a value for its reading."}
              >
                Signal<Show when={sortArrow('signal')}><span class="currency-view__sort-arrow currency-view__sort-arrow--active">{sortArrow('signal')}</span></Show>
              </span>
            </div>
            <For each={sortedPricingItems()}>
              {(item: PricingItem) => {
                const signal = () => signalMap().get(item.name);
                const change24h = () => change24hMap().get(item.name);
                return (
                  <div
                    class="currency-view__pricing-row"
                    data-guide="currency.row"
                    classList={{
                      'currency-view__pricing-row--highlighted': props.highlightedCurrency === item.name,
                      'currency-view__pricing-row--signal-buy-strong': signal()?.direction === 'buy' && signal()?.strength === 'strong',
                      'currency-view__pricing-row--signal-buy-moderate': signal()?.direction === 'buy' && signal()?.strength === 'moderate',
                      'currency-view__pricing-row--signal-sell-strong': signal()?.direction === 'sell' && signal()?.strength === 'strong',
                      'currency-view__pricing-row--signal-sell-moderate': signal()?.direction === 'sell' && signal()?.strength === 'moderate',
                    }}
                    onClick={() => handlePricingRowClick(item)}
                    {...pressable(() => handlePricingRowClick(item))}
                    onFocus={(e) => {
                      // Keyboard focus shows the icon's tooltip (not a mouse click's focus)
                      if (e.currentTarget.matches(':focus-visible')) {
                        showTip(item.name, e.currentTarget.querySelector('.currency-view__pcol--icon'));
                      }
                    }}
                    onBlur={hideTip}
                    onContextMenu={(e) => openCtxMenu(e, item.name)}
                    aria-describedby={tip()?.name === item.name ? "currency-item-tooltip" : undefined}
                  >
                    <span
                      class="currency-view__pcol--fav"
                      classList={{ 'currency-view__pcol--fav--active': props.currencyFavorites.has(item.name) }}
                      onClick={(e) => { e.stopPropagation(); props.onToggleFavorite(item.name); }}
                      {...pressable(() => props.onToggleFavorite(item.name))}
                      aria-pressed={props.currencyFavorites.has(item.name)}
                      aria-label={`Favorite ${item.name}`}
                      data-tip={props.currencyFavorites.has(item.name) ? "Remove from favorites" : "Add to favorites"}
                    >
                      &starf;
                    </span>
                    <span
                      class="currency-view__pcol--icon"
                      onMouseEnter={(e) => showTip(item.name, e.currentTarget)}
                      onMouseLeave={hideTip}
                    >
                      <Show when={item.icon} fallback={<span class="currency-view__icon-placeholder">?</span>}>
                        <img src={item.icon!} alt="" class="currency-view__currency-icon" loading="lazy" />
                      </Show>
                    </span>
                    <span class="currency-view__pcol--name">
                      {item.name}
                      <Show when={alertsFor(props.isPoe2, item.name).some(a => a.enabled)}>
                        <span class="currency-view__bell" data-tip={alertsFor(props.isPoe2, item.name).filter(a => a.enabled).map(a => describeAlert(a)).join('\n')} aria-label="Has a price alert"> 🔔</span>
                      </Show>
                    </span>
                    {/* No poe.ninja price: one note across the value columns instead
                        of a row of dashes that looked like missing data (user,
                        Dec 3 2026). Prices come from poe.ninja only, on purpose. */}
                    <Show when={item.chaos_value > 0} fallback={
                      <span class="currency-view__pcol--no-data" data-tip={NO_NINJA_DATA_TIP}>No poe.ninja data</span>
                    }>
                    <span class="currency-view__pcol--value">{formatValue(item.chaos_value)}</span>
                    <span class="currency-view__pcol--value">{item.high_tier_value > 0 ? formatValue(item.high_tier_value) : '\u2014'}</span>
                    <Show when={props.isPoe2}>
                      <span class="currency-view__pcol--value currency-view__pcol--divine">{formatDivine(divineValue(item))}</span>
                    </Show>
                    <span class="currency-view__pcol--volume" data-tip={volumeTooltip(item)}>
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
                      data-tip={item.change_7d != null ? `7d: ${formatChange(item.change_7d)}` : '7-day trend'}
                    >
                      {(() => {
                        const sparkData = item.sparkline_data ?? computeSyntheticSparkline(item.name, props.hourlyPriceHistory);
                        const hasSpark = !!sparkData && sparkData.filter(v => v != null).length >= 2;
                        return (
                          <>
                            {hasSpark && <Sparkline data={sparkData!} positive={(item.change_7d ?? 0) >= 0} />}
                            <span class="currency-view__change-7d">
                              {item.change_7d != null ? formatChange(item.change_7d) : '\u2014'}
                            </span>
                          </>
                        );
                      })()}
                    </span>
                    <span
                      class="currency-view__pcol--signal"
                      classList={{
                        'currency-view__signal--buy': signal()?.direction === 'buy',
                        'currency-view__signal--sell': signal()?.direction === 'sell',
                        'currency-view__signal--thin': !!signal()?.thin && signal()!.strength !== 'none',
                        'currency-view__signal--noisy': !!signal()?.erratic,
                      }}
                      data-tip={signal() ? signalTooltip(signal()!, item.chaos_value) : ''}
                    >
                      {signal()?.erratic ? 'noisy'
                        : signal() && signal()!.strength !== 'none'
                        ? `${formatDeviation(signal()!.pctDeviation)}${signal()!.trend ? ` ${TREND_ARROW[signal()!.trend!]}` : ''}`
                        : '\u2014'}
                    </span>
                    </Show>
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
            <button class="currency-view__swap-btn" onClick={props.onSwapCurrencies} aria-label="Swap currencies" data-tip="Swap currencies">{'\u21c4'}</button>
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

      <Show when={ctxMenu()}>
        {(m) => (
          <Portal>
            <div class="currency-ctx" role="menu" aria-label={`${m().name} actions`} ref={ctxRef}
              style={{ left: `${m().x}px`, top: `${m().y}px` }}>
              <div class="currency-ctx__title">{m().name}</div>
              <button role="menuitem" onClick={() => { const n = m().name; closeCtx(); openAlertFor(n); }}>🔔 Set price alert…</button>
              <button role="menuitem" onClick={() => { const n = m().name; closeCtx(); setTradeForm({ currency: n, side: 'buy' }); }}>Log a trade…</button>
              <Show when={props.highlightedCurrency && props.highlightedCurrency !== m().name && compareWith().length < 2 && !compareWith().includes(m().name)}>
                <button role="menuitem" onClick={() => { const n = m().name; closeCtx(); setCompareWith(c => [...c, n].slice(0, 2)); }}>
                  ⇄ Compare with {props.highlightedCurrency}
                </button>
              </Show>
              <For each={watchlists()}>
                {(w) => (
                  <button role="menuitem" onClick={() => { const n = m().name; closeCtx(); toggleInWatchlist(w.id, n); }}>
                    {w.items.includes(m().name) ? `☆ Remove from ${w.name}` : `☆ Add to ${w.name}`}
                  </button>
                )}
              </For>
            </div>
          </Portal>
        )}
      </Show>

      <Show when={alertEditing()}>
        {(ed) => <AlertEditor alert={ed().alert} existing={ed().existing} items={props.allPricingItems} onClose={() => setAlertEditing(null)} />}
      </Show>
      <Show when={tradeForm()}>
        {(tf) => <TradeForm isPoe2={props.isPoe2} league={props.league} items={props.allPricingItems}
          currency={tf().currency} side={tf().side} onClose={() => setTradeForm(null)} />}
      </Show>
    </div>
  );
}
