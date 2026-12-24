# Fixed issues: app, windows and UI

Hotkeys, windows and webviews, config, tests, installer, CSS / Solid pitfalls, clean-ups, the history rewrites.

_Moved from CLAUDE.md on Dec 6 2026; sections unchanged. Index: `CLAUDE.md`._

### Dark Text on Dark Background in Settings (Fixed)

**Issue:** Text in the settings panel (and other UI elements) appeared black on dark background, making it unreadable.

**Root Cause:** In `src/styles/base.css`, the body color was set using invalid CSS:
```css
/* BROKEN - rgba() cannot accept hex color variables */
color: rgba(var(--color-text-primary), var(--opacity-text));
```
Since `--color-text-primary` is `#e0e0e0` (a hex string), not RGB values, the `rgba()` function fails silently. The browser ignores the invalid rule and falls back to the default text color: **black**.

**Fix Applied:**
Changed `src/styles/base.css` line 64 to use the variable directly:
```css
/* FIXED - use variable directly without rgba() wrapper */
color: var(--color-text-primary);
```

**Key Styling Files (Tauri/SolidJS version):**
| File | Purpose |
|------|---------|
| `src/styles/variables.css` | CSS custom properties (colors, spacing, fonts) |
| `src/styles/base.css` | Reset, typography, body styling |
| `src/styles/settings.css` | Settings panel specific styles |
| `src/styles/components.css` | Reusable component styles |
| `src/styles/views.css` | View-specific styles |
| `src/styles/layout.css` | Layout containers |
| `src/styles/index.css` | Main entry point (imports all above) |
| `tailwind.config.js` | Tailwind color definitions (`text-poe-text`, etc.) |

**IMPORTANT:** `AppRefactored.tsx` imports from `./styles/` directory. Changes to `App.css` do NOT affect the running app!

**Prevention:**
- NEVER use `rgba(var(--hex-color), opacity)` - hex values don't work in rgba()
- For opacity with hex colors, use: `color: var(--color-name)` with separate opacity control
- Or define colors as RGB values: `--color-text-primary: 224, 224, 224;` then `rgba(var(--color-text-primary), var(--opacity))`
- Always check browser dev tools "Computed" tab to verify actual rendered color
- The `--color-text-primary` variable is `#e0e0e0` (light gray) - if you see black text, CSS is broken

---

### Hotkey Key Passthrough to Game (Fixed)

**Issue:** When pressing CTRL+D for item lookup, the 'D' key was still being sent to PoE, causing character movement. This made item lookups inconsistent and disruptive.

**Root Cause:** The `tauri_plugin_global_shortcut` plugin intercepts hotkeys but **does NOT suppress/consume them**. After Agora processed CTRL+D:
1. Global shortcut callback fired -> Agora processed item lookup
2. Original key event continued propagating -> PoE received 'D' -> character moved

**Solution:** Replaced `tauri_plugin_global_shortcut` with the `global-hotkey` crate (v0.6), which uses the Windows `RegisterHotKey()` API that properly "steals" the hotkey. When a hotkey is registered with `RegisterHotKey()`:
1. The hotkey is registered at the OS level
2. The key combination is **prevented** from reaching other applications
3. Only `WM_HOTKEY` messages are sent to the registering application

**Key Files Changed:**
- `src-tauri/Cargo.toml` - Removed `tauri-plugin-global-shortcut`, added `global-hotkey = "0.6"`
- `src-tauri/capabilities/default.json` - Removed `global-shortcut:default` permission
- `src-tauri/src/lib.rs` - Complete hotkey management refactoring:
  - Created `HotKeyManagerWrapper` to safely store `GlobalHotKeyManager` in static
  - Stored manager in `HOTKEY_MANAGER` static with `OnceCell`
  - Stored registered hotkeys in `REGISTERED_HOTKEYS` static map
  - Updated `setup_hotkeys()`, `apply_hotkeys_internal()`, `register_close_hotkey_internal()`, `unregister_close_hotkey_internal()` to use global statics

**Implementation Notes:**
- `GlobalHotKeyManager` doesn't implement `Send`/`Sync` due to internal raw pointers
- Used `unsafe impl Send/Sync for HotKeyManagerWrapper` since all access is from main thread
- Event handler uses `GlobalHotKeyEvent::set_event_handler()` which works across threads
- Close hotkey is dynamically registered/unregistered based on window visibility

**Behavior Change:**
| Before | After |
|--------|-------|
| CTRL+D -> Agora processes -> 'D' sent to PoE | CTRL+D -> Agora processes -> Key consumed (no 'D' to PoE) |
| Character moves during lookup | Character stays still |

**Prevention:**
- When implementing global hotkeys that need to be consumed (not pass-through), use `RegisterHotKey()` API or crates that wrap it
- The Tauri global shortcut plugin is for non-consuming hotkeys only (like media keys)
- The `global-hotkey` crate provides proper key suppression
- **CRITICAL:** The `global-hotkey` crate fires `GlobalHotKeyEvent` for BOTH press AND release states. Always check `event.state == HotKeyState::Pressed` before handling the event, otherwise the handler runs twice

---

### GlobalHotKeyEvent State Check Missing (Fixed)

**Issue:** Character movement during item lookups reappeared after switching to the `global-hotkey` crate.

**Root Cause:** The `GlobalHotKeyEvent::set_event_handler()` callback fires for BOTH key press AND key release events. The original code from `tauri_plugin_global_shortcut` had a state check:
```rust
if event.state == ShortcutState::Pressed { ... }
```

But when migrating to `global-hotkey`, this check was not added, causing the handler to run twice (once on press, once on release).

**Fix Applied:**
Added state check at the start of the event handler:
```rust
GlobalHotKeyEvent::set_event_handler(Some(move |event: GlobalHotKeyEvent| {
    // Only handle key PRESS events, not release events
    if event.state != HotKeyState::Pressed {
        return;
    }
    // ... rest of handler
}));
```

**Key File:**
- `src-tauri/src/lib.rs` - Added `HotKeyState` import and state check in event handler

**Prevention:**
- When using `global-hotkey` crate, ALWAYS check `event.state == HotKeyState::Pressed` in the event handler
- The event fires for both press and release - this is by design, not a bug
- Import `HotKeyState` from `global_hotkey` alongside other types

---

