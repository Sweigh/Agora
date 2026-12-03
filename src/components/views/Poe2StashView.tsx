/**
 * Poe2StashView - PoE2 "stash" view built on the account's trade listings.
 *
 * PoE2 has no stash API. The PoE2 trade search (account filter, status "any",
 * sale type "any") returns every listed item, including UNPRICED items in public
 * stash tabs. Sub-tabs:
 *   - Market:       Instant Buyout listings (have a gold fee)
 *   - Public Stash: public stash tab items (in person; price may be missing)
 *   - Sold:         the 100 most recent sales (needs POESESSID; strict GGG limit)
 *
 * Scans and history refreshes are manual only — they spend rate-limited
 * trade API requests (shared with price checks).
 */

import { createSignal, createEffect, on, onCleanup, onMount, For, Show } from "solid-js";
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  Poe2Item,
  Poe2ListedItem,
  Poe2ListingsCache,
  Poe2Price,
  Poe2ScanProgress,
  Poe2SoldHistoryCache,
} from "../../types/stash";
import { ModTierBadge } from "./stashShared";

type SubTab = "market" | "public" | "sold";

// ---------- formatting helpers ----------

function formatDateTime(iso: string | null | undefined): string {
  if (!iso) return "";
  const d = new Date(iso);
  return isNaN(d.getTime()) ? iso : d.toLocaleString();
}

function formatAgo(iso: string | null | undefined): string {
  if (!iso) return "";
  const t = new Date(iso).getTime();
  if (isNaN(t)) return iso;
  const secs = Math.max(0, Math.floor((Date.now() - t) / 1000));
  if (secs < 60) return "just now";
  const mins = Math.floor(secs / 60);
  if (mins < 60) return `${mins}m ago`;
  const hours = Math.floor(mins / 60);
  if (hours < 48) return `${hours}h ago`;
  return `${Math.floor(hours / 24)}d ago`;
}

function formatAmount(n: number): string {
  return Number.isInteger(n) ? String(n) : n.toFixed(2).replace(/\.?0+$/, "");
}

function priceLabel(price: Poe2Price | null): string {
  if (!price) return "No price";
  const kind = price.type === "~b/o" ? "" : price.type === "~price" ? "asking " : "";
  return `${kind}${formatAmount(price.amount)} ${price.currency}`;
}

/** Natural sort for tab names ("2" < "11", "Q1" < "Q2"). */
const tabCompare = (a: string, b: string) => a.localeCompare(b, undefined, { numeric: true, sensitivity: "base" });

function rarityClass(item: Poe2Item): string {
  switch (item.rarity) {
    case "Unique": return "stash-item__name--unique";
    case "Magic": return "stash-item__name--magic";
    case "Normal": return "stash-item__name--normal";
    default: return "";
  }
}

// ---------- item card ----------

