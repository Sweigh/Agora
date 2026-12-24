# Fixed issues: trade API, rate limits and network

Rate limiter bugs, GGG / Cloudflare / poe.ninja changes, search correctness, sessions, purchase.

_Moved from CLAUDE.md on Dec 6 2026; sections unchanged. Index: `CLAUDE.md`._

### Concurrent Requests Bypass Rate Limit (429 Penalty) (Fixed)

**Issue:** Two rapid CTRL+D presses fired two searches concurrently. Both `acquire_slot()` calls ran before either response came back, so neither saw a `wait_until`. The second search hit 31/30 on the strictest rule, triggering a 1800s (30-minute) penalty from the PoE API.

**Root Cause:** The reactive rate limiter only sets `wait_until` in `record_response()` after getting API headers. With concurrent requests, both `acquire_slot()` calls see no `wait_until` and proceed simultaneously, causing the second request to exceed the limit.

**Fix Applied:** Added per-endpoint in-flight serialization to `rate_limit_service.rs`:
- `in_flight: HashMap<EndpointType, bool>` tracks whether a request is currently in-flight
- `flight_notify: Arc<tokio::sync::Notify>` wakes waiting callers when in-flight completes
- `acquire_slot()` loops waiting on `flight_notify` while `in_flight[endpoint]` is true, then checks `wait_until`, then sets `in_flight = true`
- `record_response()` sets `in_flight = false` and calls `notify_waiters()`
- `clear_in_flight()` handles the error path (network failure before response)

**Flow with fix:**
```
Search 1: acquire_slot → in_flight=false → set true → HTTP → record_response → sets wait_until, in_flight=false, notify
Search 2: acquire_slot → in_flight=true → WAIT → woken → checks wait_until → waits Nms → set in_flight=true → HTTP
```

**Key Files:**
- `src-tauri/src/services/rate_limit_service.rs` — in-flight tracking and `clear_in_flight()`
- `src-tauri/src/services/trade_api.rs` — error-path calls to `clear_in_flight()`

**Prevention:**
- Any reactive rate limiter must serialize concurrent requests per-endpoint so the second request always sees the first one's response data
- Always clear in-flight on ALL exit paths (success via `record_response`, failure via `clear_in_flight`)

### Webview Search Request Not Tracked by Rate Limiter (Fixed)

**Issue:** After the concurrent-request fix, user still hit 1800s penalties. Log showed search count jumping from 29 to 31 with only one Agora search in between. The extra +1 came from the trade webview.

**Root Cause:** `show_trade_webview()` in `lib.rs` pre-acquired 2 `TradeFetch` slots for the webview's expected API calls. But the PoE trade site makes **1 search + 1 fetch** when loading a URL. The webview's search request counted against the `TradeSearch` IP rate limit pool, but our code only charged it to `TradeFetch`. So `TradeSearch`'s `wait_until` never accounted for the webview's search, and the next Agora search fired too early.

Secondary bug: `acquire_slot` sets `in_flight = true`, but these phantom webview slots never call `record_response`, so the second `acquire_slot` would block forever.

**Fix Applied:**
1. Added `reserve_slot()` to `rate_limit_service.rs` — waits for in-flight and respects `wait_until` like `acquire_slot`, but does NOT set `in_flight = true` (no HTTP response follows from our side)
2. Changed `show_trade_webview()` to use `reserve_slot(TradeSearch)` + `reserve_slot(TradeFetch)` instead of `acquire_slot(TradeFetch)` twice

**Key Files:**
- `src-tauri/src/services/rate_limit_service.rs` — `reserve_slot()` function
- `src-tauri/src/lib.rs` — `show_trade_webview()` corrected endpoint types and slot reservation

**Prevention:**
- When the embedded webview loads a trade URL, it makes its own API calls from the same IP — these must be accounted for in the rate limiter
- Use `reserve_slot()` for phantom requests where no HTTP response will come back to our code
- Use `acquire_slot()` only when `record_response()` or `clear_in_flight()` will be called afterward
- The PoE trade site makes 1 search + 1 fetch when loading a search URL — track both endpoint types correctly

### Rate Limiter TOCTOU Race, Deadlock, and Lost Wakeups (Fixed)

**Issues:** Three correctness bugs in `rate_limit_service.rs`:

1. **TOCTOU race:** `acquire_slot` read `in_flight` under one lock, then set it under a separate lock. Two concurrent tasks could both read `false` and both proceed, defeating serialization.

2. **Permanent deadlock:** `record_response` returned early (without clearing `in_flight`) when the API response had no rate limit headers. All future requests on that endpoint would hang forever.

3. **Lost wakeups:** `Notify::notify_waiters()` only wakes tasks already in `.notified().await`. Between releasing the lock and calling `.await`, a notification could fire and be lost, causing the waiting task to hang indefinitely.

**Fix Applied:**
1. **Atomic check-and-set:** Rewrote `acquire_slot` and `reserve_slot` to check `in_flight` and set `in_flight = true` in the SAME lock acquisition. Uses `Result` return from the locked scope: `Err(notify)` if in-flight, `Ok(wait_ms)` if claimed.
2. **Early return fix:** `record_response` now clears `in_flight` and calls `notify_waiters()` before the early return when headers are empty.
3. **Timeout polling:** `.notified().await` wrapped in `tokio::time::timeout(200ms)` so the loop re-checks even if a notification was missed. 200ms overhead is negligible.
4. **Extracted `countdown_wait` helper:** Shared countdown logic between `acquire_slot` and `reserve_slot`.

**Key File:** `src-tauri/src/services/rate_limit_service.rs`

**Prevention:**
- When using `tokio::sync::Notify` with `notify_waiters()`, always use a timeout on `.notified().await` to handle the inherent race between lock release and await registration
- NEVER return early from a function that owns `in_flight = true` without clearing it first
- Check-then-act patterns on shared state MUST happen in a single lock acquisition

### Superseded Searches Were Still Sent (Fixed — Dec 3 2026)

**Issue:** a search waiting in the Rust rate limiter (seconds to minutes near a limit) was sent when its turn came even after the user had moved to another item; the page only dropped its answer (`tradeGen`). Every Ctrl+D + Search on an item the user then left cost a search, and a quick-check key pressed on each stash item would have queued one per item.

