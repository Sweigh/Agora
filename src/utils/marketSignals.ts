/**
 * Buy / sell signals for the currency table, the signal-summary hotkey and
 * price alerts (one implementation for all three).
 *
 * Baseline (Dec 2026): the median of the last 7 daily prices, rebuilt from
 * poe.ninja's sparkline (cumulative % change per day, last point = now), so a
 * signal no longer depends on Agora having run for 48 hours. Items without a
 * sparkline fall back to the median of Agora's own snapshots of the last 48 h.
 *
 * Score = (price − baseline) / scaled MAD (a robust z-score), weakened for
 * low-volume items (vs. their category, and for "thin" markets trading less
 * than one unit an hour). The 7-day trend tells a dip in an uptrend from a
 * falling knife.
 */

import type { HourlyPricePoint, PricingItem } from "../types";

export type SignalDirection = "buy" | "sell" | "neutral";
export type SignalStrength = "strong" | "moderate" | "weak" | "none";
export type Trend = "up" | "down" | "flat";

export interface DeviationSignal {
  /** Robust z-score: negative = below the baseline */
  score: number;
  /** % from the baseline */
  pctDeviation: number;
  direction: SignalDirection;
  strength: SignalStrength;
  /** Baseline price in chaos */
  medianPrice: number;
  dataPoints: number;
  /** Where the baseline came from */
  baseline: "7d" | "48h" | "none";
  volumeConfidence: "high" | "low" | "none";
  /** Fewer than THIN_UNITS_PER_HOUR units trade an hour: a signal is mostly noise */
  thin: boolean;
  /** 7-day direction (poe.ninja's 7d change), null when unknown */
  trend: Trend | null;
  /** Agora's recorded price swung > 4× within 48 h: poe.ninja's value for this
   *  item is unreliable, so no signal is given (shown as "noisy") */
  erratic: boolean;
}

export const LOCAL_WINDOW_HOURS = 48;
export const MIN_LOCAL_POINTS = 6;
/** Below this many units traded per hour a market counts as thin */
export const THIN_UNITS_PER_HOUR = 1;
/** A 7-day move beyond ±5% counts as a trend */
const TREND_PCT = 5;

export function median(arr: number[]): number {
  const sorted = [...arr].sort((a, b) => a - b);
  const mid = Math.floor(sorted.length / 2);
  return sorted.length % 2 !== 0 ? sorted[mid] : (sorted[mid - 1] + sorted[mid]) / 2;
}

function scaledMad(arr: number[], med: number): number {
  return median(arr.map((v) => Math.abs(v - med))) * 1.4826;
}

/** Units traded per hour (poe.ninja's volume is chaos-equivalent) */
export function unitsPerHour(item: PricingItem): number | null {
  return item.volume != null && item.chaos_value > 0 ? item.volume / item.chaos_value : null;
}

/** The last 7 daily prices (chaos) rebuilt from poe.ninja's sparkline, oldest
 *  first, plus the day before them (the sparkline's 0% point). Null when the
 *  sparkline has fewer than 3 points. */
export function dailyPricesFromSparkline(item: PricingItem): number[] | null {
  const data = (item.sparkline_data ?? []).filter((v): v is number => v != null && Number.isFinite(v));
  if (data.length < 3 || item.chaos_value <= 0) return null;
  const last = data[data.length - 1];
  if (last <= -100) return null;
  const base = item.chaos_value / (1 + last / 100);
  if (!Number.isFinite(base) || base <= 0) return null;
  return [base, ...data.map((pct) => base * (1 + pct / 100))].filter((v) => v > 0);
}

export function trendOf(item: PricingItem): Trend | null {
  if (item.change_7d == null) return null;
  return item.change_7d > TREND_PCT ? "up" : item.change_7d < -TREND_PCT ? "down" : "flat";
}

const noSignal = (item: PricingItem, dataPoints: number): DeviationSignal => ({
  score: 0, pctDeviation: 0, direction: "neutral", strength: "none",
  medianPrice: 0, dataPoints, baseline: "none", volumeConfidence: "none",
  thin: (unitsPerHour(item) ?? Infinity) < THIN_UNITS_PER_HOUR, trend: trendOf(item), erratic: false,
});

