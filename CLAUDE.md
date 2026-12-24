# Agora

A price checker, trade overlay and market tool for Path of Exile 1 and 2 (Windows). Tauri v2: Rust backend in `src-tauri/`, SolidJS + TypeScript frontend in `src/`, a C# game-data tool in `tools/`, the project page in `site/`.

This file is the short version. The detail lives in `docs/dev-notes/` and is read when working in that area (see the index below). Personal, machine-specific instructions go in `CLAUDE.local.md` (git-ignored; Claude Code reads it after this file).

## Where things are explained (`docs/dev-notes/`)

Sections kept their headings, so a reference like `see CLAUDE.md "Price History"` in the code means: search for that heading in these files.

| File | What's in it (section headings) |
|------|----------------------------------|
| `architecture.md` | Project Structure · Agora.Json Data Generation Tool · Data Storage Architecture (AppData layout) · Architecture · Key Files · Data Files · Development Commands · Debugging |
| `styling.md` | Styling Guidelines: CSS variables (`--text-scale`, `--ui-opacity`, transparency), accessibility rules, font roles, tooltips, Classic theme (removed), Agora Light, **Adding a theme**, Design Tokens, opacity with colours |
| `features-trade.md` | League Selection · New League Available · Pseudo-Mod Calculation · Unique Prices from poe.ninja · Trade Filters · Result Cards (columns, beaten marks, Compact / Relaxed / Detailed, Compare) · Quick Price Check · Search Defaults · Saved Searches · Live Search · Listing Availability · Purchase |
| `features-market.md` | Currency Price Check · Price History · Market Tools · Currency View |
| `features-maps-stash.md` | PoE1 Stash List · PoE2 Stash View (backlogged) · Tablet Mods · Quick Map Check |
| `features-app.md` | Settings Panel & Hotkeys · Pinned Window · Window Position Memory · Help: Report a Problem · Guided Tours · Project Page & GitHub Presence · **Web Demo** · **In-App Updater** (releasing, portable copies) · **Game Data Updates** (patch watcher, Update game data now) · Transparent Splash Screen |
| `fixed-trade-and-network.md` | Rate limiter bugs, GGG / Cloudflare / poe.ninja changes, search correctness (P1 audit), sessions, purchase, PoE2 Stash Is Not Available |
| `fixed-items-and-mods.md` | Item parsing, mod matching and tiers, game-data extraction, the map / waystone pool and stash search |
| `fixed-app-and-ui.md` | Hotkeys, windows and webviews, config, `cargo test`, installer (Tauri CLI upgrades), CSS / Solid pitfalls, audits, the open-source history rewrites |

Also: `docs/style-checklist.md` (before any new look), `CONTRIBUTING.md` (building), `docs/images/screenshots/README.md` (the screenshots).

## Working rules

- **Document what you fix.** A fixed bug gets a section in the matching `fixed-*.md` (what happened, the cause, the fix, how to avoid it); a new feature gets one in the matching `features-*.md`. Keep this file short: add a line here only for a rule everyone must follow.
- **Don't claim what wasn't checked.** Say what was tested (unit tests, `tsc`, a preview in Chrome / Edge) and what only the real app over the game can show; the notes mark such things "untested in the app".
- The main component is `src/AppRefactored.tsx` (not `App.tsx`); it imports every stylesheet itself. `src/styles/index.css` is **not** loaded: a new stylesheet only applies once imported in `AppRefactored.tsx`.

## Backend (Rust, `src-tauri/`)