**Fix:** the page sends a **ticket** with each Trade-tab search (`search_trade` `ticket`, time-based `tradeTicket`, also kept across page reloads). `invalidateTradeRequests` issues a new one and calls `supersede_trade_searches`; the backend keeps the newest (`fetch_max`, so IPC arrival order doesn't matter). A search with an older ticket gives up before it's sent: `rate_limit_service::acquire_slot_cancellable` checks the cancel closure while queued (`claim_in_flight`), before recording the hit (`wait_and_record_hit`, releases in_flight, records nothing) and once a second during the countdown. Error `SEARCH_SUPERSEDED`; the page ignores it (already stale). Saved-search runs, re-sorts and live searches don't take tickets.

Also: `LAST_TRADE_REQUEST` is set **after** a search is answered (it was set before sending, so a failed or abandoned search replaced the shown one used by purchase / re-sort).

**Prevention:** a request the user can abandon needs a way to give up *before* it is sent, not just a stale-answer check after. Cancellation must release in_flight and must not record a hit.

### Auth Check Made Untracked Searches After Every Price Check (Fixed — regression)

**Issue:** 1800s rate-limit penalties kept happening even after the webview fix above. Each Ctrl+D actually cost 2 searches + 2 fetches, but the limiter only counted 1 + 1.

**Root Cause:** After every successful search the frontend calls `triggerAuthCheck()` → `check_trade_auth`, which navigated the hidden `trade-browser` webview to the **search URL** just to read login state from the DOM. Loading a search URL makes the trade site issue its own search + fetch from our IP. `check_trade_auth` (and `initiate_purchase`) never called `reserve_slot`, so this regressed the "Webview Search Request Not Tracked" fix.

**Fix Applied:**
- `check_trade_auth` no longer navigates to a search URL. It creates the webview on the trade **home** page (`trade_home_url()`, no search API calls) if needed, otherwise re-runs the auth JS on whatever trade page is already loaded.
- New helper `reserve_trade_page_load()` (reserves TradeSearch + TradeFetch) is called by `show_trade_webview` and `initiate_purchase` before navigating to a search URL.

**Key File:** `src-tauri/src/lib.rs`

**Prevention:**
- EVERY webview navigation to a `/search/` URL must call `reserve_trade_page_load()` first — grep for `.navigate(` and `ensure_trade_webview(` when adding new webview flows
- Never load a search URL just to read page state; use the trade home page

### Rate Limiter Burst Penalties, Ignored Header Families, Unthrottled Stash (Fixed)

**Issues:**
1. Near a limit the wait was `2 * window / max + 200ms` (~10s on a 60:300 rule) regardless of how bunched recent hits were. After a burst, nothing expires for minutes, so requests every ~10s still exceeded the limit → 1800s penalty.
2. Only the first of `X-Rate-Limit-{Ip,Account,Client}` was parsed; account rules were ignored when IP rules were present.
3. `reserve_slot` (webview phantom requests) didn't count its own hit and could fire concurrently with `acquire_slot`.
4. An emergency stop from an earlier 429 could clear a later, longer penalty early (the countdown task cleared unconditionally).
5. Stash (`character-window`) requests and the purchase search bypassed the limiter / ignored 429 — stash penalties land on the user's **account**.

**Fix Applied (`rate_limit_service.rs`):**
- Sliding-window model: per-endpoint `hit_log` of our own send times (acquire + reserve). Hits the API reports that our log can't explain are assumed to have happened at response time (conservative). Pure function `compute_next_allowed()` waits until `hits_in_window + 1 + headroom <= max` for every rule (unit-tested, incl. burst case).
- All header families listed in `X-Rate-Limit-Rules` are merged.
- `reserve_slot` claims in-flight while waiting, records its hit, then releases in-flight.
- `extend_emergency_stop()` stores `max(existing, new)`; stops only clear when `now >= emergency_stop_until`.
- `stash_service::send_stash_request()` wraps stash calls with `acquire_slot(StashFetch)`/`record_response`/`clear_in_flight`/`handle_rate_limited`. `StashView` stops a scan on "Rate limited"/"Session expired" and no longer rescans on every mount when cached items exist.

**Behaviour change:** after bursts, waits can now be minutes (until real hits leave the window) instead of ~10s. That is intended — it is what avoids the 1800s penalty.

**Prevention:**
- Never estimate "slots per second" from max/window — sliding windows don't refill evenly
- Every HTTP call to pathofexile.com (trade, stash, anything) must go through the limiter

### PoE2 Currency Tab Showed Only Chaos Orb (Fixed — external API change)

**Issue:** Every PoE2 currency row showed "—" except Chaos Orb; header read "1 div = 0c · 1 exa = 0c"; source label "poe2scout".

**Root Cause:** poe.ninja retired `poe2/api/economy/currencyexchange/overview` (now 404), so every fetch fell back to Poe2Scout, whose `/api/items/currency/...` endpoint now serves the website HTML. Only the synthetic Chaos Orb row survived — and that degraded snapshot was cached to disk for 45 minutes. Manual refresh only cleared the memory cache, so it couldn't escape it.

**Fix Applied (`ninja_pricing_service.rs`):**
- PoE2 now uses the same Exchange API as PoE1: `poe.ninja/poe2/api/economy/exchange/current/overview?league=&type=` over `POE2_EXCHANGE_TYPES` (Currency, Fragments, Runes, Essences, SoulCores, Idols, Ritual, Expedition, Delirium, Breach, Abyss, UncutGems, LineageSupportGems, Verisium).
- `fetch_exchange_category(is_poe2, ...)` is shared by both games. PoE2 `primaryValue` is **divine**-denominated (`core.primary = "divine"`, `core.rates` = units per divine) and is converted with `rates["chaos"]`; PoE1 is still chaos-denominated. Exalted rate = `rates.chaos / rates.exalted`.
- `has_real_prices()`: snapshots pricing nothing but Chaos Orb are never cached, and such disk caches are ignored.
- Manual refresh uses `force_clear_pricing_cache()` (memory + disk). The hourly background refresh still uses memory-only `clear_pricing_cache()` so startup can reuse a < 45 min disk cache.
- PoE2 items leave `ninja_api_type`/`details_id` unset: superseded Dec 1 2026. poe.ninja now serves PoE2 daily history on the same details endpoint, and Agora uses it (see "Price History").

**Header (Dec 2 2026):** "API" sits centred above the usage bar (stacked, to save header width), and the rates' "as of" time is the last row of the hover popup that breaks 1 div into 0.1–1.0 (`window-chrome__rate-breakdown-asof`), not beside the rates.

**Refresh cadence (Dec 1 2026):** the background loop (lib.rs) checks poe.ninja **every 10 min** with `ninja_pricing_service::currency_data_changed`: a conditional GET of the Currency category with the last ETag. Unchanged data comes back as a body-less **304** (verified). On a change it does a full refetch that also bypasses the disk cache (`force_clear_pricing_cache`) and emits `currency-pricing-updated`. A full refresh also runs every 60 min regardless. Before this it was a blind hourly refresh, and the header rates could be up to an hour behind poe.ninja (whose CDN keeps responses `max-age=1800`; data updates about hourly). The frontend also fetches at startup, from the cache when it's fresh, so the header rates appear without opening the Currency tab.

**Verisium was never fetched (fixed Dec 3 2026):** the Currency view's Verisium category (alloys, starlit ores, crests for the Verisium Anvil) showed 28 items, all "—". They came from the trade site's static data (`CurrencyTwo.json`, merged in unpriced by `merge_unpriced_currencies`), while `POE2_EXCHANGE_TYPES` had no `Verisium` type; poe.ninja prices 21 of them (checked: Celestial Alloy 4.29 div, Revered Starlit Ore 16 div). Compared every `CurrencyTwo.json` category with poe.ninja the same day: **Vaal** items are priced under poe.ninja's Currency type (fine; 2 have no price), **Waystones** have no poe.ninja exchange type (empty is expected). **Prevention:** when a league adds a currency category on the trade site, check `poe.ninja/poe2/api/economy/exchange/current/overview?league=…&type=<id>` and add it to `POE2_EXCHANGE_TYPES` (display name = the trade label, so unpriced items join the same category).

**Unpriced items in categories of their own (fixed Dec 3 2026, user report):** an item the trade site lists but poe.ninja doesn't price kept the trade site's category label, which often differs from poe.ninja's, so the Currency view had categories holding only unpriced items: "Abyssal Bones" with just Preserved Vertebrae (poe.ninja: Abyss), "Vaal", "Lineage Support Gems" (poe.ninja: Lineage Gems). Now an unpriced item joins where its trade-site siblings were priced (`sibling_categories` / `sibling_category`): the category ≥ 90% of them share; if split (PoE2 Vaal = Soul Cores + Currency, Ritual = Omens + Idols; PoE1 Fragments & Scarabs), the sibling category named in the item's name, singular ("Soul Core", "Omen", "Idol", "Scarab"); else the old label mapping (`normalize_category_for_merge`, which gained Vaal → Currency). Not the majority: a PoE1 fragment would join the more numerous scarabs. Checked on the real Forbidden Rites data: every unpriced item lands in a poe.ninja category. Test `unpriced_items_join_their_siblings_category`. **PoE2 Waystones are no longer listed** (`skip_trade_category`): valued by tier and mods (trade search), never priced by poe.ninja, always 16 empty rows. The trade list's `sep` entries ("Augments", "Soul Cores" …) are section headings, already dropped by the loader. **The price cache kept the old categories:** `PricingCache_*.json` stores the merged unpriced items with their categories, and the merge skips names it already has, so after the fix the app (restarted on a < 45 min cache) still showed Abyssal Bones / Vaal / Waystones. A cache loaded from disk is now re-merged (`remerge_unpriced`: drops unpriced items not from poe.ninja, merges with the current rules and trade list, rebuilds the categories). **Derived data in a cache must be re-derived on load, or rule changes wait for the cache to expire.**

**PoE1 categories are discovered, not listed by hand (Dec 5 2026, user report: 3.30 Covens' Threads, Astrolabes … never appeared; Beasts, Wombgifts, Maps showed "No poe.ninja data").** Causes: the trade site's "Fragments, Threads & Mapping" was mapped to poe.ninja's Fragment + Scarab only (Scarabs are gone), Allflame Embers lost their own trade category, and Beasts / Wombgifts / Corpses / Viscera / Invitations / Maps are poe.ninja **item lists** (`stash/current/item/overview`), which Agora never read. Now `fetch_poe1_pricing` asks every candidate once a day per league (`poe1_candidates`: the trade categories' known types, `POE1_EXTRA_EXCHANGE`, the old fallback list, and **guesses from the trade site's own labels**, `label_guesses`: "Fragments, Threads & Mapping" → Fragment / Thread / Mapping, so a new league's kinds are tried without an update; exchange and item lists both) and keeps those that answered with prices in `Data/NinjaTypes_<league>_poe1.json` (re-checked after 24 h, or after 1 h while the league is still filling: see "New League's poe.ninja Categories Stuck on Currency for a Day"; a failure is kept to retry; a 4xx from the item endpoint = no such category; an item list that adds no new names isn't kept). Item lists: one row per name, the most-listed line (`item_rows`: Wombgifts come in four item levels, one Viscera item in 296 mod variants), no exchange history or volume. Checked live on Covens (`live_poe1_discovery`, `#[ignore]`): Threads 10, Astrolabes 10, Ducats 1, Allflame Embers 11, Beasts 51, Wombgifts 4, Invitations 4, Corpses 102, Viscera 421, Maps 35, Unique Maps 26, Blighted Maps 16 priced; kept item lists exactly the 8 real ones. Still "No poe.ninja data", correctly: Heist contracts / Sanctum tomes (the trade site lists them per level), Reliquary Keys, Blessings, shards, legacy orbs. **PoE2 discovers its exchange categories the same way** (same day, user's request): `poe2_candidates` = `POE2_EXCHANGE_TYPES` + the trade site's PoE2 category ids (poe.ninja uses the same names for most) + plural label guesses (`label_guesses_as(…, false)`: "Abyssal Bones" → AbyssalBones), kept in `Data/NinjaTypes_<league>_poe2.json`. Exchange only: PoE2's poe.ninja item lists hold only uniques (UniqueTablets, UniqueCharms …; Waystones / Tablets / Talismans 404), which the unique price card covers. Checked live on Runes of Aldur (`live_poe2_discovery`, `#[ignore]`): the same 14 categories as the fixed list, nothing new this league.

**The category dropdown lists only categories with a price** (`priced_categories`, used by the PoE1 / PoE2 builds and `remerge_unpriced`; user, Dec 5 2026: "several categories listed without any values"): Heist Contracts, Sanctum Tomes, Legacy Items have none in Covens; their items stay under All and in the search, and a price check of one opens All (`focusCurrency`). **A split trade category's unmatched items join the sibling named first in its label** (`sibling_category`: Reliquary Keys / Blessings in "Fragments, Threads & Mapping" → Fragments; there was a "Fragments, Threads & Mapping" category of only unpriced rows next to Threads). Agora's own wording wins over a trade id used as a name ("EnshroudingCrystals" → "Enshrouding Crystals").

**Known gap (closed Dec 11 2026):** the Poe2Scout fallback stayed broken (its API moved; new location unknown) and was removed: see "Made-Up Exalted Rate and Refetches While a League Has No Prices".

**Prevention:**
- Check `core.primary` — never assume Exchange API values are in chaos
- Never cache a snapshot that priced nothing; a transient failure then sticks for the cache lifetime
- When prices look empty, curl the endpoint first — external APIs drift between leagues

### Search Correctness Batch — Nov 2026 Audit P1 (Fixed)

All in `src-tauri/src/services/trade_api.rs` unless noted; regression tests live in `mod search_correctness_tests` (realistic Ctrl+Alt+C clipboards, in-memory filter DBs).

| Bug | Root cause | Fix |
|---|---|---|
| "Adds 30 to 60" searched as {min:30,max:60} | Trade API compares multi-value stats against the **average** | `mod_search_value()` averages, sets min only. Slider stays in first-value space (tier data covers the first value); backend adds `value_offset` (avg − first) to user adjustments — if the slider ever shows the average, remove the offset |
| "20% reduced X" searched as min:−20 (matched everything); "−10% Fire Res" as min:10 | `.abs()` dropped signs; antonym matches negated but not swapped; `is_negative` never set | **SEARCH THRESHOLD RULE** (comment block ~line 1181): keep sign; positive → `min`, negative → `max`; antonym swap → `(−max, −min)`. All bounds incl. user adjustments go through `resolve_search_bounds()` |
| PoE2 rune mods searched as `explicit.*` | FiltersTwo.json label is now **"Augment"** (`rune.stat_*`) | Map to "Augment" (alias "Rune"); parse `(rune)` and `(augment)` (`affix_flag.rs`) |
| PoE2 Foci local ES searched as global | Item class "Foci" doesn't contain "focus" | `"foci"` in `armour_classes` (`item_flag.rs`) |
| Searches failed with 400 on Purity uniques, Bitterdream, tinctures | Hard-coded IDs in `stat_ids.rs` no longer in the DB; `COOLDOWN_RECOVERY1` was actually cast speed | `switch_entry_id_checked()` only switches to IDs `filter_service::stat_id_known()` confirms; missing constants (`stat_ids::ALL`) logged at DB load |
| Unique "Movement Speed" searched as `pseudo.*` | Category-agnostic fallback took the first entry (Pseudo) | Fallback excludes Pseudo, ranks Explicit > Implicit > others; `check_mod_searchability` uses the same rule (`has_searchable_candidate`) so UI and search agree |
| "Superior Vaal Regalia" / PoE2 "Exceptional Warlock Leggings" → 400 | Only "Synthesised " was stripped (`item_data.rs`) | Strip "Superior " and "Exceptional " on Normal items, any order. Safety net: `base_service::resolve_unknown_base_prefix()` — for non-unique equipment whose type isn't a known base, use the longest contained known base (handles future prefixes). Skipped when no base list is loaded for that game. Tests must not install generic base names ("Ring") into the global cache — the safety net would shorten other tests' items |
| Unidentified uniques → 0 results | `name` fell back to the base type | Omit name; type + rarity unique |
| Magic maps/waystones → 400 | Base extraction skipped for maps | Extract for maps; PoE1 "Blighted"/"Blight-ravaged" stripped and searched via `map_blighted`/`map_uberblighted` (verified against `/api/trade/data/filters`) |
| PoE2 magic items matched against PoE1 bases | One global base cache | Per-game caches (`base_service.rs`). PoE2 chain: BasesTwo.json → trade items download (`gem_data_service` now saves `base_types`) → `Waystone (Tier N)` → PoE1 list (logged) |
| PoE2 charm header lines parsed as mods | `skip_mods` only for flasks | `ItemFlag.charm` skips the first section |
| "against" → "alosest" | Antonym swap replaced substrings | Whole-word regex |
| PoE2: no socket filter; Spirit and Attack Speed chips did nothing | Socket UI was `!isPoe2()`-only and only built PoE1 `socket_filters`; `EquipmentFilterOptions` had no `spirit`/`aps` fields, so the PoE2 builder silently dropped them | PoE2 sockets → `equipment_filters.total_augment_sockets` (all sockets incl. socket-bound augments; `rune_sockets` = "Augmentable" only), verified live. `spirit`/`aps` added. Socket section shown for PoE2 items with sockets (no Links). **When adding a UI filter chip, add a builder test asserting it reaches the request JSON** |
| PoE2 Foci searched with "Any category"; ES filter matched every item type and the PoE2 trade site didn't display it | `src/utils/itemCategoryMap.ts` had "focii"/"focus" but the clipboard class is "Foci"; the map was shared by both games, so PoE2 daggers sent PoE1's `weapon.basedagger` and PoE1 life/mana/utility flasks sent `flask.life` etc. (PoE1 only has `flask`) — invalid ids silently don't apply | Map rebuilt from GGG's live category lists per game (`POE1_CATEGORIES`/`POE2_CATEGORIES`); `mapItemClassToCategory(class, isPoe2)` only returns ids valid for that game (parent or "" fallback); category picker lists only the current game's categories. Ticking an Armour/Weapon stat with no category adds the item's category. Settings "Include Category / Base Type / Rarity" are now honoured (were saved but never read). Base-type search maps PoE2 `weapon.dagger` to `weapon.basedagger`/`runedagger` bases |

**Silently-ignored filter keys (found by `*_every_filter_key_exists_in_trade_api` tests):** the trade API ignores unknown filter ids without an error, so these never applied:

| Sent | Fix |
|---|---|
| PoE1 `misc_filters.area_level` | PoE1 → `map_filters.area_level` (PoE2 stays in misc) |
| PoE1 `foulborn_item`, `transfigured`, `gem_soulcore`, `builtInSupport`, `foil` | serde renames → `mutated`, `gem_transfigured`, `gem_vaal`, `gem_imbued` (true), `foil_variation` (only "No" → `none` is expressible) |
| `memory_level`, `synthesised_item`, `alternate_art`, `map_iiq` sent for PoE2 | PoE1 only |
| `map_magic_monsters`, `map_rare_monsters` sent for PoE1 | PoE2 only |
| `map_more_maps`, `map_more_scarabs` (Nightmare maps) | Exist in neither game — removed (UI chips removed) |

The tests snapshot `GET /api/trade/data/filters` and `/api/trade2/data/filters` (`POE1_API_FILTERS`/`POE2_API_FILTERS` in `search_correctness_tests`), enable every stat filter and toggle via JSON, and assert every emitted key exists. **Refresh the snapshot when a league adds filters.**

**Filters tab layout:** since Nov 30 2026 the sections are rendered from GGG's own definitions (see "Trade Filters (Data-Driven)" under Features), so section order and labels match each game's trade site automatically.

**Frontend (`AppRefactored.tsx` and components):**
- Hybrid-mod 2nd-line slider wrote the 1st line's min → each `StatLine` reports its own index; continuations rendered with `<Index>` so the slider isn't remounted mid-drag
- Row toggle could stick on → `setModsEnabled(indices, target)` sets the whole group
- Slow responses overwrote newer items (searches can wait minutes in the limiter) → `itemGen` / `tradeGen` / `pricingGen` counters captured before the first `await` and re-checked after each; sequence counters so only the latest flow clears loading flags
- No-item searches mixed PoE1/PoE2 → single `activeIsPoe2()` (incl. league formatter)
- Game switch kept the other game's prices/map mods → cleared and refetched; `PricingSnapshot` now carries `league`/`is_poe2` so the background listener ignores other leagues/games
- League change kept old results/URL → `invalidateTradeState()`; StashView resets via `on(() => props.league, …, { defer: true })`
- Second purchase left the first stuck "loading" → one purchase at a time (the webview result event carries no listing id)

**Prevention:**
- Never send per-value bounds for multi-`#` stats; never `.abs()` a mod value
- Re-check FiltersTwo.json/Filters.json category labels and `stat_ids` load warnings after each league patch
- Async UI flows: capture a generation before the first `await`, re-check after every `await`
- Props/signals read after an `await` are not tracked in Solid — use `on()` explicitly

### No Way to Update an Expired POESESSID (Fixed — Dec 5 2026)

**Issue (user report, PoE1 Stash):** Load Tabs answered "Session expired or invalid. Please update your POESESSID.", but the Stash view had no place to enter one: the session form showed only before connecting, so the only way was Disconnect, then connect again. (Settings has no POESESSID field: the Stash view is the only place it's entered.)

**Fix (`StashView.tsx`):** an **Update Session** button beside Disconnect opens an update form under the config bar (account name prefilled, a new POESESSID, Save / Cancel), and the form **opens by itself** when pathofexile.com refuses the saved session (the backend's 403 error, also inside "Error scanning …", which keeps its "Session expired" prefix for this). It then explains why (expired: it changes when you sign out or in; or another account than the one named) and says **Save and Retry**, which re-runs what failed (the tab list, else the scan of the chosen tabs). Both forms share the fields and the "To find it" steps (F12 → Application / Storage → Cookies → POESESSID). The session hint, label and error text went from 10 px to 11 px (read text). Checked in the preview with a mocked 403: the form opens prefilled, Cancel / Update Session / Save work. **Untested in the app** against the real 403.

**Prevention:** an error that asks the user to change something must offer the control to change it right there.

**The stash now uses the Trade Site login first (Dec 5 2026, user's request).** `services/poe_session.rs` reads the POESESSID cookie of the WebView2 profile (`trade_site_session`: the `trade-browser`, `trade-bridge` or **`main`** webview: every Agora webview shares one profile, so a login from an earlier session is found before the Trade Site tab is opened) and lists the candidates (Trade Site login, then the saved one); live search's `session_candidates` now calls it too. `stash_service::get_stash_page_any` tries each for every stash request (tab list, tab items, the portfolio's stacks): a 403 costs one request and moves on, and the session that worked last goes first next time (`LAST_GOOD_SESSION`, memory only). Errors say what was tried (`session_error`: "Not signed in: …" or "Session expired or invalid: neither your Trade Site login nor the saved POESESSID can read X's stash."; test `session_errors_name_what_was_tried`). The webview's cookie is never stored. New command `get_poe_session_status` → `{trade_site, saved, account}` (never a session id). Stash view: **connected = the account name is known** (POESESSID optional: "Optional: you're signed in on the Trade Site"), the status line says which session is used, the form's "Easiest: sign in on the Trade Site tab" with a **Sign in on the Trade Site** button (`onOpenTradeSite` = AppRefactored `openTradeLogin`, the trade home page: no search), and the status is re-read on window focus and before Load Tabs. Disconnect forgets the account and the saved POESESSID, not the Trade Site login. Checked: `cargo test`, `tsc`, the preview (both refused messages, the button). **Untested in the app:** that `cookies_for_url` on the main webview returns the trade site's cookie, and a real stash read with the Trade Site login.
- **First try in the app (Dec 5 2026):** the Trade Site login was found and accepted (the status line said "using your Trade Site login"), but Load Tabs failed with "Failed to parse stash tab response: error decoding response body": reqwest's `.json()` hides the cause. Now `get_stash_page` reads the body as text and `parse_stash_page` parses it **leniently** (an item or tab that doesn't fit `CharWindowItem` / `CharWindowTab` is skipped and logged, not a lost tab; test `stash_page_parse_skips_odd_items_and_rejects_web_pages`); an unreadable answer logs its HTTP status, content type, size, serde's error and its first 400 characters to `stash_tier_log.txt` ("Unreadable stash answer …"); a web page gets its own message; a redirect off `/character-window/` (e.g. to the login page) counts as a refused session, so the next candidate is tried. With that, the tab list loaded (in the game's order), and the log showed the cause: **"Skipped 87 stash items: invalid type: map, expected a string"**: GGG moved PoE1's character-window items to the object form of mod lines (`{"description": "...", ...}`), as PoE2's trade fetch did in Nov 2026 (see "Trade Results Showed 'No mods'"). The four mod lists now go through `mod_lines` (strings or objects with `description` / `text`, markup stripped; test `mod_lines_accept_strings_and_objects`), and a skipped item's log line lists its fields and their kinds (`json_kind`), since serde doesn't name the field. **Unverified:** that the mod lists were the only changed fields (scan a tab and check the log for "Skipped"), and whether the objects carry tiers (`mods[].tier`, as in PoE2) that could replace the text-based tier analysis.

### Ended League Stayed Selected (Fixed — Dec 7 2026)

**Issue (user report):** the first launch after PoE2's Forbidden Rites league ended still showed Forbidden Rites, and its leagues list still had the ended leagues (Forbidden Rites, HC Forbidden Rites, Runes of Aldur, HC Runes of Aldur). The startup download had already saved GGG's new list (only Standard and Hardcore) to `LeaguesTwo.json`. Prices also kept coming from the ended league (the header rates).

**Root causes:**
1. **Timing:** the main window loads at app start (hidden) and read the league list **before** the startup download (`refresh_leagues`, in the splash phase) replaced it, i.e. the copy cached from the last session. Nothing told the window to reload it afterwards. The window's own check (saved league not listed → the first listed) was right, but ran against the old list.
2. **Only shown, never saved:** that check changed what's on screen, not `selected_league_poe2` in `AgoraTauri.json`.
3. **The background price refresh read the saved league unchecked** (`config_service::get_selected_league(..).unwrap_or_else(get_default_league)`): `get_default_league` validated, but only ran when nothing was saved. So it kept fetching the ended league's prices from poe.ninja.
4. Choosing the league already shown in the list didn't save it (`handleLeagueChange` returns when the choice equals the selected one, and a `<select>` fires no change for the current option), so a user couldn't fix the saved value by picking it.

**Fix:**
- `league_service::retire_ended_league(is_poe2)` runs at startup right after a **successful** league download (never against a failed or cached list): a saved league GGG no longer lists is replaced by `fallback_league` and saved. The fallback keeps the kind of league: `HC …` / `Hardcore…` → Hardcore, `Ruthless…` → Ruthless, `HCRuthless…` → HardcoreRuthless, else Standard; then Standard, then the first listed (tests `test_fallback_league_*`).
- The startup notice says so ("PoE2 league Forbidden Rites has ended: now using Standard"). It's a warning, so a quiet start (with Windows) shows it too.
- The backend then emits `leagues-updated` to the main window. `AppRefactored.tsx` listens **before** its first league load (an earlier signal is then already in the list that load reads; a later one reloads it). `reloadLeaguesAfterDownload` waits for any league load in flight, shows the new list and calls `handleLeagueChange` with the saved league (stash cache, trade state, prices, price history and the unique price follow it, as for a manual change).
- The price refresh uses `get_default_league` for both games: the saved league while listed, else the one taking over; with no list at all, the saved league (no longer "Standard").

**Checked:** `cargo test` (450 passed), `tsc`, `AppRefactored.tsx` compiled through Vite's Solid plugin. **Untested in the app:** a real launch after a league ends (the notice, the list switching while the window is open, the prices following).

**Not covered:** a league ending while Agora is running (the list is only downloaded at startup); the next start handles it.

**Prevention:** a value saved from a list that changes (leagues, anything GGG retires) is checked against the fresh list in the backend, and the replacement is **saved**, not only shown. Data the window loads at startup must be reloaded when a startup download replaces it (listen before the first load).

### PoE2 Stash Is Not Available (Investigated — Nov 2026)

The official API's stash endpoints are documented "PoE1 only". The legacy `character-window/get-stash-items` endpoint was probed live: `realm=poe2` with a PoE2 league → **400 Invalid query**; `realm=poe2` with Standard → **200 but PoE1 data** (PoE1 tabs and items, all icons PoE1). There is no way to read a PoE2 stash directly — the PoE2 Stash tab uses the account's trade listings and sale history instead (see "PoE2 Stash View" under Features). Do not "fix" this by passing `realm=poe2`. Account rate limits on this endpoint: `30:60:60,100:1800:600` (Account), `45:60:120,180:1800:600` (Ip).

### Split Scan Hit the 60s Search Limit (429, 600s Penalty) (Fixed)

**Issue:** A PoE2 listings scan ran trade searches up to 13/15 on the 60 s rule (PoE2 search IP rules: `5:10`, `15:60`, `30:300`, `600:21600`). Other traffic on the same IP (the user's browser on the trade site, the webview) took the last slots → 429 and a 600 s emergency stop on **all** price checks. After an app restart the limiter started empty and didn't know about the earlier usage.

**Root Cause:** Scans used foreground headroom (1 slot free per rule). Limiter state was in memory only. Every scan re-ran the whole split from scratch.

**Fix Applied:**
- `rate_limit_service::send_limited_background()` keeps `max(1, ceil(max × 0.4))` slots free per rule (`BACKGROUND_RESERVE_FRACTION`; 15:60 → 9 usable, 30:300 → 18). It never holds in-flight while waiting, and only goes when the endpoint is idle and no foreground caller is queued, so a price check waits behind at most one scan request. A background wait over `max_wait_ms` errors instead of waiting. Foreground (`send_limited`) behaviour is unchanged (`reserve_fraction = 0.0`).
- Limiter state is persisted to `%APPDATA%\Agora\RateLimitState.json` (at most once a second; immediately when a stop changes) and restored synchronously in `init`. Expired snapshots and stops are dropped; times that can't be mapped back (clock skew, reboot) become "now" (the conservative direction); stops are never shortened.
- Scans seed from the remembered partitions; the full split runs only if they miss listings.
- Pre-scan check (`background_budget` + `budget_refusal`): refuses with "try again in about X min" only for rules whose window is longer than the 10-minute scan wait cap (the 6 h rule). Shorter rules can't stall a scan beyond their window, so the scan paces itself through them. A wait over 10 minutes mid-scan stops the scan with a message.

**Open (Nov 30):** a later scan found all 447 listings in 25 searches, then got **429 + Retry-After 600 on its 6th fetch with NO X-Rate-Limit headers**, while GGG's last reported fetch state was 5/12 per 4 s (rules `12:4`, `16:12`, `50:300`, `1000:21600`). So a limit not in the published headers fired. Possibly burst-related: 6 fetches were sent in 1.2 s. Mitigations: `BACKGROUND_MIN_GAP` (1.5 s between background requests on an endpoint); partitions saved right after the search phase, so a failed fetch phase doesn't repeat the searches; every 429 is logged with headers and body to `%APPDATA%\Agora\rate_limit_log.txt` (`log_429`). Check that log before changing limiter logic again.

**Prevention:**
- Long-running or automatic work must use background priority, never `send_limited`.
- Never assume the limiter starts empty: GGG's windows outlive the process.
- Leave room for traffic the limiter can't see (the user's browser shares the IP).

### Cloudflare's Unposted Limit: Verified Searches (Fixed — Dec 22 2026)

**Issue (user report):** ordinary price checking got "Rate limited (429)" for 600 s again and again (Nov 30, Dec 3, 5, 12, 15, 20, 21, 22) while every counter GGG sent was far under its posted limits. A trade search in a browser and in the game worked during the block, on the same connection.

**Cause:** the block is Cloudflare's, not GGG's limiter. It has no `X-Rate-Limit-*` headers, `Retry-After: 600`, and the header set of Cloudflare's own error responses. (It isn't a challenge either: no `cf-mitigated`, a JSON body.)
- **What fits the log:** both blocks on Dec 22 came on the **31st** direct request, searches and fetches together (17:27:58, and 17:58:25 on a fetch). The second run took 8 min 18 s with only 4 requests in its last 5 min, so the window is longer than ~8 min; 31 within 20 min passed at midday, so it is shorter than that. Working figure: 30 per 10–15 min. Inferred from one day's log; Cloudflare and GGG publish nothing.
- **Agora's own requests are always unverified:** its HTTP client has no cookies, so passing the check in the Trade Site tab never helped them.
- **The API doesn't say so.** Unverified, `/trade` answers 403 + `cf-mitigated: challenge`, but the API lets requests through and counts them (`/api/trade2/data/leagues` even comes from Cloudflare's cache: useless as a test of verification).
- Other tools hit it too: StashOfExile2 (`soe2/net.py`) caps itself at 12 searches per 5 min.

**Fix:**
- **`services/search_view.rs`:** logged-out searches and fetches run as same-origin `fetch()` in a hidden webview (`search-view`) that has passed the check. It has **its own WebView2 profile** (`search-view` in the app's local data), so it doesn't share the Trade Site tab's login unless the user wants that ("Search With Your Account" below); the user passes the check there separately. Requests with a login (live searches) keep their route.
- **Verified = `/trade` loads in that view.** Looked at again before a search when the last look is over 5 min old (at most 4 s of waiting, then the search goes directly); while not verified, in the background at most once a minute.
- **Direct budget** (`rate_limit_service`: `DIRECT_MAX` 28 per `DIRECT_WINDOW` 15 min, searches + fetches, a search needs room for 2; saved in `RateLimitState.json`; the PoE2 scans count too). Used up → `search_view::pause`: the banner asks for the check and the search runs again once it's passed (`resumeAfterCheck`, by the words "browser check"; a pause with nothing to pass must not contain them, tested).
- **GGG's posted limits** are kept by the limiter on every route, as before.
- **UI:** banner (states `needed`, `paused`; event `search-check`), "Open the check" opens it in a dialog of its own (since Dec 24 2026, see "The Check Flashed Raw Text" below). Waiting for the user reads the page in the view; the trade page is asked for only once it seems passed. Settings → Verified Searches (`verified_searches`, on).
- **Message:** a 429 without GGG's headers now says Cloudflare paused Agora, without raw JSON.
- **`request_log.txt`:** one line per trade request (time, endpoint, route, status, GGG's counters; no search contents).

**Confirmed in the app (Dec 22 2026, dev build, `request_log.txt`):** the check passes in the view; 31 requests within 6 min went through it (both blocks had come on the 31st, in about 6 and 8 min), 36 within 15 min, 131 in all without a 429. Not tried: a faster or longer run, the pause banner (direct budget used up).

**Correction (Dec 24 2026): that run was signed in.** The view has its own profile, but nothing kept the user from signing in inside it: the trade page, Log in link included, stayed on screen for a moment after the check. Since the check of Dec 22, 19:18, its answers carry limits twice as high (100 fetches / 5 min instead of 50, a 3 h instead of a 6 h window) and a fifth rule (3 per 5 s on searches, 6 per 4 s on fetches), while direct requests kept the anonymous ones to the same minute. Before that the view got the anonymous limits too, so it isn't the check that raises them. Confirmed the same day: `request_log.txt` now ends each line in `rules=`, and the view's answers say `Account,Ip` (direct ones `Ip`). So "31 requests without a block" is shown for this view as it is, not for a verified logged-out one (its longest run was 16 in 10 min).

**Prevention:** a 429 without `X-Rate-Limit` headers isn't GGG's limiter: compare its headers, count ALL direct requests over 15 min, and don't tune GGG margins for it. The user passes the check; never automate it or copy `cf_clearance` into Agora's client.

### The Check Flashed Raw Text and the Trade Site Tab (Fixed — Dec 24 2026)

**Issue (user report):** "Open the check" first showed a moment of raw text, and passing it flashed the Trade Site tab before going back to the search.
**Cause:** (1) `search_view::show` put the view on screen right after `navigate()`, while it still held its idle page (`robots.txt`). (2) The check borrowed the Trade Site tab: the UI switched there, kept showing it while the passed check was looked at (every 2 s) and the idle page reloaded, then switched back.
**Fix:** `SearchCheckDialog`, over whatever the user is doing; no tab or view changes. The view comes on screen only while it holds Cloudflare's page (`watch_shown` every 250 ms, `belongs_on_screen`; a new page starting to load takes it off at once), so neither the idle page nor the trade site is shown. A page that doesn't load within 10 s is shown as it is. A hotkey that brings up something else closes the dialog.
**Checked:** `cargo test`, `tsc`, the dialog in the web demo at 1100 x 720 and 640 x 600 (area, Escape, closing on a pass, the tab stays). **In the app (Dec 24 2026, dev build):** a real check was passed and the view became verified (11:39:30 asked, 11:40:30 passed); whether anything still flashes is for the user to say.
**Prevention:** `navigate()` returns before the old page is gone: never put a webview on screen until the new page has loaded.

### Search With Your Account (Dec 24 2026)

**Why:** the search view turned out to be signed in, by accident (see the correction above). **User's decision: recommend being signed in, allow both.**
- **The choice:** `search_account` (config; `None` = not asked). Asked once, in a banner after a passed check: "Use my account" (recommended) / "Search signed out". Settings → "Search With Your Account" changes it. The question is short (user's request); the limits, and that GGG counts the searches as the account's, are in its "i" (`SEARCH_ACCOUNT_TIP`, shared with Settings). Not shown on the Trade Site tab, whose native page would cover the tooltip.
- **One login:** yes copies the Trade Site tab's login cookies into the search view's profile (`search_view::copy_login`, `poe_session::replace_login`): on the choice, when the tab reports a login, and before each look at the check. Not signed in on the tab: Agora opens its login page and notices the login (`continueAccountLogin`, the login script every 4 s for up to 5 min, no API calls).
- **No** deletes those cookies from the search view only (never `/logout`, which would end the tab's session too), and again if GGG still answers as signed in.
- **Signed in or not is read from GGG's answers:** `X-Rate-Limit-Rules` contains `Account` (`note_account`). Limits then: 60 searches and 100 fetches per 5 min instead of 30 and 50.
- **Not Tauri's `set_cookie`:** the cookie crate drops the domain's leading dot, and WebView2 treats `pathofexile.com` and `.pathofexile.com` as different (not sent to `www.`).
- **A login is two cookies: `POESESSID` and `POETOKEN`** (a token for the trade API). The first version removed only POESESSID, reported success, and every search stayed signed in (user's test, Dec 24 2026, 11:56: choice off, `rules=Account,Ip`). Both are now copied and removed, as the very cookies the profile holds (exact domain and path), the removal is read back (`replace_login`), and `rate_limit_log.txt` says which cookies went (names only, never values).
- **Prevention:** check a sign-out by what the site answers (`rules=`), not by the call that deletes something.
- **Checked:** `cargo test`; `real_webview2_login_is_copied_and_removed` (ignored by default: a real WebView2, made-up cookies, a throwaway profile; Cloudflare's pass survives); `tsc`; the banner, setting and login path in the web demo with faked answers. **Confirmed in the app (Dec 24 2026, dev build):** off → every answer through the view `rules=Ip`, on → `Account,Ip`, no block, and no new Cloudflare check. That test also showed the signed-out view's anonymous session being thrown away after every search (each login check on the Trade Site tab signed it out again): signing out now happens only on the choice, or when GGG still answers as signed in (untested in the app). Unproven: that a signed-out verified view avoids Cloudflare's block.

### PoE2's New Trade Site, pathofexile2.com: Findings and Plan (Dec 24 2026)

**Measured (a few direct, logged-out requests):**
- **No rate-limit gain.** Same policies and rules on both sites (search 5/10 s, 15/60 s, 30/300 s, 600/6 h; fetch 12/4 s, 16/12 s, 50/300 s, 1000/6 h), and **one shared count per IP**: the first requests on the new site continued Agora's count from the old one in every window.
- **Logged-out search and fetch work** there (`POST /api/trade/search/poe2/<league>`, `GET /api/trade/fetch/<ids>?query=…&realm=poe2`). A listing has the same id and the same fields on both.
- `data/stats`, `items`, `static`, `filters` are byte-identical. **`data/leagues` answers 401 logged out** (keep the old address for it).
- `/trade` isn't behind Cloudflare's check for an unverified client (the old `/trade2` is); `/login` is. So `search_view`'s test "the trade page loads" would prove nothing there.
- **Unknown:** whether Cloudflare's unposted limit applies there; whether logged-in live search, whisper and the login check work the same.

**Plan (not started; steps 2 and 3 need the user's go-ahead):**
1. **Links.** `decode_trade_url` accepts `https://pathofexile2.com/trade/search/poe2/<league>/<id>` (today such a link can't be saved in Agora); links that open in the browser use the new site for PoE2.
2. **Trade Site tab, login, purchase and live search for PoE2, together** (they share the login): `trade_home_url`, `validate_trade_url`, the search page URLs, `build_auth_check_js` (selectors to be re-read on the new page), the host check in `build_direct_purchase_js`, `initiate_purchase`, `live_url` / `Origin`, `poe_session` (a session per site). The user signs in on the new site once. That site's own cookie goes back to it only; the pathofexile.com login still goes only to pathofexile.com (PoE1, stash). CLAUDE.md's session rule changes with it. Old address as a fallback until it's confirmed.
3. **Searches, fetches and data stay on the old address** while it answers: nothing to gain, and the verified view is proven there. First put the PoE2 host and API base in one place (now ~10 call sites), so a switch is one change if GGG retires `/api/trade2`.

### Repeated Quick Check Hit GGG's Unpublished Fetch Limit (Mitigated — Dec 5 2026)

> **Dec 22 2026:** the header-less 600 s blocks below are now put down to Cloudflare, not GGG (see "Cloudflare's Unposted Limit" above). The repeat and margin rules stay.

**Issue (user testing the limiter):** price checking one item over and over got 429 + Retry-After 600 (code 3) on a fetch, **with no X-Rate-Limit headers**, instead of Agora making the user wait. Agora's limiter did nothing wrong by GGG's published rules: the quick check reused its search (`QUICK_CHECK_REUSE`), so each check only fetched the same 10 listings again: 13 fetches in ~14 s, and GGG's last reported state was 11/16 per 12 s and 4/12 per 4 s. The same header-less 429 hit twice before on fetches (PoE2 listing scans, Nov 30 2026: 6 fetches in 1.2 s). **GGG enforces a fetch limit it doesn't publish**; its shape is unknown (sustained rate, repeated identical requests, items per window …).

**Mitigation:**
- **Trade fetches keep a share of every published rule free, also in the foreground** (`FOREGROUND_FETCH_RESERVE_FRACTION`; background 0.55). It was ~40% (16/12 s → 9, 12/4 s → 7, 100/300 s → 60), which held a busy live search to ~12 listings a minute; **since Dec 10 2026 it is ~10% (the user's decision, to be watched in the 1.0 league): 16/12 s → 14, 12/4 s → 10, 6/4 s → 5, 100/300 s → 90.** If the unpublished limit strikes again (a 429 with Retry-After 600 and no rule headers in `rate_limit_log.txt`), note what was running and raise it back. A price check needs one fetch, so normal use never waits; searches keep the published limits (one slot of headroom). Test `foreground_fetches_stay_under_the_published_rules`.
- **The very same page is answered from memory for 60 s** (`fetch_trade_results`, `RECENT_FETCHES`, key = search id + listing ids + game + searched stats; test `only_the_very_same_page_is_reused_and_only_briefly`). A repeated quick check now costs no request. **Every real search clears it** (`forget_recent_fetches` in `post_search_inner`): GGG's search id is the query itself (gzip + base64), so a fresh search of the same filters gets the SAME id and, with the same listings on top, would have been answered from memory (first version, corrected the same day). Fresh results: click the Search tab again (↻) or **Search again** in the price summary; each is 1 search + 1 fetch, and the search limits (14 a minute with Agora's one slot of headroom) bind long before the fetch margin. **The quick check hotkey pressed again on the item just looked up searches afresh** (user's request, same day): `handleItemCopied` compares the copied text with the previous lookup's (`lastLookupText`, any hotkey) and `runQuickCheck(fresh)` then runs a real search (no `reuseRecent`). Checking a different item, or going back to an earlier one, still reuses an identical search from the last 3 min (stash runs keep their savings).

**Unverified:** that this keeps clear of the hidden limit (it's unknown). If a header-less 429 shows up again, read `rate_limit_log.txt` and the fetch hit times in `RateLimitState.json` before changing the margin.

**Then a search (Dec 5 2026, 18:35, user report):** 429, Retry-After 600, code 3, no X-Rate-Limit headers, on a search while GGG's own counters said 2/5 per 10 s, 4/15 per 60 s, 8/30 per 5 min. Read from `api_trade_log.txt` (request JSONs hashed): Kraken Curtain's **identical** search had been sent at 18:29:03 and 18:34:15, and the blocked one was the third (18:35:47, 92 s later); Hate Spell's was sent at 18:29:15, 18:35:23 and 18:35:27 (the quick check pressed twice on the same item, which since that morning searched afresh). Six DIFFERENT searches in 30 s at 18:04 went through. With the 15:16 fetch block (one page fetched 13 times in 14 s), the evidence points at **repeated identical requests**, not volume (GGG doesn't say; unverified). Every 429 logged since Dec 1 was header-less: Dec 1 = Cloudflare challenges, Dec 3 = an existing block (Retry-After 479, the ad-hoc searches), Dec 5 = these two fresh 600 s blocks.

**Fix: an identical search waits longer each time it's repeated** (`trade_api::repeat_wait`, `SEARCH_SENDS`, every search through `send_search_json_with`: Search, Search again, quick checks, saved searches; not live searches, re-sorts or purchase searches): counting the sends of the same request (game + league + JSON) in the last 10 min. **A search started on purpose** (Search, the Search tab, Search again, a saved search's Run) may repeat every **30 s** (`DELIBERATE_REPEAT_GAP`; user's decision: high-turnover items need refreshes about every 30 s, accepting that GGG's threshold is unknown and 20 identical searches in 10 min may still be blocked). **A repeat from the quick check hotkey** (`SearchOptions.accidental`, `from_hotkey` on `search_trade`: both of the Dec 5 repeats came from it) waits 1 min after the first send, 2 after the second, 4, then 5. Sends of either kind count. Sooner, the last answer is reused (no request; its first page is fetched as usual, at most once a minute by `FETCH_REUSE`), with `SearchResult.fresh_after` (unix secs); the price summary then says "Search from …" with a tooltip on why, and "Fresh search in 1:12" instead of Search again. A search that gave up unsent (superseded) isn't counted. Tests `repeated_identical_searches_wait_longer_each_time` (replays the user's send times), `searches_started_on_purpose_repeat_every_30_seconds`. If a header-less 429 comes back with deliberate 30 s refreshes, that's the data point for this threshold. Changing any filter makes a new search. **Untested in the app.** The quick check's "pressed again on the same item searches afresh" stays, within this rule.

**Another one, NOT from repeats (Dec 12 2026, 19:18, user report, PoE2 1.0 league's second day):** 429, Retry-After 600, code 3, no X-Rate-Limit headers, on a search. The user was checking items one after another with the filters-first hotkey (Ctrl+Shift+D: copy → adjust filters → Search). `api_trade_log.txt` shows that hotkey sent nothing itself (each copy is followed 3–7 s later by the one search the Search click made). 16 searches in the 5 min before the block, **all different** (request JSONs hashed), one every ~20 s, plus one Trade Site tab page load (`reserve_trade_page_load`, 1 search + 1 fetch) and one same-search reuse (no request). GGG's own counters on the last successful search (19:17:39): 1/5 per 10 s, 2/15 per 60 s, 15/30 per 5 min, 29/600 per 6 h; fetches 15/50 per 5 min. So the "repeated identical requests" explanation above doesn't cover this one: the hidden limit also fires on steady, varied, ordinary use, well under every published rule. Unknown whether GGG tightened it for the launch, or whether other traffic on the same IP (a browser on the trade site) counted. No code change: nothing Agora sent broke a rule it can see. (Dec 22: explained above; the fix is there.) The option considered then was a self-imposed sustained-rate cap on searches (e.g. under ~3 a minute over 5 min), which would make ordinary checking wait.

**Prevention:** GGG's published rules aren't the whole story: keep a margin, and never send the same request again and again, however far under the published limits.

### Trade Results Showed "No mods" (Fixed — external API change, Nov 30 2026)

**Issue:** Expanded PoE2 trade results showed "No mods" for every item, and the Tiers column was empty.

**Root Cause:** GGG changed the PoE2 fetch format. `explicitMods` / `implicitMods` / `runeMods` / … used to be arrays of strings, and are now arrays of objects: `{"description": "+85 to maximum [EnergyShield|Energy Shield]", "domain": "desecrated", "hash": "stat.desecrated.stat_…", "mods": [{"name": "Dazzling", "tier": "P4", …}, {"name": "Archon's", "tier": "P2", …}]}`. `fetch_trade_results` kept only strings, so it got nothing. Tiers are now inline per mod, not in `extended`.

**Fix (`trade_api.rs`):** `parse_mod_array` accepts both formats (strips markup, one row per description line, tier label `"P4 + P2"` for hybrids). `inline_tier_data` builds the per-line labels and the T1/T2/T3+ counts from the inline tiers, counting affixes rather than lines (a hybrid affix on two lines counts once), and falls back to `parse_tier_data` (`extended`) for string responses. The frontend `getTierBadgeClass` colours hybrid labels by their best tier.

**Desecrated mods** arrive inside `explicitMods` and are marked only by the entry's `domain: "desecrated"` (or `flags.desecrated`). `ModLine.domain` keeps it, and `TradeResultItem.explicit_mod_domains` (set only when a line isn't plain explicit) drives a "Desec" badge and a green row tint in the detail view, as on the trade site. The detail view orders sections like the site (augments above explicits) and labels runes "Augment" for PoE2 (`TradeResultItem.is_poe2`).

**Prevention:** Fetch item fields can change shape without notice. Parse leniently (accept strings and objects) and log the parsed result (`[TierDiag] explicitMods`) so an empty parse shows up in `api_trade_log.txt`. `poe2_listings_service` already handled the object form (`parse_mod_entry`); share helpers rather than writing a second parser.

### Cloudflare Challenge Treated as a Rate Limit (Fixed — Dec 1 2026)

**Issue:** After a day of heavy live-search testing from one IP, every search failed at once with "Rate limited (429)" and a 60 s pause, which then repeated.

**Root cause:** It wasn't GGG. The 429 carried `cf-mitigated: challenge` and Cloudflare's "Just a moment..." HTML: pathofexile.com's Cloudflare wanted a browser check. A browser passes it by running JavaScript; a native client can't. Agora treated it as a GGG 429 with no Retry-After (60 s default) and kept retrying, which can prolong the challenge.

**Fix (Dec 1 2026): pass the check in the UI, then go through the browser** (`services/browser_bridge.rs`).
- **Detection:** `rate_limit_service::is_cloudflare_challenge` (header `cf-mitigated: challenge`, any status) is checked in `trade_api::trade_request` (all searches, fetches and purchase searches) and in `send_acquired` (stash and scans).
- **States:**
  - **Native** (default): direct requests.
  - **Needed:** a request was checked. Event `cloudflare-check` makes the UI show a banner ("Open the check" opens the trade site in the Trade Site tab, where the user passes it). Trade requests send nothing directly meanwhile; they wait up to 5 s for the browser view, then fail with `needed_message()`.
  - **Active:** a hidden `trade-bridge` webview on `https://www.pathofexile.com/robots.txt` (same WebView2 profile, so it shares the cleared session; probed every 3 s with `/api/trade2/data/leagues`) got through. Searches and fetches then run as same-origin `fetch()` in it (`browser_bridge::send`), and live searches open their websocket there (`open_socket`/`poll_socket`, polled every 100 ms; `live_search_service::listen_via_browser`).
  - Every 10 min a direct request is tried. If it gets through: back to **Native**. The view stays open; if a direct request is checked again, the probe gets through at once and `trade_request` resends it through the view (no banner unless the clearance ran out as well).
- **No new attack surface:** results come back through WebView2 `ExecuteScript` (the page stores them in `window.__agora`, Rust polls them; `webview2-com`/`windows-core` 0.61, the versions wry already uses). The page has no IPC access; the trade webviews' ACL lockdown is unchanged. Only `/api/` paths and `wss://www.pathofexile.com/api/` sockets go through it (`api_path`).
- **Rate limits:** requests through the view still use Agora's limiter (`record_response_headers`, `log_429_parts`).
- **Command:** `get_cloudflare_check_state` (banner state at startup).
- **Back to where the user was** (`AppRefactored`):
  - "Open the check" remembers the view, Trade sub-tab, Settings and trade URL (`cfReturnTo`), and they are restored when the check passes.
  - The action the check interrupted is queued with `resumeAfterCheck(e, retry)` and run afterwards (latest only). It covers Live start, Search, open-on-trade-site and saved-search Run; searches are skipped if the user has moved on (`tradeGen`).
  - **Any new action that can hit the check should call `resumeAfterCheck` in its catch.** The error is recognised by "browser check" in `needed_message()`.
- **Verified Dec 1 2026:** a real check appeared after pressing Live, the user passed it in the Trade Site tab, and trade requests continued through the browser view (the return-and-resume behaviour was added after that test). Log lines go to `rate_limit_log.txt`, prefixed `[Cloudflare]`.

**Prevention:**
- **Never fake a browser to get past a Cloudflare challenge** (browser user agents, copying `cf_clearance` into Agora's own client): that is bot-detection evasion, and GGG asks tools to identify themselves honestly. The legitimate route is the one above: the user passes the check in a real browser view, and requests are made BY that browser view.
- When a 429 looks wrong, check `rate_limit_log.txt` for `cf-mitigated` / `server: cloudflare` with an HTML body before touching limiter logic.

### Purchase Stuck on "Checking..." (Fixed — Dec 1 2026)

**Issue:** every Purchase Now button (Search and Compare tabs) stayed on "Checking..." for the whole session, so nothing could be bought.

**Root cause:** the trade webview's injected scripts answer through `document.title` (`AGORA_AUTH_TRUE`, `AGORA_PURCHASE_…`) and **restored the original title after 150 ms**. Agora's `on_document_title_changed` handler reads the title *when it runs* on the main thread, not the title that fired the event. Whenever the main thread was busy for more than 150 ms (rendering a large result list or the comparison table), the handler read the restored title and the answer was lost. The login status stayed `null` ("Checking...", buttons disabled) for the rest of the session. Purchase answers had the same race and showed up as a 30 s timeout "Failed" even after a successful purchase.

**Fix:** every message stays **3 s** and ends in a unique `@@<time>` (a repeated identical answer is still a title change); `strip_title_nonce` removes it before the handler parses the message. The frontend re-runs the login check once if no answer arrives within 15 s (`triggerAuthCheck`).

**Prevention:** never pass state through the page title with a short-lived value. The reader runs late on a busy main thread, so keep the message for seconds and make it unique.

### Mirrored and Pseudo Values Never Shown on Results (Fixed — Dec 1 2026)

**Issues:** (1) No listing ever showed "Mirrored". (2) Pseudo stats (e.g. "+# total maximum Life") searched as filters never appeared on result cards. Both were found while building the column view.

**Root causes:** (1) `fetch_items_as` read `item.mirrored`, but GGG's field is **`duplicated`** (developer docs, Item object; `reference/`). Split, sanctified, unmodifiable and Foulborn (`mutated`) weren't read at all. (2) A trade fetch returns `pseudoMods` **only for the pseudo stats named with `&pseudos[]=` on the fetch URL**; Agora never sent it. Verified with a live request: without the parameter the field is absent, with it `+180% total Elemental Resistance` comes back.

**Fix:** `mirrored` reads `duplicated` (falls back to `mirrored`); every documented state flag goes into `TradeResultItem.states` (`ITEM_STATES`); `pseudos_param(searched_keys)` adds the pseudo stats of the search to every fetch (normal, Load More and live).

**Prevention:** check field names against `reference/Developer Docs - Path of Exile.html` (Item object) instead of guessing. When a searched value is missing from results, check whether the fetch needs to ask for it.

### "Link min must be an integer" on a 6-Link Quick Check (Fixed — Dec 5 2026)

**Issue (user report, PoE1 6-link Twilight Regalia, Ctrl+Shift+D):** the search failed with 400 `{"code":2,"message":"Link min must be an integer"}`. **Cause:** generic filter values (`FilterValue`, the Sockets / Link Groups pre-filled from the item, price, quality …) are `f64`, and serde writes a whole `f64` as `6.0`; GGG refuses a decimal for links. **Fix:** `FilterValue::to_json` writes whole numbers as integers (`filter_number`: `{"min": 6}`), decimals as before. Test `whole_filter_numbers_are_sent_as_integers`; three tests that pinned `6.0`-style output updated. **Prevention:** send counts (links, sockets, colours) as integers; check how a number serialises before it reaches GGG.

### Yes/No Stats Searched With a Value: No Results (Fixed — Dec 3 2026)

**Issue:** a quick check of The Searing Touch (PoE2) found nothing. The trade stat for "Ignites you inflict spread to other Enemies that stay within 1.5 metres for 1 second — Unscalable Value" is `explicit.stat_3314057862` with **no "#" in its wording** (a yes/no stat), and Agora sent it with `{"min": 1.5}`, which no listing matches.

**Root causes:** (1) `mod_search_value` took the line's first number whatever the trade wording, and user adjustments were applied too; (2) `hasVariableRoll` (`smartDefaults.ts`) counted two different numbers in one line ("1.5 metres", "1 second") as a range, so the unique seemed to have 3 rolling mods and all 3 were filtered.

**Fix:** a stat whose wording has no "#" never gets a value, typed or not (`ModMatchResult.valued`, `mod_search_value`, `resolve_search_bounds`; it is sent with an empty `value`, like unrevealed mods). The Filters tab gets `check_mod_value_kinds` (per mod: does its trade stat have a number; true when unknown) and shows no slider / Min / Max / Compare for a yes/no stat. Only a copied range ("95(80-120)") makes a unique's mod a roll. Tests: `yes_no_stats_are_searched_without_a_value`, node check of the Searing Touch defaults.

**Prevention:** never put a value on a stat without "#" in its trade wording; numbers in a mod line aren't always a value or a range.

### Live Search Never Connected: Slow Live Server (Fixed — Dec 22 2026)

**Issue (user report):** live searches stayed on connecting / reconnecting; `live_search_log.txt` said only `Dropped("connect timed out")`.
**Cause:** GGG's live server took **15–40 s** to answer the websocket handshake (measured with curl, logged out, some 10 tries: TCP + TLS 0.1 s, then 15–39 s until the 401, on PoE1's and PoE2's address and on a made-up one alike; now and then 0.4 s). Agora hung up after 15 s. Nothing of Agora's own: it had connected within 1 s on Dec 10.
**Fix:** `CONNECT_TIMEOUT` 90 s; after 6 s the search says the trade site is slow to answer (`with_slow_notice`), and the log gets how long the answer took.
**In the app (Dec 22 2026, 21:15):** connected within a second on the old address, logged in. The server was quick again, so the long wait itself is only covered by a unit test; no listing arrived in the 17 s it ran.
**Background: PoE2's trade site moved to `pathofexile2.com/trade`** (about Dec 13 2026). Players report "Disconnected from server" for live search on the old `/trade2` page; other tools moved their browser links there and keep the API on `www.pathofexile.com/api/trade2`, as Agora does. The new site's paths are `/api/trade/live/poe2/<league>/<id>` and `/api/trade/fetch/<id>?query=…&realm=poe2`. On `www.pathofexile.com` the new fetch path answered `null` for a listing `/api/trade2` returned, so don't mix them. See "PoE2's New Trade Site" above for the plan.
**Prevention:** a timeout must say which step it cut off: time DNS / TCP / TLS / answer separately before suspecting the address or the login, and test a made-up path as a control.

### Broad Live Search Lost Listings to Expired Tokens (Fixed — Dec 10 2026)

**What happened:** a broad PoE2 live search ("Lvling rings", 10 000 listings) kept the API meter near full with "delayed" notices, and `live_search_log.txt` showed `fetching 10 new listing(s) failed: ... 400 "Token is invalid"` 30 s after the search had already switched to one token per fetch.
**Cause:** three things. (1) New listings arrived (about one every 2 s) faster than GGG's fetch limit allows (100 per 5 min, about 20 a minute), so the limiter held fetches back: correct, the meter was right. (2) Live listings come as JWTs with an `exp` claim; tokens waiting in the queue for their turn expired, so each single fetch failed with 400 and cost a request anyway. (3) Each session first probed a 10-token batch, which GGG always rejects (a wasted request), and a full queue dropped the NEW arrivals, keeping old ones that were about to expire.
**Fix:** `token_expiry` reads the claim and expired tokens are skipped (no request) with a message saying how many and why; every token goes through that check (one per request); `TOKEN_BATCH` starts at "no"; `push_newest` drops the oldest waiting listings when the queue is full; the failure count in the log is the real one. Tests `token_expiry_is_read_from_the_claims`, `a_full_queue_keeps_the_newest_listings`.
**Prevention:** a queued item with a lifetime (a token, a signed URL) is checked before a rate-limited request is spent on it. A live search can't beat GGG's fetch limit: a search that matches more than ~20 listings a minute needs narrowing, and Agora says so.

### Base-Currency Prices Treated as Unknown (Fixed — Dec 11 2026)

**What happened:** found while adding the "best value" sort: in the Live feed, a Max price filter hid every listing priced in the base currency (PoE2 exalted, PoE1 chaos), "Cheapest first" put them last; in Trade results, "beaten" ignored them on a page with mixed currencies.
**Cause:** `priceInBase` returns null for a price already in the base currency (it's for showing a "≈ N ex" equivalent, which such a price doesn't need), and the comparisons read that null as "no price".
**Fix:** `priceValueInBase` (`utils/tradeResultUtils.ts`): a base-currency price is its own value, others go through `priceInBase`; used by the Live feed (`baseValue`) and `comparablePrice`.
**Prevention:** a helper whose null means "nothing to show" isn't a value lookup: compare prices with `priceValueInBase`.

### New League's poe.ninja Categories Stuck on Currency for a Day (Fixed — Dec 11 2026)

**What happened:** found while checking that PoE2 1.0 (Conquerors of Wraeclast) was picked up on launch day. At 7:43 AM Agora priced the new league for the first time. poe.ninja had nothing for it yet (every exchange category answered with 0 lines, and still did later that morning), and `Data/NinjaTypes_Conquerors_of_Wraeclast_poe2.json` was saved with `exchange: [Currency]` only. That list was trusted for 24 h, so once poe.ninja filled in, Agora would still have asked for Currency alone until the next morning: no Essences, Runes, Verisium, Omens, Fragments … prices in the new league on its first day. Every league start (both games) did the same, and so did a launch-day start of Agora a few hours in (a partial list, kept for the day).
**Cause:** category discovery (`fetch_poe1_pricing` / `fetch_poe2_ninja`) keeps the categories that answered with prices, plus Currency always (`is_required_category`: kept even when empty). `load_ninja_types` trusted any list with a non-empty `exchange` for `NINJA_TYPES_RECHECK_SECS` (24 h), and "Currency only" isn't empty. An answer from an empty league looked like a real one.
**Fix (`ninja_pricing_service.rs`):** each saved list carries `recheck_secs`, chosen by `ninja_types_recheck_secs(previous, now)` from the count of priced categories besides Currency (`priced_count`), compared with the list it replaces: **none yet → 1 h; a first look → 1 h; more than last time → 1 h; same or fewer → 24 h.** So a launch day checks again hourly until the list stops growing, then daily. An established league costs one extra discovery an hour after Agora first sees it. A list saved before the fix has no `recheck_secs` and is judged by its content (`ninja_types_ttl`: no priced category → 1 h), so the launch-day file already on disk recovers by itself, with no need to delete it. The price snapshot lasts at most 60 min (45 on disk), so the hourly check lines up with the normal refresh. Tests: `a_league_launch_is_checked_again_hourly_until_its_list_settles`, `currency_alone_doesnt_count_as_a_league_with_prices`, `a_list_saved_before_the_fix_is_judged_by_its_content`, `a_saved_list_reads_back_with_its_recheck_time_and_old_files_still_parse`.
**Checked:** `cargo test` (470 passed). **Confirmed in the app (1.0.9, Dec 11 2026):** once poe.ninja filled Conquerors of Wraeclast, the category list was found again by itself (8:34 PM) and the Currency view showed Essences, Runes, Verisium, Lineage gems … without a restart or deleting the file (the log line `categories with prices: … (checked again in N h)` shows each decision).
**Prevention:** a cached answer to "what exists?" taken while the source was empty or still filling isn't an answer: keep it briefly and only trust it for long once it stops changing. Something always kept, like Currency here, must not count as "found".

### Made-Up Exalted Rate and Refetches While a League Has No Prices (Fixed — Dec 11 2026)

**What happened (user's screenshot, 1.0.8, Conquerors of Wraeclast before its start):** the header read **"1 c = 33.3 ex"**, the Currency view's source said **"poe2scout"**, every row but Chaos Orb said "No poe.ninja data", and the category list held only Currency. The empty list was expected (poe.ninja had 0 lines in every category); the rate and the source weren't.
**Causes:**
1. **A made-up rate.** poe.ninja's empty answer has no exalted rate, so `fetch_poe2_ninja` failed ("No Exalted Orb rate") and `fetch_poe2_pricing` fell back to Poe2Scout. Its API has answered with the website's HTML since at least Dec 2 ("Known gap" above), so it priced nothing. It then added Chaos Orb at 1.0 and, with no Exalted Orb, divided by a hard-coded `unwrap_or(0.03)` chaos per exalted: 1 / 0.03 = 33.3 ex per chaos, shown in the header as a real rate. Same mistake as the PoE1 1.0 divine fallback removed earlier ("There is NO 1.0 fallback any more").
2. **Nothing cached, so everything was re-asked.** A snapshot with only the synthetic Chaos Orb has no real prices (`has_real_prices`), which kept it out of the hour cache **and** the 5-minute `DEGRADED_CACHE`. Every request for prices (each Currency view opening, the converter, a league change) went through poe.ninja's categories again (all ~20 candidates once the category list was due) plus Poe2Scout's 11 at 0.6 s each. The background refresh itself was paced (10-minute check, hourly refresh).
3. The message for an empty league blamed the wrong thing ("Poe2Scout may not have data yet"; PoE1: "The league may not be supported").
**Fix (`ninja_pricing_service.rs`):**
- **Poe2Scout removed** (`fetch_poe2_scout`, its category fetcher, types and `POE2_SCOUT_TYPES`); PoE2 asks poe.ninja only (`fetch_poe2_ninja`). If it's ever wanted again, find its new API first and check it answers JSON.
- **An empty league is an answer, not a failure:** when poe.ninja answered (Currency didn't fail) but priced nothing, `poe2_no_prices_snapshot` returns Chaos Orb and the trade site's currencies unpriced with **no exalted rate** (`high_tier_value` 0, so the header shows no rate), source "poe.ninja Exchange", and `no_prices_yet_message` ("poe.ninja has no prices for … yet. A new league's prices appear a few hours after it starts; Agora checks again by itself."), used by PoE1's empty case too. Currency failing is still an error, shown as such and never cached.
- **Every Ok snapshot that isn't cacheable now goes to the 5-minute memory cache** (partial or empty alike). The manual refresh and the 10-minute "poe.ninja has new data" check both clear it, so prices appear as soon as poe.ninja has them.
- Test `a_league_without_prices_gets_no_made_up_exalted_rate`.
**Checked:** `cargo test` (471), `tsc`. **Confirmed in the app (1.0.9, Dec 11 2026):** before Conquerors of Wraeclast had prices, the header showed no rate and the Currency view showed the message. Later that day (9:04 PM) the prices and the rate (1 div = 31.9 ex) replaced them by themselves.
**Prevention:** never stand in for a missing exchange rate with a constant: no rate means no conversion and nothing shown. A fallback source must be checked to still answer (a JSON API that starts serving HTML is a dead fallback that looks alive). "Nothing to cache" must still be cached briefly, or every caller refetches.

### Currency Icons Broken After PoE2 1.0 (Fixed — external API change, Dec 11 2026)

**What happened (user's screenshot, 1.0.9, Conquerors of Wraeclast):** once poe.ninja had prices for the new league, every priced row in the Currency view showed a broken image instead of the item's art. PoE1 and the older PoE2 leagues were fine.
**Cause:** poe.ninja's Exchange API (`/economy/exchange/current/overview`) used to give GGG's relative image paths (`/gen/image/…png`), which `fetch_exchange_category` prefixed with `https://web.poecdn.com`. For PoE2's new league it now gives its own copies as full addresses (`https://assets.poe.ninja/poe2/items/…/currencymodvalues.webp`), even for Chaos, Divine and Exalted Orbs; PoE1 still gets relative paths. Agora passed any `http…` image through unchanged, and the window's CSP (`img-src` in `tauri.conf.json`) allowed only `web.poecdn.com`, so WebView2 blocked them all. The unpriced rows (filled in from the trade site's currency list) kept GGG's art, which made it look random. 146 of the 148 priced items were in GGG's list; the two Lineage support gems (Kurgal's Leash, Ratha's Assault) aren't.
**Fix:**
- `exchange_icon_url` (`ninja_pricing_service.rs`): a relative path or a `web.poecdn.com` address → GGG's art as before; poe.ninja's own copy → **GGG's art for the same item first** (`currency_service::get_icon_url`, the trade site's list: icons match the trade site and the rest of Agora), poe.ninja's copy only when that list has none. Any other host, or `//host/…`, is dropped.
- `img-src` (both `csp` and `devCsp`) also allows `https://assets.poe.ninja`, for those items and for unique-price icons if poe.ninja moves them too (they were still on `web.poecdn.com` as of the last league). Trade listings still accept only `web.poecdn.com` (`is_item_art_url`): their art is always GGG's.
- A price snapshot already cached with poe.ninja addresses loads too (the CSP allows them) until the next refresh swaps in GGG's art.
- Test `exchange_icons_prefer_gggs_art_and_never_leave_the_allowed_hosts`.
**Checked:** `cargo test` (472 passed); poe.ninja's addresses answer 200 `image/webp`. **Untested in the app:** the icons showing in the Currency view.
**Prevention:** an image address from a third party must go through one function that knows which hosts the CSP allows; never pass `http…` through as is. When a source changes how it serves art, compare it with the CSP before blaming the images.