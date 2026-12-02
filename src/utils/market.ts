/**
 * Market tools: price alerts, watchlists and the trade ledger (portfolio).
 *
 * Saved in %APPDATA%\Agora\Market.json through `get_market_data` /
 * `save_market_data` (services/market_service.rs stores the records as given;
 * their shape is defined here). Alert settings (sound, notifications) are
 * per-device preferences in localStorage `agora.market.*`.
 *
 * Alerts are checked on every pricing snapshot of either game (the backend
 * refreshes both every 10 minutes when poe.ninja has new data), not only the
 * game on screen, and notify like Live searches: sound, an in-app toast while
 * Agora is visible, a desktop notification while it is hidden.
 */

import { createRoot, createSignal } from "solid-js";
import { invoke } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import type { HourlyPricePoint, PricingItem, PricingSnapshot } from "../types";
import { computeSignals, formatPct, isErratic, robustChange, smoothedPrice, unitsPerHour, type DeviationSignal } from "./marketSignals";
import { playAlertSound, toAlertSound, type AlertSound } from "./liveSounds";

// ---- Units -----------------------------------------------------------------

export type PriceUnit = "chaos" | "exalted" | "divine";

export const UNIT_LABEL: Record<PriceUnit, string> = { chaos: "Chaos", exalted: "Exalted", divine: "Divine" };
export const UNIT_SHORT: Record<PriceUnit, string> = { chaos: "c", exalted: "ex", divine: "div" };

/** Units a game prices in: PoE1 chaos / divine, PoE2 chaos / exalted / divine */
export const unitsFor = (isPoe2: boolean): PriceUnit[] => (isPoe2 ? ["exalted", "chaos", "divine"] : ["chaos", "divine"]);

/** The unit the game's ledger is kept in: poe.ninja's primary (PoE1 chaos, PoE2 Divine) */
export const baseUnit = (isPoe2: boolean): PriceUnit => (isPoe2 ? "divine" : "chaos");

/** Chaos per unit, from a pricing table (null when the table lacks it) */
export function chaosPerUnit(items: PricingItem[], unit: PriceUnit): number | null {
  if (unit === "chaos") return 1;
  const name = unit === "divine" ? "Divine Orb" : "Exalted Orb";
  const v = items.find((i) => i.name === name)?.chaos_value ?? 0;
  return v > 0 ? v : null;
}

/** Convert a chaos amount to a unit */
export function fromChaos(chaos: number, unit: PriceUnit, items: PricingItem[]): number | null {
  const per = chaosPerUnit(items, unit);
  return per ? chaos / per : null;
}

/** Convert an amount in a unit to chaos */
export function toChaos(amount: number, unit: PriceUnit, items: PricingItem[]): number | null {
  const per = chaosPerUnit(items, unit);
  return per ? amount * per : null;
}

export function formatAmount(value: number): string {
  const abs = Math.abs(value);
  if (abs >= 1000) return value.toLocaleString("en", { maximumFractionDigits: 0 });
  if (abs >= 100) return value.toFixed(1);
  if (abs >= 1) return value.toFixed(2).replace(/\.?0+$/, "");
  if (abs >= 0.01) return value.toFixed(3).replace(/\.?0+$/, "");
  if (abs > 0) return value.toPrecision(2);
  return "0";
}

/** "12.5 div" */
export const formatIn = (value: number, unit: PriceUnit) => `${formatAmount(value)} ${UNIT_SHORT[unit]}`;

// ---- Records ----------------------------------------------------------------

export type AlertKind = "below" | "above" | "rise" | "fall" | "signal" | "volume";
export type ChangeWindow = "1h" | "6h" | "24h" | "7d";