function Poe2ItemCard(props: { item: Poe2Item; price: Poe2Price | null; showPrice: boolean; footer: string; footerTitle?: string }) {
  const it = () => props.item;
  const scoreClass = () => {
    if (it().tier_score >= 3) return "stash-item--excellent";
    if (it().tier_score >= 2) return "stash-item--good";
    return "";
  };
  // Tier badges for rares/magic with tier data; uniques and untiered items show plain lines
  const showTiers = () => it().rarity !== "Unique" && it().mod_tiers.length > 0;
  const title = () => it().name || it().type_line;
  const showBase = () => !!it().name && it().type_line !== it().name;

  return (
    <div class={`stash-item ${scoreClass()}`}>
      <div class="stash-item__header">
        <span class={`stash-item__name ${rarityClass(it())}`}>{title()}</span>
        <Show when={showBase()}>
          <span class="stash-item__base">{it().type_line}</span>
        </Show>
        <Show when={it().ilvl > 0}>
          <span class="stash-item__ilvl">ilvl {it().ilvl}</span>
        </Show>
        <Show when={!it().identified}>
          <span class="stash-item__ilvl">Unidentified</span>
        </Show>
        <Show when={it().corrupted}>
          <span class="poe2-corrupted">Corrupted</span>
        </Show>
        <Show when={it().tier_score > 0}>
          <span class="stash-item__score" data-tip="Number of T1/T2 explicit mods">
            {it().tier_score} T1/T2
          </span>
        </Show>
        <Show when={props.showPrice}>
          <span class={`poe2-price ${props.price ? "" : "poe2-price--none"}`} classList={{ "poe2-price--push": it().tier_score === 0 }}>
            {priceLabel(props.price)}
          </span>
        </Show>
      </div>
      <div class="stash-item__mods">
        <For each={it().enchant_mods}>
          {(m) => <div class="stash-mod stash-mod--plain poe2-mod--implicit"><span class="stash-mod__text">{m}</span></div>}
        </For>
        <For each={it().rune_mods}>
          {(m) => <div class="stash-mod stash-mod--plain poe2-mod--rune"><span class="stash-mod__text">{m}</span></div>}
        </For>
        <For each={it().implicit_mods}>
          {(m) => <div class="stash-mod stash-mod--plain poe2-mod--implicit"><span class="stash-mod__text">{m}</span></div>}
        </For>
        <Show when={it().enchant_mods.length + it().rune_mods.length + it().implicit_mods.length > 0 &&
          (it().explicit_mods.length + it().fractured_mods.length + it().desecrated_mods.length) > 0}>
          <div class="poe2-mod-separator" />
        </Show>
        <For each={it().fractured_mods}>
          {(m) => <div class="stash-mod stash-mod--plain poe2-mod--fractured"><span class="stash-mod__text">{m}</span></div>}
        </For>
        <Show when={showTiers()} fallback={
          <For each={it().explicit_mods}>
            {(m) => <div class="stash-mod stash-mod--plain"><span class="stash-mod__text">{m}</span></div>}
          </For>
        }>
          <For each={it().mod_tiers}>
            {(mod) => <ModTierBadge result={mod} />}
          </For>
        </Show>
        <For each={it().crafted_mods}>
          {(m) => <div class="stash-mod stash-mod--plain poe2-mod--rune"><span class="stash-mod__text">{m}</span></div>}
        </For>
        <For each={it().desecrated_mods}>
          {(m) => <div class="stash-mod stash-mod--plain poe2-mod--desecrated"><span class="stash-mod__text">{m}</span></div>}
        </For>
      </div>
      <Show when={props.footer}>
        <div class="stash-item__tab" data-tip={props.footerTitle}>{props.footer}</div>
      </Show>
    </div>
  );
}

// ---------- view ----------

