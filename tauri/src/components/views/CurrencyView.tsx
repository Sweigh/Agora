/**
 * CurrencyView - Currency exchange lookup, pricing table, and converter
 *
 * Three sections:
 * A. Item Lookup (shown when CTRL+D on a currency) - exchange listings
 * B. Currency Pricing Table - all currency values from poe.ninja
 * C. Currency Converter - convert between currencies
 */

import { Show, For, createSignal, onMount, createEffect, onCleanup } from "solid-js";
import { invoke } from "@tauri-apps/api/core";
import { createChart, LineSeries, type IChartApi } from "lightweight-charts";
import type { ItemData, ExchangeResult, ExchangeListing, PricingItem, CurrencyHistoryPoint } from "../../types";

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

function formatTimeAgo(isoDate: string): string {
  if (!isoDate) return "";
  const elapsed = Date.now() - new Date(isoDate).getTime();
  const minutes = Math.floor(elapsed / 60000);
  if (minutes < 1) return "just now";
  if (minutes < 60) return `${minutes}m ago`;
  const hours = Math.floor(minutes / 60);
  if (hours < 24) return `${hours}h ago`;
  return new Date(isoDate).toLocaleDateString();
}

function formatLocalTime(isoDate: string): string {
  if (!isoDate) return "";
  const d = new Date(isoDate);
  if (isNaN(d.getTime())) return "";
  return d.toLocaleTimeString([], { hour: '2-digit', minute: '2-digit', timeZoneName: 'short' });
}

function statusDot(status: string): string {
  switch (status) {
    case "online": return "status-online";
    case "afk": return "status-afk";
    default: return "status-offline";
  }
}

// --- Inline History Chart Component ---
// Extracted to its own component so that `onMount` guarantees the DOM container
// is inserted and laid out before lightweight-charts measures it.

interface HistoryChartProps {
  data: CurrencyHistoryPoint[];
  range: number;
  chaosPerHighTier: number; // chaos value of 1 Divine/Exalted for conversion
  mode: 'chaos' | 'highTier';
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
    const filtered = props.data
      .filter(p => p.daysAgo <= props.range)
      .sort((a, b) => b.daysAgo - a.daysAgo);
    if (filtered.length === 0) return;

    if (chartInstance) { chartInstance.remove(); chartInstance = null; }

    const divisor = props.mode === 'highTier' && props.chaosPerHighTier > 0
      ? props.chaosPerHighTier : 1;

    const chart = createChart(containerRef, {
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
      filtered.map(p => ({
        time: dateFromDaysAgo(p.daysAgo),
        value: p.value / divisor,
      }))
    );

    chart.timeScale().fitContent();
    chartInstance = chart;
  };

  onMount(buildChart);

  // Rebuild when range or mode changes (skip initial run handled by onMount)
  createEffect((prev: string | undefined) => {
    const key = `${props.range}-${props.mode}`;
    if (prev !== undefined && prev !== key) buildChart();
    return key;
  });

  onCleanup(() => {
    if (chartInstance) { chartInstance.remove(); chartInstance = null; }
  });

  return <div class="currency-view__history-chart" ref={containerRef} />;
}

interface CurrencyViewProps {
  // Item lookup
  currencyItem: ItemData | null;
  exchangeResults: ExchangeResult | null;
  isExchangeSearching: boolean;
  exchangeError: string | null;
  haveCurrency: string;
  onHaveCurrencyChange: (tag: string) => void;
  onSearchExchange: () => void;

  // Pricing table
  pricingItems: PricingItem[];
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

  // Cooldown ticker — counts down 1s at a time after refresh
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

  // Re-fetch when view opens and data is stale
  createEffect(() => {
    if (props.pricingItems.length === 0 && !props.isPricingLoading && !pricingLoaded()) {
      props.onFetchPricing();
      setPricingLoaded(true);
    }
  });

  // Handle refresh with cooldown
  const handleRefresh = () => {
    props.onRefreshPricing();
    startCooldown();
  };