export interface PriceAlert {
  id: string;
  is_poe2: boolean;
  currency: string;
  kind: AlertKind;
  /** below/above: a price in `unit`; rise/fall: a percent; volume: units per hour */
  value: number;
  unit: PriceUnit;
  /** rise/fall: over what time */
  window: ChangeWindow;
  /** signal: which signals */
  signal: "buy" | "sell" | "either";
  min_strength: "moderate" | "strong";
  /** once: switched off after it fires; every: again each time the condition
   *  becomes true (after it cleared, at most every 30 minutes) */
  repeat: "once" | "every";
  /** "default" = the alert settings' sound, "none" = silent, or a sound */
  sound: "default" | "none" | AlertSound;
  enabled: boolean;
  /** false while the condition is still true since the last alert */
  armed: boolean;
  last_fired: number | null;
  note: string;
  created: number;
  /** Unix seconds: not checked until then (null = not snoozed) */
  snoozed_until: number | null;
}

export interface AlertLogEntry {
  id: string;
  alert_id: string;
  is_poe2: boolean;
  league: string;
  currency: string;
  message: string;
  time: number;
  seen: boolean;
}

export interface Watchlist {
  id: string;
  name: string;
  is_poe2: boolean;
  items: string[];
}

export interface LedgerEntry {
  id: string;
  is_poe2: boolean;
  league: string;
  currency: string;
  side: "buy" | "sell";
  quantity: number;
  /** Price per unit as entered */
  price: number;
  unit: PriceUnit;
  /** Price per unit in the game's base unit (baseUnit) at the time of the trade */
  base_each: number;
  time: number;
  note: string;
  source: "manual" | "sale-history";
  /** sale-history: the sale's id, so an import never adds it twice */
  source_key?: string;
}

interface MarketData {
  alerts: PriceAlert[];
  alert_log: AlertLogEntry[];
  watchlists: Watchlist[];
  ledger: LedgerEntry[];
}

export function newId(): string {
  return `${Date.now().toString(36)}${Math.random().toString(36).slice(2, 8)}`;
}

const nowSecs = () => Math.floor(Date.now() / 1000);

// ---- Store ------------------------------------------------------------------

const store = createRoot(() => {
  const [data, setData] = createSignal<MarketData>({ alerts: [], alert_log: [], watchlists: [], ledger: [] });
  const [loaded, setLoaded] = createSignal(false);
  const [error, setError] = createSignal<string | null>(null);
  return { data, setData, loaded, setLoaded, error, setError };
});

export const marketData = store.data;
export const marketLoaded = store.loaded;
/** The last save error (shown in the Alerts / Portfolio tabs) */
export const marketError = store.error;

let loading: Promise<void> | null = null;

export function loadMarket(): Promise<void> {
  if (loading) return loading;
  loading = (async () => {
    try {
      const d = await invoke<Partial<MarketData>>("get_market_data");
      store.setData({
        alerts: (d.alerts ?? []).map(normalizeAlert),
        alert_log: d.alert_log ?? [],
        watchlists: d.watchlists ?? [],
        ledger: d.ledger ?? [],
      });
    } catch (err) {
      store.setError(`Couldn't load market data: ${err}`);
    } finally {
      store.setLoaded(true);
    }
  })();
  return loading;
}

let saveChain: Promise<void> = Promise.resolve();

/** Change the data and save it (saves run one after another, newest state wins) */
function update(fn: (d: MarketData) => MarketData) {
  store.setData((d) => fn(d));
  const snapshot = store.data();
  saveChain = saveChain.then(async () => {
    try {
      await invoke("save_market_data", { data: snapshot });
      store.setError(null);
    } catch (err) {
      store.setError(`Couldn't save market data: ${err}`);
    }
  });
}

// ---- Alerts: CRUD -------------------------------------------------------------

export function defaultAlert(isPoe2: boolean, currency: string): PriceAlert {
  return {
    id: newId(), is_poe2: isPoe2, currency, kind: "below", value: 0, unit: baseUnit(isPoe2),
    window: "24h", signal: "buy", min_strength: "moderate", repeat: "every", sound: "default",
    enabled: true, armed: true, last_fired: null, note: "", created: nowSecs(), snoozed_until: null,
  };
}

