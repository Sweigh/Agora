/**
 * CurrencyView - Currency detail panel, pricing table, and converter
 *
 * Three sections:
 * A. Detail Panel (shown when a currency is selected) - history chart + pricing
 * B. Currency Pricing Table - all currency values from poe.ninja
 * C. Currency Converter - convert between currencies
 */

import { Show, For, createSignal, onMount, createEffect, onCleanup } from "solid-js";
import { invoke } from "@tauri-apps/api/core";
import { createChart, LineSeries, type IChartApi } from "lightweight-charts";
import type { ItemData, PricingItem, CurrencyHistoryPoint, CurrencyHistoryResponse } from "../../types";

// Value formatting helpers (ported from C# CurrencyRateViewModel)
function formatValue(value: number): string {
  if (value >= 1000) return value.toLocaleString('en', { maximumFractionDigits: 0 });
  if (value >= 1) return value.toFixed(1);
  if (value >= 0.01) return value.toFixed(2);
  if (value >= 0.001) return value.toFixed(3);
  if (value > 0) return value.toFixed(4);
  return "0";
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

// Known permanent leagues (no meaningful "Day 1")
const PERMANENT_LEAGUES = ['Standard', 'Hardcore', 'Ruthless', 'Hardcore Ruthless',
  'SSF Standard', 'SSF Hardcore'];

// --- History Chart Component ---

interface HistoryChartProps {
  data: CurrencyHistoryPoint[];
  showLeagueDays: boolean;
  leagueMaxDaysAgo: number; // Total league length from unfiltered data (for correct day labels)
}

function HistoryChart(props: HistoryChartProps) {
  let containerRef!: HTMLDivElement;
  let chartInstance: IChartApi | null = null;

  const dateFromDaysAgo = (daysAgo: number): string => {
    const d = new Date();
    d.setDate(d.getDate() - daysAgo);
    return d.toISOString().slice(0, 10);
  };

  const buildChart = () => {
    const sorted = [...props.data].sort((a, b) => b.daysAgo - a.daysAgo);
    if (sorted.length === 0) return;

    if (chartInstance) { chartInstance.remove(); chartInstance = null; }

    // Use the full league length (not filtered data) so day labels stay correct when filtering
    const leagueStartMs = Date.now() - (props.leagueMaxDaysAgo * 86400000);

    const chart = createChart(containerRef, {
      autoSize: true,
      width: containerRef.clientWidth || 300,
      height: 180,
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
        timeVisible: false,
        tickMarkFormatter: props.showLeagueDays
          ? (time: any) => {
              let dateMs: number;
              if (typeof time === 'object' && 'year' in time) {
                dateMs = new Date(time.year, time.month - 1, time.day).getTime();
              } else if (typeof time === 'string') {
                dateMs = new Date(time + 'T00:00:00').getTime();
              } else {
                dateMs = time * 1000;
              }
              const dayNum = Math.round((dateMs - leagueStartMs) / 86400000) + 1;
              return `D${dayNum}`;
            }
          : undefined,
      },
      rightPriceScale: {
        borderColor: '#333',
      },
      crosshair: {
        horzLine: { color: '#555', style: 3 },
        vertLine: { color: '#555', style: 3 },
      },
    });

    const series = chart.addSeries(LineSeries, {
      color: '#af6025',
      lineWidth: 2,
      priceFormat: {
        type: 'price',
        precision: 2,
        minMove: 0.01,
      },
    });

    series.setData(
      sorted.map(p => ({
        time: dateFromDaysAgo(p.daysAgo),
        value: p.value,
      }))
    );

    chart.timeScale().fitContent();

    chartInstance = chart;
  };

  onMount(buildChart);

  createEffect((prev: string | undefined) => {
    const key = `${props.data.length}-${props.data[0]?.value ?? 0}`;
    if (prev !== undefined && prev !== key) buildChart();
    return key;
  });

  onCleanup(() => {
    if (chartInstance) { chartInstance.remove(); chartInstance = null; }
  });

  return <div class="currency-view__history-chart" ref={containerRef} />;
}

interface CurrencyViewProps {
  // Item lookup (from CTRL+D)
  currencyItem: ItemData | null;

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

  // Converter
  converterAmount: number;
  converterFrom: string;
  converterTo: string;
  converterResult: number | null;
  onConverterAmountChange: (amount: number) => void;
  onConverterFromChange: (currency: string) => void;
  onConverterToChange: (currency: string) => void;
  onConvert: () => void;
  onSwapCurrencies: () => void;

  isPoe2: boolean;
  league: string;
}

