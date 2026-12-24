// Agora web demo: a stand-in for the Rust backend, installed before the app loads.
// The app talks to Rust through window.__TAURI_INTERNALS__ (invoke, events); this
// answers every command from sample data (demo/data, Agora's own data shapes) and
// keeps what the visitor changes (saved searches, marks, live searches) in memory.
// Nothing here contacts pathofexile.com; the one request out is Settings → Updates'
// release history, read from GitHub's public API (as the project page does).

import { version as APP_VERSION } from "../package.json";

const loaders = import.meta.glob("./data/*/*.json", { import: "default" });
const cache = new Map();
/** One data file of one game ("poe1" / "poe2"), loaded once */
export function data(game, name) {
  const key = `./data/${game}/${name}.json`;
  if (!cache.has(key)) {
    const load = loaders[key];
    cache.set(key, load ? load() : Promise.resolve(null));
  }
  return cache.get(key);
}
const clone = (v) => (v == null ? v : JSON.parse(JSON.stringify(v)));
const now = () => Math.floor(Date.now() / 1000);
const DAY = 86400;

export const S = (window.__DEMO = {
  game: "poe2", // the game the app last loaded leagues for
  search: { poe2: "ring", poe1: "ring" }, // which sample search the last search shows
  unknown: new Set(),
  saved: null,
  live: [],
  favorites: { poe2: ["Divine Orb", "Exalted Orb"], poe1: ["Divine Orb", "Exalted Orb"] },
  market: { poe2: null, poe1: null },
  marks: {}, // area-mod marks the visitor set: "game|text" -> tier
  tablet: {},
  stashPrefs: { monitored_tabs: ["t-gear", "t-weapons", "t-jewels"], min_score: 2, view_mode: "by-tab", auto_poll: false, item_filter: null },
  theme: "agora-dark",
});

const LEAGUE = { poe2: "Forbidden Rites", poe1: "Covens" };
const gameOf = (a) => (a && a.isPoe2 === false ? "poe1" : a && a.isPoe2 === true ? "poe2" : S.game);

// ---------------------------------------------------------------- events
const listeners = new Map(); // event -> [callback ids]
const callbacks = new Map();
function transformCallback(cb, once) {
  const id = Math.floor(Math.random() * 2 ** 31);
  callbacks.set(id, (d) => { if (once) callbacks.delete(id); return cb && cb(d); });
  return id;
}
export function emit(event, payload) {
  for (const id of listeners.get(event) || []) {
    const cb = callbacks.get(id);
    if (cb) cb({ event, id, payload });
  }
}

// ---------------------------------------------------------------- sample searches
async function savedSearches() {
  if (S.saved) return S.saved;
  const [r2, a2, r1] = await Promise.all([data("poe2", "ring_search"), data("poe2", "armour_search"), data("poe1", "ring_search")]);
  const t0 = now() - DAY * 3;
  const s = (id, name, group, q, isPoe2 = true) => ({ id, name, is_poe2: isPoe2, league: LEAGUE[isPoe2 ? "poe2" : "poe1"], group, query: clone(q), created_at: t0, updated_at: t0 });
  S.saved = [
    s("s1", "Life + resistance ring", "Witch: Ember Fusillade", r2.query),
    s("s2", "ES body armour, 60+ life", "Witch: Ember Fusillade", a2.query),
    s("s3", "Life + resistance ring (budget)", "Leveling", r2.query),
    s("s4", "ES chest for mapping", "", a2.query),
    s("s5", "Two-Stone Ring: life + fire / lightning res", "Righteous Fire", r1.query, false),
  ];
  return S.saved;
}

async function liveInit() {
  if (S.liveReady) return S.live;
  S.liveReady = true;
  const [r2, a2] = await Promise.all([data("poe2", "ring_search"), data("poe2", "armour_search")]);
  S.live = [
    { id: "l1", name: "Life + resistance ring", is_poe2: true, league: "poe2/Forbidden Rites", trade_url: r2.trade_url, saved_search_id: "s1", status: "live", message: null, started_at: now() - 1260, item_count: 0, query: r2.query, columns: r2.columns },
    { id: "l2", name: "ES body armour, 60+ life", is_poe2: true, league: "poe2/Forbidden Rites", trade_url: a2.trade_url, saved_search_id: "s2", status: "live", message: null, started_at: now() - 540, item_count: 0, query: a2.query, columns: a2.columns },
  ];
  return S.live;
}