function normalizeAlert(a: Partial<PriceAlert>): PriceAlert {
  const base = defaultAlert(!!a.is_poe2, a.currency ?? "");
  return { ...base, ...a, sound: a.sound === "default" || a.sound === "none" ? a.sound : (toAlertSound(a.sound) ?? "default") } as PriceAlert;
}

export function saveAlert(alert: PriceAlert) {
  // A saved (new or edited) alert starts armed, so it checks against the next prices
  const fresh = { ...alert, armed: true };
  update((d) => {
    const i = d.alerts.findIndex((a) => a.id === alert.id);
    const alerts = [...d.alerts];
    if (i >= 0) alerts[i] = fresh; else alerts.push(fresh);
    return { ...d, alerts };
  });
}

export function setAlertEnabled(id: string, enabled: boolean) {
  update((d) => ({ ...d, alerts: d.alerts.map((a) => (a.id === id ? { ...a, enabled, armed: true } : a)) }));
}

/** Pause an alert until `until` (unix seconds), or resume it (null) */
export function setAlertSnooze(id: string, until: number | null) {
  update((d) => ({ ...d, alerts: d.alerts.map((a) => (a.id === id ? { ...a, snoozed_until: until } : a)) }));
}

export const isSnoozed = (a: PriceAlert, now = nowSecs()) => a.snoozed_until != null && now < a.snoozed_until;

export function deleteAlert(id: string) {
  update((d) => ({ ...d, alerts: d.alerts.filter((a) => a.id !== id) }));
}

export function clearAlertLog() {
  update((d) => ({ ...d, alert_log: [] }));
}

export function markAlertLogSeen() {
  if (!store.data().alert_log.some((e) => !e.seen)) return;
  update((d) => ({ ...d, alert_log: d.alert_log.map((e) => (e.seen ? e : { ...e, seen: true })) }));
}

export const unseenAlertCount = () => store.data().alert_log.filter((e) => !e.seen).length;

/** Alerts set on a currency (for the table's bell marks) */
export const alertsFor = (isPoe2: boolean, currency: string) =>
  store.data().alerts.filter((a) => a.is_poe2 === isPoe2 && a.currency === currency);

// ---- Alerts: describing them ------------------------------------------------

const WINDOW_LABEL: Record<ChangeWindow, string> = { "1h": "1 hour", "6h": "6 hours", "24h": "24 hours", "7d": "7 days" };

/** "Divine Orb at or below 390 ex" */
export function describeAlert(a: PriceAlert): string {
  switch (a.kind) {
    case "below": return `at or below ${formatIn(a.value, a.unit)}`;
    case "above": return `at or above ${formatIn(a.value, a.unit)}`;
    case "rise": return `rises ${a.value}% or more within ${WINDOW_LABEL[a.window]}`;
    case "fall": return `falls ${a.value}% or more within ${WINDOW_LABEL[a.window]}`;
    case "signal": {
      const which = a.signal === "either" ? "a buy or sell" : `a ${a.signal}`;
      return `${which} signal${a.min_strength === "strong" ? " (strong only)" : ""}`;
    }
    case "volume": return `trading volume ${a.value}+ per hour`;
  }
}

// ---- Alerts: checking -----------------------------------------------------------

export interface AlertContext {
  item: PricingItem;
  items: PricingItem[];
  signal: DeviationSignal | undefined;
  /** The item's stored snapshots, oldest first (for 1h / 6h / 24h changes) */
  series: HourlyPricePoint[];
  now: number;
}

const WINDOW_SECS: Record<Exclude<ChangeWindow, "7d">, number> = { "1h": 3600, "6h": 6 * 3600, "24h": 86400 };

/** The price (chaos) about `secs` ago: the nearest snapshot within a quarter of
 *  the window (at least 20 min), else null (Agora wasn't running then) */