### Ctrl+D Still Moved the Character in PoE2 (WASD) (Fixed — Nov 30 2026)

**Issue:** In PoE2 (WASD movement) Ctrl+D often moved the character slightly, and the lookup sometimes didn't happen.

**Root Cause:** `RegisterHotKey` only stops the WM_KEYDOWN message. The physical key still updates the async key state and raw input, which a game can read. Also, the copy sequence injects Ctrl-up while the user still holds D, so keyboard auto-repeat then sends plain `D` presses (no longer Ctrl+D) to PoE. The old `send_key_release(D)` only cancels a key-down PoE already saw.

**Fix:** `services/key_guard.rs`, a `WH_KEYBOARD_LL` hook on its own thread. While a `POEWindowClass` window is in the foreground it takes over every registered hotkey except `close`: the key-down is swallowed and dispatched through `dispatch_hotkey` (via `run_on_main_thread`). Repeats and the key-up of that key are swallowed until it is released; a latch older than 1.5 s counts as stale, so a missed key-up can't block the key. Injected input (Agora's own Ctrl+Alt+C) is never touched. Outside PoE everything passes through and `RegisterHotKey` works as before; a swallowed press never reaches it, so nothing is handled twice. `register_configured_hotkeys` feeds the hook the hotkeys that registered.

**Prevention:**
- `RegisterHotKey` is not enough for keys a game binds. Game keys need the low-level hook.
- Keep the hook callback trivial (no I/O, no waiting): Windows silently removes slow low-level hooks.
- New hotkey actions go in `dispatch_hotkey`, which both paths use.

---

### League Dropdown Only Shows One Option (Fixed)

**Issue:** League dropdown only showed "Standard" even though both Standard and Hardcore were in the JSON file.

**Root Causes:**
1. BOM character (`\u{feff}`) in `LeaguesTwo.json` causing JSON parse failure
2. CSS `overflow: hidden` on parent elements clipping the upward-opening dropdown menu

**Fix Applied:**
1. Added BOM stripping in `league_service.rs`: `contents.trim_start_matches('\u{feff}')`
2. Changed CSS to `overflow: visible` on `html, body, #root` and `.app-container`

**Key Files:**
- `src-tauri/src/services/league_service.rs` - BOM stripping
- `src/styles/base.css` - overflow: visible

---

### Remote Trade Webview Could Invoke Any App Command (Fixed — security)

**Issue:** The embedded `trade-browser` webview (pathofexile.com, plus any third-party script it loads or site the user navigates to) could call every `#[tauri::command]`, including `open_url` which passed arbitrary strings to ShellExecute.

**Root Cause:** Tauri v2 only enforces the ACL for app commands when the app defines an **app manifest** (`tauri-2.9.5 src/webview/mod.rs`: `if plugin_command.is_some() || has_app_acl_manifest`). `build.rs` was a bare `tauri_build::build()`, so app commands were never checked regardless of origin.

**Fix Applied:**
- `src-tauri/build.rs` defines an app manifest listing every command (`COMMANDS`)
- `src-tauri/permissions/app-commands.toml` groups `allow-<command>` permissions into the `app-commands` set
- `capabilities/default.json` grants `app-commands` to window `main` with no `remote` entry → local app origin only. Removed unused `opener:default`, `clipboard-manager:default`, `core:webview:allow-create-webview-window`
- Deleted the unused `open_url` command
- Trade webview: `.on_navigation()` allows only `https`/`about` schemes; `validate_trade_url()` requires https pathofexile.com for URLs passed to `show_trade_webview`/`initiate_purchase`

**Prevention:**
- **When adding a new `#[tauri::command]`: add it to `generate_handler!`, to `COMMANDS` in `build.rs`, AND to `permissions/app-commands.toml`** (slug: underscores → hyphens, e.g. `get_leagues` → `allow-get-leagues`). Missing entries fail at runtime with "Command X not allowed by ACL".
- Never add a `remote` entry to a capability that grants app commands
- Injected trade-page scripts report back via `document.title` (`AGORA_*` prefixes), not IPC — keep it that way

### Stale Clipboard Parsed When Nothing Was Copied (Fixed)

**Issue:** Pressing Ctrl+D with the cursor not over an item (or while PoE was slow) re-parsed and re-searched the *previous* item, spending rate-limit budget. The Craft of Exile hotkey URL-encoded whatever was on the clipboard (could be a password) and opened it on craftofexile.com. The hideout hotkey wiped the user's clipboard.

**Root Cause:** `copy_item_from_game` sent Ctrl+Alt+C, slept, and callers read the clipboard without checking that it changed.

**Fix Applied:** `copy_item_from_game` snapshots `GetClipboardSequenceNumber()` before copying and polls (≤300ms extra) until it changes, returning `CopyResult { game_version, copied }`. Item lookup emits an empty payload (blank manual-search view) when `!copied`; wiki/ninja/CoE do nothing. CoE only sends text that parses as a valid item. Hideout restores the previous clipboard text.

**Key Files:** `src-tauri/src/lib.rs`, `src-tauri/Cargo.toml` (`Win32_System_DataExchange` feature)

**Prevention:**
- Never trust that a simulated copy succeeded — always compare the clipboard sequence number
- Never send raw clipboard contents to an external site

### Config File Silently Reset to Defaults (Fixed)

**Issue:** Any read/parse failure of `AgoraTauri.json` (crash mid-write, Notepad-added BOM) yielded defaults, and the next setter overwrote the file — losing hotkeys, POESESSID, install paths and map-mod tiers. Concurrent setters (main thread + async commands + startup task) could also undo each other.

**Fix Applied (`config_service.rs`):**
- BOM stripped before parsing
- Unparseable file is copied to `AgoraTauri.json.bak` (or a timestamped `.bak` if one exists) before running on defaults; saves are refused until the backup exists. `get_config_load_warning()` is shown in the startup toast.
- Atomic save: write `.tmp`, flush, rename
- `update_config(|c| ...)` holds the write lock through mutate + save; all setters use it
- Legacy `opacity` migrated once at load (was dropped on first save)

**Prevention:**
- All config mutations go through `update_config` — never `get_config()` → modify → save
- Never `unwrap_or_default()` a user data file that will be written back

### `cargo test` Could Not Run (Fixed)