/** Which sample result set a query asks for (armour or ring) */
function kindOf(query) {
  const q = JSON.stringify(query || {});
  return /armour|body_armour|"es"|energy_shield|ES/i.test(q) && q.includes("armour") ? "armour" : "ring";
}

async function searchResult(game, kind) {
  const s = clone(await data(game, `${kind}_search`)) || clone(await data(game, "ring_search"));
  s.searched_at = now();
  return s;
}

async function listings(game, kind) {
  const items = clone(await data(game, `${kind}_items`)) || clone(await data(game, "ring_items"));
  // Listed a few minutes to a few hours ago, newest last in price order doesn't matter
  items.forEach((it, i) => { it.listed_time = new Date((now() - (240 + i * 1730)) * 1000).toISOString(); });
  // The sample listings predate mod_details.stat_id (the full trade id the app
  // now sends): rebuild it from the line's category and stat key
  for (const it of items) {
    for (const m of it.mod_details ?? []) {
      if (!m.stat_id && m.stat) m.stat_id = `${m.domain || (m.section === "utility" ? "explicit" : m.section)}.${m.stat}`;
    }
  }
  return items;
}

// ---------------------------------------------------------------- currency
async function pricing(game) {
  const p = clone(await data(game, "pricing"));
  if (p) { p.fetch_time = new Date().toISOString(); p.data_timestamp = p.fetch_time; }
  return p;
}

/** A currency's daily history. Five have real ones; any other takes the shape
    of a real one, scaled to its own price, so every chart in the demo has data. */
async function currencyHistory(game, detailsId) {
  const [hist, p] = await Promise.all([data(game, "currency_histories"), data(game, "pricing")]);
  const item = p.items.find((i) => i.details_id === detailsId);
  if (!item) throw "No history";
  if (hist[item.name]) return clone(hist[item.name]);
  const template = hist["Orb of Annulment"] || Object.values(hist)[0];
  const tItem = p.items.find((i) => i.name === (hist["Orb of Annulment"] ? "Orb of Annulment" : Object.keys(hist)[0]));
  const ratio = (item.chaos_value || 1) / (tItem.chaos_value || 1);
  let seed = [...item.name].reduce((a, c) => (a * 31 + c.charCodeAt(0)) >>> 0, 7);
  const rnd = () => { seed = (seed * 1664525 + 1013904223) >>> 0; return seed / 4294967296; };
  const out = clone(template);
  const wobble = out.pairs[0].points.map(() => 1 + (rnd() - 0.5) * 0.06);
  for (const pair of out.pairs) {
    pair.points = pair.points.map((pt, i) => ({ ...pt, value: pt.daysAgo === 0 ? pt.value * ratio : pt.value * ratio * wobble[i] }));
  }
  if (out.latest_rates) for (const k of Object.keys(out.latest_rates)) if (typeof out.latest_rates[k] === "number") out.latest_rates[k] *= ratio;
  return out;
}