export function priceAgo(series: HourlyPricePoint[], now: number, secs: number): number | null {
  const target = now - secs;
  const tolerance = Math.max(1200, secs / 4);
  let best: HourlyPricePoint | null = null;
  for (const p of series) {
    if (!best || Math.abs(p.timestamp - target) < Math.abs(best.timestamp - target)) best = p;
  }
  return best && Math.abs(best.timestamp - target) <= tolerance && best.chaosValue > 0 ? best.chaosValue : null;
}

/** The item's stored snapshots plus today's price (the newest point) */
function withCurrent(ctx: AlertContext) {
  const last = ctx.series[ctx.series.length - 1];
  return last && last.timestamp >= ctx.now - 300
    ? ctx.series
    : [...ctx.series, { timestamp: ctx.now, chaosValue: ctx.item.chaos_value, highTierValue: ctx.item.high_tier_value }];
}

/** % change over a window (null when unknown). Median-smoothed (robustChange),
 *  so one bad poe.ninja value can't make a move. */
export function changeOver(ctx: AlertContext, window: ChangeWindow): number | null {
  if (window === "7d") return ctx.item.change_7d;
  const series = withCurrent(ctx);
  // Noisy items: "now" is the median of the last 2 h, so one glitch can't fire a
  // 1 h alert either; steady items keep reacting to the newest reading
  const span = isErratic(series, ctx.now) ? 2 * 3600 : undefined;
  return robustChange(series, ctx.now, WINDOW_SECS[window], span);
}

/** The price a threshold alert compares: today's, or for an item whose record
 *  swung > 4× in 48 h, the median of its last readings (one glitch can't fire it) */
export function alertPrice(ctx: AlertContext): { chaos: number; smoothed: boolean } {
  const series = withCurrent(ctx);
  if (isErratic(series, ctx.now)) {
    const s = smoothedPrice(series, ctx.now);
    if (s != null) return { chaos: s, smoothed: true };
  }
  return { chaos: ctx.item.chaos_value, smoothed: false };
}

/** Is the alert's condition true? null = can't tell (missing price / history).
 *  `message` says what happened, for the notification and the log. */
export function checkAlert(a: PriceAlert, ctx: AlertContext): { met: boolean | null; message: string } {
  const { item } = ctx;
  switch (a.kind) {
    case "below":
    case "above": {
      if (item.chaos_value <= 0) return { met: null, message: "" };
      const { chaos, smoothed } = alertPrice(ctx);
      const price = fromChaos(chaos, a.unit, ctx.items);
      if (price == null) return { met: null, message: "" };
      const met = a.kind === "below" ? price <= a.value : price >= a.value;
      return {
        met,
        message: `${formatIn(price, a.unit)}${smoothed ? " (smoothed: noisy price data)" : ""} (alert: ${a.kind === "below" ? "≤" : "≥"} ${formatIn(a.value, a.unit)})`,
      };
    }
    case "rise":
    case "fall": {
      const pct = changeOver(ctx, a.window);
      if (pct == null) return { met: null, message: "" };
      const met = a.kind === "rise" ? pct >= a.value : pct <= -a.value;
      return { met, message: `${formatPct(pct)} in ${WINDOW_LABEL[a.window]}` };
    }
    case "signal": {
      const s = ctx.signal;
      if (!s || s.strength === "none") return { met: s ? false : null, message: "" };
      const dirOk = a.signal === "either" ? s.direction !== "neutral" : s.direction === a.signal;
      const strengthOk = a.min_strength === "strong" ? s.strength === "strong" : s.strength === "strong" || s.strength === "moderate";
      return {
        met: dirOk && strengthOk,
        message: `${s.strength} ${s.direction} signal: ${formatPct(s.pctDeviation)} vs. its 7-day median${s.thin ? " (thin market)" : ""}`,
      };
    }
    case "volume": {
      const units = unitsPerHour(item);
      if (units == null) return { met: null, message: "" };
      return { met: units >= a.value, message: `${formatAmount(units)} traded per hour` };
    }
  }
}