  // History chart state
  const [expandedCurrency, setExpandedCurrency] = createSignal<string | null>(null);
  const [historyData, setHistoryData] = createSignal<CurrencyHistoryPoint[]>([]);
  const [isLoadingHistory, setIsLoadingHistory] = createSignal(false);
  const [historyError, setHistoryError] = createSignal<string | null>(null);
  const [historyRange, setHistoryRange] = createSignal<number>(30); // days to show
  const [chartMode, setChartMode] = createSignal<'chaos' | 'highTier'>('chaos');

  // Toggle history chart for a pricing row
  const handleToggleHistory = async (item: PricingItem, e: MouseEvent) => {
    e.stopPropagation(); // Don't trigger row click

    if (expandedCurrency() === item.name) {
      // Collapse
      setExpandedCurrency(null);
      setHistoryData([]);
      setHistoryError(null);
      return;
    }

    // Expand new item
    setExpandedCurrency(item.name);
    setHistoryData([]);
    setHistoryError(null);
    setIsLoadingHistory(true);

    try {
      const data = await invoke<CurrencyHistoryPoint[]>("fetch_currency_history", {
        league: props.league,
        apiType: item.ninja_api_type!,
        detailsId: item.details_id!,
      });
      setHistoryData(data);
      setHistoryError(null);
    } catch (err) {
      setHistoryError(String(err));
    } finally {
      setIsLoadingHistory(false);
    }
  };

  // Handle row click in pricing table
  const handlePricingRowClick = (item: PricingItem) => {
    props.onHighlightCurrency(item.name);
    props.onConverterFromChange(item.name);
    props.onConvert();
  };

  // Open trade URL in browser
  const handleOpenTradeUrl = async () => {
    const results = props.exchangeResults;
    if (results?.trade_url) {
      try {
        await invoke("open_url", { url: results.trade_url });
      } catch (e) {
        console.error("Failed to open trade URL:", e);
      }
    }
  };