/** Signals for every item. `history` = Agora's recent snapshots (fallback baseline). */
export function computeSignals(
  items: PricingItem[],
  history: Map<string, HourlyPricePoint[]>,
  nowSecs = Math.floor(Date.now() / 1000),
): Map<string, DeviationSignal> {
  const result = new Map<string, DeviationSignal>();
  const cutoff = nowSecs - LOCAL_WINDOW_HOURS * 3600;

  // Category median volumes for dampening
  const categoryVolumes = new Map<string, number[]>();
  for (const item of items) {
    if (item.volume != null && item.volume > 0) {
      const vols = categoryVolumes.get(item.category) || [];
      vols.push(item.volume);
      categoryVolumes.set(item.category, vols);
    }
  }
  const categoryMedianVol = new Map<string, number>();
  for (const [cat, vols] of categoryVolumes) categoryMedianVol.set(cat, median(vols));

  for (const item of items) {
    if (item.chaos_value <= 0) {
      result.set(item.name, noSignal(item, 0));
      continue;
    }
    const erratic = isErratic(history.get(item.name) ?? [], nowSecs);
    let prices = dailyPricesFromSparkline(item);
    let baseline: DeviationSignal["baseline"] = "7d";
    if (!prices) {
      const local = (history.get(item.name) || []).filter((p) => p.timestamp >= cutoff).map((p) => p.chaosValue);
      if (local.length < MIN_LOCAL_POINTS) {
        result.set(item.name, noSignal(item, local.length));
        continue;
      }
      prices = local;
      baseline = "48h";
    }

    const med = median(prices);
    const mad = scaledMad(prices, med);
    if (mad === 0 || med === 0) {
      result.set(item.name, { ...noSignal(item, prices.length), medianPrice: med, baseline, erratic });
      continue;
    }

    let score = (item.chaos_value - med) / mad;
    const pctDeviation = ((item.chaos_value - med) / med) * 100;

    // Volume dampening: low-volume items get weaker signals
    const catMedVol = categoryMedianVol.get(item.category) || 0;
    let volumeConfidence: DeviationSignal["volumeConfidence"] = "none";
    if (item.volume != null && catMedVol > 0) {
      const volRatio = item.volume / catMedVol;
      volumeConfidence = volRatio >= 0.5 ? "high" : "low";
      if (volRatio < 1.0) score *= Math.max(0.3, volRatio);
    }
    const units = unitsPerHour(item);
    const thin = units != null && units < THIN_UNITS_PER_HOUR;
    if (thin) score *= 0.5;

    const absScore = Math.abs(score);
    // Noisy data gives no signal: the table, the summary hotkey and signal
    // alerts all see "none" (the deviation is kept for the tooltip)
    const strength: SignalStrength = erratic ? "none"
      : absScore >= 2.5 ? "strong" : absScore >= 1.8 ? "moderate" : absScore >= 1.2 ? "weak" : "none";
    const direction: SignalDirection = erratic ? "neutral" : score < -1.2 ? "buy" : score > 1.2 ? "sell" : "neutral";

    result.set(item.name, {
      score, pctDeviation, direction, strength, medianPrice: med, dataPoints: prices.length,
      baseline, volumeConfidence, thin, trend: trendOf(item), erratic,
    });
  }
  return result;
}

/** One-line reading of a signal with its trend ("Dip in an uptrend") */
export function signalReading(s: DeviationSignal): string | null {
  if (s.direction === "buy") {
    return s.trend === "up" ? "Dip in an uptrend"
      : s.trend === "down" ? "Falling: below its week, and the week is down"
      : "Below its usual price";
  }
  if (s.direction === "sell") {
    return s.trend === "up" ? "Running hot: above its week in an uptrend"
      : s.trend === "down" ? "Bounce in a downtrend"
      : "Above its usual price";
  }
  return null;
}

/**
 * A price change over a window that one bad snapshot can't fake: the median of
 * the newest snapshots (up to 3, within a sixth of the window, at least 25 min)
 * vs. the median of those within a quarter of the window (20 min – 3 h) of
 * `windowSecs` ago. poe.ninja's PoE2 values for thin items jump 10–300×
 * between refreshes and back (seen Dec 1 2026: 0.004 → 1.1 → 0.004 chaos), so
 * a single-point comparison produced moves like −99.6% / +2369%.
 */
export function robustChange(
  points: HourlyPricePoint[],
  nowSecs: number,
  windowSecs: number,
  /** How far back "now" reaches (default: a sixth of the window, at least 25 min).
   *  Noisy items use 2 h, so even a 1 h window has 3 readings to take the median of. */
  recentSpanSecs?: number,
): number | null {
  const sorted = points.filter((p) => p.chaosValue > 0).sort((a, b) => a.timestamp - b.timestamp);
  const recentSpan = recentSpanSecs ?? Math.max(25 * 60, windowSecs / 6);
  const recent = sorted.filter((p) => p.timestamp >= nowSecs - recentSpan).slice(-3).map((p) => p.chaosValue);
  const target = nowSecs - windowSecs;
  const tolerance = Math.min(3 * 3600, Math.max(20 * 60, windowSecs / 4));
  const then = sorted.filter((p) => Math.abs(p.timestamp - target) <= tolerance).map((p) => p.chaosValue);
  if (recent.length === 0 || then.length === 0) return null;
  const a = median(then), b = median(recent);
  return a > 0 ? ((b - a) / a) * 100 : null;
}

/** The current price with noise taken out: the median of the newest 3
 *  snapshots of the last 2 h (null without any) */
export function smoothedPrice(points: HourlyPricePoint[], nowSecs: number): number | null {
  const recent = points
    .filter((p) => p.chaosValue > 0 && p.timestamp >= nowSecs - 2 * 3600)
    .sort((a, b) => a.timestamp - b.timestamp)
    .slice(-3)
    .map((p) => p.chaosValue);
  return recent.length > 0 ? median(recent) : null;
}

/** The recorded price swung more than `ratio`× within the window: unreliable data */
export function isErratic(points: HourlyPricePoint[], nowSecs: number, windowSecs = 48 * 3600, ratio = 4): boolean {
  const vals = points.filter((p) => p.timestamp >= nowSecs - windowSecs && p.chaosValue > 0).map((p) => p.chaosValue);
  if (vals.length < 3) return false;
  return Math.max(...vals) / Math.min(...vals) > ratio;
}

export const TREND_ARROW: Record<Trend, string> = { up: "↗", down: "↘", flat: "" };

export function formatPct(pct: number): string {
  const sign = pct > 0 ? "+" : "";
  if (Math.abs(pct) >= 100) return `${sign}${pct.toFixed(0)}%`;
  return `${sign}${pct.toFixed(1)}%`;
}