/** Minimum time between two alerts of a repeating alert */
export const REPEAT_COOLDOWN_SECS = 30 * 60;

/** Pure step: the alert's next state and whether it fires now */
export function stepAlert(a: PriceAlert, met: boolean | null, now: number): { next: PriceAlert; fire: boolean } {
  if (!a.enabled || met == null) return { next: a, fire: false };
  if (!met) return { next: a.armed ? a : { ...a, armed: true }, fire: false };
  if (!a.armed) return { next: a, fire: false };
  if (a.repeat === "every" && a.last_fired != null && now - a.last_fired < REPEAT_COOLDOWN_SECS) {
    return { next: a, fire: false };
  }
  return {
    next: { ...a, armed: false, last_fired: now, enabled: a.repeat === "once" ? false : a.enabled },
    fire: true,
  };
}

// ---- Alert settings (localStorage) ------------------------------------------

const LS = "agora.market.";
const readBool = (k: string, d: boolean) => { const v = localStorage.getItem(LS + k); return v == null ? d : v === "1"; };
const readNum = (k: string, d: number) => { const v = Number(localStorage.getItem(LS + k)); return Number.isFinite(v) && localStorage.getItem(LS + k) != null ? v : d; };

const settings = createRoot(() => {
  const [sound, setSound] = createSignal(readBool("sound", true));
  const [soundId, setSoundId] = createSignal<AlertSound>(toAlertSound(localStorage.getItem(LS + "soundId")) ?? "crystal");
  const [volume, setVolume] = createSignal(readNum("volume", 70));
  const [onlyWhenHidden, setOnlyWhenHidden] = createSignal(readBool("onlyWhenHidden", false));
  const [desktop, setDesktop] = createSignal(readBool("desktop", true));
  const [inApp, setInApp] = createSignal(readBool("inApp", true));
  const [quiet, setQuiet] = createSignal(readBool("quiet", false));
  const [quietFrom, setQuietFrom] = createSignal(localStorage.getItem(LS + "quietFrom") ?? "23:00");
  const [quietTo, setQuietTo] = createSignal(localStorage.getItem(LS + "quietTo") ?? "08:00");
  return {
    sound, setSound, soundId, setSoundId, volume, setVolume, onlyWhenHidden, setOnlyWhenHidden, desktop, setDesktop,
    inApp, setInApp, quiet, setQuiet, quietFrom, setQuietFrom, quietTo, setQuietTo,
  };
});

export const alertSettings = {
  sound: settings.sound,
  soundId: settings.soundId,
  volume: settings.volume,
  onlyWhenHidden: settings.onlyWhenHidden,
  desktop: settings.desktop,
  inApp: settings.inApp,
  quiet: settings.quiet,
  quietFrom: settings.quietFrom,
  quietTo: settings.quietTo,
  setQuiet: (v: boolean) => { settings.setQuiet(v); localStorage.setItem(LS + "quiet", v ? "1" : "0"); },
  setQuietFrom: (v: string) => { if (/^\d{2}:\d{2}$/.test(v)) { settings.setQuietFrom(v); localStorage.setItem(LS + "quietFrom", v); } },
  setQuietTo: (v: string) => { if (/^\d{2}:\d{2}$/.test(v)) { settings.setQuietTo(v); localStorage.setItem(LS + "quietTo", v); } },
  setSound: (v: boolean) => { settings.setSound(v); localStorage.setItem(LS + "sound", v ? "1" : "0"); },
  setSoundId: (v: AlertSound) => { settings.setSoundId(v); localStorage.setItem(LS + "soundId", v); },
  setVolume: (v: number) => { const c = Math.max(0, Math.min(100, Math.round(v))); settings.setVolume(c); localStorage.setItem(LS + "volume", String(c)); },
  setOnlyWhenHidden: (v: boolean) => { settings.setOnlyWhenHidden(v); localStorage.setItem(LS + "onlyWhenHidden", v ? "1" : "0"); },
  setDesktop: (v: boolean) => { settings.setDesktop(v); localStorage.setItem(LS + "desktop", v ? "1" : "0"); },
  setInApp: (v: boolean) => { settings.setInApp(v); localStorage.setItem(LS + "inApp", v ? "1" : "0"); },
};