  return (
    <div class="currency-view">
      {/* Section A: Item Lookup (shown when CTRL+D on currency) */}
      <Show when={props.currencyItem}>
        {(item) => (
          <div class="currency-view__lookup">
            {/* Header: icon + name */}
            <div class="currency-view__lookup-header">
              <span class="currency-view__item-name">{item().type_line}</span>
            </div>

            {/* Description lines */}
            <Show when={item().description && item().description!.length > 0}>
              <div class="currency-view__description">
                <For each={item().description}>
                  {(line) => (
                    <div class={`currency-view__desc-line currency-view__desc-line--${line.category}`}>
                      {line.text}
                    </div>
                  )}
                </For>
              </div>
            </Show>

            {/* Currency toggle buttons */}
            <div class="currency-view__currency-toggles">
              <button
                class="currency-view__toggle-btn"
                classList={{ 'currency-view__toggle-btn--active': props.haveCurrency === 'chaos' }}
                onClick={() => props.onHaveCurrencyChange('chaos')}
              >
                Chaos
              </button>
              <button
                class="currency-view__toggle-btn"
                classList={{ 'currency-view__toggle-btn--active': props.haveCurrency === (props.isPoe2 ? 'exalted' : 'divine') }}
                onClick={() => props.onHaveCurrencyChange(props.isPoe2 ? 'exalted' : 'divine')}
              >
                {props.isPoe2 ? 'Exalted' : 'Divine'}
              </button>
              <button
                class="currency-view__search-btn"
                onClick={props.onSearchExchange}
                disabled={props.isExchangeSearching}
              >
                {props.isExchangeSearching ? 'Searching...' : 'Search'}
              </button>
            </div>

            {/* Exchange error */}
            <Show when={props.exchangeError}>
              <div class="currency-view__error">{props.exchangeError}</div>
            </Show>

            {/* Exchange results table */}
            <Show when={props.exchangeResults && props.exchangeResults.listings.length > 0}>
              <div class="currency-view__exchange-section">
                <div class="currency-view__exchange-header">
                  <span>{props.exchangeResults!.total} listings</span>
                  <Show when={props.exchangeResults!.trade_url}>
                    <button class="currency-view__link-btn" onClick={handleOpenTradeUrl}>
                      Open in Browser
                    </button>
                  </Show>
                </div>
                <div class="currency-view__exchange-table">
                  <div class="currency-view__exchange-row currency-view__exchange-row--header">
                    <span class="currency-view__col--price">Unit Price</span>
                    <span class="currency-view__col--stock">Stock</span>
                    <span class="currency-view__col--seller">Seller</span>
                    <span class="currency-view__col--time">Listed</span>
                  </div>

                  {/* Market ratio row from poe.ninja */}
                  <Show when={props.exchangeResults!.market_ratio != null}>
                    <div class="currency-view__exchange-row currency-view__exchange-row--market">
                      <span class="currency-view__col--price">
                        {formatValue(props.exchangeResults!.market_ratio!)}
                      </span>
                      <span class="currency-view__col--stock">-</span>
                      <span class="currency-view__col--seller currency-view__market-label">poe.ninja</span>
                      <span class="currency-view__col--time">market</span>
                    </div>
                  </Show>

                  <For each={props.exchangeResults!.listings}>
                    {(listing: ExchangeListing) => (
                      <div class="currency-view__exchange-row">
                        <span class="currency-view__col--price">
                          {formatValue(listing.unit_price)}
                        </span>
                        <span class="currency-view__col--stock">{listing.stock}</span>
                        <span class="currency-view__col--seller">
                          <span class={`currency-view__status-dot ${statusDot(listing.seller_status)}`} />
                          {listing.seller}
                        </span>
                        <span class="currency-view__col--time">{formatTimeAgo(listing.listed_time)}</span>
                      </div>
                    )}
                  </For>
                </div>
              </div>
            </Show>

            {/* No results */}
            <Show when={props.exchangeResults && props.exchangeResults.listings.length === 0 && !props.isExchangeSearching}>
              <div class="currency-view__no-results">No exchange listings found.</div>
            </Show>
          </div>
        )}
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
              <span class="currency-view__pcol--chart"></span>
            </div>
            <For each={props.pricingItems}>
              {(item: PricingItem) => (
                <>
                  <div
                    class="currency-view__pricing-row"
                    classList={{
                      'currency-view__pricing-row--highlighted': props.highlightedCurrency === item.name,
                      'currency-view__pricing-row--expanded': expandedCurrency() === item.name,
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
                    <span class="currency-view__pcol--chart">
                      <Show when={item.details_id != null}>
                        <button
                          class="currency-view__chart-btn"
                          classList={{ 'currency-view__chart-btn--active': expandedCurrency() === item.name }}
                          onClick={(e) => handleToggleHistory(item, e)}
                          title="Show price history"
                        >
                          <svg width="14" height="14" viewBox="0 0 14 14" fill="none">
                            <polyline points="1,11 4,7 7,9 10,4 13,6" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" fill="none" />
                          </svg>
                        </button>
                      </Show>
                    </span>
                  </div>
                  {/* Inline chart expansion */}
                  <Show when={expandedCurrency() === item.name}>
                    <div class="currency-view__history-expansion">
                      <Show when={isLoadingHistory()}>
                        <div class="currency-view__history-loading">
                          <div class="currency-view__loading-spinner" />
                          <span>Loading history...</span>
                        </div>
                      </Show>
                      <Show when={historyError()}>
                        <div class="currency-view__error">{historyError()}</div>
                      </Show>
                      <Show when={historyData().length > 0}>
                        <div class="currency-view__history-controls">
                          <For each={[7, 30, 90, 365]}>
                            {(days) => (
                              <button
                                class="currency-view__range-btn"
                                classList={{ 'currency-view__range-btn--active': historyRange() === days }}
                                onClick={() => setHistoryRange(days)}
                              >
                                {days === 365 ? '1y' : `${days}d`}
                              </button>
                            )}
                          </For>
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
                        <HistoryChart
                          data={historyData()}
                          range={historyRange()}
                          mode={chartMode()}
                          chaosPerHighTier={(() => {
                            const htItem = props.pricingItems.find(i => i.name === props.highTierName);
                            return htItem ? htItem.chaos_value : 1;
                          })()}
                        />
                      </Show>
                    </div>
                  </Show>
                </>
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
          {showConverter() ? '▾ Converter' : '▸ Converter'}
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
            <button class="currency-view__swap-btn" onClick={props.onSwapCurrencies}>⇄</button>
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