export function CurrencyView(props: CurrencyViewProps) {
  const [showConverter, setShowConverter] = createSignal(false);
  const [pricingLoaded, setPricingLoaded] = createSignal(false);
  const [refreshCooldown, setRefreshCooldown] = createSignal(0);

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
  onMount(() => {
    if (props.pricingItems.length === 0 && !props.isPricingLoading && !pricingLoaded()) {
      props.onFetchPricing();
      setPricingLoaded(true);
    }
  });

  createEffect(() => {
    if (props.pricingItems.length === 0 && !props.isPricingLoading && !pricingLoaded()) {
      props.onFetchPricing();
      setPricingLoaded(true);
    }
  });

  const handleRefresh = () => {
    props.onRefreshPricing();
    startCooldown();
  };

  // Detail panel history chart state
  const [historyData, setHistoryData] = createSignal<CurrencyHistoryResponse | null>(null);
  const [isLoadingHistory, setIsLoadingHistory] = createSignal(false);
  const [historyError, setHistoryError] = createSignal<string | null>(null);
  const [chartMode, setChartMode] = createSignal<'chaos' | 'highTier'>('chaos');
  const [historyRange, setHistoryRange] = createSignal<'7d' | '14d' | '30d' | 'all'>('all');

  // Track which currency we last fetched history for (to avoid redundant fetches)
  let lastHistoryFetch = "";

  // Fetch history for the selected currency
  const fetchHistory = async (item: PricingItem) => {
    if (!item.ninja_api_type || !item.details_id) return;

    const fetchKey = `${item.name}:${props.league}`;
    if (fetchKey === lastHistoryFetch) return;
    lastHistoryFetch = fetchKey;

    setHistoryData(null);
    setHistoryError(null);
    setIsLoadingHistory(true);

    try {
      const data = await invoke<CurrencyHistoryResponse>("fetch_currency_history", {
        league: props.league,
        apiType: item.ninja_api_type,
        detailsId: item.details_id,
      });
      setHistoryData(data);
      setHistoryError(null);
    } catch (err) {
      setHistoryError(String(err));
    } finally {
      setIsLoadingHistory(false);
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

  // Filter history points by the selected time range
  const getFilteredHistory = (): CurrencyHistoryPoint[] => {
    const points = getActiveHistory();
    const range = historyRange();
    if (range === 'all') return points;
    const maxDays = range === '7d' ? 7 : range === '14d' ? 14 : 30;
    return points.filter(p => p.daysAgo <= maxDays);
  };

  // Calculate % change across the selected time range
  const periodChange = (): number | null => {
    const points = getFilteredHistory();
    if (points.length < 2) return null;

    const sorted = [...points].sort((a, b) => a.daysAgo - b.daysAgo);
    const oldest = sorted[sorted.length - 1].value;
    const newest = sorted[0].value;
    if (oldest === 0) return null;
    return ((newest - oldest) / oldest) * 100;
  };

  // Auto-fetch history when highlighted currency changes
  createEffect(() => {
    const name = props.highlightedCurrency;
    if (!name) return;
    setHistoryRange('all'); // Reset range for new currency
    // Look up in allPricingItems (unfiltered) so it works even if category filter hides the item
    const item = props.allPricingItems.find(i => i.name === name);
    if (item) fetchHistory(item);
  });

  // Derive the selected PricingItem for the detail panel
  const selectedPricing = () => {
    const name = props.highlightedCurrency;
    if (!name) return null;
    return props.allPricingItems.find(i => i.name === name) || null;
  };

  // Handle row click in pricing table
  const handlePricingRowClick = (item: PricingItem) => {
    props.onHighlightCurrency(item.name);
    props.onConverterFromChange(item.name);
    props.onConvert();
  };

  return (
    <div class="currency-view">
      {/* Section A: Currency Detail Panel */}
      <Show when={props.highlightedCurrency && (selectedPricing() || props.currencyItem)}>
        <div class="currency-view__detail-panel">
          {/* Header: icon + name + pricing values */}
          <div class="currency-view__detail-header">
            <Show when={selectedPricing()?.icon}>
              <img src={selectedPricing()!.icon!} alt="" class="currency-view__detail-icon" />
            </Show>
            <span class="currency-view__detail-name">
              {props.highlightedCurrency}
            </span>
            <Show when={selectedPricing()}>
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
          </div>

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
          <Show when={historyData() && historyData()!.pairs.length > 0}>
            <div class="currency-view__history-controls">
              <For each={(['7d', '14d', '30d', 'all'] as const)}>
                {(range) => (
                  <button
                    class="currency-view__range-btn"
                    classList={{ 'currency-view__range-btn--active': historyRange() === range }}
                    onClick={() => setHistoryRange(range)}
                  >
                    {range === 'all' ? 'All' : range}
                  </button>
                )}
              </For>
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
                onClick={() => setChartMode('chaos')}
              >
                Chaos
              </button>
              <button
                class="currency-view__range-btn"
                classList={{ 'currency-view__range-btn--active': chartMode() === 'highTier' }}
                onClick={() => setChartMode('highTier')}
              >
                {props.highTierName.split(' ')[0]}
              </button>
            </div>
            <Show when={getActiveHistory().length > 0} fallback={
              <div class="currency-view__history-unavailable">
                No {chartMode() === 'chaos' ? 'Chaos' : props.highTierName.split(' ')[0]} history available.
              </div>
            }>
              <HistoryChart
                data={getFilteredHistory()}
                showLeagueDays={!PERMANENT_LEAGUES.includes(props.league)}
                leagueMaxDaysAgo={Math.max(...getActiveHistory().map(p => p.daysAgo), 0)}
              />
            </Show>
          </Show>
          <Show when={!isLoadingHistory() && !historyError() && (!historyData() || historyData()!.pairs.length === 0) &&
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
          <select
            class="currency-view__category-select"
            value={props.selectedCategory}
            onChange={(e) => props.onCategoryChange(e.currentTarget.value)}
          >
            <For each={props.pricingCategories}>
              {(cat) => <option value={cat}>{cat}</option>}
            </For>
          </select>
          <Show when={props.pricingDataSource}>
            <span class="currency-view__data-source">{props.pricingDataSource}</span>
          </Show>
          <span class="currency-view__data-info">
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
          <div class="currency-view__pricing-table">
            <div class="currency-view__pricing-row currency-view__pricing-row--header">
              <span class="currency-view__pcol--icon"></span>
              <span class="currency-view__pcol--name">Name</span>
              <span class="currency-view__pcol--value">Chaos</span>
              <span class="currency-view__pcol--value">{props.highTierName.split(' ')[0]}</span>
              <span class="currency-view__pcol--change">7d</span>
            </div>
            <For each={props.pricingItems}>
              {(item: PricingItem) => (
                <div
                  class="currency-view__pricing-row"
                  classList={{
                    'currency-view__pricing-row--highlighted': props.highlightedCurrency === item.name,
                  }}
                  onClick={() => handlePricingRowClick(item)}
                >
                  <span class="currency-view__pcol--icon">
                    <Show when={item.icon} fallback={<span class="currency-view__icon-placeholder">?</span>}>
                      <img src={item.icon!} alt="" class="currency-view__currency-icon" loading="lazy" />
                    </Show>
                  </span>
                  <span class="currency-view__pcol--name">{item.name}</span>
                  <span class="currency-view__pcol--value">{formatValue(item.chaos_value)}</span>
                  <span class="currency-view__pcol--value">{formatValue(item.high_tier_value)}</span>
                  <span
                    class="currency-view__pcol--change"
                    classList={{
                      'currency-view__change--positive': (item.change_7d ?? 0) > 0,
                      'currency-view__change--negative': (item.change_7d ?? 0) < 0,
                    }}
                  >
                    {item.change_7d != null ? formatChange(item.change_7d) : '\u2014'}
                  </span>
                </div>
              )}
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
              value={props.converterAmount}
              onInput={(e) => props.onConverterAmountChange(parseFloat(e.currentTarget.value) || 0)}
              min="0"
              step="1"
            />
            <input
              type="text"
              class="currency-view__converter-currency"
              value={props.converterFrom}
              onInput={(e) => props.onConverterFromChange(e.currentTarget.value)}
              placeholder="From currency"
            />
            <button class="currency-view__swap-btn" onClick={props.onSwapCurrencies}>\u21c4</button>
            <input
              type="text"
              class="currency-view__converter-currency"
              value={props.converterTo}
              onInput={(e) => props.onConverterToChange(e.currentTarget.value)}
              placeholder="To currency"
            />
            <button class="currency-view__convert-btn" onClick={props.onConvert}>
              Convert
            </button>
          </div>
          <Show when={props.converterResult != null}>
            <div class="currency-view__converter-result">
              = {formatValue(props.converterResult!)} {props.converterTo}
            </div>
          </Show>
          <Show when={props.converterResult === null && props.converterFrom && props.converterTo}>
            <div class="currency-view__converter-result currency-view__converter-result--empty">
              Enter amount and click Convert
            </div>
          </Show>
        </Show>
      </div>
    </div>
  );
}