const readSoundFile = (name: string) => invoke<ArrayBuffer>("read_alert_sound", { name });

const minutesOf = (hhmm: string) => { const [h, m] = hhmm.split(":").map(Number); return h * 60 + m; };

/** Inside the quiet hours (local time; a range like 23:00–08:00 wraps midnight)? */
export function inQuietHours(from: string, to: string, date = new Date()): boolean {
  const now = date.getHours() * 60 + date.getMinutes();
  const a = minutesOf(from), b = minutesOf(to);
  if (!Number.isFinite(a) || !Number.isFinite(b) || a === b) return false;
  return a < b ? now >= a && now < b : now >= a || now < b;
}

export function playMarketSound(id: AlertSound) {
  return playAlertSound(id, settings.volume(), readSoundFile);
}

// ---- Evaluating a snapshot ------------------------------------------------------

type ToastFn = (t: { title: string; message: string; type: "success" | "warning" | "error" }) => void;
let inAppToast: ToastFn | null = null;

/** AppRefactored registers its toast function (in-app notifications) */
export function setMarketToast(fn: ToastFn) {
  inAppToast = fn;
}

let lastSoundAt = 0;

/**
 * Check every enabled alert of the snapshot's game against it. Called for each
 * pricing snapshot (both games). `recentHistory` = the app's recent snapshots
 * when the snapshot is for the game on screen (signal fallback), else empty.
 */
export async function evaluateAlerts(snapshot: PricingSnapshot, recentHistory: Map<string, HourlyPricePoint[]>) {
  await loadMarket();
  const isPoe2 = snapshot.is_poe2 ?? snapshot.high_tier_currency_name !== "Divine Orb";
  const league = snapshot.league ?? "";
  // Snoozed alerts are skipped entirely (state unchanged), so one whose condition
  // is still true fires when the snooze ends
  const alerts = store.data().alerts.filter((a) => a.enabled && a.is_poe2 === isPoe2 && !isSnoozed(a));
  if (alerts.length === 0 || snapshot.items.length === 0) return;

  const byName = new Map(snapshot.items.map((i) => [i.name, i]));
  const signals = alerts.some((a) => a.kind === "signal") ? computeSignals(snapshot.items, recentHistory) : new Map();

  // Stored series only for alerts that need past prices
  const needHistory = [...new Set(alerts
    .filter((a) => a.kind === "below" || a.kind === "above" || ((a.kind === "rise" || a.kind === "fall") && a.window !== "7d"))
    .map((a) => a.currency))];
  let series: Record<string, HourlyPricePoint[]> = {};
  if (needHistory.length > 0 && league) {
    try {
      series = await invoke<Record<string, HourlyPricePoint[]>>("load_price_history_items", { league, isPoe2, names: needHistory });
    } catch {
      series = {};
    }
  }

  const now = nowSecs();
  const fired: { alert: PriceAlert; message: string }[] = [];
  const nextById = new Map<string, PriceAlert>();
  for (const a of alerts) {
    const item = byName.get(a.currency);
    if (!item) continue;
    const { met, message } = checkAlert(a, {
      item, items: snapshot.items, signal: signals.get(a.currency),
      series: (series[a.currency] ?? []).slice().sort((x, y) => x.timestamp - y.timestamp), now,
    });
    const { next, fire } = stepAlert(a, met, now);
    if (next !== a) nextById.set(a.id, next);
    if (fire) fired.push({ alert: next, message });
  }
  if (nextById.size === 0) return;

  const logEntries: AlertLogEntry[] = fired.map(({ alert, message }) => ({
    id: newId(), alert_id: alert.id, is_poe2: isPoe2, league, currency: alert.currency,
    message: `${alert.currency}: ${message}`, time: now, seen: false,
  }));
  update((d) => ({
    ...d,
    alerts: d.alerts.map((a) => nextById.get(a.id) ?? a),
    alert_log: [...d.alert_log, ...logEntries].slice(-200),
  }));
  if (fired.length > 0) await notify(fired, isPoe2);
}