- **A new `#[tauri::command]` goes in three places:** `generate_handler!` in `lib.rs`, `COMMANDS` in `build.rs`, and `permissions/app-commands.toml` (`allow-<name>` with hyphens). Missing entries fail at runtime ("not allowed by ACL"). Never give a capability with app commands a `remote` entry: the trade webview is a remote site.
- **Every request to pathofexile.com goes through the rate limiter** (`rate_limit_service`: `send_limited`, background work `send_limited_background`). A webview navigation to a trade `/search/` URL must call `reserve_trade_page_load()` first. Cloudflare also blocks unverified requests after about 30 in 10–15 min: logged-out trade requests go through `trade_request` (verified view, or the direct budget; see "Cloudflare's Unposted Limit"), and never repeat an identical request quickly.
- **Never fake a browser** to get past a Cloudflare challenge; the user passes it in a webview and requests go through that webview (`browser_bridge`, in the Trade Site tab; searches: `search_view`, in its own dialog).
- **Config:** every change through `config_service::update_config`. User data files: atomic writes (`fs_util::write_atomic`), back up an unreadable file, never overwrite it with defaults.
- **Sessions:** the POESESSID lives in Windows Credential Manager, never in a file or a log; never send it anywhere but pathofexile.com. The Trade Site login is copied into the search view only if the user chose that (`search_account`).
- **Hotkeys:** handle only `HotKeyState::Pressed`; game keys need the low-level hook (`key_guard.rs`); new actions go in `dispatch_hotkey`; never sleep in a hotkey callback.
- **Injected trade-page scripts** report through `document.title` (`AGORA_*` messages, kept for seconds and made unique), never IPC; values go into eval'd JS only through `js_string()`.
- **Agora.Json** (`tools/Agora.Json`): after changing the C# source, rebuild and reinstall it into `src-tauri/resources/tools/` (`architecture.md`). Its table layouts come from the community dat-schema, not by hand. `oo2core.dll` isn't in git (proprietary): keep a local copy.
- Tests: `cargo test --manifest-path src-tauri/Cargo.toml`. A struct used in fixtures: `..Default::default()`. Tests that touch global caches hold the shared test lock.

## Frontend (SolidJS, `src/`)

- **Colours are theme tokens** (`src/styles/tokens.css`), never literals; a new token goes in every theme block. Run `npm run check:colours` before a release: it fails on a literal colour, an incomplete theme, or text under 4.5:1.
- **Font sizes** are `var(--font-size-*)` or `calc(Npx * var(--text-scale))`, never bare `px` / `rem`; never scale `em`. Smallest 10 px (tags only), read text ≥ 11 px.
- **Accessibility:** text contrast ≥ 4.5:1; don't fade readable content with `opacity`; clickable non-buttons get `pressable()` (`utils/a11y.ts`); icon-only buttons need `aria-label`; never `outline: none` without a replacement; motion off under `prefers-reduced-motion`.
- **Tooltips:** `data-tip` (instant, in-game style) or `InfoTip`; a native `title` only for disabled controls and whole-row hints.
- **Solid pitfalls:** `tsc` doesn't catch Solid compile errors (load changed modules through Vite too); never combine a changing `class` with `classList`; `<select>` options from `<For>` need `selected` on the option; async flows capture a generation counter before the first `await` and re-check after each.
- **CSS pitfalls:** never `rgba(var(--hex-colour), a)` (invalid, renders black): use `color-mix()` with a token; in a column flex container `flex-basis` is a height; a state must never change a control's size; never measure an element sized by what you're sizing.
- **Guides:** an element a guide step points at has `data-guide="area.thing"`; run `npm run check:guides` after changing them. A step never starts a rate-limited request on its own.
- **Texts that name a key** use `hotkeyText(fonction, fallback)`, so they show the user's own keys.
- **The web demo** (`demo/`, on the project page) runs `src/` on sample data: a command or event a view relies on needs an answer in `demo/mock.js`; check with `npm run demo` (`features-app.md` "Web Demo").
- Checks: `npx tsc --noEmit`, `npm run check:colours`, `npm run check:guides`.

## Releases and the project page

- Bump the version in `package.json`, `src-tauri/Cargo.toml`, `src-tauri/tauri.conf.json` (and `Cargo.lock`), commit, then `scripts/release.ps1 -NotesFile … -Publish` (needs the updater signing key; never commit the key). It publishes to **Sweigh/Agora** (installer, `.sig`, `latest.json`, the portable zip), refuses a private repo, a missing `oo2core.dll`, or an exe containing the home-folder path. Details: `features-app.md` "In-App Updater".
- Release notes are Markdown in the subset `utils/releaseNotes.ts` renders (headings, bullets, bold, code).
- The project page `site/` publishes itself on push (`.github/workflows/pages.yml`); screenshots live in `docs/images/screenshots/`. What the page, `site/llms.txt`, the page's structured data and the README claim must stay true: check them when a feature they describe changes (`features-app.md` "Project Page & GitHub Presence").
- Agora isn't affiliated with or endorsed by Grinding Gear Games: keep that line wherever Agora is presented.