**Issues:**
1. Test fixtures didn't compile after struct fields were added (E0063) — tests silently hadn't run for months. `ItemModifier` now derives `Default`; fixtures use `..Default::default()`.
2. The lib test executable crashed at launch with `STATUS_ENTRYPOINT_NOT_FOUND (0xc0000139)`: tauri-build only links its Common Controls v6 manifest into bin targets. `build.rs` now disables tauri-build's manifest (`WindowsAttributes::new_without_app_manifest()`) and embeds the same `windows-app-manifest.xml` into every target via `/MANIFEST:EMBED /MANIFESTINPUT`.
3. Filter cache tests raced on the process-global cache — serialized with `CACHE_TEST_LOCK`.

**Prevention:**
- Run `cargo test --manifest-path src-tauri/Cargo.toml` after changing any struct used in tests
- Tests touching global caches/statics must hold a shared test lock

### Trade Webview Stayed Visible Over Settings (Fixed)

**Issue:** Opening Settings while on the Trade Site tab left the pathofexile.com webview drawn over the settings panel.

**Root Cause:** The trade webview is a **native child webview** layered above the page — `<Show>`/CSS can't hide it. The show/hide effect in `AppRefactored.tsx` tracked view/tab/url but not `showSettings()`. Also, `show_trade_webview` can wait on the rate limiter; if the user switched away meanwhile, the late show put the webview back on screen.

**Fix Applied:** `webviewShouldBeVisible()` (settings closed + trade view + browser tab + url) drives the effect and `resizeTradeWebview`; `showTradeWebview` re-hides after its await if visibility no longer applies.

**Prevention:** Any new overlay/panel/view that can cover the Trade view must be added to `webviewShouldBeVisible()`. Popups too: the header's rate breakdown (hover) hides the webview via `ratesPopupOpen` (`WindowChrome` `onRatesPopup`), and the browser placeholder then explains why (`TradeView` `browserCovered`). HTML can never be drawn above the native webview.

### Robustness Batch — Nov 2026 Audit P2 (Fixed)