async function market(game) {
  if (S.market[game]) return S.market[game];
  const p = await data(game, "pricing");
  const isPoe2 = game === "poe2";
  const price = (n) => (p.items.find((i) => i.name === n) || {}).chaos_value || 0;
  const div = price("Divine Orb") || 1;
  const base = (n) => price(n) / div;
  const t = now();
  const lg = LEAGUE[game];
  const trade = (id, currency, side, quantity, daysAgo, f) => ({ id, is_poe2: isPoe2, league: lg, currency, side, quantity, price: +(base(currency) * f).toFixed(4), unit: "divine", base_each: base(currency) * f, time: t - daysAgo * DAY, note: "", source: "manual" });
  const alert = (id, currency, kind, value, extra = {}) => ({ id, is_poe2: isPoe2, currency, kind, value, unit: "divine", window: "24h", signal: "buy", min_strength: "moderate", repeat: "every", sound: "default", enabled: true, armed: true, last_fired: null, note: "", created: t - 5 * DAY, snoozed_until: null, ...extra });
  const second = isPoe2 ? "Exalted Orb" : "Chaos Orb";
  S.market[game] = {
    alerts: [
      alert("a1", "Orb of Annulment", "below", +(base("Orb of Annulment") * 0.9).toFixed(3)),
      alert("a2", second, "rise", 10, { repeat: "once", created: t - 2 * DAY }),
      alert("a3", "Divine Orb", "signal", 0, { signal: "either", min_strength: "strong", last_fired: t - 6 * 3600, created: t - 9 * DAY }),
    ],
    alert_log: [{ id: "g1", alert_id: "a3", is_poe2: isPoe2, league: lg, currency: "Divine Orb", message: "Strong buy signal: 12% under its 7-day median", time: t - 6 * 3600, seen: true }],
    watchlists: [{ id: "w1", name: "Crafting", is_poe2: isPoe2, items: [second, "Orb of Annulment", "Divine Orb"] }],
    ledger: [
      trade("t1", "Orb of Annulment", "buy", 40, 12, 0.92), trade("t2", "Orb of Annulment", "sell", 25, 4, 1.08),
      trade("t3", second, "buy", isPoe2 ? 1200 : 900, 15, 0.9), trade("t4", second, "sell", isPoe2 ? 600 : 400, 2, 1.04),
    ],
  };
  // Both games' data live in one market file in the app
  return S.market[game];
}