async function notify(fired: { alert: PriceAlert; message: string }[], isPoe2: boolean) {
  // Quiet hours: logged (and counted on the badge) without sound or pop-ups
  if (settings.quiet() && inQuietHours(settings.quietFrom(), settings.quietTo())) return;
  let hidden = false;
  try {
    hidden = !(await getCurrentWindow().isVisible());
  } catch {
    /* assume visible */
  }
  // Sound: the first alert's own choice (or the default), at most once a second
  if (settings.sound() && (!settings.onlyWhenHidden() || hidden)) {
    const choice = fired[0].alert.sound;
    const id = choice === "none" ? null : choice === "default" ? settings.soundId() : choice;
    if (id && Date.now() - lastSoundAt > 1000) {
      lastSoundAt = Date.now();
      void playMarketSound(id);
    }
  }
  const first = fired[0];
  const more = fired.length > 1 ? ` (+${fired.length - 1} more)` : "";
  const title = `Price alert: ${first.alert.currency}`;
  if (hidden && settings.desktop()) {
    try {
      await invoke("show_desktop_toast", {
        title,
        message: `${first.message}${more} · Click to open`,
        toastType: "success",
        durationMs: 10000,
        action: `currency:${isPoe2 ? "2" : "1"}:${first.alert.currency}`,
      });
    } catch (err) {
      console.error("Price alert notification failed:", err);
    }
  } else if (!hidden && settings.inApp() && inAppToast) {
    inAppToast({ title, message: `${first.message}${more}`, type: "success" });
  }
}

// ---- Watchlists ---------------------------------------------------------------

export function saveWatchlist(w: Watchlist) {
  update((d) => {
    const i = d.watchlists.findIndex((x) => x.id === w.id);
    const watchlists = [...d.watchlists];
    if (i >= 0) watchlists[i] = w; else watchlists.push(w);
    return { ...d, watchlists };
  });
}

export function deleteWatchlist(id: string) {
  update((d) => ({ ...d, watchlists: d.watchlists.filter((w) => w.id !== id) }));
}

export function toggleInWatchlist(id: string, currency: string) {
  update((d) => ({
    ...d,
    watchlists: d.watchlists.map((w) =>
      w.id !== id ? w : { ...w, items: w.items.includes(currency) ? w.items.filter((n) => n !== currency) : [...w.items, currency] }),
  }));
}

export const watchlistsFor = (isPoe2: boolean) => store.data().watchlists.filter((w) => w.is_poe2 === isPoe2);

// ---- Ledger -------------------------------------------------------------------

export function addLedgerEntries(entries: LedgerEntry[]) {
  if (entries.length === 0) return;
  update((d) => ({ ...d, ledger: [...d.ledger, ...entries] }));
}

export function saveLedgerEntry(e: LedgerEntry) {
  update((d) => {
    const i = d.ledger.findIndex((x) => x.id === e.id);
    const ledger = [...d.ledger];
    if (i >= 0) ledger[i] = e; else ledger.push(e);
    return { ...d, ledger };
  });
}

export function deleteLedgerEntry(id: string) {
  update((d) => ({ ...d, ledger: d.ledger.filter((e) => e.id !== id) }));
}

export const ledgerFor = (isPoe2: boolean, league: string) =>
  store.data().ledger.filter((e) => e.is_poe2 === isPoe2 && e.league === league);