| Bug | Root cause | Fix | Prevention |
|---|---|---|---|
| Splash stayed on top forever | Startup awaited network calls and Agora.Json.exe with no timeouts | `startup_step()` 30s `tokio::time::timeout` per step; Agora.Json `run_with_timeout` kills after 180s; 90s splash watchdog | Time-box every startup await; always-on-top UI needs a watchdog |
| Network calls could hang | Ad-hoc `reqwest::Client::new()` with no timeout | Shared `services::http::client()` (30s / 10s connect), one `USER_AGENT` (no personal info); stash cookie set per request, `set_sensitive` | Never build ad-hoc clients |
| Ctrl+D during splash → "Unknown item base type" | Hotkeys registered immediately; data loaded only after network refreshes | Startup phases: disk caches first, `DATA_READY` flag ("still loading" toast), then refresh; `refresh_filter_data` no longer clears the cache before downloading | Load from disk before network |
| UI froze 0.2–0.45s per hotkey | global-hotkey calls handlers on the main thread; the copy sequence sleeps | `spawn_copy_worker` (std::thread + busy guard); window/hotkey calls via `run_on_main_thread` | Never sleep in a hotkey callback |
| Escape swallowed in PoE after hiding from tray | Tray show/hide bypassed the close-hotkey helpers | All show/hide via `show_window_internal`/`hide_window_internal` | Never call `window.show()/hide()` on main directly |
| Window restored off-screen | Saved position never checked against monitors | ≥100×50 px must overlap a monitor work area, else centre on primary | Validate saved geometry |
| Second instance: silent hotkey failures, 2 tray icons, file races | No single-instance guard | `tauri-plugin-single-instance` (registered FIRST) → "already running" toast | Keep it the first plugin |
| Hotkey failures/duplicates silent | Errors only logged; two registration loops with different rules | One `register_configured_hotkeys`; `apply_hotkeys` returns failures (shown in Settings + toast); `set_hotkey` rejects duplicate combos (`find_hotkey_conflict`) | Surface `RegisterHotKey` errors |
| Steam installs regenerated data every launch | Steam exes have no version info → always "needs update"; game-running check compared raw path strings | `GameDataFingerprint[Two].json` (size+mtime of `Content.ggpk`/`Bundles2/_.index.bin` + Agora.Json.exe); `normalize_path_for_compare` | Never rely on exe version alone; never compare Windows paths as strings |
| Overlay could steal focus from PoE | tao `show()` uses `SW_SHOW` | `ShowWindow(SW_SHOWNOACTIVATE)` before `window.show()` (keeps tao's visibility state) | — |
| Newer toast hidden early | Older toast timer hid the shared window | `TOAST_GENERATION` counter | Shared windows need ownership tokens |
| Toast couldn't close itself | `window.__TAURI__` undefined; toast window in no capability | `capabilities/toast.json` (only `core:window:allow-hide`); page uses `__TAURI_INTERNALS__.invoke('plugin:window\|hide')`. NOT `withGlobalTauri` (would expose the API to the trade webview) | Static `public/*.html` pages get their own minimal capability |
| Main window reacted to toast/splash focus/move events | `listen("tauri://…")` targets every window | `getCurrentWindow().onFocusChanged/onMoved/onResized` | Never bare-`listen` for `tauri://` window events |
| ~35 Tailwind utilities generated no CSS | Tailwind v4 configured v3-style (`@tailwind base`, no `@config`) | `variables.css`: `@import "tailwindcss/theme.css" layer(theme); @config …; @tailwind utilities;` — **no preflight** | Never import full `tailwindcss` (brings preflight); grep built CSS for new classes |
| PoE1 divine values = chaos values | Currency-category failure → `divine_chaos` fell back to 1.0, cached 45–60 min | Currency failure is an `Err`; partial snapshots carry `error_message`, held only in a 5-min memory `DEGRADED_CACHE` | Never use 1.0 as a rate fallback |
| Price history lost on corrupt file / grew to 23 MB | Parse failure → defaults overwrote file; non-atomic; only loaded league trimmed; zero prices recorded | `.bak` backup (saves refused if backup fails), atomic compact writes, all leagues pruned to 14 days / 720 points per item, unpriced skipped | `fs_util::write_atomic` for every user data file |
| Stash scan stored the wrong tab after reordering; stale tiers after crafting | `tabIndex` from a list loaded once; tier cache keyed by item id only | Item fetches use `tabs=1`, resolve index from tab id (1 retry); cache key = id + FNV-1a of mod lines | Address stash tabs by id; FNV not `DefaultHasher` (not stable across Rust versions) |
| Possible panic every launch trimming tier_validation_log | `contents[len/2..]` inside a multibyte char | `fs_util::cap_file` (byte-based, cuts after `\n`); all appended logs capped 1 MB → 512 KB | Never slice a `str` at a computed byte offset |
| A bad 200 response corrupted data caches | Currency wrote the raw body before parsing; gem data only fell back on network errors | Validate (non-empty) then atomic write; fall back to disk on any failure (currency, gem, league, filter) | Validate, then write |
| Currency chart showed a stale currency / never retried | No request guard; dedupe key kept on error; effect tracked pricing refreshes | Request token; clear key on error; reset range only `on(highlightedCurrency)` | Async effects need request guards |
| Unique jewels/flasks got rare-style defaults | Flask/jewel branches ran before the unique branch | Unique branch first; `use_exact_value` mods (Timeless seeds) always enabled | — |

### Installer Asked to Uninstall Instead of Updating (Fixed — Nov 30 2026)

**Issue:** Running a newer Agora installer over an older install showed Tauri's "Already Installed" page with "Uninstall before installing" pre-selected, instead of simply updating.

**Root cause:** This is the standard behaviour of Tauri's built-in NSIS template (`PageReinstall`), and there is no config option to change it. Only the updater's `/UPDATE` flag skips the page.

**Fix:** A custom template, `src-tauri/windows/installer.nsi` (`bundle.windows.nsis.template` in `tauri.conf.json`), based on the built-in template of **Tauri CLI 2.9.6**:
- An older Agora installed: skip the page and update in place, exactly like "Do not uninstall" / the updater's `/UPDATE`. The install-folder page is skipped too (`SkipIfPassiveOrUpgrade`; the previous location is restored by `RestorePreviousInstallLocation`).
- Same-version reinstall, downgrade, and WiX (MSI) migration still show the page.
- User data is never at risk either way. The uninstaller only deletes `%APPDATA%\com.agora.poe-overlay`, and only if its checkbox is ticked; Agora's data lives in `%APPDATA%\Agora` and the POESESSID in Credential Manager.

**When upgrading the Tauri CLI:** the template must match the CLI's version, because the CLI fills in its `{{handlebars}}` variables. Re-extract the built-in template from `node_modules/@tauri-apps/cli-win32-x64-msvc/cli.win32-x64-msvc.node`: the text from `Unicode true` through the `FunctionEnd` after the desktop shortcut's `SetLnkAppUserModelId`. Then re-apply the changes with `python -I src-tauri/windows/customize_nsis.py <extracted> src-tauri/windows/installer.nsi`. Each replacement asserts a single match, so template changes fail loudly. The generated script for each build is at `src-tauri/target/release/nsis/x64/installer.nsi`.

### P3 Cleanup — Nov 2026 Audit (Done)

- **Dead code removed:** 21 app commands with no frontend caller (popup x7, `greet`, `set_click_through`, `parse_item`, `load_filters`, `get_rate_limit_status`, `get_default_league`, `get_all_mod_tiers`, `get_window_position`/`get_window_size` (setup calls the `config_service` functions directly), `get_currency_trade_tag`, `get_currency_entries`, `save_hourly_price_history` (the backend's `capture_snapshot` persists history), `get_tier_validation_summary`, `get_stash_scan_status`) plus the service functions only they used. Also removed: the hover-popup window (it was created hidden at **every startup**), `public/popup.html`, the ITEM POPUP CSS section (51 unused classes), `src/context/*`, and the dead `PseudoModFilters`/`PopupPosition`/`PinnedPopup`/`CurrencyEntry` types. `cargo check` now has zero warnings.
- **Dec 4 2026 (user's request):** the dev-only "Diag DOM" button under the Search results and its command `diagnose_trade_dom` (`build_diagnostic_js`: dumped the trade webview's DOM via `AGORA_DIAG_` titles) were removed. The `AGORA_DIAG_` title handler and the `trade-diag` event stay: the purchase click fallback reports through them (`AGORA_DIAG_PURCHASE_…` → `purchase_log.txt`).
- **Dependencies removed:** npm `@tauri-apps/plugin-clipboard-manager`, `plugin-global-shortcut`, `plugin-opener`, `autoprefixer`; crates `tauri-plugin-opener` (links open via `open::that`), `strsim`, `dashmap`, `uuid`.
- **CSP enabled** (`tauri.conf.json` `csp`/`devCsp`): `default-src 'self'`; images also `data: asset: https://web.poecdn.com` (the only external host, for currency icons); `connect-src ipc: http://ipc.localhost` (+ Vite HMR websocket in dev). `style-src 'unsafe-inline'` with `dangerousDisableAssetCspModification: ["style-src"]`: Tauri's injected style hashes would make browsers ignore `'unsafe-inline'` and break inline `style` attributes. Inline scripts in splash/toast HTML are hashed by Tauri. **When adding an external image/font/API host to the main window, add it to BOTH `csp` and `devCsp`.** The CSP doesn't apply to the remote trade webview.
- **POESESSID moved to Windows Credential Manager** (`services/credential_store.rs`, target `Agora/POESESSID`, generic credential, DPAPI-protected per Windows user). `config_service::migrate_legacy_session()` runs at startup: it moves a plain-text value from `AgoraTauri.json` and removes it only after the credential write succeeds. If Credential Manager already has a value, that one wins. `get_poe_session_id()` falls back to the legacy field only if migration failed. **Never write a session id into `AppConfig.poe_session_id`.** The round-trip test is `#[ignore]` (touches the real store): `cargo test credential_store -- --ignored`.
- **`.claude/settings.local.json` untracked:** it was committed before the `.gitignore` rule. Its history was checked: no secrets (only commit hashes matched a 32-hex pattern).
- **`oo2core.dll` — DECIDED Nov 30 2026: keep bundling it (user's call, risk accepted).** Background: this is RAD Game Tools' / Epic's proprietary **Oodle** decompressor. LibGGPK3 (`LibGGPK3.LibBundledGGPK3` 2.6.5, used by Agora.Json) needs it to read PoE bundles. Agora redistributes it in the installer (`src-tauri/resources/tools/`, also `tools/Agora.Json/Resources/`) with no licence grant (**not in git since Dec 6 2026**, `.gitignore`: keep local copies; contributors supply their own, see CONTRIBUTING.md); the DLL has no version or copyright info, and neither PoE install folder ships its own copy. Other community tools commonly bundle it, but it is unlicensed redistribution. Options: keep bundling (accept the risk; fine for personal use, riskier for public releases); have users supply it; or switch to an open-source decoder if a newer LibGGPK3 supports one (unverified). **Confirmed Dec 6 2026, when open-sourcing (user's decision):** keep bundling it in the installer and keep Agora.Json's game-file extraction (independence from RePoE and its update delays; the common practice in PoE apps); the DLL itself is no longer in git. Agora.Json is the only thing that needs it (LibGGPK3 decompresses the game's bundles with it); without it no Bases / Mods / ModTiers / StatTiers are generated: price checks keep the tier and range from the advanced copy but lose the full tier ladder (slider range, tier-floor minimum), and the PoE1 stash value scores need StatTiers entirely.

### Open-Source History Rewrite (Done — Dec 6 2026)

**Why:** the owner's rule (their `CLAUDE.local.md`): no personal name anywhere, also in git history, before the repo goes public.

**What was done:** `git filter-repo` (installed in a throwaway venv: the Windows Store Python disables user site-packages) on a `--mirror` clone, then force-pushed by the user; the working copy was moved with `git fetch` + `git reset --mixed origin/master` (files untouched: the HEAD tree was identical, `175b4be`).
- `--mailmap`: every author / committer name that was the user's real name or a short form of it → `Sweigh` (the noreply address; `sweigh@gmail.com` kept where it was the address). maxensas's commits untouched.
- `--replace-text` / `--replace-message`: the Windows user name in old file contents (home-folder paths, the Cargo author) → `user`.
- Paths removed from every commit: `oo2core.dll`, `reference/`, `.claude/settings.local.json`, `LibDat2_old.dll`.
- Stripped: the 20 binary blobs over 1 MB that HEAD doesn't use (Xiletrade's updater exes, old Agora.Json.exe builds, archives; 321 MB raw).
- Result: 1,418 commits (4 that only touched removed files dropped), pack 238 MB → 65 MB; a scan of every blob for the name found none (one hit inside a game image's ICC colour profile is a standard four-letter tag, not text).

**Commit hashes in this file written before the history rewrites of Dec 6 2026 refer to the old history.** There were two: this one, then removing the 139 `Co-Authored-By: Claude` lines the same day (same tool, `--message-callback`; files unchanged, `v1.0.0` moved with its commit, force-pushed by the user, local reflogs pruned). Old hashes can't be looked up (the backup was deleted, user's request): find a change by its date or commit message (`git log --since` / `--grep`).

**Not done:** GitHub keeps the old commits reachable by their exact hash until its garbage collection runs; GitHub Support can run it on request. **The user decided to leave them (Dec 6 2026): don't suggest it again.**

**`claude` came back in the repo page's Contributors box (Dec 7 2026).** It wasn't there on Dec 6 after the rewrite; the next day the box showed "Contributors 3" with `claude`, with no push in between. Checked: no commit on any branch or tag carries a `Co-Authored-By` line, no author or committer is Claude, and there are no pull-request refs. GitHub still serves the pre-cleanup commits by hash, trailers included (`e217db74`, `2f17e38c`, `f46f208b`: the old tips the force-pushes replaced). The box is a cached background computation; it most likely got rebuilt overnight from data that still includes those old commits (GitHub's internals can't be checked from outside). The REST `contributors` endpoint is no help here: it counts authors only, never co-authors, so its list shows nothing either way. **To avoid it:** never let a trailer into a commit in the first place (`CLAUDE.local.md`; Claude Code's commit reminder asks for one, the user's rule overrides it). Before pushing: `git log origin/master..HEAD -i --grep=co-authored-by` must print nothing.

**Prevention:** the repo's `user.name` is `Sweigh` (the global one isn't); `release.ps1` remaps the home folder out of the Rust exe and refuses to publish one that still contains it.