export function Poe2StashView(props: { league: string }) {
  // Account / session (shared config with the PoE1 Stash tab)
  const [accountName, setAccountName] = createSignal("");
  const [hasSession, setHasSession] = createSignal(false);
  const [editingAccount, setEditingAccount] = createSignal(false);
  const [accountInput, setAccountInput] = createSignal("");
  const [sessionInput, setSessionInput] = createSignal("");
  const [formError, setFormError] = createSignal<string | null>(null);

  // Data
  const [subTab, setSubTab] = createSignal<SubTab>("market");
  const [minScore, setMinScore] = createSignal(0);
  const [listings, setListings] = createSignal<Poe2ListingsCache | null>(null);
  const [scanning, setScanning] = createSignal(false);
  const [progress, setProgress] = createSignal<Poe2ScanProgress | null>(null);
  const [scanError, setScanError] = createSignal<string | null>(null);
  const [sold, setSold] = createSignal<Poe2SoldHistoryCache | null>(null);
  const [soldLoading, setSoldLoading] = createSignal(false);
  const [soldError, setSoldError] = createSignal<string | null>(null);
  const [soldNote, setSoldNote] = createSignal<string | null>(null);

  // Generation guard: bumped on league change so slow results for the old
  // league (scans can wait minutes in the rate limiter) are dropped.
  let gen = 0;
  const isStale = (myGen: number, league: string) => myGen !== gen || league !== props.league;

  const loadSession = async () => {
    try {
      const [exists, account] = await invoke<[boolean, string | null]>("get_poe_session");
      setHasSession(exists);
      setAccountName(account ?? "");
      if (!account) setEditingAccount(true);
    } catch (e) {
      console.error("[Poe2Stash] Failed to read session:", e);
    }
  };

  const loadCaches = async (league: string) => {
    const myGen = gen;
    try {
      const [cachedListings, cachedSold] = await Promise.all([
        invoke<Poe2ListingsCache | null>("get_cached_poe2_listings", { league }),
        invoke<Poe2SoldHistoryCache | null>("get_cached_poe2_sold_history", { league }),
      ]);
      if (isStale(myGen, league)) return;
      setListings(cachedListings);
      setSold(cachedSold);
    } catch (e) {
      console.error("[Poe2Stash] Failed to load caches:", e);
    }
  };

  let unlistenProgress: UnlistenFn | null = null;
  let unlistenDone: UnlistenFn | null = null;
  let disposed = false;
  onMount(async () => {
    // Follow ANY running scan for this league — not only one started by this
    // mount. Switching views doesn't cancel a scan, so a re-mounted view must
    // pick it up (otherwise it showed "Scan listings" + stale results while the
    // backend kept scanning).
    const un = await listen<Poe2ScanProgress>("poe2-listings-progress", (event) => {
      if (event.payload.league !== props.league) return;
      setScanning(true);
      setProgress(event.payload);
    });
    const unDone = await listen<{ league: string; ok: boolean; error: string | null }>("poe2-listings-done", async (event) => {
      if (event.payload.league !== props.league) return;
      setScanning(false);
      setProgress(null);
      if (event.payload.ok) {
        setScanError(null);
        await loadCaches(props.league);
      } else {
        if (event.payload.error && event.payload.error !== "Scan cancelled") {
          setScanError(event.payload.error);
        }
        // A scan stopped mid-fetch saves a partial cache
        await loadCaches(props.league);
      }
    });
    if (disposed) { un(); unDone(); } else { unlistenProgress = un; unlistenDone = unDone; }
    await loadSession();
    await loadCaches(props.league);
    // A scan may already be running (started before this view was mounted)
    try {
      const running = await invoke<Poe2ScanProgress | null>("get_poe2_scan_progress");
      if (running && running.league === props.league) {
        setScanning(true);
        setProgress(running);
      }
    } catch (e) {
      console.error("[Poe2Stash] Failed to read scan progress:", e);
    }
  });

  onCleanup(() => {
    disposed = true;
    unlistenProgress?.();
    unlistenDone?.();
    // A running scan is NOT cancelled when the view unmounts (e.g. switching to
    // the Trade view to price check): it finishes in the backend and saves the
    // disk cache, which the next mount loads. League changes do cancel it.
  });

  // League change: everything shown belongs to the old league. Stop a running
  // scan (it would keep spending trade fetch budget), reset, reload caches.
  createEffect(on(() => props.league, async (league) => {
    gen++;
    if (scanning()) {
      invoke("cancel_poe2_listings_scan").catch(() => {});
    }
    setScanning(false);
    setProgress(null);
    setScanError(null);
    setListings(null);
    setSold(null);
    setSoldLoading(false);
    setSoldError(null);
    setSoldNote(null);
    await loadCaches(league);
  }, { defer: true }));

  const saveAccount = async () => {
    const acct = accountInput().trim();
    const sid = sessionInput().trim();
    if (!acct) {
      setFormError("Account name is required (e.g. Name#1234).");
      return;
    }
    try {
      // Empty POESESSID keeps the saved one
      await invoke("set_poe_session", { sessionId: sid, accountName: acct });
      setSessionInput("");
      setFormError(null);
      setEditingAccount(false);
      await loadSession();
    } catch (e) {
      setFormError(`Failed to save: ${e}`);
    }
  };

  const startEdit = () => {
    setAccountInput(accountName());
    setSessionInput("");
    setFormError(null);
    setEditingAccount(true);
  };

  const scan = async () => {
    if (scanning() || !accountName()) return;
    const myGen = gen;
    const league = props.league;
    setScanning(true);
    setScanError(null);
    setProgress(null);
    try {
      const result = await invoke<Poe2ListingsCache>("scan_poe2_listings", { league });
      if (isStale(myGen, league)) return;
      setListings(result);
    } catch (e) {
      if (isStale(myGen, league)) return;
      const msg = String(e);
      if (msg !== "Scan cancelled") setScanError(msg);
      // A scan stopped mid-fetch saves a partial cache
      await loadCaches(league);
    } finally {
      if (!isStale(myGen, league)) {
        setScanning(false);
        setProgress(null);
      }
    }
  };

  const cancelScan = () => {
    invoke("cancel_poe2_listings_scan").catch(() => {});
  };

  const refreshSold = async (force: boolean) => {
    if (soldLoading()) return;
    const myGen = gen;
    const league = props.league;
    setSoldLoading(true);
    setSoldError(null);
    setSoldNote(null);
    try {
      const result = await invoke<Poe2SoldHistoryCache>("fetch_poe2_sold_history", { league, force });
      if (isStale(myGen, league)) return;
      setSold(result);
      if (result.from_cache) {
        setSoldNote("Sold history is less than 10 minutes old — showing the saved copy.");
      }
    } catch (e) {
      if (isStale(myGen, league)) return;
      setSoldError(String(e));
    } finally {
      if (!isStale(myGen, league)) setSoldLoading(false);
    }
  };

  // ---------- derived lists ----------

  const allListed = () => listings()?.items ?? [];
  const marketItems = () => allListed().filter((i) => i.kind === "market");
  const publicItems = () => allListed().filter((i) => i.kind === "public");
  const soldItems = () => sold()?.items ?? [];

  const groupedByTab = (items: Poe2ListedItem[]): [string, Poe2ListedItem[]][] => {
    const groups = new Map<string, Poe2ListedItem[]>();
    for (const item of items) {
      if (item.tier_score < minScore()) continue;
      const key = item.tab_name || "(unknown tab)";
      if (!groups.has(key)) groups.set(key, []);
      groups.get(key)!.push(item);
    }
    for (const list of groups.values()) {
      list.sort((a, b) =>
        b.tier_score - a.tier_score || (b.listed_at ?? "").localeCompare(a.listed_at ?? ""));
    }
    return Array.from(groups.entries()).sort((a, b) => tabCompare(a[0], b[0]));
  };

  const visibleGroups = () => groupedByTab(subTab() === "market" ? marketItems() : publicItems());
  const visibleCount = () => visibleGroups().reduce((n, [, list]) => n + list.length, 0);

  const listedFooter = (item: Poe2ListedItem) => {
    const pos = item.stash_x !== null && item.stash_y !== null ? ` (${item.stash_x}, ${item.stash_y})` : "";
    const listed = item.listed_at ? ` · listed ${formatAgo(item.listed_at)}` : "";
    return `Tab ${item.tab_name}${pos}${listed}`;
  };

  return (
    <div class="stash-view">
      {/* Account setup / edit */}
      <Show when={editingAccount()}>
        <div class="stash-session">
          <div class="stash-session__title">PoE2 Account</div>
          <div class="stash-session__hint">
            PoE2 has no stash API, so this view lists everything your account has on the PoE2 trade site —
            Market (Instant Buyout) listings and items in public stash tabs, even unpriced ones.
            <br />
            <b>Market</b> and <b>Public Stash</b> only need your account name, including the #number
            (e.g. Name#1234). <b>Sold</b> also needs your POESESSID login cookie (from your browser's
            cookies for pathofexile.com).
          </div>
          <div class="stash-session__fields">
            <div class="stash-session__field">
              <label class="stash-session__label">Account Name</label>
              <input
                class="stash-session__input"
                type="text"
                placeholder="Name#1234"
                value={accountInput()}
                onInput={(e) => setAccountInput(e.currentTarget.value)}
              />
            </div>
            <div class="stash-session__field">
              <label class="stash-session__label">
                POESESSID (optional — only for Sold{hasSession() ? "; leave blank to keep the saved one" : ""})
              </label>
              <input
                class="stash-session__input"
                type="password"
                placeholder={hasSession() ? "Saved — leave blank to keep" : "Paste your POESESSID cookie value"}
                value={sessionInput()}
                onInput={(e) => setSessionInput(e.currentTarget.value)}
                onKeyDown={(e) => { if (e.key === "Enter") saveAccount(); }}
              />
            </div>
            <div class="poe2-form-actions">
              <button class="stash-session__btn" onClick={saveAccount}>Save</button>
              <Show when={accountName()}>
                <button class="stash-config__poll-btn" onClick={() => setEditingAccount(false)}>Cancel</button>
              </Show>
            </div>
          </div>
          <Show when={accountInput().trim() && !accountInput().includes("#")}>
            <div class="poe2-note">PoE2 account names usually end in #1234 — the trade search needs the full name.</div>
          </Show>
          <Show when={formError()}>
            <div class="stash-session__error">{formError()}</div>
          </Show>
        </div>
      </Show>

      <Show when={accountName() && !editingAccount()}>
        {/* Controls */}
        <div class="stash-config">
          <div class="poe2-scan">
            <div class="poe2-scan__row">
              <button
                class="stash-config__poll-btn poe2-btn"
                onClick={scan}
                disabled={scanning()}
              >
                {scanning()
                  ? progress()?.phase === "fetch" && progress()!.total > 0
                    ? `Fetched ${progress()!.fetched} / ${progress()!.total}`
                    : progress()?.total
                      ? `Searching... found ${progress()!.fetched} / ${progress()!.total} (${progress()!.searches} searches)`
                      : "Searching..."
                  : "Scan listings"}
              </button>
              <Show when={scanning()}>
                <button class="stash-config__disconnect-btn" onClick={cancelScan}>Stop</button>
              </Show>
              <Show when={scanning() && (progress()?.wait_secs ?? 0) > 0}>
                <span class="stash-status__text">
                  Pausing {progress()!.wait_secs}s to leave rate-limit room for price checks
                </span>
              </Show>
              <span class="stash-status__text">
                {listings()
                  ? listings()!.partial
                    ? `Partial scan: ${formatDateTime(listings()!.scanned_at)} (${formatAgo(listings()!.scanned_at)}) · ${listings()!.items.length} of ${listings()!.total} listings — scanning again within an hour continues from here`
                    : `Last scan: ${formatDateTime(listings()!.scanned_at)} (${formatAgo(listings()!.scanned_at)}) · ${listings()!.items.length} listings`
                  : "Not scanned yet"}
              </span>
            </div>
            <div class="poe2-note">
              GGG returns at most 100 listings per trade search, so larger accounts are scanned with several
              narrower searches (by rarity and item level) plus 1 fetch per 10 items. Scans run at low
              priority: they leave ~40% of the trade rate limit free for price checks (and your browser), so a big
              scan can take a few minutes. Later scans re-use the groups found last time. Items appear on trade a
              few minutes after being placed in a public tab.
            </div>
            <Show when={listings()?.truncated}>
              <div class="poe2-note">
                Fetched {listings()!.items.length} of {listings()!.total} listings — some groups still had more than
                100 listings after splitting (or the 1000-item cap was reached).
              </div>
            </Show>
          </div>
          <div class="stash-config__controls">
            <button
              class="stash-config__tab-btn"
              onClick={startEdit}
              data-tip={hasSession() ? "POESESSID saved" : "No POESESSID — Sold history unavailable"}
            >
              {accountName()}
            </button>
          </div>
        </div>

        <Show when={scanError()}>
          <div class="stash-status" style={{ color: "rgba(239, 68, 68, 0.9)" }}>{scanError()}</div>
        </Show>

        {/* Sub-tabs + filter */}
        <div class="stash-toolbar">
          <div class="stash-toolbar__left">
            <div class="stash-toolbar__modes">
              <button
                class="stash-toolbar__mode-btn"
                classList={{ "stash-toolbar__mode-btn--active": subTab() === "market" }}
                onClick={() => setSubTab("market")}
                data-tip="Instant Buyout listings"
              >
                Market ({marketItems().length})
              </button>
              <button
                class="stash-toolbar__mode-btn"
                classList={{ "stash-toolbar__mode-btn--active": subTab() === "public" }}
                onClick={() => setSubTab("public")}
                data-tip="Public stash tabs (in-person trade)"
              >
                Public Stash ({publicItems().length})
              </button>
              <button
                class="stash-toolbar__mode-btn"
                classList={{ "stash-toolbar__mode-btn--active": subTab() === "sold" }}
                onClick={() => setSubTab("sold")}
              >
                Sold ({soldItems().length})
              </button>
            </div>
          </div>
          <Show when={subTab() !== "sold"}>
            <div class="stash-toolbar__filter">
              <label class="stash-toolbar__label">Min T1/T2:</label>
              <select
                class="stash-toolbar__select"
                aria-label="Minimum T1/T2 mods"
                value={minScore()}
                onChange={(e) => setMinScore(parseInt(e.currentTarget.value))}
              >
                <option value="0">Any</option>
                <option value="1">1+</option>
                <option value="2">2+</option>
                <option value="3">3+</option>
                <option value="4">4+</option>
              </select>
            </div>
          </Show>
        </div>

        {/* Market / Public Stash */}
        <Show when={subTab() !== "sold"}>
          <div class="stash-items">
            <Show when={visibleCount() > 0} fallback={
              <div class="stash-empty">
                <p class="stash-empty__text">
                  {!listings()
                    ? "No listings scanned yet."
                    : (subTab() === "market" ? marketItems() : publicItems()).length > 0
                      ? "No items match the current filter."
                      : subTab() === "market" ? "No Market listings." : "No public stash tab items."}
                </p>
                <p class="stash-empty__hint">
                  {!listings()
                    ? "Click Scan listings to load everything your account has listed."
                    : (subTab() === "market" ? marketItems() : publicItems()).length > 0
                      ? "Try lowering the minimum tier score."
                      : "Items in public tabs show up a few minutes after you place them."}
                </p>
              </div>
            }>
              <For each={visibleGroups()}>
                {([tabName, tabItems]) => (
                  <div class="stash-tab-group">
                    <div class="stash-tab-group__header">{tabName} ({tabItems.length})</div>
                    <For each={tabItems}>
                      {(item) => (
                        <Poe2ItemCard
                          item={item}
                          price={item.price}
                          showPrice={true}
                          footer={listedFooter(item)}
                          footerTitle={item.listed_at ? `Listed ${formatDateTime(item.listed_at)}` : undefined}
                        />
                      )}
                    </For>
                  </div>
                )}
              </For>
            </Show>
          </div>
        </Show>

        {/* Sold */}
        <Show when={subTab() === "sold"}>
          <div class="stash-status">
            <button
              class="stash-config__poll-btn poe2-btn"
              onClick={() => refreshSold(false)}
              disabled={soldLoading() || !hasSession()}
            >
              {soldLoading() ? "Loading..." : "Refresh sold history"}
            </button>
            <span class="stash-status__text">
              {sold() ? `Updated ${formatDateTime(sold()!.fetched_at)} (${formatAgo(sold()!.fetched_at)})` : "Not loaded yet"}
            </span>
          </div>
          <div class="poe2-note poe2-note--padded">
            History refreshes are limited by GGG (15 per 3 hours). Shows your 100 most recent sales.
            <Show when={!hasSession()}>
              {" "}Needs your POESESSID — click your account name above to add it.
            </Show>
          </div>
          <Show when={soldNote()}>
            <div class="poe2-note poe2-note--padded">
              {soldNote()}{" "}
              <button class="poe2-link-btn" onClick={() => refreshSold(true)} disabled={soldLoading()}>
                Refresh anyway
              </button>
            </div>
          </Show>
          <Show when={soldError()}>
            <div class="stash-status" style={{ color: "rgba(239, 68, 68, 0.9)" }}>{soldError()}</div>
          </Show>
          <div class="stash-items">
            <Show when={soldItems().length > 0} fallback={
              <div class="stash-empty">
                <p class="stash-empty__text">{sold() ? "No sales in this league yet." : "Sold history not loaded."}</p>
                <p class="stash-empty__hint">
                  {sold() ? "" : "Click Refresh sold history to load your recent sales."}
                </p>
              </div>
            }>
              <For each={soldItems()}>
                {(entry) => (
                  <Poe2ItemCard
                    item={entry.item}
                    price={entry.price}
                    showPrice={true}
                    footer={`Sold ${formatAgo(entry.sold_at)} · ${formatDateTime(entry.sold_at)}`}
                  />
                )}
              </For>
            </Show>
          </div>
        </Show>
      </Show>
    </div>
  );
}