// ---------------------------------------------------------------- stat search
async function searchFilters(game, query) {
  // As the app (filter_service::search_filter_entries): every typed word starts
  // a word of the stat; GGG's order (the sample file's)
  const words = (s) => s.toLowerCase().split(/[^\p{L}\p{N}']+/u).filter(Boolean);
  const q = words(String(query || ""));
  if (q.length === 0) return [];
  const stats = await data(game, "stats");
  const out = [];
  for (const [id, text, category] of stats) {
    const t = [...words(text), ...words(category), id.split(".")[0].toLowerCase()];
    if (q.every((w) => t.some((x) => x.startsWith(w)))) out.push({ id, text, category });
    if (out.length >= 300) break;
  }
  return out;
}

// ---------------------------------------------------------------- area mods
// Marks are kept by the line's wording with its numbers as "#", so a pool entry
// ("#% maximum Player Resistances") and a map's line ("-7% maximum …") meet.
export const normMod = (t) => String(t || "").toLowerCase().replace(/[+-]?\d+(\.\d+)?/g, "#").replace(/\s+/g, " ").trim();
export function setMark(game, text, tier) { S.marks[`${game}|${normMod(text)}`] = tier; }
const markOf = (game, text) => S.marks[`${game}|${normMod(text)}`] || 0;

async function areaMods(game) {
  const list = clone(await data(game, "area_mods")) || [];
  for (const e of list) e.tier = markOf(game, e.text);
  return list;
}

// Settings → Updates' release history: the real one, from GitHub's API (which allows
// browsers), shaped like the backend's answer (updater_service::release_history)
let releaseHistoryCache = null;
async function releaseHistory() {
  if (!releaseHistoryCache) {
    const r = await fetch("https://api.github.com/repos/Sweigh/Agora/releases?per_page=10", { headers: { Accept: "application/vnd.github+json" } });
    if (!r.ok) throw `GitHub answered ${r.status} for the release list`;
    releaseHistoryCache = (await r.json())
      .filter((x) => !x.draft && !x.prerelease)
      .slice(0, 5)
      .map((x) => ({ version: x.tag_name.replace(/^v/, ""), date: x.published_at, notes: (x.body || "").trim() }));
  }
  return releaseHistoryCache;
}

// Settings → Updates → Game data: PoE2 installed, PoE1 not; the button plays the
// steps the backend reports (game_data_refresh.rs) without doing anything
const GAME_DATA = { busy: null, read_at: new Date(Date.now() - 36 * 3600e3).toISOString(), message: null, ok: null };
function gameData() {
  const base = { game_running: false, patched: false, waiting_for_close: false };
  return [
    { ...base, is_poe2: true, installed: true, ...GAME_DATA },
    { ...base, is_poe2: false, installed: false, busy: null, read_at: null, message: null, ok: null },
  ];
}
function simulateGameDataUpdate() {
  const steps = ["Downloading the trade site's stats and filters…", "Reading the game files (about a minute)…", "Loading the new mod tiers…"];
  steps.forEach((step, i) => setTimeout(() => { GAME_DATA.busy = step; emit("game-data-status", gameData()); }, i * 900));
  setTimeout(() => {
    Object.assign(GAME_DATA, { busy: null, read_at: new Date().toISOString(), ok: true, message: "Mods, tiers and item bases now match the game's files." });
    emit("game-data-status", gameData());
  }, steps.length * 900);
}

// ---------------------------------------------------------------- the commands
async function respond(cmd, a) {
  a = a || {};
  const g = gameOf(a);
  switch (cmd) {
    // ---- the event and window plugins ----
    case "plugin:event|listen":
      if (!listeners.has(a.event)) listeners.set(a.event, []);
      listeners.get(a.event).push(a.handler);
      return a.handler;
    case "plugin:event|unlisten": return null;
    case "plugin:event|emit": case "plugin:event|emit_to": emit(a.event, a.payload); return null;
    case "plugin:window|is_maximized": case "plugin:window|is_minimized": return false;
    case "plugin:window|is_visible": case "plugin:window|is_focused": return true;
    case "plugin:window|scale_factor": return window.devicePixelRatio || 1;
    case "plugin:window|inner_size": case "plugin:window|outer_size": return { width: innerWidth, height: innerHeight };
    case "plugin:window|inner_position": case "plugin:window|outer_position": return { x: 0, y: 0 };
    case "show_without_focus": return null;
    case "plugin:app|version": return APP_VERSION;
    case "plugin:app|name": return "Agora";

    // ---- settings ----
    case "get_text_scale": return 100;
    case "get_ui_transparency": return 0;
    case "get_ui_solid_on_hover": case "get_ui_solid_on_show": return true;
    case "get_theme": return S.theme;
    case "set_theme": S.theme = a.theme || a.id || S.theme; return null;
    case "get_window_pinned": return S.pinned ?? true;
    case "set_window_pinned": S.pinned = !!a.pinned; return null;
    case "get_auto_close_on_blur": return false;
    case "get_descriptive_affix_labels": return false;
    case "get_autostart": return false;
    case "get_click_through_state": return false;
    case "get_hotkeys": return HOTKEYS;
    case "get_search_defaults": return SEARCH_DEFAULTS;
    case "get_leagues": S.game = g; return clone(await data(g, "leagues"));
    case "get_selected_league": return S.league?.[g] || LEAGUE[g];
    case "set_selected_league": (S.league ||= {})[g] = a.league; return null;
    case "get_last_game_is_poe2": return true;
    case "set_last_game_is_poe2": return null;
    case "detect_active_game": return null;
    case "get_guide_state": return GUIDE_STATE;
    case "take_pending_guide": return null;
    case "take_window_reveal": return false;
    case "get_cloudflare_check_state": return "native";
    case "get_search_check_state": return "off";
    case "get_verified_searches": return true;
    case "get_search_account": return { choice: true, signed_in: true };
    case "get_update_status": return { current_version: APP_VERSION, configured: true, available: null, installing: false, portable: false };
    case "check_for_update": return null;
    case "get_release_history": return releaseHistory();
    case "get_game_data_status": return gameData();
    case "update_game_data_now": simulateGameDataUpdate(); return null;
    case "get_new_leagues": return [];
    case "dismiss_new_leagues": return null;
    case "get_support_info": return { app_version: APP_VERSION, os: "Windows 11", webview: "WebView2", debug_build: false, reports_in_app: true };
    case "get_poe_session_status": return { trade_site: true, saved: false, account: "DemoExile" };
    case "check_trade_auth": setTimeout(() => emit("trade-auth-status", "TRUE"), 50); return null;
    case "list_alert_sounds": return [];

    // ---- price check & trade ----
    case "get_example_item": return clone(await data(g, "example_item"));
    case "get_trade_filter_defs": return clone(await data(g, "filter_defs"));
    case "check_mod_searchability": {
      const ex = await data(g, "example_item");
      return a.item && ex?.item && a.item.name === ex.item.name ? clone(await data(g, "searchability")) : (a.item?.all_mods || []).map(() => true);
    }
    case "check_mod_value_kinds": {
      const ex = await data(g, "example_item");
      return a.item && ex?.item && a.item.name === ex.item.name ? clone(await data(g, "value_kinds")) : (a.item?.all_mods || []).map(() => true);
    }
    case "lookup_unique_price": throw "Not a unique";
    case "prefetch_unique_prices": return null;
    case "search_trade": {
      await wait(650); // the trade site's answer takes a moment
      rateStatus();
      S.search[g] = a.item && /armour|chest|body/i.test(a.item.item_class || "") ? "armour" : "ring";
      return searchResult(g, S.search[g]);
    }
    case "search_trade_query": {
      await wait(650);
      rateStatus();
      S.search[g] = kindOf(a.query);
      return searchResult(g, S.search[g]);
    }
    case "resort_last_search": await wait(400); return searchResult(g, S.search[g]);
    case "fetch_results": {
      const all = await listings(g, S.search[g]);
      const ids = new Set(a.resultIds || []);
      const hit = all.filter((i) => ids.has(i.id));
      return hit.length ? hit : all.slice(0, (a.resultIds || []).length || 10);
    }
    case "refresh_listings": return { items: [], gone: [] };
    case "build_trade_query": return clone((await data(g, "ring_search")).query);
    case "get_stat_texts": {
      const t = (await data(g, "stat_texts")) || {};
      return (a.ids || []).map((id) => t[id] || { id, text: id, category: "Explicit" });
    }
    case "search_filters": return searchFilters(g, a.query);
    case "search_items": return [];
    case "supersede_trade_searches": return null;
    case "initiate_purchase":
      setTimeout(() => emit("purchase-result", "SUCCESS"), 900);
      window.dispatchEvent(new CustomEvent("agora-demo", { detail: { kind: "purchase", seller: a.sellerAccount } }));
      return null;
    case "show_trade_webview":
      window.dispatchEvent(new CustomEvent("agora-demo", { detail: { kind: "trade-site", show: true, x: a.x, y: a.y, width: a.width, height: a.height } }));
      return null;
    case "hide_trade_webview":
      window.dispatchEvent(new CustomEvent("agora-demo", { detail: { kind: "trade-site", show: false } }));
      return null;
    case "resize_trade_webview": return null;
    case "decode_trade_url": throw "In this demo, pasting a link is switched off. In Agora, it saves the trade site's search as it is.";

    // ---- saved searches ----
    case "list_saved_searches": return clone(await savedSearches());
    case "save_search": {
      const list = await savedSearches();
      const s = clone(a.search);
      s.group = String(s.group || "").replace(/\s+/g, " ").trim();
      s.updated_at = now();
      if (!s.id) { s.id = "s" + Math.random().toString(36).slice(2, 8); s.created_at = now(); list.push(s); }
      else { const i = list.findIndex((x) => x.id === s.id); if (i >= 0) list[i] = { ...list[i], ...s }; else list.push(s); }
      return clone(s);
    }
    case "delete_saved_search": S.saved = (await savedSearches()).filter((s) => s.id !== a.id); return null;
    case "rename_saved_search_group": {
      const from = String(a.from).toLowerCase();
      for (const s of await savedSearches()) if (s.group.toLowerCase() === from) s.group = a.to;
      const i = (S.groupOrder ?? []).findIndex((g) => g.toLowerCase() === from);
      if (i >= 0) {
        if (!a.to || S.groupOrder.some((g, j) => j !== i && g.toLowerCase() === String(a.to).toLowerCase())) S.groupOrder.splice(i, 1);
        else S.groupOrder[i] = a.to;
      }
      return null;
    }
    case "get_saved_search_group_order": return [...(S.groupOrder ?? [])];
    case "set_saved_search_group_order": S.groupOrder = a.order.filter((g) => g); return [...S.groupOrder];

    // ---- live searches ----
    case "list_live_searches": return clone(await liveInit());
    case "start_live_search": {
      await liveInit();
      const base = await searchResult(gameOf(a), kindOf(a.query));
      const info = { id: "l" + Math.random().toString(36).slice(2, 8), name: a.name, is_poe2: a.isPoe2, league: `${a.isPoe2 ? "poe2" : "poe1"}/${a.league}`, trade_url: base.trade_url, saved_search_id: a.savedSearchId ?? null, status: "live", message: null, started_at: now(), item_count: 0, query: a.query, columns: base.columns };
      S.live.push(info);
      window.dispatchEvent(new CustomEvent("agora-demo", { detail: { kind: "live-started", id: info.id } }));
      return clone(info);
    }
    case "update_live_search": {
      const l = S.live.find((x) => x.id === a.id);
      if (l) { l.name = a.name; l.query = a.query; }
      return clone(l);
    }
    case "stop_live_search": { const l = S.live.find((x) => x.id === a.id); if (l) l.status = "stopped"; return null; }
    case "restart_live_search": { const l = S.live.find((x) => x.id === a.id); if (l) { l.status = "live"; l.started_at = now(); } return clone(l); }
    case "remove_live_search": S.live = S.live.filter((x) => x.id !== a.id); return null;

    // ---- currency & market ----
    case "fetch_currency_pricing": return pricing(g);
    case "get_item_descriptions": return clone(await data(g, "descriptions"));
    case "load_hourly_price_history": return clone(await data(g, "hourly_history"));
    case "load_price_history_items": {
      const h = await data(g, "history_items");
      const out = {};
      for (const n of a.names || []) if (h[n]) out[n] = clone(h[n]);
      return out;
    }
    case "fetch_currency_history": return currencyHistory(g, a.detailsId);
    case "get_currency_favorites": return [...S.favorites[g]];
    case "toggle_currency_favorite": {
      const f = S.favorites[g];
      const i = f.indexOf(a.name);
      if (i >= 0) f.splice(i, 1); else f.push(a.name);
      return [...f];
    }
    case "get_currency_history_timeframe": return S.timeframe || "30d";
    case "set_currency_history_timeframe": S.timeframe = a.timeframe; return null;
    case "convert_currency": {
      const p = await data(g, "pricing");
      const v = (n) => (p.items.find((i) => i.name === n || i.id === n) || {}).chaos_value;
      const from = v(a.fromCurrency), to = v(a.toCurrency);
      return from && to ? (a.amount * from) / to : null;
    }
    case "get_market_data": return market(g);
    case "save_market_data": if (a.data) S.market[g] = a.data; return null;
    case "save_csv_export": return null;

    // ---- maps & tablets ----
    case "get_area_mods": return areaMods(g);
    case "get_tablet_mods": {
      const t = clone(await data("poe2", "tablet_mods"));
      if (t) for (const m of t.mods) if (m.id in S.tablet) m.marked = S.tablet[m.id];
      return t;
    }
    case "get_mod_tier": return markOf(a.isPoe1Map ? "poe1" : S.game, a.modText);
    case "set_mod_tier": {
      const mg = a.isPoe1Map ? "poe1" : S.game;
      const entry = a.statId && ((await data(mg, "area_mods")) || []).find((e) => e.stat_id === a.statId);
      setMark(mg, entry ? entry.text : a.modText, a.tier);
      return null;
    }
    case "set_tablet_mod_marked": S.tablet[a.id] = a.marked; return null;
    case "resolve_temple_rooms": return [];
    case "record_area_mod_lines": return null;

    // ---- the PoE1 stash ----
    case "get_poe_session": return null;
    case "get_stash_preferences": return clone(S.stashPrefs);
    case "save_stash_preferences": Object.assign(S.stashPrefs, a.preferences || a.prefs || {}); return null;
    case "load_stash_cache": return clone((await data("poe1", "stash")).items);
    case "get_stash_cached_items": return clone((await data("poe1", "stash")).items.filter((i) => i.tier_score >= (a.minScore ?? 0)));
    case "fetch_stash_tabs": return clone((await data("poe1", "stash")).tabs);
    case "fetch_stash_tab_items": {
      await wait(500);
      return clone((await data("poe1", "stash")).items.filter((i) => i.tab_id === a.tabId));
    }
    case "fetch_stash_tab_stacks": return [];
    case "clear_stash_cache": return null;
    case "set_poe_session": case "clear_poe_session": return null;
  }
  if (!cmd.startsWith("plugin:")) S.unknown.add(cmd);
  return null;
}

const wait = (ms) => new Promise((r) => setTimeout(r, ms));

// The header's rate-limit meter: how much of GGG's published limits Agora has
// used. Each demo search counts one, and the usage drains again over time.
let used = [];
function rateStatus() {
  const t = Date.now();
  used = used.filter((u) => t - u < 60000);
  used.push(t);
  const in10 = used.filter((u) => t - u < 10000).length;
  const in60 = used.length;
  const pct = Math.round(Math.max(in10 / 8, in60 / 15) * 100);
  emit("rate-limit-status", {
    usage_percent: pct, usage_level: pct < 50 ? "safe" : pct < 75 ? "warning" : pct < 90 ? "high" : "critical",
    requests_used: in10, requests_max: 8, is_blocked: false, blocked_until_secs: 0, emergency_stop: false,
    is_waiting: false, wait_secs: 0,
    endpoints: [{ endpoint: "search", rules: [{ current_usage: in10, max_hits: 8, window_seconds: 10 }, { current_usage: in60, max_hits: 15, window_seconds: 60 }] }],
  });
}

// Agora's default hotkeys for a new install (config_service::default_hotkeys)
const hk = (enabled, modifier, keycode, fonction) => ({ enabled, modifier, keycode, fonction, value: null });
const HOTKEYS = [hk(true, 2, 68, "quickcheck"), hk(true, 6, 68, "run"), hk(true, 2, 88, "mapquickcheck"),
  hk(true, 6, 88, "mapcheck"), hk(true, 2, 79, "config"), hk(true, 0, 27, "close"), hk(false, 3, 68, "wiki"),
  hk(false, 3, 78, "ninja"), hk(false, 4, 84, "coe"), hk(false, 0, 116, "hideout"),
  hk(false, 6, 67, "signal_summary"), hk(true, 3, 76, "live")];
// Settings → Search, as a new install has them
const SEARCH_DEFAULTS = { include_category: true, include_base_type: true, base_type_mode: "normal_magic", listing_status: "securable", collapse_by_account: false, include_rarity: true, search_fractured_as_fractured: true, search_desecrated_as_desecrated: true, rare_max_tier: 2, rare_best_mods_fallback: true, min_mode: "tier_floor", min_below_pct: 10.0, life_res_mode: "mods", unique_roll_tolerance: 10.0, unique_filter_all_rolls: false };
const done = { step: "done", completed: true, dismissed: false, updated_at: 0 };
const GUIDE_STATE = { new_install: false, progress: { "getting-started": done, trading: done, currency: done, maps: done }, poe1_path: true, poe2_path: true };

window.__TAURI_INTERNALS__ = {
  invoke: (cmd, args) => respond(cmd, args),
  transformCallback,
  unregisterCallback: (id) => callbacks.delete(id),
  runCallback: (id, d) => { const cb = callbacks.get(id); if (cb) cb(d); },
  callbacks,
  convertFileSrc: (p) => p,
  metadata: {
    currentWindow: { label: "main" },
    currentWebview: { windowLabel: "main", label: "main" },
  },
};
window.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener: () => {} };