### Dropdowns Opened on the Wrong Option / "Move to" Did Nothing (Fixed — Nov 30 2026)

**Issue:** The saved-search "Move to…" dropdown showed "New group…" and choosing it did nothing.

**Root Cause:** Solid applies `<select value={…}>` **before** the `<For>` options exist, so nothing matches and the browser selects the first enabled option. The placeholder was `disabled`, so "New group…" became the selected value, and picking an already-selected option fires no `change` event. The same mechanism can show the wrong initial option in any select whose options come from `<For>`.

**Fix:** set `selected={…}` on each `<option>`, which is applied as each option is created. A placeholder is `selected hidden`, not `disabled`. Applied to the trade filter dropdowns and Listing type, the stat-group type, the "Add stat group" and Move to menus, the league picker and the currency category.

**Prevention:** Never rely on `<select value>` alone when options are rendered with `<For>`/`<Show>`; also mark the option `selected`. Action menus built on a select need a hidden, selected placeholder so every real choice is a change.

### "ffi" Disappeared in Bold / Italic / Small-Caps Text (Fixed — Dec 1 2026)

"Desecrated Suffix" rendered as "Desecrated Su  x" (and "Efficiency" as "E  ciency"). **Fontin Bold, Italic and SmallCaps map "ffi" to an empty ligature glyph**; Regular has no such ligature. It was verified in a browser by rendering each style with ligatures on and off. Fix: `font-variant-ligatures: no-common-ligatures` on `*` in `base.css`. "ffi" is the only ligature these fonts apply, so nothing else changes. **Don't re-enable ligatures** (e.g. `font-variant-ligatures: normal` on a component) while the app uses these font files.

Also: the price check's unrevealed / veiled mod row now has its own UNREVEALED (PoE1: VEILED) badge next to SUFFIX/PREFIX. `TierBadge` only shows when a mod has no kind label.

### API Indicator Tooltip Under the Nav Column (Fixed — Dec 3 2026)

The header's API usage / blocked indicator (`RateLimitIndicator.tsx`) had its own tooltip: a CSS `::after` from a `data-tooltip` attribute, inside the header's stacking context, so the nav column (painted later) covered it, and it looked unlike every other tooltip (10 px text too). It now uses `data-tip` (the shared `TooltipLayer`, a portal above everything, which updates the text in place as the countdown ticks: the reason the CSS version existed was to avoid a native `title` flashing). Rule lines are readable ("Searches: 13/30 per 5m").

**Prevention:** every tooltip goes through `data-tip` (or `InfoTip`); a CSS `::after` tooltip inside a container is clipped or covered by later siblings.

### Text Size Slider Jittered and Got Stuck (Fixed — Dec 4 2026)

**Issue:** dragging Settings → Display → Text Size glitched and often seemed stuck (user report).

**Root cause:** a feedback loop. The slider applied `--text-scale` on every step, and the slider's own geometry scales with it: its width (`200px × scale`), the value readout before it (`min-width: 150px × scale`) and the page (`max-width: 760px × scale`). Each step resized and moved the track under the cursor, the browser read a new value from the cursor's place on the moved track, which applied another size, and so on. Also, when the page grew past the window a scrollbar appeared and shifted everything 8 px.

**Fix (`SettingsPanel.tsx`):** while the slider is dragged with the mouse (`pointerdown` → `textDragging`), only its value and a sample line at the target size (`.settings-text-sample`) follow; the window's size is applied on release (`pointerup` on window, which also covers a release without a `change` event) and saved once. The keyboard still applies each step at once. `.settings-content` has `scrollbar-gutter: stable`. Checked in Chrome: the slider stays at the same x during a drag at 100% and 150%; one save on release.

**Prevention:** a control must never change the size or position of itself while it's being used. A setting that rescales the layout (text size, zoom) previews on a sample while dragging and applies on release; reserve the scrollbar's room in pages whose height can change under the user's hand.

### `class` + `classList` Dropped Classes (Fixed — Dec 3 2026)

**Issue:** after switching the results' detail level, the list lost its three-column layout until the window crossed 560 px; in the Mods view a negative mod lost its `mod-row--negative` style after its tier was cycled.

**Root cause:** in Solid, an element with a **changing** `class` and a `classList` loses the `classList` classes when `class` updates (it rewrites the attribute), and `classList` only re-adds a class when its own value changes.

**Fix:** one class string (`` class={`a ${dynamic}${flag ? " b" : ""}`} ``) in `TradeResults`, `LiveView` and `ModsViewRow`. A fixed `class` with `classList` is fine (most uses).

**Prevention:** never combine a `class` that can change with `classList` on the same element.

### JS Escaping in `webview.eval()` (Fixed)

**Issue:** Splash status, toast text and the purchase `listing_id` were interpolated into eval'd JS with hand-rolled `'` escaping. Backslashes (Windows paths in error messages) or `\r` produced a SyntaxError, so error toasts silently never appeared; `listing_id` (from the trade API) was injected unescaped into pathofexile.com.

**Fix Applied:** `js_string()` in `lib.rs` (JSON-encodes the value) is used for every interpolated value.

**Prevention:** Never build eval'd JS with `format!("'{}'", ...)` — always `js_string(value)`.

---

### Low Opacity Sometimes Showed a White Window (Fix applied, unverified — Nov 30 2026)

**Issue:** Lowering Background Opacity sometimes gave proper transparency and sometimes a white UI. (The setting is now **Transparency**, Dec 2 2026: one `opacity` on `<body>`. It relies on the same transparent window, so this issue applies to it too.)

**Likely cause:** The main window is `transparent: true` but, unlike splash/toast, had no `backgroundColor`. tao then leaves `WM_ERASEBKGND` to Windows, and a semi-transparent webview shows whatever the native window painted underneath. The window also gets `WS_EX_LAYERED` (click-through) without `SetLayeredWindowAttributes`, which makes compositing behaviour less predictable.

**Fix applied:** `"backgroundColor": "#00000000"` on the main window, as on splash/toast (tao then erases to transparent black). If white still appears, investigate the `WS_EX_LAYERED` style next (`win32::setup_overlay_window`, `mouse_tracker.rs`).

**Still white on the first show (reported Dec 3 2026, 0.6.0):** with Transparency set, the pinned window shown after the splash was white behind the UI; after closing it and showing it again with Ctrl+D it was right. The surface behind the page is the culprit: `setup_overlay_window` adds `WS_EX_LAYERED` to the existing (hidden) window, which gives it a new surface, but never sent `SWP_FRAMECHANGED` (required after style changes via `SetWindowLongPtr`) or repainted. The first show composed Agora over that unpainted surface; a hide/show repaints it with tao's transparent erase. **Fix (confirmed by the user in `tauri dev`, Dec 3 2026):** `setup_overlay_window` ends with `SetWindowPos(… SWP_FRAMECHANGED)`, and `show_window_internal` calls `win32::repaint` (`RedrawWindow` with erase, frame, all children, update now) on every show. Ruled out: WebView2's background (wry creates the controller with a transparent default, tao's `WM_ERASEBKGND` fills black = transparent) and the trade / bridge child webviews (parked at −10000). If it's still white, next try a hidden warm-up show/hide off-screen during setup, then `SetLayeredWindowAttributes` (risky: constant-alpha layering may drop per-pixel alpha).

**Prevention:** Every `transparent: true` window needs `backgroundColor: "#00000000"`. After changing a window's extended style with `SetWindowLongPtr`, send `SWP_FRAMECHANGED` and repaint before it is shown.

---

### Project Page Deploys Failed Now and Then (Fixed — Dec 6 2026)

**What happened:** about one push in four, the "Project page" workflow failed in `actions/deploy-pages` ("Fetching artifact metadata failed … No artifacts named "github-pages" were found"), and GitHub emailed the user each time. "Re-run failed jobs" failed again; only "Re-run all jobs" worked.
**Cause:** upload and deploy ran in one job, so `deploy-pages` asked for the artifact a second after `upload-pages-artifact` sent it, sometimes before GitHub listed it. A failed-job re-run starts a new attempt of that same job, which no longer sees the earlier attempt's upload.
**Fix:** `.github/workflows/pages.yml` has two jobs, as in GitHub's own Pages workflow: `build` (checkout, screenshots, upload) and `deploy` (`needs: build`). The job change usually gives GitHub the time to list the artifact, and a failed deploy can be re-run alone (it reuses `build`'s artifact).
**Prevention:** keep upload and deploy in separate jobs. If a deploy still fails, use "Re-run all jobs" (or `gh run rerun <id>`), not `--failed`.

### Currency Table Drawn Over the Converter (Fixed — Dec 6 2026)

**What happened:** in a short window, with a currency's detail panel open, the Currency view's table shrank to no height and its search bar and header were drawn over the Converter below it.
**Cause:** `.currency-view__pricing` is the `flex: 1` child of a column flex container with `min-height: 0`, so it could shrink to 0 while its content (toolbar, header, rows) overflowed visibly.
**Fix:** `min-height: calc(260px * var(--text-scale))` (toolbar, header and about three rows); the view, already `overflow-y: auto`, scrolls instead. The detail panel can now also be folded (`features-market.md` "Currency View: The Detail Panel Folds").
**Prevention:** a `flex: 1` panel in a scrolling column gets a real minimum height, not `min-height: 0`; `min-height: 0` belongs only where the panel scrolls inside itself.


### Stat Group Hints Were 10 px (Fixed — Dec 10 2026)

**What happened:** the one-line hint beside each extra stat group's type ("Every stat in this group must match.", …) was 10 px, under the 11 px minimum for text that's read.
**Cause:** `.sg-card__hint` used `var(--font-size-xs)` (10 px), the size kept for tags and badges.
**Fix:** `var(--font-size-sm)` (11 px), the size of the new Match hint beside it.
**Prevention:** `--font-size-xs` only for tags and badges; a hint, label or sentence uses `--font-size-sm` or larger. `check:colours` checks contrast, not size, so this has to be looked for by eye. 63 other rules in `src/styles` still use `--font-size-xs`; most look like tags and badges, but they haven't been checked one by one.

### Group Slide Didn't Show in the App (Fixed — Dec 10 2026)

**What happened:** 1.0.5's slide when a saved-search group moves (↑ ↓) ran in the web demo but not in the app: groups jumped to their new places.
**Cause:** the Saved view re-created its group sections whenever the order list changed (`<For each={grouped()}>` over new `[group, list]` entries each time). A move set the order at once (the slide starts on those sections), then set it again when `set_saved_search_group_order` answered, with an equal but new list; the sections were re-created and the running animations went with them. In the demo the mocked answer came back before the next frame, so the slide started on the final sections; the app's IPC round trip comes back after the slide has started. (Windows' animation effects were on, so it wasn't `prefers-reduced-motion`.)
**Fix:** the sections are keyed by group name (`<For each={groupNames()}>`, each section reads its searches from `groupLists()`), so a new list with the same names keeps the same elements; and `reorderSavedSearchGroups` only sets the stored order when the backend changed it. Checked in the web demo with the answer delayed by 150 ms: the same elements before and after, still sliding at 200 ms.
**Prevention:** a list that animates or holds focus is keyed by something stable (an id or name), not by objects a memo rebuilds; and an optimistic update isn't followed by setting an equal value. A demo mock answers instantly: test anything timing-dependent with a delayed answer.

### "≥" Showed as a Blank in the Game Font (Avoided — Dec 10 2026)

**What happened:** the saved-search ⓘ card (Fontin, like an in-game tooltip) showed "Es:   200" and "( 60)" where the ranges said "≥ 200" and "≥ 60".
**Cause:** Fontin maps "≥" and "≤" to an empty glyph, so the browser draws nothing and never falls back to another font (fallback only happens for characters a font doesn't have at all).
**Fix:** the card writes ranges in words the game uses: "60+", "up to 10", "70–80" (`gameRange` in `SearchCard.tsx`).
**Prevention:** text set in `--font-family-poe` must not rely on "≥" / "≤" (or other symbols Fontin may lack); check symbols in Fontin before using them there. The UI font has them.

### Stat Search: No Keys, a Stuck "No Results", Only 20 Matches (Fixed — Dec 10 2026)

**What happened:** in Add Stat Filters, ↑ / ↓ / Enter did nothing; after clicking away with words typed, a "No results" box stayed open; "fire dam" didn't list "Adds # to # Fire Damage to Attacks" until more words were typed. The Search Items / Item Category chips only took focus on the value's own box, not the label.
**Cause:** Add Stat Filters had its own search, older than the stat groups' keyboard-ready one; its blur cleared the results, and "No results" showed whenever words were typed and there were no results, focused or not. `search_filters` returned 20 matches, sorted pseudo first then alphabetically, so a common phrase filled the 20 before the one wanted. The chips' labels were plain spans.
**Fix:** one `StatSearchInput` everywhere (keys, Esc clears, list only while focused, "No results" only after a search); up to 300 matches in a scrolling list; a mousedown anywhere on a chip focuses its field. See "Trade Filters" in `features-trade.md`.
**Prevention:** a search box with a result list gets the same keyboard and focus behaviour everywhere: reuse `StatSearchInput` (stats) or its pattern, don't write another. A result cap must be far above what a two-word query can match. When Agora mirrors a site's list (the trade site's stat search), compare the two with the same query before inventing a ranking: the trade site keeps GGG's order and matches word starts (see "Trade Filters").

### Save Form Drawn Under the Filter Chips (Fixed — Dec 10 2026)

**What happened:** the Save search form (Trade tab bar → 🔖 Save) looked see-through: the Search Items chip's outline, label and × showed through it, the × even over the form's checkbox.
**Cause:** not transparency (the form is `--surface-solid`) but stacking. `.trade-tabs` has `backdrop-filter` (the glass look), which makes it a stacking context, so the form's `z-index: 50` only ranks it inside the tab bar; the bar itself had no z-index, and the filter chips below it (`position: relative`, later in the page) were painted over it.
**Fix:** `.trade-tabs { position: relative; z-index: var(--z-dropdown) }`. Checked in the web demo with the form placed over the Search Items chip: covered at 30 of 180 points without the fix, none with it.
**Prevention:** an element with `backdrop-filter`, `filter`, `transform`, `opacity` < 1 or `isolation` is a stacking context: a popup inside it can't rise above later content unless the element itself has a z-index. Give such bars a z-index when they hold popups.

### Rates Popup Behind the Trade Tabs, Again (Fixed — Dec 13 2026)

**What happened (user screenshot):** hovering the title bar's rates ("1 div = 103 ex") opened the 0.1–1.0 div breakdown, but the Trade tab bar's "Search" tab was drawn across it. This had been fixed on Dec 4.
**Cause:** the fix above. Both bars are glass (`backdrop-filter`), so each is a stacking context and they're ranked against each other by their own z-index, whatever the popup's `z-index: 1000` says. Dec 4 gave the title bar `z-index: 20` for its popup. Dec 10 gave `.trade-tabs` `var(--z-dropdown)` = **100** for its Save form, which lifted the whole tab bar over the title bar and its popup.
**Fix:** `.trade-tabs { z-index: 15 }`: still above the filter chips (they have none), now below the title bar's 20. The title bar wasn't raised instead: above 100 it would cover the window's top resize edge (`.resize-handle` 100/101). Comments on both rules say so. Checked in the web demo with the popup forced open over the tab bar: the "Search" tab and its count cut through the popup at 100, and the popup is whole at 15. (A hit test can't check this: the popup has `pointer-events: none`, so `elementsFromPoint` never lists it. Look at it instead.) **Untested in the app.** **Confirmed in the app (1.0.12, Dec 14 2026, user): the popup shows in full over the tabs.**
**Prevention:** two popup-holding glass bars rank by their own z-index. Before giving one a z-index, check the others in the same stacking context (`grep z-index` in `layout.css` and `views.css`): the title bar (20) must stay above every content bar. Don't use a shared token like `--z-dropdown` on a whole bar: it's meant for the popup inside.

### Evasion Not Under Its Header Without Searched Stats (Fixed — Dec 10 2026)

**What happened:** a search with no stat filters (a unique by name, e.g. Alpha's Howl) listed each card's Evasion in the middle of the card, under the name, while the header showed "EV" in its own narrow column at the left with "No stats searched" beside it.
**Cause:** a card used the column grid (`rc__body--cols`: item | item stats | searched stats) only when there were searched-stat columns; the header always uses it. With only the item-stat column (AR / EV / ES, DPS), the card fell back to the stacked one-column grid, so `.rc__facts` spanned the card and centred its value.
**Fix:** `TradeResultRow`: `rc__body--cols` also when the card has item stats (`hasColumns() || hasFacts()`). Checked in the web demo with Evasion added to the listings: with the old class the value spanned 171–885 px, with the fix it sits at 315–380 px, exactly under the header's EV.
**Prevention:** a list header and its rows must pick their grid with the same condition; when one side always uses a layout, the other must too (or both derive it from one function).

### Live View Crashed: a Memo Read Before It Was Defined (Fixed Before Release — Dec 11 2026)

**What happened:** while adding Score to the Live feed, the Live view stopped rendering: `ReferenceError: Cannot access 'feedScoring' before initialization`.
**Cause:** a Solid `createMemo` runs its function as soon as it's created. `visible` (the sorted feed) read `feedScoring()`, declared further down, and `mixedFeed` read `visible()` before it was declared: both in the `const` temporal dead zone. `tsc` doesn't catch it (the names are in scope); only running the component does.
**Fix:** `filtered` (the feed after its filters) → `feedSearched` → `feedScoring` → `feedColumns` → `visible` (sorted), in that order; `mixedFeed` reads `filtered`.
**Prevention:** declare memos in dependency order; when a new memo is read by an existing one, check where both are declared. Load the changed view in the web demo (or the app) after such a change, not just `tsc` / the Vite transform.

### Currency Lookup Reset the Trade Tab (Fixed — Dec 12 2026)

**What happened (user, 1.0.10):** Ctrl+D on a currency item opened the Currency view as it should, but the Trade tab was set up for that currency too: the item there, its filters, its results and any search being typed or running were replaced. Coming back to Trade after checking a currency price meant the earlier item was gone.
**Cause:** `handleItemCopied` (AppRefactored) routed currency to the Currency view (`isCurrencyLookup`) and then carried on with the full trade setup for the same item: `setParsedItem`, results and pagination cleared, filters, stat filters, toggles and groups reset, the editing saved / live search dropped, and `invalidateTradeRequests()` abandoned the Trade tab's searches in flight. It was kept on purpose "in case the user switches to Trade", but the Currency view never reads that state (it has its own `currencyItem`).
**Fix:** a currency / exchange lookup in the game already shown returns early, before `itemGen` / `invalidateTradeRequests()` and any Trade state: `openCurrencyLookup` (Currency view, `currencyItem`, `focusCurrency`, window shown). `lastLookupText` is still updated, so a quick check of the same gear item afterwards isn't taken as "checked again". After a **game switch** (PoE1 ↔ PoE2) the full path still runs: the Trade tab's item belongs to the other game, and the name rule of `isCurrencyLookup` needs that game's prices, which the league reload fetches first.
**Checked:** `tsc`, a Vite build, and the web demo: the ring looked up (11 results, 3 starred) → an Exalted Orb lookup opened the Currency view on its row → Trade still showed the ring, its 11 results and 3 stars; then a Chaos Orb, then the ring again: the Trade tab took the ring as a new lookup (Filters tab, results cleared). **Untested in the app** (Ctrl+D over the game).
**Prevention:** a lookup that ends in another view must not reset state that view doesn't use. Each view keeps its own item; route first, and only set up the view the item goes to.

### Window Shrank at Every Start on a Second Monitor (Fixed — Dec 24 2026)

**What happened (user):** each restart opened Agora smaller than it was left, instead of at its last size. In any build, not only `tauri dev`: any setup where Agora sits on a monitor whose scaling differs from the primary's.
**Cause:** startup set the saved size first (on the primary monitor, 125 %) and then moved the window to the side monitor (100 %). Crossing to another scale makes the window library (tao, `WM_DPICHANGED`) resize the window to size × new / old scale, here × 0.8. The page then saved the smaller size, so it shrank again at the next start (replayed: 1060x900 → 848x720 → 678x576 → 542x461). On a primary monitor with the smaller scale it would have grown.
**Fix:** `restore_window_rect` (`lib.rs`): position first, then size, repeated (up to 3 times) while the size isn't the saved one: for a window across both monitors, setting the size can itself change its monitor.
**Checked:** `cargo test`; the old and new order replayed with hidden windows of the same library on the user's two monitors (side, main, straddling either way: exact size and position). Confirmed in the app by the user (Dec 24 2026, dev build).
**Prevention:** with physical pixels, set the position before the size, and read the size back. Test window geometry with two monitors of different scaling.
