- always publish new builds to "%USERPROFILE%\projects\New folder\Agora\publish"
- No personal name anywhere in code, documents, commits or release notes (user's rule, Dec 6 2026): the only personal contact allowed is sweigh@gmail.com; never write the Windows user name or home-folder path (use `%USERPROFILE%` / `$env:USERPROFILE` / `%APPDATA%`). Release builds remap the home folder out of the Rust binary (`--remap-path-prefix` in `scripts/release.ps1`, which refuses to publish if the path is still in the exe): Rust writes each crate's source path (`<home>\.cargo\registry\…`) into panic messages, and 0.3.0–0.11.1 shipped `C:\Users\<name>\` ~1,400 times.
- No AI co-author credit (user's rule, Dec 6 2026): commit messages and PR descriptions carry no `Co-Authored-By: Claude …` line or "Generated with Claude Code" footer, so Claude isn't listed as a contributor on GitHub. The 139 existing trailers were removed from the history the same day.
- Do NOT build the application during active development. Only build and publish once the application is ready for deployment.
- Document the known bug so we can avoid replicating it in the future.
- Do NOT attempt to kill running processes - ask the user to close the application instead
- Do NOT attempt to start the application after building - ask the user to launch it instead

## Project Structure

```
Agora/
├── package.json              # Node.js dependencies & scripts
├── tsconfig.json             # TypeScript config
├── vite.config.ts            # Vite bundler config
├── tailwind.config.js        # Tailwind CSS config
├── postcss.config.js         # PostCSS config
├── index.html                # Vite entry point
├── src/                      # Frontend (SolidJS + TypeScript)
│   ├── index.tsx             # Entry point → AppRefactored
│   ├── AppRefactored.tsx     # Main component
│   ├── components/           # UI components
│   └── styles/               # CSS modules
├── src-tauri/                # Backend (Rust + Tauri v2)
│   ├── Cargo.toml
│   ├── tauri.conf.json
│   └── src/                  # Rust source
├── public/                   # Static assets
├── site/                     # Project page (GitHub Pages), see "Project Page & GitHub Presence"
├── tools/                    # C# data generation tool
│   ├── Agora.Json/           # Game data JSON generator (AOT compiled)
│   ├── Agora.Library/        # Shared library used by Agora.Json
│   └── Agora.sln             # Solution file for tools only
├── reference/                # PoE API reference documentation (local only, not in git: GGG's pages)
└── licenses/                 # License files
```

## Remaining Features (TODO)

Open items (Dec 1 2026; updated with the 0.7.2 release, Dec 4 2026):
- **Search defaults (Dec 2 2026):** confirmed by the user: the Base Type choice (a rare tablet searched by its base), the Fractured fix (non-fractured items returned with the setting off) and the Listing Type default (kept after a restart, Dec 3 2026). One Listing per Seller reaches GGG (`"collapse": {"option": "true"}` in `api_trade_log.txt`), but no search has yet shown a seller's listings being collapsed (no result had two from one seller). Still unchecked: that collapsing, and Purchase Now on a collapsed search.
- **Transparency (Dec 2–3 2026): confirmed by the user in the app** (Dec 3 2026): the game shows through, the first-show white window is fixed, solid-on-hover and the slider preview work, no shadow halo (`"shadow": false`), resizing from every edge and corner (native follow, see "No window shadow"), solid while resizing, **Find Agora** and **Solid until you click elsewhere**. Settings → System → Start with Windows works. **Released in 0.7.0.**
- **Tablet mods (Dec 2 2026): confirmed by the user in the app** (Dec 3 2026): Ctrl+X on a real tablet, the mod highlights, and the copied stash search in game (see "Tablet Mods").
- **Guides audit + Stash guide (Dec 5 2026) are untested in the app** (see "Guided Tours": Stash guide, Audit). Unverified: every new / changed step on screen (the Stash guide end to end with a real PoE1 account; the theme choice in Getting Started; "Read the listings"; the Maps "at the cursor" step with the popup over the game while Agora stays open).
- **Quick Map Check (Ctrl+X, Dec 5 2026, user's request) is untested in the app** (see "Quick Map Check"). Checked: Rust tests (popup placement, default hotkey count), `tsc`, `check:colours`, `check:guides`, and the popup page in Chrome with a mocked IPC (a waystone with marks, clicking a line, a tablet with a wanted / unknown line, the "Not a map" note, Agora Dark / Light at 100% / 150%; contrast audit clean in all four themes; sizes reported to `map_check_show`). Unverified: that clicking the popup doesn't take the focus from PoE (`WS_EX_NOACTIVATE`; fallback `give_focus_back`), the popup's place next to PoE's own item tooltip, how fast it appears after the copy, a flash of the previous item on show (the page clears before hiding), a monitor with another DPI, Escape and click-outside closing it, and the main window's Mods view following a mark made in the popup.
- **Search → Mods settings (Dec 3 2026) are untested in the app** (see "Search Defaults"). Checked with Rust tests (settings repair, the pseudo line lists), `tsc`, Vite, and node runs of every option on synthetic items. Unverified: real items (totals on a PoE1 item with Strength, a two-line life mod), the Mods group's layout at 150% text.
- **Quick Price Check (Ctrl+Shift+D, Dec 3 2026) is untested in the app** (see "Quick Price Check"). Checked with Rust tests (ticket supersede, search reuse, hotkey merge), `tsc`, a Vite transform of every changed module and a node run of the price-summary maths. Unverified: that PoE copies the item with the injected Shift release (Ctrl+Shift+D held), the summary's look at 100% / 150% text and in a narrow window, and that a superseded search really gives up in the limiter during a fast run through a stash (`[RateLimit]` lines in the `tauri dev` console).
- **Guided tours, phase 1 (Dec 4 2026) are untested in the app** (see "Guided Tours"). Getting Started, Help → Guides and the one-time toast for existing users. Checked with Rust tests (first-run detection, start / offer rules, guide ids, the example items parse), `tsc`, a Vite transform of every changed module, `npm run check:guides`, and every step rendered on a temporary page in Chrome at ~460×600 with mocked app state (100% and 150% text; dock bar; auto-advance). Unverified: a real fresh install (delete or rename `AgoraTauri.json`: the window should open focused after the splash on Welcome), the existing-user toast and its click → Help → Guides, the login step's detection (`check_trade_auth` polled every 4 s while the step is open; unknown whether it reports TRUE once GGG's login redirects back), a real search with the example item, the folder-browse dialog with a guide open. **Polish pass + motion / look pass (Dec 4 2026, same checks, previewed in Chrome at 460×600 and 760×600, 100% / 150%; the glide sampled: box, frame and cut-out move together in ~0.42 s; first price check → next step 0.36 s):** also unverified in the app: the glide's smoothness in WebView2 over the game, the transparency choice's preview over the real game (`setGuideTransparencyPreview`), the pin choice registering / releasing the close hotkey mid-guide, and the text-size / transparency choices staying in step with Settings → Display (re-read on every step change). **Phase 2 (Dec 4 2026): the Trading, Currency & market and Maps guides are built but untested in the app** (see "Guided Tours"). Checked with `tsc`, a Vite transform of every changed module, `npm run check:guides` (63 anchors) and a run of each guide in Chrome against a mock layout carrying the same `data-guide` ids, simulating the user's actions (every step found its element; PoE1 / PoE2 counts for Maps). Unverified: that every anchor is visible in the real views at the moment its step opens (e.g. `trade.listing` needs the filter definitions loaded, `currency.signal` the price table, `tablets.*` the PoE2 tablet list), the Currency / Mods views following `requestCurrencyTab` / `requestModsSection`, and the guide events firing from the real controls.
- **Design tokens migration (Dec 4 2026, user's decision: Classic dropped, no legacy option; see "Design Tokens (Modern design)")**: DONE: the window frame and the Trade view (tabs, item header, filters, modifiers, results in all three layouts, Compare, unique price card); shared pieces follow (mod rows in Mods, result cards in Live, switches, scrollbars). Checked in Chrome with mocked commands in both themes: the contrast audit finds nothing under 4.5:1 in any view except existing misses (the Pseudo / prefix "P" / T3+ game badges, dark; Currency's "by value" switch, dark, 4.2:1: accent fill + cream text). **Untested in the app.** **Live view migrated too (Dec 4 2026):** search cards, alert settings, status dots / text on the new status tokens, the feed (Trade result cards; Compact zebra), and the shared view header / title / buttons / empty state (`searches-view__*`, so Saved's header and buttons are already new: the primary button is the gold fill); audit clean in both themes (checked with mocked live searches in each state and a feed). **Saved view migrated (Dec 4 2026):** rows as cards (editing = gold outline), group headers as section labels with a gold count pill, drag & drop targets in the accent, the PoE2 / Both games filter as a pill switch, and "Move to…" sized and outlined like the row's buttons (it was a 26 px field among 22 px buttons). Search names stay in Fontin (they're item names, like the Live view's). Audit clean in both themes. **Currency view migrated (Dec 4 2026):** Prices / Alerts / Portfolio as the same tab bar as Trade (raised selection, fading rules); the price table a card with opaque uppercase column heads and `--zebra` rows; switches (chart range, denomination, segmented choices, "by value / by count") as pills with a gold selected state; market buttons one outline, the primary the gold fill, toggled gold soft; panel / modal / section headings the new title and label styles; modals on `--scrim` with an opaque panel; menus and the icon tooltip opaque (`--surface-solid`; the tooltip keeps Fontin for in-game text, its name in `--poe-rarity-currency`); rise / fall / buy / profit / loss / errors and flip liquidity on the status tokens (the sell signal keeps its orange: not "bad"). Audit clean in both themes (Prices with a selected item, Alerts, Portfolio, the alert dialog); fixed on the way: Currency's "by value" switch (4.2:1 in dark) and a red fall % on a buy-signal row (4.47:1). New tokens: `--scrim`, `--zebra`. Not seen in the preview: the icon tooltip (needs item descriptions), the chart with real history. **Mods view migrated (Dec 4 2026):** the header a card, the list heading the uppercase label, Good / Warning / Dangerous chips as pills whose active state is the rows' own highlight (`--poe-tier-good / -warning / -dangerous` + `-bg`), the stash-search mode and Waystones / Tablets switches as pills, the search text a field, **Copy the gold primary**, "not filtered" warnings on the status tokens. Audit clean in both themes, both sections, chips on and off. **Fixed on the way: the tablet type badges in Agora Light were 1.1-1.6:1** (their colour is `rgb(var(--tablet-rgb))`, which the light derivation can't see through; it never mapped them): light shades per type in components.css (>= 4.8:1 on their own tint). **Settings migrated (Dec 4 2026):** the section tabs are the shared tab component (they still had the coloured underline), the title the view title, group titles the uppercase label (no frieze), rows on panel cards, segmented choices and buttons as everywhere (primary gold fill), sliders filled with the accent up to the value with a light knob, theme cards with the selected gold outline (the swatches keep their fixed colours: `migrate-to-tokens.mjs` now skips `/* agora-light: keep */` rules too), status text / alerts on the status tokens, the Updates card and release notes on the new title / label styles. Audit clean in both themes on all five tabs; tabs one height in every state. With it the browser-check banner's button (gold primary) and the Compare star's fill moved to tokens: **`theme-agora.css` now holds no rules, only the legacy `--agora-*` variables** that Help and the guides still read (`--agora-gold-leaf`). **Help migrated (Dec 4 2026):** guide cards flat (Getting Started's "Start here" a gold ring + gold ribbon, no glow; titles the title style; progress bars a gold fill on the switch track), Quick answers' open question gold, the report kinds selectable like the theme cards, success notes / the "sent" mark on the status tokens. Audit clean in both themes. (The guide cards' icons are still emoji, unlike the nav's line icons: a candidate with the guides.) **Stash migrated (Dec 4 2026; PoE1, and the hidden PoE2 listings' classes):** panels and item cards on the standard radii, item names on the game's rarity tokens (Fontin kept), score / "excellent" / polling / errors on the status tokens, Connect the gold primary, Disconnect a danger outline, view-mode and tab buttons as pills; tier badges keep their game colours. Seen in the preview: only the connect panel (both themes, clean); the item list needs a session and stash data. **`apply-token-spec.mjs` now leaves typography.css alone unless the spec sets that selector's font** (it had dropped Fontin from `.stash-item__name`; restored). **Guide overlay migrated (Dec 4 2026; see "Design Tokens"), and with it Classic is gone: `theme-agora.css` and `theme-agora-light.css` are deleted** (nothing read the `--agora-*` variables any more; their light-only washes moved to `tokens.css`). The unused marble / engraving assets were deleted too. **Every literal colour tokenized (Dec 4 2026, user's request): ~430 game / status colours → `--poe-*`, `--hue-*`, status and UI tokens (`color-mix()` for tints / borders / glows), the theme colour objects and the Agora Light PostCSS derivation deleted, `npm run check:colours` added** (see "Agora Light theme"). Checked: the check passes (no literal outside tokens.css; lowest text token 4.54:1 dark / 4.56:1 light), `tsc`, `check:guides`, every referenced variable defined, and the preview audit in both themes over Trade Filters / results, Live, Saved, Currency, Mods, Help, Settings: nothing under 4.5:1, with no exceptions (five pre-existing misses fixed on the way). **Untested in the app;** a few dark shades of one-off chips changed on purpose (unified into the hue palette).
- **Obsidian theme (Dec 4 2026, user's request) ships in 0.10.0 (user's decision, Dec 5 2026) and is untested in the app.** Polished black glass: a neutral, faintly cool near-black (`#0b0b0d`), flat surfaces with hairline edges, no glass blur, bright gold accent and rules (one thin fading gold rule under the title bar: a gradient `--key-hairline`, 1px), warm off-white text (`#e6e2d8`: no cool white, the eye-strain rule), sharp corners (`--radius-scale: 0`, switch tracks 2px), crisp motion (`--motion-scale: 0.75`), Agora's fonts (so no recorded browser checks needed), no canvas glow (`--canvas-light: none`). Game / status / chart / tablet colours fitted by `theme-palette.mjs --ground #1f1f22 --from agora-dark`; unlike Agora Dark, the game's unique orange, corrupted red and red socket are lifted to 4.6:1 (designer's choice). Checked: `check:colours` (lowest 4.75:1), `tsc`, the Rust registry test, the preview's contrast audit in 9 views (nothing under 4.5:1, tier badges included), screenshots of Filters / results / Currency / Settings. Its Settings swatch read close to Agora Dark's (black, gold, cream), so it carries a cool steel band on its black (`--swatch-stripe`, user's request Dec 5 2026).
- **Scholar's Ledger theme (Dec 4 2026, user's request; the first theme made with the theme process) ships in 0.9.0 (user's decision, Dec 4 2026) and is untested in the app.** A trading ledger: cream paper with a faint grain (an SVG `feTurbulence` filter in `--canvas-image`, no image file) and aged edges (its `--canvas-light`), iron-gall ink, an oxblood accent (fills, switches, focus), blue-grey ruled lines and zebra rows, a red double rule under the title bar (a CSS gradient as `--key-hairline`), solid paper instead of glass, near-square corners (`--radius-scale: 0.25`, pills 3px), Palatino for view titles and section labels, motion × 1.15. Game / status / chart / tablet colours fitted by `theme-palette.mjs --ground #dccfb3 --from agora-light`. Checked: `check:colours` (lowest 4.60:1), the two browser checks (recorded in its block), Rust tests, screenshots of Filters / results / Currency / Settings at 460 px and 150%. Unverified: WebView2 over the game (Transparency > 0; the grain's cost while scrolling), native select menus, Palatino where it isn't installed (falls back to Book Antiqua / Georgia), the guide overlay in this theme.
- **Agora Light theme (Dec 4 2026) is untested in the app** (see "Agora Light theme"). Checked: `npm run check:colours` (every text token >= 4.5:1 in both themes; at first the derivation's report), `tsc`, Rust tests (`set_theme` whitelist), and the real app in Chrome with mocked commands (Trade Filters / results in all three detail levels, Currency table + chart, Mods, Saved, Live, Settings, Help, a guide step, hover states), with an automated audit of every visible text element against its composited background: no element under 4.5:1 in light. **After pulling this, restart `npm run tauri dev`:** Vite caches `postcss.config.js` (the light derivation was removed from it). Unverified: the look over the real game (Transparency > 0), WebView2's native select menus (`color-scheme: light`), the Currency chart with real history, the Compare tab, Tablets, Stash (PoE1), 150% text, and the first-show flash (should be none: `applySavedThemeEarly`). Not themed (stay dark): the splash, the desktop toast window, and the Trade Site tab (pathofexile.com itself).
- **Live searches don't survive a restart** (session-only). Offered to the user: restart them automatically at startup.
- **Listing availability (Dec 1 2026) is untested in the app** (see "Listing Availability"). Checked with Rust tests, `tsc`, a Vite transform of every changed module and a node run of the background picker; the API behaviour was verified with direct requests. Unverified: how soon a *sold* listing turns `null` (only unknown ids were tested), the GONE purchase answer, and the background check's rate-limit cost in a busy session.
- **Open source since Dec 6 2026 (user's decision): `Sweigh/Agora` is public, and releases go there from 1.0.0.** Done: README (links, building without Oodle, licences incl. the AGPL of LibGGPK3 / LibDat2 in `Agora.Json.exe`, credits), root `LICENSE` (GPLv3), `oo2core.dll` and `reference/` out of git (kept locally), `LibDat2_old.dll` deleted, issue forms in `.github/`, the app's issue links (`support_service::ISSUES_URL`) and its one updater endpoint on `Sweigh/Agora`, `release.ps1` publishing there, the relay's `wrangler.toml` on `Agora`, the `from-app` label. History rewritten (no personal name, no Oodle / GGG docs / old build binaries) and force-pushed: see "Open-Source History Rewrite" under Fixed Issues. **Oodle and Agora.Json stay (user's decision, Dec 6 2026):** extracting from the game files keeps Agora independent of other projects' data and of their update delays after a patch, and other PoE apps do the same; RePoE was offered as a replacement and declined. Only `oo2core.dll` is out of git. **`Sweigh/Agora-releases` is retired** (user, Dec 6 2026: only the user ever installed from it): copies up to 0.11.2 only know its update address; the user installed 1.0.0 by hand and **deleted the repo on Dec 6 2026** (restorable from GitHub Settings → Repositories → Deleted repositories for 90 days). **The relay was moved (checked Dec 6 2026):** the deployment of 17:15 UTC has `GITHUB_REPO` = `Agora`, and the user's test report became Sweigh/Agora issue #1 by `app/agora-reports` with `bug` + `from-app`. Still a risk: the Fontin fonts' free licence (exljbris) forbids redistribution without permission; Agora's installer has always shipped them and Awakened PoE Trade's public repo carries them too. Asking exljbris for permission is the clean fix.
- **1.0.0 released Dec 6 2026** (user: published; the first release on `Sweigh/Agora`). Open source, updates and reports from `Sweigh/Agora`. Checked: release `v1.0.0` on commit `7514651` (`c15a346` before the co-author lines were removed), the latest link's `latest.json` (version, installer URL answering 200, signature = the `.sig`, notes without encoding damage), the published installer byte-identical to the local build, no user path in the exe, the exe's only GitHub addresses `Sweigh/Agora/issues` and the new update address. **Confirmed by the user:** installed by hand over 0.11.2 and working. Not yet seen: an in-app update from 1.0.0 to a later version (the first real test of the new address).
- **0.11.2 released Dec 6 2026** (user: published). The DPS tooltip breakdown in Compact, and the first build with the home folder remapped out of the exe (checked: no user path in the published exe; the published installer is byte-identical to the local build). Bump `21a91cb`. **Not checked in the app.**
- **0.11.1 released Dec 5 2026** (user: published; `latest.json` pub_date 2026-12-06 01:34 UTC). Bug fixes: hiding on a click in the game (see "Hiding on a click in the game" under Transparency), a price check brings a minimized Agora back (see "Pinned Window"), identical searches paced (30 s when started on purpose, 1 / 2 / 4 / 5 min from the quick check hotkey; see "Repeated Quick Check Hit GGG's Unpublished Fetch Limit"), Compact's one-stat layout (fact widths, stats want, the measured switch to stacked, the "+N" room only when folded), "Sort by +N more" beside the detail switch, the "Cheapest first" reset, the Transparency note in Settings. Commit `799eb10`, bump `2332601`; notes `publishelease-notes-0.11.1.md`. `latest.json` checked on the tagged URL and the "latest" link (both already 0.11.1): notes intact, installer URL answers 200 (11.8 MB), signature identical to the `.sig` asset. **No in-app check of these fixes was reported before the release.**
- **0.11.0 released Dec 5 2026** (user: published; `latest.json` pub_date 2026-12-06 00:29 UTC). The results layout (Compact stats first, source letters, the DPS / defences column, the beaten symbol, fitted columns), the expanded listing (item art with sockets, every property, best tier first, hybrids grouped), Detailed as full cards with a Sort by bar, Compare (locked items, header bands, the tab's glow), Settings → Search → Uniques (Filter Every Roll, Roll Tolerance), a fresh search on a repeated quick check and the fetch safeguards, lore / descriptions behind an "i", lineage gems and other exchange items to the Currency view, the currency table's shrinking columns, map mods coloured only by marks. Bump commit `b063c9f`; notes `publishelease-notes-0.11.0.md`. `latest.json` checked on the tagged URL and the "latest" link (both already 0.11.0): no encoding damage (… and → intact), installer URL v0.11.0 answers 200 (11.8 MB), signature identical to the `.sig` asset. **No in-app check of the 0.11.0 features was reported before the release.**
- **0.10.0 released Dec 5 2026** (user: published; `latest.json` pub_date 2026-12-05 20:18 UTC). The quick map check at the cursor, quick checks on the plain keys (new installs), the trade filter / summary / item art work, PoE1 currency discovery and stack value, the PoE1 stash rework, the guides audit + Stash guide, Obsidian. Bump commit `39e5b9d`; notes `publish\release-notes-0.10.0.md`. `latest.json` checked on the tagged URL and the "latest" link (both already 0.10.0): no encoding damage (✕ and → intact), installer URL v0.10.0 answers 200 (11.8 MB), signature present and identical to the `.sig` asset. **No in-app check of the 0.10.0 features was reported before the release** (now in users' hands: the quick map popup over the game, focus after clicking it, the stash with the Trade Site login, the new guide steps).
elease-notes-0.10.0.md`): the quick map check, quick checks on the plain keys (new installs), the trade filter / summary / item art work, PoE1 currency discovery and stack value, the PoE1 stash rework, the guides audit + Stash guide, Obsidian. **No in-app check of the 0.10.0 features was reported before the release.**
- **0.9.0 released Dec 4 2026** (user: published; `latest.json` pub_date 2026-12-05 03:53 UTC). The design-token look (Classic dropped), themes **Agora Dark**, **Agora Light** and **Scholar's Ledger** (Settings → Display → Theme, cross-fade), the contrast fixes and light-theme native controls. Commits: `fa8edb4` (the work), bump `e1b8bde`, `0b88790` (Ledger ships). Notes: `publish\release-notes-0.9.0.md`. `latest.json` checked on the tagged URL and the "latest" link (both already 0.9.0): no encoding damage (→ intact), installer URL v0.9.0 answers 200, signature present. **No in-app check was reported before the release**, so the whole look and the three themes are now in users' hands untested in WebView2: watch for reports, above all over the game with Transparency on, Scholar's Ledger's grain while scrolling, the theme cross-fade, the canvas glow, and native dropdowns in the light themes.
- **0.8.0 released Dec 4 2026** (user: published; `latest.json` pub_date 2026-12-04 23:42 UTC). Guided tours: Getting Started (auto-start on a fresh install or with no game folder, one-time toast for existing users), Trading, Currency & market, Maps; Help → Guides. Bump commit `7dea0eb` pushed before the release (guides: `8f21c06`, `7cecdd1`). `latest.json` checked on the tagged URL and the "latest" link (both already 0.8.0): no encoding damage (→ intact), installer URL v0.8.0 answers 200, signature present. **Confirmed by the user (Dec 4 2026):** the in-app update 0.7.2 → 0.8.0 installed, and the "New in Agora: guided tours" toast showed at the next start (existing user). **Released without an in-app check of** (now in users' hands, watch for reports): clicking that toast (→ Help → Guides), a real fresh install / the auto-start, the login step's detection, and the Currency and Maps guides end to end (checked only against a mock layout). The user ran parts of Trading (up to the Save step) and Currency (the price table step) in `tauri dev` and reported the issues fixed before the release; **the fixes themselves weren't re-checked in the app**: the docking glide on the Trade Site step, the Save form framing, and the point-at-a-line hint / demonstration.
- **0.7.2 released Dec 4 2026** (user: published; `latest.json` pub_date 2026-12-04 16:20 UTC). Help page with in-app bug reports (relay `agora-reports.poeagora.workers.dev`, GitHub App, issues on Agora-releases; see "Help: Report a Problem"), implicit + explicit columns for one stat (Astramentis), the Diag DOM button removed. Bump commit `85acf78` pushed before the release. `latest.json` checked: no encoding damage, installer URL v0.7.2, and the "latest" link already served 0.7.2. **Confirmed before release:** Send report from `tauri dev` and via curl. **Not yet checked in the app:** Help → See open reports and Open logs folder, the Astramentis columns, and a report sent from an installed copy (release build: the relay address is compiled in).
- **0.7.1 released Dec 3 2026** (user: published; `latest.json` pub_date 2026-12-04 04:32 UTC). Currency view fixes: Verisium prices (`POE2_EXCHANGE_TYPES`), unpriced items joining their siblings' category, Waystones no longer listed, the price cache re-merged on load, "No poe.ninja data" rows. Bump commit `5b520e9` pushed before the release. Notes in `latest.json` checked: no encoding damage, installer URL v0.7.1. **The first release attempt didn't publish** (no v0.7.1 on GitHub and no 0.7.1 build in the publish folder; the user re-ran `release.ps1`). **The "latest" download link served 0.7.0's `latest.json` for a few minutes after publishing** (GitHub's cache; the release's own `download/v0.7.1/latest.json` was right at once): check the tagged URL, not the latest link, right after a release. **Not yet checked in the installed app:** the Currency category list and the "No poe.ninja data" rows (the user saw the cache problem in `tauri dev` before the re-merge fix).
- **0.7.0 released Dec 3 2026** (user: published; `latest.json` pub_date 2026-12-04 04:08 UTC). Quick Price Check + price summary (with poe.ninja for uniques), Settings → Search → Mods, the detail level switch (Trade and Live), the three-column result cards, value sources, unique roll columns, the Desecrated / PoE2 Crafted switches and Search Desecrated as Desecrated, window resizing from every edge, Find Agora / Move Agora to This Screen, solid until you click elsewhere, and the fixes (yes/no stats, first-show white window, superseded searches, API tooltip). Bump commit `eff6fc0` pushed before the release. Notes in `latest.json` checked: no encoding damage. **Released without an in-app check** (now in users' hands, watch for reports): the Search → Mods settings, the Desecrated badge + switch + setting, the PoE2 Crafted switch, and the quick check's injected Shift release (the user ran quick checks during development; not confirmed from the logs).
- **0.6.0 released Dec 3 2026** (user: published, live). Tablets, Transparency, search defaults, the Settings polish pass and the eye-strain / font passes. Its notes in `latest.json` have no encoding damage (checked). The bump commit `3d271bc` reached the source repo later, with the next push (Dec 3 2026). The untested items above and below (Transparency, collapse by seller, tablets) are now in users' hands: watch for reports.
- **0.5.0 released Dec 1 2026** (user: published and auto-updated from 0.4.0 without issues; the Start with Windows toggle turned on fine in the installed app). Confirmed since: the desktop notification while Agora is hidden (a live search, Dec 3 2026), Purchase Now from the Live feed (Dec 3 2026). Still unchecked: the quiet start itself after signing in (tray only, no splash), clicking a **price-alert** notification (→ the currency), and an alert for the game not on screen. The PoE1 price cache file now exists (fix confirmed).
- **Market follow-ups (Dec 1 2026): the user found the Currency view extras good in the app** (Dec 3 2026): volume bars on the chart, the "What changed" summary, snooze / quiet hours / ±% presets, the right-click row menu, the CSV export.
- **On hold (user, Dec 1 2026: no server to run it yet): GGG's official Currency Exchange API** (`GET /currency-exchange[/<realm>][/<id>]`, scope `service:cxapi`; hourly digests per currency pair with lowest/highest ratio, stock and volume, PoE1 PC / xbox / sony / poe2). Real spreads, which poe.ninja's daily averages lack. **Desktop apps can't use it:** public OAuth clients "cannot use any service:* scopes" (reference/ Authorization doc), so Agora would need its own server registered with GGG as a confidential client that fetches and serves the data. Needs the user's call on hosting and registration.
- **Market tools (Dec 1 2026) are untested in the app** (see "Market Tools"). Checked with `tsc`, a Vite transform of every module, Rust tests, and a node run of the pure logic (portfolio maths, the alert state machine, alert conditions, signals on the real PoE2 price cache). **Confirmed by the user (Dec 1 2026):** a PoE2 "at or above" alert fired with its sound, was logged under Recent alerts, and the "Once" alert switched itself off. The in-app toast showed too. Still unchecked: the desktop notification while hidden and its click → the currency, an alert for the game not on screen, the modals and dropdowns at 150% text scale, the comparison chart's "Today" range, and the PoE1 stash-tab valuation (needs a POESESSID).
- **Price history redesign (Dec 1 2026) needs a few days of real use** (see "Price History"). The v1 file was migrated live (the running `tauri dev` restarted on the Rust change): 10.7 MB → 4.2 MB in `PriceHistory\`, every point kept. Unverified so far: the thinning tiers on real data (needs points older than 3 days), PoE2 daily history in the chart (30d / All should now cover the whole league), and drill-down into a day older than 14 days ("Only the day's closing price is kept").
- **Currency view readability pass (Dec 1 2026):** the table layout (sizes, Divine column, 7d %) was confirmed in the app by the user (PoE2, full width). Still unchecked (see "Currency View: Sizing, Descriptions, Divine Values"): column widths at 100% / 150% text scale and in a narrow window (sparklines hide under 760 px), tooltip placement near the window edges, the PoE2 chart's 7d/14d ranges (now drawn from hourly snapshots), and the first-ever description download (~5 MB from RePoE, PoE2).
- **Result cards redesign (Dec 1 2026) needs real-world testing** (see "Result Cards"). Checked with unit tests and a layout preview of real listings, not yet against live searches. Watch: header labels for unusual stats, roll ranges on PoE1 items (the `extended.mods` path is tested only with a synthetic item), and a stat that comes from both an augment and an explicit roll. Also untested in the app: column sorting (keys verified with direct API requests only).
- **Unique prices and the faster currency check (Dec 1 2026, shipped in 0.4.0):** the user confirmed both feel faster in the app. Still unchecked in real use: variant picks on PoE1 uniques with many variants, and the unidentified-unique list (see "Unique Prices from poe.ninja").
- `src/assets/logo.svg` is the SolidJS template logo, unused. It can be deleted. `src/styles/index.css` is not loaded (see the Agora theme notes).

(Data file auto-update was done Nov 30 2026: see "Game Data Extraction Silently Failed After Patches".)

**Backlog:** Price alerts to the phone via a Discord webhook (user's own webhook; sends only the currency name and price; Dec 1 2026). PoE2 stash analytics (see "PoE2 Stash View" — blocked by an undocumented trade API limit). **Character / build tracking** (Dec 2 2026; scope too large for now, revisit when direct API access is possible): track characters, gear value, gaps (resists, low-tier mods), weighted upgrade searches per slot, history between snapshots. Data sources found:
  - **PoE1:** `character-window/get-characters`, `get-items`, `get-passive-skills` with the stored POESESSID (undocumented, long stable; not yet tested from Agora).
  - **PoE2:** no reliable automated source. The `character-window` endpoints are PoE1 only. The official OAuth API (`GET /character/poe2/<name>`, scope `account:characters`, allowed for public clients) needs a registered client, and **GGG wasn't accepting OAuth applications** (Dec 2 2026). The website loads a character through `pathofexile2.com/internal-api/my-account/character/<id>?realm=poe2`; the same request made from the logged-in page returned **401** (the page sends something besides the cookie). Don't copy that credential; if ever used, let a hidden webview load the page and read the page's own response (like the Purchase request logging).
  - **Path of Building codes** (user pastes; base64 + zlib XML, decodable offline) work for both games: items, tree, skills, probably PoB's computed stats (unverified).
  - Real DPS / EHP upgrade deltas need PoB's calculation engine (headless Lua); not worth reimplementing.

## Agora.Json Data Generation Tool

The Tauri app bundles a pre-compiled `Agora.Json.exe` in `src-tauri/resources/tools/` for generating game data files (Mods, Bases, Words, etc.) from PoE's `.datc64` game files.

**Source code:** `tools/Agora.Json/` (depends on `tools/Agora.Library/`)

**Build:** `cd tools && dotnet publish Agora.Json/Agora.Json.csproj -c Release -r win-x64`. It is a NativeAOT single-file build, and the native link step needs `vswhere.exe` on PATH. Without it the build fails with "'vswhere.exe' is not recognized" / link.exe exit 123. Fix in PowerShell: `$env:PATH = "C:\Program Files (x86)\Microsoft Visual Studio\Installer;$env:PATH"`.

**Install:** replace `src-tauri/resources/tools/` with the contents of `tools/Agora.Json/bin/Release/net9.0/win-x64/publish/`: `Agora.Json.exe`, `DatDefinitions.json`, `DatDefinitions2.json`, `e_sqlite3.dll`, `oo2core.dll`. No other DLLs are needed. **Always reinstall after changing the C# source.** The bundled exe was a Mar 2 build that lacked the Mar 3–8 source changes (StatTiers.json, tier validation) until Nov 30 2026.

**Arguments:** `--silent --output <dir> --ggpk <Content.ggpk | Bundles2/_.index.bin> [--poe2] [--definitions <LibDat2 defs json>]`. Exit codes: 0 = ok; 1 = error; **2 = a required table (baseitemtypes/mods) could not be read**, which means the definitions are out of date. The NativeAOT build prints LibDat2 errors as `[<unknown> error] mods.datc64 : Actual record length …`.

**Table definitions are NOT maintained by hand any more:** `dat_schema_service` generates them from the community schema (see "Game Data Extraction Silently Failed After Patches" under Fixed Issues). The bundled `DatDefinitions*.json` are only the offline fallback. They are known stale and make PoE1 exit 2.

---

## Data Storage Architecture

### AppData Structure (`%APPDATA%\Agora\`)
All user-specific and downloaded data is stored in AppData. **Exception:** the POESESSID is in Windows Credential Manager (`Agora/POESESSID`), never in these files.

```
%APPDATA%\Agora\
├── AgoraTauri.json      (Tauri app settings)
├── api_trade_log.txt    (API debug log)
├── league_debug.txt     (League loading debug log)
├── Market.json          (price alerts, alert log, watchlists, trade ledger; user data: atomic writes, .bak on corrupt)
├── RateLimitState.json  (rate limiter state, restored at startup so limits survive restarts)
├── SavedSearches.json   (saved trade searches as GGG query JSON; user data: atomic writes, .bak on corrupt)
├── purchase_log.txt     (purchase path diagnostics)
├── live_search_log.txt  (live search connects, drops, reasons)
├── Sounds\             (the user's own live-search alert sounds, copied in on import)
├── PriceHistory\<league>_<poe1|poe2>.json (local price snapshots, compact; thinned with age, kept 150 days; replaced HourlyPriceHistory.json)
├── (Data\ItemDescriptions_poe{1,2}.json: in-game currency descriptions from RePoE, re-checked daily with conditional requests)
├── (Data\UniquePrices_<league>_poe{1,2}.json: poe.ninja unique prices, refreshed in the background when > 1 h old)
├── rate_limit_log.txt   (full details of every 429 response: searches, fetches, scans; since Dec 1 2026 also price-check searches and result fetches, which weren't logged before)
└── Data\
    ├── FiltersTwo.json   (API downloaded - refreshed on startup)
    ├── LeaguesTwo.json   (API downloaded - refreshed on startup)
    ├── CurrencyTwo.json  (API downloaded - refreshed on startup)
    ├── BasesTwo.json     (Generated by Agora.Json.exe)
    ├── ModsTwo.json      (Generated by Agora.Json.exe; + ModTiers/StatTiers/EldritchTiers*.json)
    ├── WordsTwo.json     (Generated by Agora.Json.exe)
    ├── GameDataFingerprint[Two].json  (game files + extractor + definitions hash of the last successful extraction)
    ├── GameDataFailed[Two].json       (last failed extraction: not retried for 6 h unless something changed)
    └── DatSchema\
        ├── schema.min.json             (poe-tool-dev/dat-schema, refreshed when > 1 h old before an extraction)
        └── DatDefinitions_poe{1,2}.json (LibDat2 definitions generated from it, passed via --definitions)
```

---

# Tauri Version (Rust + SolidJS)

## Architecture

- **Frontend:** SolidJS + TypeScript + TailwindCSS (`src/`)
- **Backend:** Rust + Tauri v2 (`src-tauri/`)
- **Release build:** `.\scripts\release.ps1 -Notes "..." [-Publish]`, run by the user (it needs the updater signing key password). Output: `src-tauri/target/release/agoratauri.exe` + signed NSIS installer. Plain `npm run tauri build` fails without the key because `createUpdaterArtifacts` is on. See "In-App Updater".

## Styling Guidelines

**All visual styling must use CSS/HTML** - not Win32 API or other native APIs.

**Rationale:**
- CSS provides full customizability and is more nimble/modern
- Separates visual styling from native window behavior
- Easier to maintain and extend
- Matches web development best practices

**CSS Variables for Dynamic Styling:**
- `--text-scale` (0.8-1.5, Settings → Display → Text Size, config `text_scale` in percent): every font size is multiplied by it. **New CSS font sizes must be `var(--font-size-*)` or `calc(Npx * var(--text-scale))`**, never a bare `px`/`rem`. Tailwind `text-xs`/`text-sm`/… follow it via the `--text-*` overrides in `variables.css`. Never scale `em` sizes (they would scale twice).
- `--ui-opacity` (0.1-1.0, Settings → Display → **Transparency**, config `ui_transparency` in percent 0-90, 0 = solid; `utils/transparency.ts`). **The slider works like PoE's map transparency** (user's request, Dec 2 2026): the bar is full when solid, sliding left makes Agora more transparent, 1% steps; its value is the opacity (`100 - ui_transparency`): one CSS `opacity` on `<body>` (`base.css`), so panels, text, icons, images, charts, tooltips and toasts fade together and the game shows through (html/body stay transparent; the window is `transparent` with `#00000000`). Not affected: the Trade Site tab (a native webview above the page). **Replaced the Background Opacity / Text Opacity sliders (Dec 2 2026):** those only reached colours written with the variables below, so hard-coded colours, images and canvases stayed solid; the old config keys (`opacity`, `background_opacity`, `text_opacity`) are ignored and dropped on save, and every user starts solid.
  - **"Solid while the mouse is over Agora"** (config `ui_solid_on_hover`, default on; commands `get_/set_ui_solid_on_hover`): opacity 1 while the cursor is inside the window, fading back (150 ms, off with reduced motion) when it leaves. Hover comes from the Rust mouse tracker (`overlay/mouse_tracker.rs`, polls `GetCursorPos` vs `GetWindowRect` every 16 ms, emits `click-through-changed`, false = inside), **not** from browser `mouseenter`/`mouseleave`: the window is click-through while the cursor is outside, so the page never sees it leave. A maximized window covers the screen, so it stays solid.
  - **"Solid until you click elsewhere"** (config `ui_solid_on_show`, default on; commands `get_/set_ui_solid_on_show`; Dec 3 2026, user's request): when Agora shows something (`item-copied` = price / map check, `open-settings`, `open-live`, `open-currency` = a clicked alert), `holdSolid()` keeps it solid wherever the mouse is, until the next mouse press **outside** the window; then it hides / fades as usual. The click comes from the mouse tracker (any button, physical, a new press only), reported as `clicked-outside` **only while `watch_outside_clicks(true)` is on** (`mouse_tracker::WATCH_OUTSIDE_CLICKS`, set by the page while a hold is active), so ordinary game clicks send nothing. No hold at Transparency 0. A hold left over after Escape hides Agora ends at the next click in the game. **Hiding on a click in the game (fixed Dec 5 2026, user report: an unpinned, see-through Agora stayed over the game after a click there):** "Hide When You Click the Game" only listened for the window losing the focus, but a price check shows Agora **without** the focus (PoE keeps the keyboard), so unless the user had clicked into Agora there was no blur and it never hid (at any Transparency; a see-through window just makes it obvious). Now the mouse tracker also reports `clicked-outside` for a new press outside while Agora is visible and another process's window is in front (`pressed_beside_visible_agora`: not when an Agora window or dialog is in front, where the blur applies, nor on the quick map check's popup), and the page hides Agora with the blur's rules (the setting, pinned, a guide). **Untested in the app.** **Prevention:** a window shown without activation never gets a blur: "hide when the user clicks elsewhere" needs the click itself.
  - **No window shadow** (`"shadow": false` on the main window, Dec 3 2026): Windows draws an undecorated window's drop shadow outside the page, so `--ui-opacity` can't fade it, and a dark halo stayed around a transparent Agora (user's screenshot). **Resizing:** the shadow's invisible frame was what resized the window from the left, right and bottom; without it only the top worked (our own handles). Tauri's replacement (`tauri-runtime-wry` `undecorated_resizing`: a child window with an edge-only region above the webview) didn't respond in Agora (reason unknown; possibly the layered / click-through styles). So the page has **its own handles on all 8 edges and corners** (`RESIZE_HANDLES` in `AppRefactored.tsx`, `.resize-handle--<edge>` in `layout.css`: 5 px edges, 12 px corners, hidden while maximized). **They don't use `startResizeDragging`:** Windows' sizing loop it starts (a posted `WM_NCLBUTTONDOWN`) only worked from the top edge here; the other edges showed the cursor and did nothing (user, Dec 3 2026). Instead `start_window_resize(edge)` follows the cursor itself (`win32::follow_resize`: polls `GetCursorPos` every 8 ms, `SetWindowPos`, stops when the primary button is released (`GetAsyncKeyState`, `SM_SWAPBUTTON` aware) or after 2 min; minimum 400 logical px = the config's min size) and emits `window-resize-ended` (until then the page keeps the resize cursor via `html[data-resizing]` and **stays solid**, `setResizing` in `utils/transparency.ts`: a fast drag left the cursor just outside the window between steps, so "solid on hover" flickered). Tauri's strip is destroyed at startup and before each resize (`win32::remove_tauri_resize_strip`, class `TAURI_DRAG_RESIZE_BORDERS`), so nothing sits over the handles. The saved position / size (outer rect) loses the shadow's invisible insets, so the window may sit a few pixels off once.
  - **Find Agora** (Dec 3 2026, user's request: a very transparent window in an odd spot is hard to find): `revealWindow` (`utils/transparency.ts`) makes the window solid at once with a pulsing gold frame (`html.agora-reveal .app-shell::after`, `base.css`) for 1.6 s, then fades back over 0.7 s. Triggers: the **first show of the session** (only while Transparency is above 0) and the **tray**: left-click on the icon, **Find Agora**, and **Move Agora to This Screen** (`move_main_window_to_cursor_screen`: centred on the monitor under the mouse, i.e. where the tray was clicked; restored if maximized, shrunk to fit the work area). The backend holds the request (`WINDOW_REVEAL`, `take_window_reveal`, event `reveal-window`), so one sent before the page's listener existed isn't lost.
  - **Preview exception** (the bar and its scale only, not the label row, so reading the label's "i" doesn't fade Agora): while the Transparency slider is pointed at, dragged or keyboard-focused (`:focus-visible`), the real transparency shows (`setTransparencyPreview`), otherwise the mouse over the slider would keep Agora solid and the slider would seem to do nothing.
- `--opacity-background` / `--opacity-text`: **legacy, always 1.** ~370 colour rules still read them; never set them from code again. To fade the UI, use `--ui-opacity`.
- Update via: `document.documentElement.style.setProperty('--variable-name', value)`

**Accessibility rules (WCAG 2.1 AA, Nov 30 2026 pass):**
- **Text contrast ≥ 4.5:1** on every surface (`--color-bg-dark` … `--color-bg-active`). The dimmest allowed grey text is `--color-text-muted` **#8f8f8f** (rgba 143,143,143). Never use darker greys for text, including placeholders. Check with the WCAG formula before adding a colour.
- **Orange text** uses `--color-accent-text` (#d4843f) or Tailwind `text-poe-accent-text`. `--color-accent` (#af6025) is for fills and borders only, since it is 3.1–4.2:1 as text. PoE's own colours (rarities, corrupted) stay as in-game for recognisability.
- **Form control outlines** use `--color-border-input` (#666, 3:1).
- **Smallest font size is 10px** (× `--text-scale`), and only for tags, uppercase labels and badges (PSEUDO, NO LONGER LISTED, column header labels, the Σ mark). **Text people read is at least 11px** (`--font-size-sm`): status and error messages, meta lines (age, league, "checked …"), roll ranges, slider values, button labels, the stash regex. Main content (mod lines, result names and values, rows) is 13px (`--font-size-base`). Pass of Dec 2 2026: Live / Mods / Trade / Saved had 12–61% of their font rules at 10px, including the Live searches' error messages; the Currency view already followed this.
- **Don't fade readable content with `opacity`.** Off/unchecked/"Any" options must stay readable: show state with border/colour plus the checkbox, not opacity. Opacity ≤ 0.5 is only for genuinely disabled controls. (Dec 2 2026: an off Filters-tab section was faded to 50%; it now shows a dashed edge, muted labels and a "Section off" note. "Not searchable" mod rows were faded to 60%; now muted italic text, with only the disabled toggle dimmed.)
- **Don't cap text that people need at a fixed width when there's room** (the stash regex was cut at 200 px in any window; it now takes the free space and the filter row wraps). Result cards' price column is 124 px × text scale so ↻ + "Purchase Now" fit at 11 px; the column header uses the same variable.
- **Keyboard:** anything clickable that isn't a `<button>`/`<input>` gets `{...pressable(handler)}` from `src/utils/a11y.ts` (role, tab stop, Enter/Space). Icon-only buttons need `aria-label` (or `title`); selects/inputs without a visible `<label>` need `aria-label`.
- **Focus:** the global `:focus-visible` ring is `--color-accent-bright`. Never add `outline: none` without a visible replacement (e.g. accent border on focus).
- **Motion:** `prefers-reduced-motion` disables animations and transitions globally (`base.css`).
- **Font roles** (`src/styles/typography.css`, Dec 2 2026, approved from a before/after render). Before this the app mixed them (mod lines in Fontin in the price check but Segoe in result details and Compare; headings in three styles; numbers in monospace in some views):
  - **Fontin** (`--font-family-poe`): game text. Item names (14 px on cards / Compare), base types, mod and stat lines, currency names.
  - **Fontin SmallCaps**: headings. Section labels, tabs, column headers, the price-checked item's name (like an in-game tooltip header). Small caps get +2 px (`text-transform: none`, weight 400).
  - **Segoe UI** (default): controls, meta, helper text, badges and **every number**, with `font-variant-numeric: tabular-nums` where numbers line up (no Fontin figures: small and hard to scan at 11–13 px; roll ranges and "2 of 3" inside Fontin areas are set back to Segoe).
  - **Monospace**: only typed / pasted text: the stash search, `kbd`, the hotkey field.
  - A new role assignment goes in `typography.css` (imported after the component sheets, before the theme), not scattered in component rules.
- **Tooltips are instant and in the in-game style** (Dec 2 2026; the user: "just like when we hover on in-game items"). A native `title` waits ~0.5–1 s, which read as "no tooltip".
  - **Plain text:** put `data-tip="…"` on the element (line breaks kept). `components/TooltipLayer.tsx`, mounted once in `AppRefactored`, shows it at once on hover / keyboard focus, below the element (flipped / clamped at the window edges), sets `aria-describedby` while shown, and hides it on leave, scroll, Escape or a click. Truncated text: add `data-tip-overflow` (shows only when the text is actually cut off).
  - **Structured details next to an item:** `components/InfoTip.tsx` (an SVG "i" in a circle, sections with titles / lists, red when a section is a warning). Put it right after the text it explains (`mod-row__text--fit`); never as tags that shift aligned columns, never in a warning block away from the item.
  - **Settings explanations are InfoTips too** (Dec 2 2026, user's request): `components/settings/SettingHelp.tsx`. `SettingLabel` (name + "i" with the description; `for` = the control's id) replaces the muted line under each setting, and `SectionTitle` (heading + "i") holds what were the section intros and "About …" boxes (removed, with their CSS). Visible text left in Settings: values, slider end labels, status / error messages and the theme cards' own descriptions (they tell the choices apart). New settings: use these, not a description line. **No title in a tip that only repeats the label beside it** (user feedback: the setting's name sits right next to the icon); `InfoSection.title` is optional, and a title is only for a sub-heading the UI doesn't already show ("About hotkeys").
  - **Keep a native `title` for:** "click to …" hints on whole rows (an instant pop-up on every row crossed is noise); **controls that can be `disabled`** (Chromium sends no mouse events to a disabled button, so the layer never sees the hover); `<option>`; a `title` prop passed to a component. 143 `title`s were converted; ~20 stay native for these reasons.
  - **`data-tip` is not an accessible name:** icon-only buttons need an `aria-label` too.

**Classic theme ("The Stoa at Night", Dec 1–4 2026): REMOVED Dec 4 2026** (user's decision; replaced by the token design below, no legacy option). `theme-agora.css` and `theme-agora-light.css` are deleted; every view's rules now live in the base sheets on tokens. What stays true from it:
- **The app imports each stylesheet directly in `AppRefactored.tsx`; `styles/index.css` is NOT loaded.** A new stylesheet only takes effect once it's imported there.
- **Only public-domain or CC0 art, recorded in `src/assets/agora/CREDITS.md`.** For a public domain scan, check the Commons licence field ("No restrictions" / "Public domain") and that the work is 1929 or older. The art left: `frieze-key@2x.png` / `frieze-key-ink@2x.png` (the key hairline under the title bar, Speltz 1910; built by `tools/theme-assets/build_assets.py` (+ `engrave.py`) and `build_light_assets.py`, both trimmed to just this), `hourglass@2x.png` (the brand mark beside "AGORA") and `logo-medallion@2x.png` (the Settings nav icon; `build_logo_assets.py`). **Deleted Dec 4 2026 (user's request), unused since the token design:** the marble (`stone.jpg`, `stone-light.jpg`), `granite-grain.webp`, the egg-and-dart, palmettes and upright key band (dark and ink versions); git history has them and the builder sections that made them.
- **Lessons from the user's feedback on it:** real art over code-drawn shapes; texture only where it's subtle; data never sits on a busy background (panels); the nav must read as a nav bar; a nav item state that stacks backgrounds must repeat every layer (a divider rule once outranked the active state on every item but the first).
- **Calm reading surface (eye-strain pass, Dec 2 2026)**, still the rules for every colour: the user found the Trade tab tiring next to the in-game Market (measured: 9 px-tall labels vs. 17 px in game, 6:1 labels beside 15:1 cool white values, 8 vivid hues vs. 1, a busy background, three always-on pulses).
  - **One warm parchment tone:** primary text #ded5be (`--color-text-primary` in `agora-dark.ts`, `--text-1`); **no pure / cool white text on dark surfaces** (white only on coloured fills); **no neutral greys lighter than the muted #8f8f8f for text: use the parchment hue** (cool greys were converted at the same luminance, so contrast was unchanged).
  - **No always-on motion or glow on text. Glow behind text blurs it; don't add one.** Glows that show only while dragging a slider are fine.
  - Colours that carry meaning (rarity, tiers, tier highlights, desecrated / fractured, errors) keep their colour; accents stay quiet.
  - On elements whose state sets a background colour (`.mod-row` tiers / disabled), decoration must never set a background colour, or the tier highlight is lost.

**Agora Light theme (Dec 4 2026, user's request):** warm daylight, not bright: cream surfaces, sepia ink, the gold / bronze accent kept. (First built as "The Stoa at Noon" over the Classic look.) Settings → Display → Theme (cards; config `theme` in `AgoraTauri.json`, commands `get_theme` / `set_theme`, whitelist `config_service::THEMES`, default not written). **Every colour of both themes is a token in `src/styles/tokens.css`** (see "Design Tokens"); applying a theme only sets `data-theme` on `<html>` (`themes/index.ts` `applyThemeById`).
- **Light values:** OKLCH picks at hue ~82; no surface above L 0.95 (comfortable for hours); primary ink #35291b (not black: no glare); game colours keep the dark theme's hue at the lightest shade reaching >= 4.6:1 on the darkest light surface (#e0d3bb), so rare is a dark gold, magic still blue.
- **History (Dec 4 2026):** the light theme was first DERIVED at build time by a PostCSS plugin (`scripts/postcss-agora-light.mjs`: a light twin of every rule with a colour, mapped by role in OKLCH), with the named colours set inline on `<html>` from `src/themes/agora-dark.ts` / `agora-light.ts`. Once every literal colour was tokenized (user's request, the same day), the plugin and both theme colour objects were deleted: `tokens.css` is the only place a colour is themed. **The tokenization changed a few dark-theme shades on purpose:** one-off chip / badge / tag colours that were close were unified into a small hue palette (`--hue-*`, e.g. the influence and item-state chips, the fractured golds into `--hue-gold` #d4b26a), success greens into `--status-ok`, error reds into `--status-bad` / `--color-error`, and 15-30 % tints / 40 % borders are now `color-mix()` of their hue's token (so in light they are a wash of the deep shade, like the mod highlight washes).
- **Art:** only `frieze-key-ink@2x.png` (the key hairline re-inked in deep bronze, `tools/theme-assets/build_light_assets.py`) is still used.
- **Canvas charts** can't be reached by CSS: `utils/chartTheme.ts` `chartColors()` reads the active theme's `--chart-*` tokens at draw time (literal values only: a `var()` in a chart token would reach the chart as text) and tracks `activeThemeId()`, so a theme change rebuilds the charts (it's in their rebuild keys).
- **Colours built from a variable** (the tablet type colours, `rgb(var(--tablet-rgb))`): `.tablet-type--<type>` sets `--tablet-rgb: var(--tablet-<type>-rgb)`, a token (numeric RGB) in every theme block.
- **Writing CSS:** never a literal colour; use a token, or add one to `tokens.css` in EVERY theme block (or the shared block if it reads on any ground). A rule that must look the same in every theme (the guide's gold Next button and glints) gets the comment `/* same in both themes */`. **Before a release run `npm run check:colours`** (`scripts/check-colours.mjs`): it fails on a literal colour outside `tokens.css`, on themes out of step (registry / token blocks / Rust list), on an incomplete theme block, and on a text token under 4.5:1 on its theme's `--contrast-ground` (known exceptions listed with their reason: the game's unique orange, corrupted red and red socket in dark themes). Inline `style` colours in components aren't checked: use a class.
- **Startup:** `src/index.tsx` calls `applySavedThemeEarly()` (localStorage `agora.theme`) before rendering, so there's no dark flash; `useThemeInit` then reads the config, which wins if they differ.
- **Switching cross-fades** (Dec 4 2026, user's request): `chooseTheme` (`hooks/useTheme.ts`) applies the new theme inside `fadeThemeChange` (`themes/index.ts`, `document.startViewTransition`): the browser snapshots the old look and fades it into the new one in 420 ms (`::view-transition-old/new(root)` in base.css). The theme must be applied INSIDE the update callback (it is, before `setTheme`), or the "before" snapshot already shows the new theme. Startup and the config check stay instant; reduced motion or no View Transitions = instant. Checked in Chrome (the transition's animations run, 420 ms, the theme saved); **not yet seen in WebView2 over the game** (the snapshot of a transparent window should keep its transparency; unverified).
- **Fixed (dark theme, Dec 4 2026, user's request):** the theme objects set `--color-*` / `--poe-*` inline on `<html>`, which beat every `:root` rule, and `agora-dark.ts` still had the cool greys and #e0e0e0 text, so the warm surfaces and the parchment `--color-text-primary: #ded5be` (eye-strain pass) had never applied in the app. (Gone since: the values are in `tokens.css` and nothing sets them inline.) **Lesson: one source per colour.**
- **Dark contrast misses fixed with the tokenization (Dec 4 2026):** the Pseudo tier badge (4.0 → 5.0:1, `--poe-tier-pseudo-bg` darker), the prefix "P" badge (4.3 → 5.0:1, `--poe-tier-prefix-bg`), the T3+ tier number (4.5 → 4.9:1, `--poe-tier-t3plus` #a6a6a6), the tier-1 red on its white chip (4.4 → 5.1:1, `--poe-tier-t1` #cc1f1f), the crafted badge's ink (4.2 → 4.9:1, `--poe-tier-crafted-bg` at 0.9); light: the warning amber on the darkest surface (4.4 → 4.7:1, `--status-warn` / `--poe-tier-warning` #874a0e). The preview audit finds nothing under 4.5:1 in any view, in either theme, with no exceptions.

**Style checklist:** `docs/style-checklist.md` lists the questions to answer before a new theme, a redesign or a new view's look, each with Agora's current answer (context, identity, readability, colour, type, surfaces, states, motion, themes, verification). Start there.

**Adding a theme (Dec 4 2026, user's request: themes are made by one repeatable process).** A theme is a token block plus a registry entry; nothing else names a theme:
1. `node scripts/theme-palette.mjs --id <id> --ground <hex>` prints a complete `[data-theme="<id>"]` block. `--ground` is the theme's `--contrast-ground`: the DARKEST surface text sits on in a light theme (a pressed row), the LIGHTEST in a dark one (a raised card). The tool FITS every colour with a meaning of its own (`--poe-*`, `--hue-*`, status, chart series, tablet types) to that ground: the default theme's hue at the shade reaching 4.6:1 (light ground: the lightest such shade, so yellow stays a dark gold; dark ground: the default's own value, lifted only if short), badge fills as pale tints on a light ground. It COPIES the design values (surfaces, ink, accent, lines, shadows) from the existing theme of the same scheme, marked `/* design: choose */`: those are the theme's character.
2. Paste the block into `src/styles/tokens.css`, choose the design values.
3. Add the theme to `src/themes/registry.ts` (`THEMES`: id, name, description; `ThemeId` is derived from it) and to `config_service::THEMES` (Rust, same order; the saved choice is refused otherwise).
4. `npm run check:colours`: themes in step, the block complete (every token the default sets; never a shared one; `--scheme` light | dark; `--contrast-ground`), every text token >= 4.5:1. `cargo test` also checks the Rust list against the registry (`themes_match_the_frontend_registry`).
- **Character beyond colour (Dec 4 2026, user's request: themes may be more than a recolouring):** a second shared `:root` block, marked `/* adjustable by a theme */`, holds defaults (today's look) a theme block MAY override: **shape** `--radius-scale` (every corner radius in the sheets is `calc(Npx * var(--radius-scale))`, also `--radius-sm…xl` and `--radius-control / -card / -panel`; circles stay `50%`) and `--radius-pill` (pills, switch tracks, count badges: 46 radii); **surface** `--canvas-image` (painted on `.app-shell` itself under its content and under the theme's `--canvas-light`; may be a list of layers) and `--glass-blur`; **ornament** `--key-height / -size / -repeat` (the band under the title bar; `--key-hairline`, a colour token, may be an image or a gradient); **headings / labels** `--font-display`, `--font-label`, `--label-case`, `--label-variant` (the 15 `--font-ui` uppercase section-label rules); **swatch** `--swatch-stripe` (an image layer over the Settings swatch's ground stripe, for a theme whose ground / accent / ink read like another's; Obsidian's steel band); **motion** `--motion-scale` (every transition / animation duration in the sheets × it; not the guide's glide, whose timing is shared with code, and not under reduced motion). The adjustable block's selector is `:root, [data-theme]` (Dec 5 2026), so a swatch shows its own theme's character, not the active theme's inherited from `<html>`. Opening them changed nothing visible in Agora Dark / Light (fingerprints of computed colours, radii, fonts, label case / tracking and durations in 8 views × 2 themes; the only differences were pills already fully rounded, now 999px, and an empty image layer on `.app-shell`).
  - **A theme that changes fonts or sets a ground image must record two browser checks** in its block, a comment starting `checked in the preview:` (`check:colours` fails without it): (1) **contrast over the texture**: the audit of every visible text element in every view, over the texture and with the ground replaced by a flat colour as dark as the texture's average darkening (plus any vignette); (2) **layout**: text cut off in the new theme but whole in a reference theme of the same scheme, at full width, 760 and 460 px, text 100% and 150%, every view, and no page overflow. (Narrow widths in the preview: set `document.body.style.width`; the app's narrow layouts are container queries. Let lists settle ~1 s after a theme switch, or ResizeObserver re-layouts show up as false clipping.)
  - The palette tool lists the adjustable tokens (commented, with their defaults) at the end of the block it prints.
- **The ground's layers (fixed Dec 4 2026, user's request):** `.app-shell` paints the ground colour and `--canvas-image` (grain …); its `::before` paints only the theme's light, `--canvas-light` (Dark: a warm glow from the top; Light: a soft brightening; Ledger: aged edges); content on top. Until then the light had **never been visible**: `::before` is `z-index: -1` and the shell formed no stacking context, so it painted under the shell's own background. Now `.app-shell { isolation: isolate }`. Checked in the preview: the glow shows in all three themes; the guide's dimming and box, the tooltip layer and dialogs (portals in `<body>`) still sit above the shell; the contrast audit stays clean in all three (the light only lightens a dark ground / brightens a light one). Unverified in WebView2 over the game.
- **How it fits together:** `tokens.css` has a shared `:root` block (type, radii, glass blur, the guide's gold, the few fills that read on any ground with their own ink: tier-1 chip, crafted badge, desecrated wash, nav count), then one block per theme; the default (Agora Dark) is `:root, [data-theme="agora-dark"]`. Theme blocks are selected by `[data-theme]`, not `:root[...]`, so any element can show another theme: the Settings swatches are `<span data-theme={id}>` showing `--canvas` / `--accent` / `--text-1` of their own theme. The native controls' colour scheme is the theme's `--scheme` (`.app-shell` and the time inputs read it; `applyThemeById` sets it on `<html>` only for a light theme, as before).
- **Tried end to end (Dec 4 2026):** two throwaway themes from the tool (a light "sand" ground #d8cbb0, a dark "night" ground #2a2620) were added to the three lists: the check caught a design value too light for the darker ground (`--text-3`) and, at first, tablet colours fitted to the ground instead of their own 12% tint (fixed in the tool); with `--text-3` chosen, both passed, and the Settings cards (4) and swatches came out right in the preview. Removed afterwards.
- **The refactor changed nothing visible in Agora Dark / Light** (checked by fingerprinting every element's computed colours in 8 views × 2 themes before and after): except the Settings swatches (now the themes' own tokens), three light chart series deepened to reach 4.5:1 on the darkest surface (`--chart-series-1 / -2 / -4`), and a fix: since the PostCSS derivation was removed, `.app-shell` and the alert time inputs had `color-scheme: dark` in Agora Light too (native select menus / checkboxes dark on cream); now `var(--scheme)`.

**Design Tokens (Modern design, Dec 4 2026; replaces Classic, user's decision):** `src/styles/tokens.css` (imported right after variables.css): semantic tokens with Agora Dark values in `:root` and Agora Light values under `[data-theme="agora-light"]`, so a rule reads tokens only and works in both themes. UI tokens: `--canvas` (+ `--canvas-light`), `--surface-sunk / -1 / -2 / -3 / -solid` (opaque, for sticky rows and menus), `--hover`, `--line`, `--line-strong`, `--field`, `--field-line` (3:1), `--text-1 / -2 / -3` (text-3 the dimmest, 5.6:1 on a card), `--accent` (gold fill), `--accent-deep`, `--on-accent`, `--accent-text`, `--accent-soft`, `--accent-line`, `--glass` (+ `--glass-line`, `--glass-blur`), `--shadow-raised`, `--radius-control / -card / -panel`, `--font-ui`, `--font-display`, `--key-hairline` (+ opacity), `--toggle-off`, `--toggle-knob`, status (`--status-ok / -warn / -bad / -info`, `-ok-soft` / `-bad-soft`), `--scrim`, `--zebra`, `--gilded-text`, `--shadow-ink` (use `color-mix(in srgb, var(--shadow-ink) N%, transparent)`: black in dark, a soft umber in light), `--glow-gold`, `--guide-gold`, `--badge-bg`, `--count-bg`, `--tip-line`, `--banner-*`. **Game colours** `--poe-*` (rarities, sockets, mod kinds with their badge fill `-bg`, tiers, the map mod highlights), **hues** `--hue-*` (yellow, gold, amber, orange, coral, lime, green, teal, sky, blue, mist, indigo, lavender, violet, pink, rose; some with a `-bg` fill) for chips and tags whose colour means nothing by itself, and the **legacy** `--color-*` names older rules read. **A tint, border or glow of a colour is `color-mix(in srgb, var(--token) N%, transparent)`**, never a new literal. Direction ("modern structure, Greek accents"): flat layered surfaces with hairline edges; glass (translucent + `backdrop-filter`) only where something floats over content (title bar, Trade tab bar, result column header; **CSS glass can't blur the game behind the window**, Transparency still does); one gold accent (selection, the ON switch, Purchase on its card's hover); `--font-ui` labels (11 px uppercase, tracked; `typography.css` "Labels") and bigger key numbers; Fontin for game text and "AGORA"; the Greek identity in the title, hourglass, Settings medallion and one thin Greek-key hairline under the title bar. Nav: line icons drawn for Agora (`Navigation.tsx` `LINE_ICONS`, `currentColor`), the selection a gold-outlined pill.
- **Migrating a view** (DONE for every view and every literal colour, Dec 4 2026; kept as the method for a new view written with literals):
  1. `node scripts/migrate-to-tokens.mjs "<selector regex for the view>" --files=components,views` (dry run first, then `--write`): neutral text / surfaces / lines and the bronze-gold family → tokens by role and level; legacy `--color-text-* / --color-border* / --color-bg-*` → tokens. Game / status rules (rarity, tier, fractured, warnings …) keep their colours. Gradients and shadows are left for the hand pass.
  2. Hand pass in the view's own rules: radii, `--font-ui` labels, no bevels / textures / glows, opaque `--surface-solid` for sticky or floating panels, shadows → `--shadow-raised`. Write values into the base rule; **no override layer** (the prototype's mirrored selectors were fragile).
     - **Glass makes a stacking context** (`backdrop-filter`): a popover inside a glass bar only competes inside it. Give the glass bar its own `z-index` (fixed Dec 4 2026: the title bar's rates popup slid under the Trade tab bar). **Every popover / floating panel is `--surface-solid`** (it was see-through; the tool now does this for absolute / fixed / sticky rules).
     - **Selection is never a coloured underline or bottom border** (user's rule, Dec 4 2026: the common AI-design default). The selected Trade tab is a raised surface with a gold rule fading outward on either side of its label (`.trade-tabs__tab--active::before / ::after`, `--accent-text`). Reuse that motif for tab-like selections; pills (nav, segmented switches) use the accent fill / outline.
     - **A state never changes a control's shape** (user's rule, Dec 4 2026: the first version's rules were flex items with a fixed basis and pushed "Trade Site" onto two lines). The rules take only LEFTOVER space (`flex: 1 1 0`, `max-width`, the label `flex-shrink: 0` + `nowrap`), so they shrink to nothing, never to stubs; tabs are `min-width: max-content` (with `overflow: hidden` a flex item's automatic minimum is 0) so the bar wraps instead of cutting a label. Checked at 1000 / 760 / 560 / 460 px: every tab 31 px in every state, no label cut.
     - Buttons that sit together look alike: Save / Live / Clear share one outline (Live's orange outline went; its bolt keeps its colour). A control that sits among buttons (a select used as a menu, e.g. "Move to…") takes the buttons' height, radius and outline. A hover rule must not outrank a selected state (`--active:hover` keeps the selection).
  3. Take the view's Fontin SmallCaps roles out of `typography.css` (the Classic layers this step also emptied are deleted). Steps 2–3 together: write the hand pass as a spec file (plain selectors, token values) and run `node scripts/apply-token-spec.mjs <spec.css> [--home=views.css] [--strip="sel;sel"]`: it merges each rule into the base rule with the same selector and takes those selectors' font roles (plus `--strip`) out of `typography.css`. Review with git diff.
     - Status colours use the status tokens (`--status-ok / -warn / -bad`, `-ok-soft` / `-bad-soft`; added with the Live view). Tab-like sub-navigation (Trade tabs, Currency tabs) is one component: equal-width tabs in a bar, the selection raised with the fading rules. View titles: `--font-display` 17 px semibold, `--text-1`; section titles: the 11 px uppercase label. Primary buttons: the gold fill (`--accent` / `--on-accent`); others one outline (`--line-strong`).
  4. Check both themes with a contrast audit of every visible text element (the preview harness: Vite + a mocked Tauri IPC fed with cached AppData files and Rust-parsed fixtures; temporary, not committed).
- **The guide overlay (Dec 4 2026, the last part):** the dimming on `--scrim`, the box's panel and the dock bar on `--surface-solid` with a warm `--accent-soft` light from the top, shadows on `--shadow-raised` plus the gold glow, titles `--font-display` filled with `--gilded-text` (a token: a light-gold gradient in dark, deep bronze in light, >= 6.2:1 on the light panel), labels / chapter numbers / tips on the UI label and accent tokens, success and checklist marks on the status tokens, the track's empty segments `--toggle-off`. **Kept on purpose, the same in both themes:** the `--guide-gold` frame, its corner brackets, the random light and glints, and the polished gold Next / Finish (its #f3d486 / #fff0c2 edges). Checked in the preview: Getting Started steps 1–9 in both themes, audit clean (the contrast script reads a `background-clip: text` title's gradient as a background: ignore that line).

**CRITICAL - Using Opacity with Colors:**
```css
/* WRONG - rgba() doesn't accept hex color variables! */
color: rgba(var(--color-text-primary), var(--opacity-text)); /* Results in black text */

/* CORRECT - use numeric RGB values with opacity variable */
color: rgba(222, 213, 190, var(--opacity-text)); /* warm primary text (#ded5be); see "Calm reading surface" */
```

The `rgba()` function requires numeric RGB values (0-255), NOT hex color strings. CSS variables containing hex colors (like `#e0e0e0`) will cause invalid CSS, which browsers silently ignore, falling back to black text.

**Text Opacity Behavior:**
When reducing text opacity against a dark background, text appears **darker** (blends toward background color). This is expected CSS alpha blending behavior - it's not making the text "more transparent" in isolation, it's blending the text color with the background.

**Key Styling Files (Tauri/SolidJS):**
| File | Purpose |
|------|---------|
| `src/styles/variables.css` | CSS custom properties (--color-*, --opacity-*, --spacing-*) |
| `src/styles/base.css` | Body styling, typography helpers, rarity colors |
| `src/styles/components.css` | Component-specific styles |
| `src/styles/settings.css` | Settings panel styles |
| `src/styles/views.css` | View layouts and containers |
| `src/AppRefactored.tsx` | Main app - imports all CSS from `./styles/` |

**Important:** The main app component is `AppRefactored.tsx` (NOT `App.tsx`). It imports all CSS from `./styles/` directory.

**Native Win32 API is ONLY used for:**
- Focus management (`SetWindowPos` with `SWP_NOACTIVATE`)
- Overlay mode (`WS_EX_TOOLWINDOW`, `WS_EX_LAYERED`)

**Native Win32 API is NOT used for:**
- Visual styling (colors, opacity, borders, etc.) - use CSS
- Text rendering - use CSS
- Layout - use CSS/HTML

## Key Files

### Frontend
- `src/AppRefactored.tsx` - Main UI component, handles item display, mod toggles, trade search

### Backend (Rust)
- `src-tauri/src/lib.rs` - Tauri commands, hotkey setup, window management
- `src-tauri/src/parser/` - Item parsing (ItemData, ItemModifier, AffixFlag)
- `src-tauri/src/services/trade_api.rs` - Trade API request building and mod matching
- `src-tauri/src/services/filter_service.rs` - Filter database loading from FiltersTwo.json
- `src-tauri/src/services/league_service.rs` - League data loading from LeaguesTwo.json
- `src-tauri/src/services/config_service.rs` - Config persistence (AgoraTauri.json)

## Data Files

- Filter database: `%APPDATA%\Agora\Data\FiltersTwo.json`
- League data: `%APPDATA%\Agora\Data\LeaguesTwo.json` (PoE2), `Leagues.json` (PoE1)
- AgoraTauri config: `%APPDATA%\Agora\AgoraTauri.json`
- API logs: `%APPDATA%\Agora\api_trade_log.txt`

---

## Features

### League Selection (Implemented)

**Feature:** Users can select which league to search in (Standard, Hardcore, temp leagues).

**Frontend (`App.tsx`):**
- `leagues` signal holds available leagues from API
- `selectedLeague` signal tracks current selection
- Dropdown in footer next to Search Trade button
- Persists selection between sessions
- Automatically switches league list when game version changes (PoE1 <-> PoE2)

**Backend Services:**
- `src-tauri/src/services/league_service.rs` - League data loading from JSON
- `src-tauri/src/services/config_service.rs` - Config persistence to `AgoraTauri.json`

**Tauri Commands:**
- `get_leagues(is_poe2: bool)` - Get available leagues for a game version
- `get_selected_league(is_poe2: bool)` - Get saved league preference
- `set_selected_league(league, is_poe2)` - Save league preference
- `get_default_league(is_poe2)` - Get default league (respects saved preference)

**Trade API URL Format:**
- PoE2: `https://www.pathofexile.com/api/trade2/search/poe2/{league}`
- PoE1: `https://www.pathofexile.com/api/trade2/search/{league}`

### Settings Panel & Hotkey Configuration (Implemented)

**Feature:** Settings panel (`components/SettingsPanel.tsx`) with tabs. Users can customize all keyboard shortcuts with immediate effect.

**UI Structure (polish pass, Dec 2 2026; checked by rendering the real panel at 100% / 150% text and a 520 px window):**
- Tabs (`role="tablist"`): **Hotkeys** (Keyboard Shortcuts) · **Display** (Overlay: Transparency, Solid While the Mouse Is Over Agora · Text: Text Size, Descriptive Affix Labels · Theme: Agora Dark / Agora Light) · **System** (Window: Start with Windows, Close on Focus Loss · Game Installation Paths: PoE1, PoE2) · **Search** (Listings: Listing Type, One Listing per Seller · Item Filters: Category, Base Type, Rarity, Fractured, Desecrated) · **Updates**. Close on Focus Loss moved from Display to System (window behaviour, not looks).
- **Every tab uses the same blocks** (`components/settings/SettingHelp.tsx`): `SettingsGroup` (heading + "i" over one bordered panel of rows), `SettingRow` (name + "i" left, control right, optional `note` on its own line, `lead` for the hotkey toggle, `status` beside the name), `SettingRange` (bronze-filled slider via `--pct`, value + Reset in a fixed-width readout so sliders line up). Controls: `.toggle-switch`, dropdowns `tf-input tf-input--select settings-select` (one width, same look as the Trade filters), buttons `.settings-btn` (`--primary` = bronze plate), ✕ in a fixed `.settings-icon-slot` (key fields line up with or without one), messages `.settings-alert` / `-error` / `-hint` / `-success`. **New settings: use these, not hand-styled rows.**
- Content is capped at 760 px × text scale (`.settings-page`), so a control stays near its name in a wide window.
- **Second polish pass, Display / System / Search / Updates (Dec 4 2026, user's request; Hotkeys the same day, see "Hotkeys tab" below):**
  - **Display:** Transparency's two "Solid …" settings are indented under it (`SettingRow` `class="settings-row--sub"`: a thin bronze rule) and, while Transparency is Solid, muted with "When Agora is see-through" (`settings-row--idle`; still settable). **Transparency itself is muted with "Only while pinned: Agora hides when you click the game (Settings → System)" while Agora is unpinned and Hide When You Click the Game is on** (Dec 5 2026, user's request: with the click-to-hide fix, an unpinned Agora is solid for as long as it's seen: held solid after a check, then hidden by the click that ends the hold); `hidesOnGameClick` in SettingsPanel, the pin re-read on opening Display / System. Still settable. Descriptive Affix Labels shows what labels look like now (`settings-example`: "P5" / "T5 Prefix"). Theme is a card with a colour swatch (`settings-themes`, radio buttons), not a dropdown with one choice.
  - **System:** "Close on Focus Loss" → **Hide When You Click the Game**, muted with "Pinned: Agora stays open" while pinned (`get_window_pinned`). "Game Installation Paths" → **Game Folders**: each says ✓ Found / ✗ Not a game folder / Not set, a **Find** button (new command `detect_install_path(is_poe2)` → `game_data_service::auto_detect_poe_install_path`, the startup's search of Steam libraries and the standalone / Epic folders; saves nothing itself) shown until the folder is found, and after a change "Agora reads the game files the next time it starts."
  - **Search:** "Search Fractured / Desecrated as …" toggles → **Fractured Mods / Desecrated Mods** with two choices each (`Segmented`: "Fractured only | Any source"; Desecrated tagged PoE2). "Best Mods When None Qualify" → "Use the 3 Best Mods When None Qualify". "Below the Roll By" indented under Starting Minimum. **Restore the default search settings** at the end (two steps: asks, then Restore / Cancel; `DEFAULT_SEARCH_DEFAULTS`).
  - **Updates:** one status panel (`updates-card`): before a check "Agora 0.8.0 — Agora checks for a new version each time it starts" (never "up to date" before a check said so), after one "Agora is up to date — Version … · checked at …", with an update "Agora X is available — You have … · released …" and Update now; progress and messages inside the panel; What's new below.
  - **Narrow windows:** slider rows and game-folder rows wrap (`.settings-range`, `.settings-path` `flex-wrap`, controls `max-width: 100%`); they ran past the right edge at 460 px (sliders at any text size: older than this pass).
  - Checked by rendering the real SettingsPanel in Chrome with mocked commands: every tab at 460 and 1000 px, 100% / 150% text (nothing overflows), Find (looking → not found), the sub-setting and the restore, Updates before / after a check and with an update.
- Before: Hotkeys had filled cards, Search bare rows with a hover tint, Display / System no rows at all; the Text Size track was white past the thumb; Transparency showed "Solid" twice; disabled hotkey fields shifted right (no ✕ slot); two dropdown widths. ~100 lines of dead CSS (old sidebar nav, opacity sliders, theme grid, mod-tier rows, hotkey list) were removed from `settings.css`.
- Back button returns to item view
- Hotkey capture: click field, press desired key combination

**Available Hotkeys:**
| Function | Default | Description |
|----------|---------|-------------|
| `quickcheck` | Ctrl+D | Quick Price Check - copies the item, searches right away, opens on the results (see "Quick Price Check") |
| `run` | Ctrl+Shift+D | Price Check - same setup, opens the Filters tab (Search runs it) |
| `mapquickcheck` | Ctrl+X | Quick Map Check - only the item's mods, in a popup beside the cursor (see "Quick Map Check") |
| `mapcheck` | Ctrl+Shift+X | Map & Waystone Check - the Mods view (the item's mods + the whole pool) |

**Defaults reversed Dec 5 2026 (user's choice: the quick checks are the plain keys).** Until then Price Check was Ctrl+D, Map Check Ctrl+X, the quick price check Ctrl+Shift+D. These are the defaults of a NEW install only: a saved config keeps its keys. The quick checks are usually not in a saved config (they're merged in by `get_hotkeys`), so a default whose keys are taken falls back to `config_service::fallback_combo` (quickcheck Ctrl+Shift+D, mapquickcheck Ctrl+Shift+X) before being added switched off: users from before keep Price Check on Ctrl+D, Map Check on Ctrl+X, and get the quick checks on Shift (test `older_configs_keep_their_keys_and_get_the_quick_checks_on_shift`). Texts that name a key use `hotkeyText(fonction, fallback)` (the user's own key); the fallbacks follow the new defaults.
| `config` | Ctrl+O | Open Settings panel |
| `live` | Ctrl+Alt+L | Show Agora on the Live searches tab (works outside PoE too) |
| `close` | Escape | Hide Agora (only while it's open) |

**Hotkeys tab (polish pass Dec 4 2026, user's points 1–4):**
- **Groups** (`HOTKEY_GROUPS` in `SettingsPanel.tsx`): Price Checks (run, quickcheck, mapcheck) · Agora's Window (config, close, live) · Websites (wiki, ninja, coe) · More (hideout, signal_summary, and any hotkey no group lists). The wrapper `.hotkey-groups` carries `data-guide="settings.hotkeys"` (Getting Started frames all groups).
- **Names say what the key does:** Map & Waystone Check, Hide Agora (was Close Window), Look Up on the Wiki (Open Wiki), Look Up on poe.ninja (Open Ninja), Open in Craft of Exile, Go to My Hideout (Hideout), Currency Signals Summary (Signal Summary). Descriptions stay in the "i" (the user's Dec 2 choice).
- **Off is clearly off, app-wide:** an off switch is the `--toggle-off` track with the `--toggle-knob` (it was a bronze knob once: both states read as "bronze, on"); on is the gold accent track. An off hotkey's name and keys are muted grey and its key box dashed (`:has()` on the row; no opacity). Its keys can be changed while it's off (the box isn't disabled any more), so a clash can be fixed first.
- **Clashes** (`clashWith`): a hotkey that's off with the same keys as one that's on gets an amber key box and the note "Same keys as Quick Price Check: pick other keys before switching this on." Switching it on is refused in the panel (`Toggle` `refuse`: the switch snaps back, the browser having already flipped it) with the reason on that row. A refusal from the backend (`set_hotkey`) is shown on the row too, with the other hotkey's name instead of its id.
- Checked by rendering the real SettingsPanel in Chrome with mocked commands (the user's hotkeys from a screenshot: Open Ninja on Ctrl+Shift+D like Quick Price Check). **A preview's mock must return a number for `get_text_scale`:** the panel applies it on mount, and a null made every font 0 px.

**Modifier Encoding:**
- Ctrl = 0x2
- Alt = 0x1
- Shift = 0x4
- Combined via bitwise OR (e.g., Ctrl+Shift = 0x6)

**Frontend (`SettingsPanel.tsx`):**
- `hotkeys` signal holds current configuration
- `capturingHotkey` tracks which hotkey is being captured
- Click-to-capture keyboard input with live preview
- Calls `apply_hotkeys` after save for immediate effect

**Backend (`lib.rs`):**
- `get_hotkeys()` - Returns all configured hotkeys
- `set_hotkey(fonction, enabled, modifier, keycode)` - Saves hotkey to config
- `apply_hotkeys()` - Re-registers all hotkeys from config immediately
- `get_close_shortcut()` - Reads close hotkey from config (not hardcoded)
- `register_close_hotkey_internal()` - Dynamically registers close hotkey

**Config Persistence (`config_service.rs`):**
- `HotkeyConfig` struct: `{ enabled, modifier, keycode, fonction, value }`
- Stored in `%APPDATA%\Agora\AgoraTauri.json`
- Default hotkeys created on first run

**Deadlock Prevention:**
- Hotkey registration from within a hotkey callback causes deadlock
- All close hotkey registrations deferred to async tasks with 10ms delay
- Pattern: `tauri::async_runtime::spawn(async move { sleep(10ms); register(); })`

**Key Files:**
- `src/components/SettingsPanel.tsx` - Settings UI component
- `src/AppRefactored.tsx` - View navigation (item <-> settings)
- `src-tauri/src/lib.rs` - Hotkey commands and registration
- `src-tauri/src/services/config_service.rs` - HotkeyConfig persistence
- `src/styles/settings.css` - Settings panel styling

### Pinned Window (Implemented Dec 1 2026)

The title-bar pin (next to ×, `WindowChrome` `pinned`/`onPinClick`) keeps Agora open, e.g. on a second monitor. Config `window_pinned` (commands `get_window_pinned` / `set_window_pinned`). While pinned:
- No auto-close on blur, and Escape inside the window doesn't hide it. The × button still hides it.
- **The global close hotkey is not registered** (`show_window_internal` skips it, `set_window_pinned` unregisters it). Otherwise Escape would be taken from PoE for as long as the window stays open.
- The window is shown again at startup (after the splash).
- **Price checks don't hide it** (`handle_item_lookup`). If Agora has the focus (the user clicked into it last), the focus is handed to PoE's window (`win32::focus_poe`, class `POEWindowClass`) instead, so the copy reaches the game.
- **Showing never un-maximizes** (fixed Dec 1 2026): `win32::show_no_activate` uses `SW_SHOWNA` ("current state"). `SW_SHOWNOACTIVATE` shows the window *restored*, which un-maximized and moved a maximized window on every price check. **But a minimized window is restored (fixed Dec 5 2026, user report: after minimizing Agora (taskbar / Win+Down), a price check showed nothing):** SW_SHOWNA left it minimized. `show_no_activate` now restores an iconic window: SW_SHOWNOACTIVATE (no activation) when it goes back to normal size; SW_RESTORE when it was minimized from maximized (`WPF_RESTORETOMAXIMIZED`), which activates, so the focus goes straight back to the previous foreground window (the game). The tray / Settings shows (`ShowMode::Focus / ForceForeground`) call `unminimize()`. **Untested in the app.**

### Window Position Memory (Implemented)

**Feature:** Window position is remembered between sessions. When the app starts, it restores the last saved position instead of centering on screen.

**How it works:**
1. **Save on move:** Frontend listens for `tauri://move` events and saves position after 500ms debounce
2. **Restore on startup:** Backend reads saved position from config and applies it before window is shown

**Config Fields (`AgoraTauri.json`):**
- `window_x: number | null` - X coordinate (logical pixels)
- `window_y: number | null` - Y coordinate (logical pixels)

**Tauri Commands:**
- `save_window_position(window)` - Reads current position from window and saves to config
- (Restore happens in setup via `config_service::get_window_position()`; the `get_window_position` command was removed as unused in Nov 2026.)

**Frontend (`App.tsx`):**
```typescript
// Listen for window move events to save position (debounced)
unlistenWindowMove = await listen("tauri://move", () => {
  if (savePositionTimeout) clearTimeout(savePositionTimeout);
  savePositionTimeout = setTimeout(async () => {
    await invoke("save_window_position");
  }, 500);
});
```

**Backend (`lib.rs` setup):**
```rust
// Restore saved window position (if any)
// Note: outer_position() returns PhysicalPosition, so we restore with Physical too
let (saved_x, saved_y) = config_service::get_window_position();
if let (Some(x), Some(y)) = (saved_x, saved_y) {
    let _ = window.set_position(tauri::Position::Physical(
        tauri::PhysicalPosition::new(x, y)
    ));
}
```

**Maximize button (Dec 1 2026):** the window has no native frame, so the title bar has a maximize/restore button next to the pin (`WindowChrome` `maximized`/`onMaximizeClick`; needs `core:window:allow-toggle-maximize` in `capabilities/default.json`). Its icon follows the real state (`isMaximized` on every resize), however the window was maximized (button, title-bar double-click, Win+Up).

**Maximized (Dec 1 2026):** config `window_maximized`. `save_window_size` records the flag but keeps the normal size, and neither saver runs while minimized (the position would be −32000). At startup the normal geometry is restored, then `maximize()` on that monitor. `maximize()` shows the window, so it's hidden again unless pinned. Later shows use `SW_SHOWNA`, which keeps the maximized state.

**Important:** Use `PhysicalPosition` for both save and restore. Using `LogicalPosition` causes position drift on high-DPI displays because `outer_position()` returns physical pixels.

**Key Files:**
- `src-tauri/src/services/config_service.rs` - `window_x`, `window_y` fields and getters/setters
- `src-tauri/src/lib.rs` - Position restoration in setup, Tauri commands
- `src/AppRefactored.tsx` - Move event listener with debounce

### Pseudo-Mod Calculation (Implemented — restored Nov 2026)

**Feature:** A "Pseudo Stats" list under the mods shows an item's calculated totals. Enabling a row searches GGG's server-computed pseudo stat, pre-filled with Agora's estimate as the minimum.

| Row (label = trade site text) | Trade API ID | Calculation (`parser/pseudo_stats.rs`) |
|---|---|---|
| +# total maximum Life | `pseudo.pseudo_total_life` | flat "+X to maximum Life" + **Strength × 0.5 (PoE1) / × 2 (PoE2)**; Strength summed across mods first, incl. hybrid "+X to Strength and Y" and "+X to all Attributes" |
| +#% total Elemental Resistance | `pseudo.pseudo_total_elemental_resistance` | fire + cold + lightning; "all Elemental" ×3; signed |
| +#% total Resistance | `pseudo.pseudo_total_resistance` | elemental + chaos; signed (negative chaos lowers it) |
| +# total maximum Energy Shield | `pseudo.pseudo_total_energy_shield` | flat "+X to maximum Energy Shield" |

**Strength → Life was verified against the live trade API:** rings with exactly 25 Str and no life mods match `pseudo_total_life` == **12.5** in PoE1 (fraction kept) and == **50** in PoE2. The old code used Str/2 truncated per mod for both games (4× too low for PoE2).

**Excluded:** percent/increased/reduced mods, maximum resistance, minion/totem/ally/companion mods, "per X" mods, leech/regeneration/on-kill/on-hit. Hidden for uniques, jewels and unidentified items.

**Wiring:** no dedicated backend parameter — `AppRefactored.buildPseudoFilters()` appends enabled rows to the additional stat filters sent to `search_trade` (both search paths). Row definitions: `PSEUDO_ROWS` in `src/components/mods/PseudoModList.tsx`.

**History:** the section was lost when `App.tsx` was deleted (wiring lived there); `src/context/*` still holds a dead copy.

### Unique Prices from poe.ninja (Implemented Dec 1 2026)

A price-checked unique shows poe.ninja's price at once, in a card under the item header (`components/item/UniquePriceCard.tsx`), before any trade search.
- **Endpoints (verified Dec 1 2026; the website's own API, not documented):** `poe.ninja/{poe1|poe2}/api/economy/stash/current/item/overview?league=&type=`.
  - PoE1 types are singular (`UniqueWeapon`, `UniqueArmour`, `UniqueAccessory`, `UniqueFlask`, `UniqueJewel`, `UniqueMap`, `UniqueRelic`, `UniqueTincture`). Lines carry `chaosValue` / `divineValue`, `variant`, `links` (5/6), `itemClass` 10 = relic, and Foulborn copies named "Foulborn <name>".
  - PoE2 types are **plural** (`UniqueWeapons`, `UniqueArmours`, `UniqueAccessories`, `UniqueFlasks`, `UniqueCharms`, `UniqueJewels`, `UniqueTablets`, `UniqueSanctumRelics`); the singular names 404. Lines carry only `primaryValue` in `core.primary` (divine), converted with `core.rates` (units per primary). No variants or links; some jewels have a `corrupted` copy.
  - The old `/api/data/itemoverview` is gone (404). The `exchange` API has no uniques (empty).
- **Service** `services/unique_pricing_service.rs`: all categories in parallel, kept in memory and in `Data/UniquePrices_<league>_poe{1,2}.json`. **A lookup never waits for the network when any copy exists:** a copy older than 1 h is returned and refreshed in the background. Only a league with no copy at all waits for the download; `prefetch_unique_prices` (called by `loadPricing`: startup, league / game change) makes that rare. A failed category keeps its old entries; a partial table is retried after 5 min. Downloads are serialised, so a lookup during the prefetch waits for it instead of downloading twice.
- **Matching** (`match_entries`, unit-tested; also checked against real downloads): by name (case-insensitive), then Foulborn, relic, base type (PoE2 has one unique on several bases, e.g. Temporalis), links (5 / 6 from `largest_link`), corrupted (PoE2). A step that would leave nothing is skipped, with a note ("No 6-link price: showing the unlinked unique"). If several variants are left, the item's mod lines are compared with each variant's roll patterns (`mod_pattern`: numbers become `#`, ranges are kept; a line the item has scores 2, +1 when its value is in range; a missing line costs 1). Equal scores = `ambiguous` ("Closest variant"). Patterns are only stored where a name has several entries.
- **Unidentified uniques** list every unique on the base with its price (one row per name: its most-listed variant).
- **Card:** headline in divines once it's worth 1 div, else the base unit (PoE2 ex, PoE1 c); "N listed" (under 10 listings: "low confidence", easy to skew); 7-day change; variant; notes; "N other versions" (other variants / links / bases). The header shows the league and the data's age (amber over 3 h).
- **Commands:** `lookup_unique_price(item, league)`, `prefetch_unique_prices(league, is_poe2)`. Frontend: `lookupUniquePrice` in `AppRefactored` (own generation counter; re-run on a league change).
- poe.ninja is not GGG: these calls don't use the rate limiter. At most 8 requests per game per hour.

### Currency Price Check (Sped up Dec 1 2026)

Ctrl+D on currency / a divination card opens the Currency view. It felt slow because the whole view was **rebuilt on every check**: the table lists every priced item (PoE1 ~1,400 rows, PoE2 ~780), each with a sparkline, under the "All" category.
- **The view stays mounted once opened** (`currencyViewMounted` memo + `.view-keepalive` wrapper: `display: contents`, `none` while hidden). Switching to it is now a style change, not a rebuild.
- **A check narrows the table to the item's category** (`focusCurrency`: Essences, Runes, Idols, Abyssal Bones…), so it's compared with its peers and only that category's rows render. The user can pick "All" again. Before prices have loaded, the category is applied when they arrive (`pendingCurrencyFocus`). `focusSeq` makes the view clear its search box and scroll the row into view.
- **The window is shown right after routing** for currency checks, not after the trade-filter setup (searchability / defaults IPC), which only matters if the user switches to Trade.
- **The checked row has a gold frame** (`--color-accent-bright`, inset box-shadow, `.currency-view__pricing-row--highlighted`). It used to be a faint blue tint + left bar, which was hard to see and looked like the buy/sell signal shading (also a tint + left bar). Keep the selection a different shape from the signals.
- **PoE2 lineage support gems go to the Currency view (fixed Dec 5 2026, user: Oisín's Oath ran a trade search that found nothing):** they trade on the currency exchange (poe.ninja "Lineage Gems"), but their copy says "Item Class: Support Gems", so the parser's "lineage support gems" class no longer matched. `ItemFlag::parse`: a PoE2 gem whose tag line names Lineage (`has_lineage_tag`: a comma-separated line of words only, so "lineage" in prose doesn't count) is `currency`. Its name is poe.ninja's ("Oisín's Oath" in the price cache). Test `poe2_lineage_support_gems_are_exchange_items` (the user's copy). **Any exchange-priced item goes to the Currency view, whatever its copy says (same day, user's request: check for others):** `isCurrencyLookup` (AppRefactored): the parser's currency / divination card flags, OR a non-rare, non-magic item (not a map, waystone, tablet or temple) whose name is exactly an item poe.ninja prices on the **exchange** (`PricingItem.details_id`) in the snapshot of the same game (`pricingStore.isPoe2`). Checked against RePoE's item classes and the price caches: the parser's class list misses PoE2 Augment (runes, soul cores, idols, talismans), Omen (the list says "omens"), Uncut Skill / Spirit / Support Gems, Vault / Pinnacle Keys, Breachstones, Expedition Logbooks, and PoE1 Vault Keys / Quest Items (invitations); for those that are exchange-priced the name rule now catches them (if their copy isn't "Rarity: Currency": the real Rarity lines weren't seen). Left as trade searches on purpose: PoE1 poe.ninja **item lists** (corpses, viscera, beasts, maps …: no `details_id`; priced per mod / level). Still relying on the parser: exchange items poe.ninja doesn't price (unpriced runes, some vault keys, wombgifts). A magic / rare logbook stays a trade search. **Untested in the app.**
- **The copied item's description is behind an "i" by the name** (Dec 5 2026, user: lore such as Vorana's Crest's took several lines of the detail panel): `InfoTip` right after the name (both in `.currency-view__detail-title`, which takes the free width, so the "i" stays by the name, not by the prices; 13 px × text scale there), the text first, then "Use" (lines the parser tags `usage`). All of it, not just lore: the copy doesn't mark lore apart from effect text (unquoted lore is `detail`, like a currency's effect). `classify_description_line` also tags "Can be used at …" (the Verisium Anvil) as usage. `.info-tip__text` keeps line breaks (`pre-line`). The icon's own tooltip (RePoE descriptions) is unchanged. **Not seen in the app.**
- **Detail panel:** the stack's value and its rank in the category ("#3 of 82 in Essences · 2.1× the category median"). **The stack's value sits on the right under the unit price, as large** (Dec 5 2026, user's request: "Stack of 1043: …" in the line under the title was easy to miss): rows "Each" and "Stack of 1,043" (`currency-view__detail-prices`, `PriceValues`; `ItemData.stack_size`).

### Price History (Redesigned Dec 1 2026)

Charts combine two sources:
- **poe.ninja daily history, both games** (`ninja_pricing_service::fetch_currency_history(league, type, detailsId, is_poe2)`, endpoint `{poe1|poe2}/api/economy/exchange/current/details?league=&type=<overview type>&id=<detailsId slug>`). It covers the whole league with no gaps.
  - PoE1: the real per-currency pairs.
  - **PoE2's pairs are sparse and partly junk** (Mirror: 88 divine days, 4 chaos, no exalted; Omen of Whittling's exalted pair said 8,250 ex with zero volume while it traded at ~6,500). `build_poe2_history` therefore takes each day's most-traded pair (`volumePrimaryValue`, Divine-denominated; ties → divine > chaos > exalted), converts it to Divines with the Divine Orb's own daily rates (`divine-orb` details: `exalted` / `chaos` pairs = units per Divine; cached 1 h per league; nearest day within a week), and returns complete `divine` / `exalted` / `chaos` series.
  - Rates are "units of that currency per item" in both games. Verified Dec 1 2026: the derived values match the table exactly (Mirror 83,321 c / 2,690,414 ex / 6,671 div).
- **Agora's own snapshots** (`services/price_history_service.rs`): every pricing refresh (~48 a day per PoE1 item, ~23 for PoE2; not hourly despite the old name).
  - **One compact file per league:** `%APPDATA%\Agora\PriceHistory\<league>_<poe1|poe2>.json`, `{"version":2,"league","is_poe2","items":{name:[[ts,chaos,high,vol|null],...]}}`, values rounded to 6 significant digits (~35 bytes per point; v1 objects were ~91).
  - **Thinned with age on every save** (`compact_points`, idempotent): every snapshot for 3 days, the last of each hour to 14 days, the last of each UTC day to 150 days, then dropped. Files untouched for 150 days are deleted at first use. Expected size for a full 4-month league: roughly 10–17 MB per game (dominated by the hourly tier) instead of ~600 MB.
  - **Loading:** `load_hourly_price_history` returns only the last 50 h of every item (`RECENT_WINDOW_SECS`: signals use 48 h, the 24h change 18–30 h); the frontend keeps the same window in memory (`RECENT_HISTORY_SECS`). The chart loads the selected item's full series with `load_price_history_items` (PoE2 also the Divine Orb's, to convert old points to Divines). Before, a whole league (14 days, every item) went to the webview, and the in-memory copy grew all session.
  - **v1 migration:** `HourlyPriceHistory.json` is split into per-league files once (merged with any v2 file) and deleted only after every league was written. Corrupt files are backed up as before.
- **Overview chart** (`mergedChartData`): poe.ninja's daily points where no local snapshot lies within a day, plus all local snapshots in the range. Recent days get local detail; older days and the times Agora wasn't running get poe.ninja's daily prices.
- Synthetic sparklines (`computeSyntheticSparkline`, only for items poe.ninja gives none) now see only the 50 h window.

### Market Tools (Dec 1 2026)

The Currency view has three tabs: **Prices** (the detail panel and table; kept mounted while hidden, `.currency-view__tab` `display: contents`/`none`), **Alerts** and **Portfolio**. A price check switches back to Prices.

- **Signals** (`utils/marketSignals.ts`, one implementation for the table, the signal-summary hotkey and alerts; was duplicated in CurrencyView and AppRefactored):
  - **Baseline = the median of the last 7 daily prices**, rebuilt from poe.ninja's sparkline (cumulative % change per day; the last point is today's price, so base = price / (1 + last/100)). It no longer needs Agora to have run for 48 h. Items without a sparkline fall back to Agora's 48 h record (6+ points).
  - Score = robust z-score (scaled MAD), weakened for low volume vs. the category, and halved for **thin markets** (< 1 traded per hour; shown muted/italic).
  - **Trend** from the 7-day change (±5%): an arrow ↗/↘ in the Signal cell and a reading in the tooltip ("Dip in an uptrend", "Bounce in a downtrend"...).
  - Real PoE2 data (Dec 1 2026): 573 of 779 items have a 7-day baseline; 71 moderate/strong signals; 187 thin.
- **Alerts** (`utils/market.ts`, UI `components/currency/AlertsPanel.tsx` + `AlertEditor.tsx`; bell button on the chart panel, 🔔 on table rows):
  - Kinds: price ≤ / ≥ a value (c / ex / div), rise / fall by N% within 1 h / 6 h / 24 h (Agora's own records via `load_price_history_items`; unknown if Agora wasn't running then) or 7 d (poe.ninja's change), a buy / sell / either signal (moderate+ or strong), trading volume ≥ N per hour. Repeat: once (then switched off) or every time (re-armed when the condition clears, ≥ 30 min apart). Per-alert sound (default / none / any built-in or custom sound) and note.
  - **State machine** `stepAlert` (pure): fires only when armed; `armed` / `last_fired` are saved, so a restart doesn't re-fire a still-true condition. Unknown conditions (`met == null`) change nothing.
  - **Checked on every pricing snapshot of both games** (`evaluateAlerts` in the `currency-pricing-updated` listener, before the other-game filter, and in `applyPricingSnapshot`), so alerts work for the game not on screen.
  - Notify like Live searches: sound (settings in localStorage `agora.market.*`: on/off, sound, volume, only while hidden), an in-app toast while visible, a desktop notification while hidden. The notification's action is `currency:<1|2>:<name>`; `toast_clicked` emits `open-currency`, which switches game if needed and focuses the currency. The Currency nav item and the Alerts tab show the unseen count; opening the tab marks them seen.
- **Flip calculator** (`FlipCalculator.tsx`, under the chart): buy/sell/qty/unit, prefilled with today's price and the 7-day median (reversed when the item is above its median). Shows profit per unit, total in every unit, return %, and **liquidity**: the quantity as hours of the whole market's trading (≤ 15 min fine, ≤ 2 h slow, more = you'd have to move the price). Gold fees not included.
- **Cross-rate check** (`PairRates.tsx`, under the chart): the item's latest daily rate in each currency it trades for (`CurrencyHistoryResponse.latest_rates`, raw poe.ninja pairs; PoE2's `pairs` are derived), converted to the base unit, with the gap to the item's price and each pair's share of volume. A spread ≥ 5% between two traded pairs is flagged as "worth checking in game": daily averages, the gap may be gone.
- **Portfolio** (`PortfolioPanel.tsx`, `TradeForm.tsx`, maths in `utils/portfolio.ts`): a per-league ledger of buys and sells (price per unit or for the lot, any unit, any date). **Stored per trade in the base unit** (`base_each`: PoE1 chaos, PoE2 Divine, at the rates when saved), so later rate changes don't rewrite past profits. Average-cost method; selling more than was logged as bought realises nothing for the extra units (⚠ on the holding). Shows holdings, cost, unrealised / realised / total profit in a chosen unit, and **value and profit over the league** (each day at poe.ninja's daily price, fetched per traded currency and cached 1 h; today at the live price).
  - **PoE1: value a stash tab** (`fetch_stash_tab_stacks`: one account-limited stash request, stacks summed per type; `CharWindowItem.stack_size`), with "Log these as bought at today's prices" to start a portfolio.
  - **Not built: importing PoE2 sales** from `fetch_poe2_sold_history`. Currency mostly trades on the in-game exchange, which isn't in that history, and it's unverified whether a listing's price is per unit or per stack (a wrong guess would be off by the stack size).
- **Watchlists:** named lists per game (☆ Watchlist menu on the chart panel, which also creates them; a filter next to the category in the table). No `window.prompt` (not reliable in the webview).
- **Compare** (`CompareChart.tsx`, generic `LineChart.tsx`): up to two more currencies overlaid on the chart as % change since the start of the range. "Today" uses Agora's own records; longer ranges poe.ninja's daily history.
- **Storage:** `services/market_service.rs` keeps `Market.json` (`alerts`, `alert_log` ≤ 200 newest, `watchlists`, `ledger`) as JSON objects the frontend defines, with size limits; commands `get_market_data` / `save_market_data` (the frontend sends it whole, saves chained in order). Atomic writes; an unreadable file is backed up and saves are refused if that fails.
- **Volume bars** under the price chart (HistogramSeries on its own `volume` scale, bottom fifth): units traded. Daily points use `CurrencyHistoryResponse.daily_volume` (poe.ninja volume summed over all pairs ÷ that day's price in the primary currency; Mirror = 3, the same as the table's Vol). Local points use the snapshot's own volume ÷ its own price (was ÷ today's price). **Unverified:** Agora labels poe.ninja's volume "per hour" everywhere (Vol column, flip liquidity, volume alerts); daily history and the overview use the same scale, but poe.ninja doesn't document the period.
- **"What changed"** (`MarketSummary.tsx`, collapsible, top of the Prices tab; open state in `agora.market.summaryOpen`): risers / fallers (24 h once Agora has a day of records for 20+ items, else poe.ninja's 7 d), strong signals, most traded (switch: by value, shown in div / ex / c per hour, or by count; Chaos / Exalted / Divine Orb left out, since everything trades against them; `agora.market.summaryTradedBy`), and the watched currencies (watchlists, else favourites) since the previous session.
  - **poe.ninja's PoE2 prices are noisy for thin items** (found Dec 1 2026, user screenshot showed −99.6% / +2369% "24h" moves): values jump 10–300× between refreshes and back (Ancient Liquid Disgust 0.004 → 1.1 → 0.004 c; Uncut Skill Gem (Level 13) alternating ~1 ↔ 14 c). **392 of 779 PoE2 items swung more than 4× within 48 h.** So the movers and the summary's signals only list items with ≥ 1 traded per hour, ≥ ~1 Divine of value traded per hour (units alone let a 0.004 c item "trade" 2.7/hr), and no > 4× swing in 48 h (`isErratic`). 24h moves use `robustChange` (median of the newest 3 snapshots vs. the median within ±3 h of 24 h ago), not one snapshot each side. On the real data that left 172 candidates. **Applied everywhere since (Dec 1 2026, user's request):**
    - **Signals:** `DeviationSignal.erratic`; a noisy item gets strength "none", so the Signal column shows a muted, dotted "noisy" (tooltip explains), and neither the summary hotkey nor signal alerts use it. Real data: 360 noisy; moderate/strong signals 71 → 36.
    - **24h column:** `compute24hChanges` uses `robustChange` (today's price as the newest reading).
    - **Alerts:** 1 h / 6 h / 24 h changes use `robustChange`; for a noisy item "now" is the median of the last 2 h (`recentSpanSecs`), so a single glitch can't fire even a 1 h alert, while steady items still react to the newest reading. Price ≤ / ≥ alerts on a noisy item compare the median of its last 3 readings (`alertPrice`, message says "smoothed: noisy price data"); history is now loaded for threshold alerts too. Checked with a glitch series (0.004 → 1.1 c): no alert; a sustained +20% move still fires. The baseline is this game + league's prices at the start of the previous session (`agora.market.lastVisit.<game>.<league>`, read once per session, then replaced).
- **Alert conveniences:** per-alert snooze (1 h / 4 h / 24 h / until 8:00; `snoozed_until`; snoozed alerts are skipped entirely, so a still-true condition fires when the snooze ends), quiet hours (`agora.market.quiet/quietFrom/quietTo`, local time, wraps midnight; alerts are logged and counted but make no sound or pop-up), ±5/10/20% presets in the editor, and a **right-click menu on table rows** (set alert, log trade, compare, add to / remove from a watchlist; also the Menu key).
- **CSV export** of the league's trades (Portfolio → Export CSV, `ledgerCsv`): local times, base-unit columns, UTF-8 BOM for Excel; fields starting with = + - @ get a leading ' (no formula injection). `save_csv_export` opens the save dialog **in the backend** and writes the file itself, so the page never picks a path to write.
- **Start with Windows** (Settings → **System**, moved from Display Dec 2 2026; `tauri-plugin-autostart`, HKCU Run key, launched with `--autostart`): no splash, no "ready" toast unless something failed, the window stays hidden even when pinned. Development builds refuse to turn it on (they would register target\debug\agoratauri.exe). `get_autostart` / `set_autostart` are app commands (the plugin is driven from Rust; the webview gets no plugin permissions). The Run key isn't removed by the uninstaller; Windows ignores it once the exe is gone.
- Styles: `styles/market.css` (imported in `AppRefactored.tsx` before the theme).

### Currency View: Sizing, Descriptions, Divine Values (Dec 1 2026)

- **Sizing:** the table was 10 px text with 20 px icons and fixed 34–48 px number columns, so the name column took all the spare width. Now 13 px text (`--font-size-base`), 28 px icons, 84 px value columns, and the 7d column shows the % next to its sparkline (the % used to be only in the hover title). Column widths are variables on `.currency-view__pricing-table` (`--cv-values`, `--cv-value-w`, `--cv-7d-w`), all × `--text-scale`. **Since Dec 5 2026 the number columns are ranges, not widths** (user: a PoE2 table needed ~824 px and scrolled sideways): values `minmax(62, 84)`, Vol 44-48, 24h 48-64, 7d the 52 px sparkline + its % to 116, Signal 56-64 (× text scale), name `minmax(110, 1fr)`; they shrink evenly before anything scrolls and are full width again when there's room. The sparklines drop below **54em** (`cvtable` container query in em: the table's font is 13 px × text scale, so ~700 px at 100%, ~1050 px at 150%; a px value scrolled at 150%; was 760 px). Measured on a stand-in table with the widest real contents: no sideways scroll down to ~670 px (PoE2) / ~600 px (PoE1) at 100%, ~1000 px at 150%; nothing cut off. The search box grows (`flex: 1 1 260px`, max 440 px). The faded (`opacity: 0.7`) source/updated text broke the contrast rule and is now plain muted text.
- **Items poe.ninja doesn't price** (listed because the trade site's currency list has them, e.g. PoE2 wombgifts and 7 Verisium items, checked Dec 3 2026: not even in poe.ninja's item lists) show one muted note **"No poe.ninja data"** across the value columns (`.currency-view__pcol--no-data`, `grid-column: 4 / -1`) with a tooltip saying why, instead of a row of dashes; the detail panel says the same. **The user's decision: prices come from poe.ninja only** (no trade-site or other fallback: mixing sources risks wrong prices).
- **Icon tooltips** (hover, or keyboard focus on a row / the detail icon): an in-game style card (name, class, stack size, description, rune / soul core effects per slot, usage line). It's one `Portal` element positioned next to the icon (`showTip` / `tip`), hidden on scroll.
  - **Source:** `services/item_description_service.rs`, command `get_item_descriptions(is_poe2)` → name → `ItemDescription`. From RePoE: `base_items.min.json` (`properties.description` / `directions` / `stack_size`), plus for PoE2 `augments.min.json` (per-slot `stat_text` of runes, soul cores, talismans) and `skill_gems.min.json` (`support_text` of lineage gems). Markup `[Key|Display]` stripped with `poe2_listings_service::strip_markup`. A released entry wins over a legacy duplicate.
  - Cached in `Data/ItemDescriptions_poe{1,2}.json`. A copy is returned at once; if over 24 h old it's re-checked in the background with ETags (304 = unchanged) and `item-descriptions-updated` (is_poe2) is emitted if it changed. Only the very first load waits for the download.
  - **Coverage (PoE2, Dec 1 2026):** 745 of 779 currency rows. No text in RePoE for waystones, reliquary keys and wombgifts; PoE1 divination cards aren't covered either. For those the tooltip falls back to the Ctrl+D-copied item's description, if that's the item.
  - poe.ninja's exchange API has no descriptions (checked), and the trade static data has none either.
- **Divine values (PoE2; PoE1's second column already is Divine):** `divineValue(item)` = chaos value / the Divine Orb's chaos value.
  - Table: a sortable **Divine** column ("<0.01" for tiny fractions).
  - Detail header: the Divine price first when the item is worth ≥ 1 div; the stack line too.
  - Chart: a **Divine** denomination button. Past points are converted with the Divine Orb's own hourly snapshot nearest to that moment (within 3 h; else today's rate), `divineChaosAt`. Items worth ≥ 1 div open in Divine; others keep the most-traded denomination.
  - **Chart tooltip shows every denomination** at the hovered point (`ChartDataPoint.alt`; daily PoE1 points take the other pair's value of the same day).
  - Axis precision: whole numbers from 1,000 up ("270000.00" before).
- **PoE2 7d / 14d / 30d / All charts** were empty (no poe.ninja PoE2 history was used). Since the price history redesign the same day they combine poe.ninja daily history with local snapshots: see "Price History".

### Trade Filters (Data-Driven) (Implemented Nov 30 2026)

**Goal:** match or exceed the trade site / in-game Market. Every filter GGG offers is available, including the ones future leagues add.

- **Definitions:** `services/trade_filter_defs_service.rs` loads `GET /api/trade2/data/filters` / `/api/trade/data/filters` (section titles, labels, `minMax`, `option.options`, `input`, `tip`, `fullSpan`). Startup order: disk cache `Data/TradeFilterDefs[Two].json` → API refresh (accepted only if it validates) → bundled copy `services/data/trade_filter_defs_poe{1,2}.json` (Nov 2026) when nothing else exists. Command `get_trade_filter_defs(is_poe2)`. Filter ids are unique per game (tested), so a filter's group is found by id.
- **UI:** `components/trade/TradeFilterSections.tsx` renders the definitions in the in-game layout:
  - sections with an on/off checkbox (→ `disabled: true` for the group);
  - "Label | Min | Max" rows in two columns (`minmax(320px, 1fr)`);
  - dropdowns for option filters, and a Listing dropdown (`query.status`: Instant Buyout = `securable`, the default);
  - Agora extras: values pre-filled from the item (item value as the Min placeholder), row checkboxes, scroll-wheel steps, active counts, and relevant sections/filters only unless "Show all filters" is on (`isGroupRelevant` / `isFilterRelevant` in `utils/tradeFilters.ts`; unknown future sections appear only under "Show all").
- **Bindings** (`bindingFor` in `utils/tradeFilters.ts`): a GGG filter id is bound to Agora's typed, item-aware state only where the backend's typed builder actually emits it for that game. `STAT_BINDINGS` maps to `StatFilters` (ilvl, defences, DPS, map stats, requirements, sockets…), `TOGGLE_BINDINGS` to tri-state `SearchToggles`, plus rarity and category. Everything else is **generic**: `FilterSelectionState` → `toApiSelections()` → backend `FilterSelections`, keyed by GGG ids. `TradeRequest::to_json()` merges selections over the typed filters (a selection wins), and `search_for_purchase` strips the user's status/seller from them.
- **Sections open only when they have an active filter** (Dec 5 2026, user's request: Armour / Equipment Filters opened for every armour piece with nothing ticked, pushing the mods out of view). `TradeFilterSections` `isOpen` = the user's choice, else an active filter (`groupActiveCount`), sticky for the item (`autoOpened`: unticking the last filter doesn't fold the section away); `isGroupOpenByDefault` now only opens Type Filters when there's no item (manual search). **A section with nothing set is shown unticked and muted** (`tf-section--idle`: transparent card, `--text-3` title; no opacity fade), same day, user's request: "focus only on the filter sections being used". It's a display state, not stored: setting one of its filters makes it a used (ticked) section; ticking an idle section only opens it; unticking a used one is the old "Section off" (kept but not searched). Values inside stay for when the user picks them. **A filter in use is filled** (`.tf-row--active`: `--accent-soft` fill + `--accent-line` edge, label `--text-1` semibold; same day, user's request: the gold border alone didn't stand out), and so are the Type Filters boxes when set (`.item-search-chip--active`: Item Category, Search Items). Theme tokens only, so each theme fills with its own accent; contrast audit clean in all four. **Searched mods and pseudo stats are filled the same way** (`.mod-row--on`, ModRow / PseudoModList; same day, user's request): only in the price check (not where `showTierHighlight` paints the row's tier colour, nor unsearchable rows); declared before `.mod-row--negative` and the `!important` tier highlights, so those keep their meaning; Foulborn / veiled text keeps its colour; hover deepens the fill (`color-mix` of `--accent`). **Influence (PoE1) is drawn like the GGG sections** (same day, user's request: it had no on/off box and an always-tinted header, because it was Agora's older `FilterSection`, written before the sections came from GGG's definitions; GGG's filter list has no Shaper / Elder / Conqueror filter, Agora searches them through pseudo stats). `TradeView` `InfluenceSection` uses the `.tf-section` markup and states (idle while every influence is Any, ticked once one is set, unticking a used one = off), and set chips are filled (`.search-toggle--tristate-yes / -no`: `--accent-soft`, the value keeps its green / red). **Off** is `influenceOff` in AppRefactored: `searchTogglesForSend` sends the six influences as "any" for Search and `build_trade_query` (Save, Live) while the chips keep the choices; reset with every fresh set of toggles (new item, Clear, editing a saved search). Checked in the preview: off sends shaper "any", on again "true"; audit clean in four themes. The old `FilterSection` component and its 14 CSS rules were removed.
- **Rules:**
  - A filter rendered as generic must never also be sent by the typed path invisibly. Imbued gems were moved to generic (`initialSelections` pre-sets `gem_imbued`) for that reason, and `initialSelections` also mirrors the item-implied PoE1 blighted/scourge values.
  - The Listing choice persists for the session (it starts at Settings → Search's Listing Type); other generic filters reset with each item and on Clear ("One listing per seller" comes back from its default).
  - Rarity ids are GGG's (`uniquefoil`, not the old invalid `foil`, which the backend now maps).
- **Tests:** `every_trade_api_filter_is_reachable_through_selections` (snapshot `POE1/POE2_API_FILTERS`; refresh it when a league adds filters), plus merge/override/disabled/status and invalid-id tests, and defs parsing/uniqueness tests.
- **Stat groups** (`components/trade/StatGroupsEditor.tsx`, `utils/statGroups.ts`): the item's mods, pseudo rows and Add Stat Filters form the main "and" group. Extra groups of GGG's types `and`/`not`/`if`/`count`/`weight`/`weight2` (Weighted Sum / v2) go as `StatGroupInput` (`stat_groups` param), validated (type whitelist, stat-id charset; empty groups dropped) and appended to `query.stats` by `to_json()`. Count/Weighted groups carry `value {min,max}`; Weighted stats carry `value.weight`. Lists use `<Index>` so edits don't remount inputs (focus loss).
- **PoE1 Sockets / Link Groups** are generic (they take R/G/B/W colour counts, `FilterValue.r/g/b/w`). `initialSelections` pre-fills them from the item (on at 5+). `typedStatFiltersForSend()` switches the typed `sockets`/`links` off so they are never sent twice. Selections merge **field-wise** over typed values (`apply_selections`).
- **Search Items** (TradeView `ItemSearch`, command `search_items`): uniques first (name or base matches, `gem_data_service::search_uniques`, from the trade items data `uniques` cache field), then base types. A unique sets `FilterSelections.name` (`query.name`) + `base_type_value`.
- **Number inputs** use `components/trade/NumberBox.tsx`: wheel only while focused; uncontrolled while focused, because a controlled `type=number` wipes "1." mid-typing.
- **Saved searches** and **live search**: see their own sections below.

### Result Cards (Redesigned Dec 1 2026 for comparison)

The old cards (Nov 30) repeated each searched stat's full sentence on every card, gave identical chips colour on every listing, and showed tiers twice. The redesign shows only what differs between listings; logic in `utils/resultColumns.ts`, layout in `TradeResultRow.tsx` / `ResultColumnsHeader.tsx` / `TradeResults.tsx`.
- **Columns = what the search filtered on.** `trade_api::result_columns(request)` (sent with `SearchResult.columns` and `LiveSearchInfo.columns`): every enabled stat of enabled, non-`not` groups (each stat key once **per line family**, with its trade wording), then numeric item filters with a min/max (`PROP_COLUMNS`: DPS, defences, Spirit, gem level, quality, ilvl). The header names each column once in the **trade site's own "#" notation** (`shortLabel`: "#% inc ES", "+# max ES", "+#% Fire Res"; familiar from the stat filters, and it keeps "% increased" and flat versions of a stat apart). `columnLabels` guarantees no two columns read the same (first test: two columns both read "ES"). Full text and searched bounds are in the tooltip; cards show only the numbers, right-aligned.
  - **Implicit and explicit of one stat are two columns** (fixed Dec 4 2026, user report: Astramentis, PoE2, "+# to all Attributes" implicit +7 and explicit +97; keyed by the stat alone, only the implicit got a column and the price-driving +97 had none). Columns are keyed by **line family** + stat (`trade_api::line_family`, TS `lineFamily`): explicit, desecrated, fractured and crafted are sources of one explicit affix (alternatives in a count group stay one column); implicit, enchant, augment, pseudo are separate lines. `ResultColumn.others` lists the other columns' families for the same stat, and `columnLines` never takes those lines (the implicit +7 can't land in the explicit column). `matched_mods` de-duplicates by stat id + text (it used text alone, so an implicit and an explicit reading the same would have lost one). The Compare tab's searched-stat rows are keyed by the column's id. Test `implicit_and_explicit_of_one_stat_are_two_columns`.
  - **Alignment:** every card and the header share one grid with fixed lead and price widths; cells are `auto-fit` tracks (min 70 px, capped at 130 px × columns via `--rc-ncols`), so they share the free space and wrap identically on every card. Narrow lists (container query `rclist` < 680 px) put the cells on their own row spanning under the price (`.rc__body` is `display: contents`); wide lists put them beside the name. Verified at 460 px and full width, text scale 100% and 150%: 0 misaligned cells.
  - **Cell value** (`cellFor`): lines of the stat (`MatchedMod.stat`), preferring the filter's own category (explicit filter → the explicit roll); several lines are summed and marked Σ. Multi-value stats show "2–63" and compare by their average (as the trade API does). Columns no loaded listing has are hidden.
  - **One row of columns only** (Dec 1 2026, after a 10-filter search wrapped into 3 rows nobody could read): `columnFit.ts` measures the header's value area (ResizeObserver) and `splitColumns` keeps as many columns as fit (70 px × text scale each); the sorted column always stays a column. The other searched stats are listed under each listing's values as **filled-in stat text** (`filledLabel`: "+#% Fire Res" + 40 → "+40% Fire Res"), which needs no header. **"Sort by +N more"** (`MoreSort` in ResultColumnsHeader.tsx) sorts by a stat that isn't a column, which then becomes one. **Since Dec 5 2026 it sits beside the detail level switch above the list** (user's request: in the Item column's header, where it had moved from an earlier line above the list that the user didn't find, it crowded the "Item" label in narrow lists); not in Detailed (its sort bar lists every stat). The "N beaten on price and searched stats" line above the list was removed the same day (user: no practical purpose; each beaten card keeps its mark). Labels are unique across all searched stats (`labelsWithin`).
  - **Category tags** (`categoryTag`): stats that aren't plain explicit mods carry their category as a tag on the column header and the stat text: PSEUDO (GGG's computed totals), IMPLICIT, AUGMENT (PoE2 runes / soul cores; RUNE in PoE1), CRAFTED, FRACTURED, DESECRATED, ENCHANT ... Pseudo filters were indistinguishable before (user feedback, Dec 1 2026). Two columns with the same label in different categories are told apart by the tag; in the same category they show the full wording.
  - **No tier colours in cells:** within one stat a higher tier always means a higher number, so tier colour only repeated the value. Tiers are in the expanded view.
- **"Beaten by X"** (`findBeaten`, Trade tab only, `sortedByPrice`): another listing costs the same or less (`comparablePrice`: base unit from live rates) and is at least as good on every column **and on the card's defences / DPS / Spirit** (`FACT_KEYS`), cheaper or strictly better on one (max-only filters: lower is better; a missing stat is worse). The facts were added after the first real test: a River Raiment with better searched mods but 424 ES was "beating" robes with 733 ES. It links to a listing nothing beats (beating is transitive), and clicking scrolls to it. **Only valid with price-ascending results** (normal and saved searches both send `price: asc`): later pages cost more, so a mark never has to be taken back on Load More. Never hide or fade a beaten listing: it only covers the searched columns. **Shown as a symbol since Dec 5 2026** (user: the words widened the item column): `BeatenIcon` (a falling trend line: this one is the worse deal; the first symbol, an arrow out of a box, read as a browser's "open in a new tab": user) in a small gold round button **at the item column's right edge** (`margin-left: auto`; Compact's tags line grows to reach it), so the marks line up down the list; **in Relaxed / Detailed on the name's row** (`beatenMark()` in `.rc__title`; on the tags line it made a second line and pushed the name off-centre beside the art; the name shortens with "…" before the mark; `fitItem` counts name + gap + mark) (`.rc__beaten`, 18 px × text scale; `aria-label` "Beaten by X: show it"; the tooltip names it and its price), the same symbol in the "N beaten" line above the list and in the guides' tips, so it explains itself. Compact's item column went from ~200 to 156 px in a quarterstaff search; icon contrast >= 5.5:1 in four themes.
- **Sort by any column** (header click, `ResultColumnsHeader` `onSort` → `resort_last_search`, 1 search): re-runs the shown search (`LAST_TRADE_REQUEST`) with another `sort`, so the order covers **every** listing, not just the loaded page. Like any table (`nextSort`): a new column sorts best first (desc; asc for max-only filters), Price cheapest first, and clicking the sorted header again reverses it (Price: most expensive first). Every new search starts cheapest first. "Beaten" marks only when cheapest first (`isCheapestFirst`). **Sort keys verified against the PoE2 API (Dec 1 2026):** `"stat.<filter id>"` for stats (`stat.explicit.stat_3372524247`: GGG sums the listing's lines of that category; `stat.pseudo.pseudo_total_elemental_resistance` works too) and the bare filter id for properties (`"es"`). `valid_sort_key` whitelists those shapes. In any other order the summary line says what the order is.
- **Status tags are on every card** (Dec 3 2026). History: tags every loaded listing shared were folded into one line above the list ("All 10 loaded: Desecrated", then "Every listing shown: Desecrated", leaving out tags the search itself required); the user found the line easy to miss, and it made looking for fractured mods harder. With the three-column card the item column has room, so `commonChips`, `chipsRequiredBy` and the line were removed. **Critical states come first** (`StatusChip.critical`: Corrupted, Mirrored, Split, Sanctified, Unmodifiable, Unidentified; Compact shows `StatusChip.short`, "Corr.", with the full label kept for screen readers, hidden visually). States come from GGG's item flags (`TradeResultItem.states`, `trade_api::ITEM_STATES`, from the Item object in `reference/`). "≈ value in base unit" only appears when the list mixes currencies.
- **Compact's item line never cuts anything** (Dec 3 2026; with the tags back on the cards, words like "Desecrated" ran off the one-line item column and names shrank to "Hate …"). (1) **Letter tags** in their colours (`StatusChip.short`): F Fractured, D Desecrated, S Synthesised, U Unrevealed, M Mutated (PoE1 Fb Foulborn), two-letter influences (Sh El Cr Hu Re Wa, Ex Searing Exarch, Ea Eater); the critical ones keep "Corr." / "Sanct." …; the full label stays for screen readers (visually hidden). (2) **Folding** (`TradeResultRow` `fitLine`, a ResizeObserver on the item column): what doesn't fit beside the name's minimum folds into a dashed "+N" whose tooltip lists it (mechanics as coloured badges); priority: critical tags (never folded), mechanics, influences, then the facts (ES …). `statusChips` is in that order now. Widths are measured while shown (everything is, before the first fit; again after a detail-level change). (3) **The name keeps ~9–10 characters** (`min-width: 6em`; em already follows the text scale: never multiply em by `--text-scale`); only if what can't fold (critical tags, "Beaten") + "+N" doesn't fit does it go to 2.5em (`rc--tight`; was 3em; since Dec 5 2026 also for a listing with nothing to fold, whose "Beaten" was clipped). Stacked Compact wraps instead of folding. Checked over 3 text sizes × 6 widths × 4 mode switches (72 combinations): nothing clipped by any ancestor, no critical tag folded, nothing folded outside Compact, rows one line in three-column lists.
- **No stat columns** (a search by name, e.g. a unique with more than 3 rolling mods, which `applyUniqueStrategy` leaves all off): the header is always shown and its stats area says "No stats searched: the listings aren't compared on their rolls." with an **Adjust filters** button (`ResultColumnsHeader` `emptyNote`). Before, the stats column was simply empty (user screenshot, Ingenuity). The Live feed doesn't pass it (a feed mixing searches lists the searched lines as text).
- **A unique's rolls are always result columns (Dec 3 2026):** every rolling mod of a unique (one with a copied range, `hasVariableRoll`) is shown as a column **without narrowing the search**, filtered or not: switching a roll off keeps its column, it just stops filtering. `smartDefaults` `compareIndices` → App `comparedMods` → `search_trade` / `build_trade_query` `compareModIndices` (minus the enabled ones); the backend (`build_full_request` → `compare_group`) puts those stats in a **`count` group with `min: 0`** and no values: it matches every item (**verified live**, PoE2 Hardcore, Ingenuity's five rolling mods: 1,127 listings, the same as by name alone), yet the stats are searched, so `result_columns` / `matched_mods` show them (columns, sortable). The summary line says "N rolls shown" (`summarizeQuery`), not "stat filters". **They're not marked as filtered in the expanded view** (fixed Dec 5 2026, user: "A stat your search filtered on" showed on rolls the Filters tab had off): `searched_stat_keys` keeps the compare group's stats (`count`, min 0, no max: `is_compare_only_group`) with the `SHOWN_ONLY` prefix "~"; `matched_mods` and `pseudos_param` take both (`is_searched`), `mod_details`' `searched` only real filters. Test `compare_only_stats_are_matched_but_not_marked_filtered`. Uniques with ≤ 3 rolls still filter them at the item's own rolls; with more, none are filtered (before, a unique with more than 3 rolls searched nothing and the results showed no rolls: user report, Ingenuity). **No control of its own:** a "Compare" button on each mod row shipped first and was removed the same day; the user found "compare vs. switch on" confusing ("if I don't get it, others won't either"). The switch keeps one meaning: only show items at least this good.
  - Why not "filter at the bottom of the roll range": tried first; the backend bounds are right (test `unique_range_bottom_bounds_reach_the_api_unchanged`) but live (PoE2 Hardcore, Ingenuity) it **did** narrow: 1,127 listings → 608 with five range-bottom filters, 653 with the three whose range excludes 0, ~690 with any one. A roll of 0 in a range crossing zero has no mod line, and permanent leagues keep old versions of a unique without the current mods.
  - **Live checks in bursts trip GGG's limits.** 13 ad-hoc searches in ~4 minutes (outside Agora's limiter, same IP) got a 429 with `Retry-After` and no `X-Rate-Limit` headers, and blocked Agora's own searches for ~8 minutes (`RateLimitState.json` `emergency_stop_until_ms` shows the end). Space ad-hoc trade searches ≥ 10 s, stop at ~8, and never retry before `Retry-After` has passed (a retry can extend it).
- **poe.ninja's price in the price summary** (Dec 3 2026): a quick check (Ctrl+Shift+D) opens on the results, so the unique price card on the Filters tab was missed. `PriceSummary` shows "poe.ninja 2 ex" after the search's own figures (divider; alone when the search found nothing), with listings, 7-day change and age in its tooltip, **only when the search is for that unique** (query name = the lookup's name), so a saved search for another item can't pick it up. Same headline as the card (`UniquePriceCard` `headline`).
- **Value sources** (Dec 3 2026, user's idea): a stat value from a mechanic (`Cell.source`: fractured, desecrated, crafted incl. PoE2 essences, mutated / PoE1 Foulborn; from `MatchedMod.kind` / `.mutated`, `lineSource`) is **coloured like its tag and underlined** (colour is never the only cue), in columns, overflow lines and Compact's "+N" tooltip, with **the tag as a badge in its tooltip** (`withSourceBadge` writes "⟦fractured⟧"; `TooltipLayer` draws known tokens as `.tip-badge--<source>`, plain text otherwise). **Coloured in every column**, also one searched as that category (Dec 3 2026: that exception left a Desecrated-searched column the only plain one while all its values were desecrated, user screenshot; the header tag says what was searched, the colour where the value came from). Not coloured when summed parts (Σ) come from different sources (the tooltip lists each part with its badge). Fractured uses #d4b26a (the game's #a29162 read as dimmed next to the other values; the card's Fractured tag uses it too); all four colours ≥ 4.8:1 on every row surface. Checked: node tests of the rules, a rendered preview in all three modes (computed colours, underline, badges in tooltips).
  - **The mechanic's letter beside the value, not in the name column (Dec 5 2026, user's request: the stat columns have room, the name column doesn't):** a value from a mechanic carries a letter badge (`SourceBadges` in TradeResultRow, `sourceShort`: F fractured, D desecrated, C crafted, M mutated / PoE1 Fb), **before** the value in a column so the numbers stay right-aligned, after it in Relaxed's overflow lines; mixed sources (Σ) show each letter (`Cell.sources`). The card's Fractured / Desecrated / Mutated tag then leaves the name column (`SOURCE_CHIP`), **only when a shown value carries that badge** (Compact's "+N" stats don't count: they're hidden): a fractured mod that isn't searched keeps the tag. The states that lock the item (Corrupted, Mirrored, Sanctified, Split, Unmodifiable, Unidentified) and Synthesised / Unrevealed / influences stay. The underline under coloured values was dropped (the badge is the non-colour cue). Checked in a temporary preview: Compact and Relaxed, 3 and 5 stats; badge contrast >= 5.1:1 in all four themes. **Untested in the app.**
- **Card facts** (`cardFacts`): DPS / defences / Spirit (gems: level + quality) unless they are columns. Item level and quality moved to the expanded view. **Since Dec 5 2026 (user's request: in Compact they folded into a "+1" that hid them) they're not on the card:** searched item stats are columns and come **first, before the mods** (`trade_api::result_columns` puts the prop columns in front; test updated), and unsearched ones are in **the name's tooltip** (name, base in Compact, "Energy Shield: 733" …; `nameTip` in TradeResultRow, read out for screen readers) and the expanded item panel. **Gems keep level / quality on the card** (they identify the gem). Age is always relative ("75d", italic and dimmer over 30 days, full date on hover). Buy stays quiet until its card is hovered or focused.
- **Fractured per mod (fixed Dec 2 2026):** PoE2 puts fractured mods in `explicitMods` with `domain: "fractured"` / `flags.fractured` (verified with a live-search fetch), exactly like desecrated ones; PoE1 lists them in `fracturedMods`. The FRACTURED tag only checked the PoE1 section, so PoE2 fractured mods were never tagged while the card said "Fractured". `isFracturedLine` (`resultColumns.ts`) checks both, for the expanded view and the Compare tab ("fractured" under the value, like "desecrated"). **When adding a per-mod tag, check both the section (PoE1 arrays) and the domain (PoE2 object format).**
- **Corruption enchants (PoE2, Dec 2 2026):** a CORRUPTION tag on enchant lines that came from corrupting the item ("Corruption Enhancement" in the advanced copy). **The trade data doesn't say so** (`domain: "enchant"`, no source, no mod name), so it is inferred (`isCorruptionEnchant`): PoE2, item corrupted, and the line is neither an anoint ("Allocates …") nor a waystone/tablet line ("… Area / Map"). Basis, RePoE poe2 mods vs. the trade site's 1,001 enchant stats: 875 anoints, 13 area/map lines, 101 corruption enhancements (108 `generation_type: corrupted` item mods), 11 with no current source (likely older corruption mods: "Charms gain # charge per Second", "Meta Skills gain #% increased Energy" …). The tag's tooltip says it's inferred.
- **Desecrated per mod:** every desecrated line carries a DESECRATED tag (expanded view, Compare tab), also when the whole item is desecrated (the trade site marks each one). It used to be tagged only on items mixing desecrated and plain mods, so on fully desecrated items you couldn't see which mods they were.
- **Every item detail in the expanded view (Dec 5 2026, user: half the pane was empty and the item's ES / armour / quality were missing):** **Layout (user's, same day): top to bottom** the item panel across the full width (`.rd__item`: base type + item class (GGG's first property without values) + the states that **lock** the item at the right (`lockChips`; the mechanics' tags are on their mods), then every property as "Label value" pairs in columns across (`.rd__props`: auto-fill 150 px × text scale; Requires spans two; a value goes under its label rather than breaking)), then the mods. **The listing is ↻ alone in the gutter left of the item panel** (under the card's star; `.rd__check`, absolute in `.rd`, whose left padding grows with the text size): seller, listing date and the last check's result are in its tooltip (`listingTip`) and its `aria-label`; its ring turns green after "still listed", amber after a failed check; never `disabled` (a disabled button gets no hover, so no tooltip), `aria-busy` while checking; without a re-check an "i" carries the tooltip (user, same day: first a muted line at the bottom right, then into the tooltip). **Prefixes / Suffixes run best tier first** (`withRuns(lines, side)` sorts by `sideTier`: the best tier on that side, "P4 + P2" = 2; a hybrid's run by its best line; no tier / "P0" last; ties keep the listing's order). **Enchant, Implicit, Augment / Rune, Utility, Scourge are one row each** (`INLINE_GROUPS`, `.rd__inline-groups`: the label in a column, the lines flowing across and wrapping; a searched line gets the gold left edge), since they're short and have no tiers; Explicit (uniques' mods), Crafted, Fractured, Desecrated without a side stay lists (same day, user's request). **No note** (it only repeats the price). Properties as the game writes them (`{0}` placeholders filled; GGG's value types coloured: 1 augmented = the game's blue `--poe-rarity-magic`, 4-7 fire / cold / lightning / chaos), weapon DPS / pDPS / eDPS (computed, italic label), item level, sockets, requirements. Values the card shows are repeated on purpose (Compact folds them). Backend: `TradeResultItem.requirements` (same shape as properties), `.sockets` (`format_sockets`: PoE1 "R-G-B B", PoE2 the count; test `sockets_are_written_like_the_game`), `.note` (unused since the layout change). Detailed's Prefixes | Suffixes side by side from 680 px (the panel is above them). Audit clean in four themes (lowest: the Corrupted tag on the panel, 4.51:1 in Agora Light). **Untested in the app** (real property names / value types of PoE1 and PoE2 items, gems, flasks, maps).
- **Relaxed / Detailed: an item-stat column, no base type (Dec 5 2026, user's request):** between the name and the searched stats, **weapons show pDPS / eDPS / DPS, armour AR / EV / ES** (`factColumns`: only values some listing has, minus those already a column), one value a line with its short label, **each value a sort button** (the same re-sort as a column header: a prop column whose GGG sort key is the bare filter id; active = gold + ▼/▲; the card doesn't expand on the click). **Fitted** (`--rc-facts-fit`: the widest "label value" + padding + a divider on its right, like the item column's; was a fixed 84 px, too wide: user), its own track in wide lists, header "DPS" / "Defences" centred; stacked lists put the values in a row under the name (header cell hidden). **Compact (same day, user: the name took most of the room):** weapons show only the total DPS, armour AR / EV / ES, **side by side, one sub-column each** (`--rc-fact-w`: the widest value or header label), the labels in the header as sort buttons (`.rc-head__fact-key`; the rows hide them, except stacked rows, which have no header); pDPS / eDPS stay in the name's tooltip, and the DPS value's own tooltip breaks the total down ("Physical: 0 · Elemental: 414", plus Chaos when there is some; `breakdown` in TradeResultRow, only while pDPS and eDPS aren't shown beside it; user, Dec 5 2026; untested in the app). And **Compact's item column is fitted too**: no wider than its name + tags need (`min(--rc-item-fit, …)` in the stats-first clamp), from each row's `data-need` (TradeResultRow `fitLine`: the name in full + every tag at its full width, NOT the visible line, which shrinks as tags fold and would shrink the column, folding more). The layout choices count the sub-columns (`listLayout.ts` `factsWidth`: ~40 px × text scale each, in `fitsWide` and `compactBuyIcon`). The name's tooltip no longer repeats them. **The base type left the card** in every density (name's tooltip and the expanded panel have it), **the item column is fitted too** (`--rc-item-fit`, Relaxed / Detailed wide lists: the widest name (`scrollWidth`) or tag line, 110-300 px × text scale; `clamp(150px, 28%, 260px)` until measured), the searched stats get all the width left (the `.rc__cells` cap of max(columns, 2) × 130 px is gone, so no empty gap before the price), **every column header is centred over its column and the stat values under it** (the end of components.css), and the art sits against the name (`.rc__lead` space-between). Checked in a preview by measurement (art 10 px from the name, column order, header aligned, sort toggles, 520 px stacked, 150% text no overflow; labels >= 5.3:1 in four themes); screenshots of that preview kept timing out. **Untested in the app;** GGG accepting `ar` / `ev` / `dps` / `pdps` / `edps` as sort keys is assumed from `es` (verified Dec 1 2026).
- **Item art with sockets in the expanded view (Dec 5 2026, user's request: like the trade site and the game):** `components/results/ItemArt.tsx`, left of the stats in the item panel (`.rd__item--art`). GGG's art is the bare base (its image address only encodes base, size and realm), so the sockets are drawn from the listing: **PoE1** on the item's cells in the game's snake order (row by row, every other row reversed; a short row centred), rings in the socket colour, a link bar from rim to rim between sockets of one group, the gem's art inside; **PoE2** a centred row of rune / gem / jewel sockets with the rune / soul core / talisman art. Each socket's tooltip: what's in it and its lines, or "Empty … socket". Size: the game's 47 px a cell, capped at **88 px tall** (`maxHeight`; was 150, then 104: a tall staff left empty space beside the panel's stats, ~84 px; user, Dec 5 2026), so a 1x4 staff is 22x88 with 14 px sockets. Colours: shared `--art-socket-*` tokens (the art is the game's dark picture in every theme, so the sockets look like the game's too). Backend: `TradeResultItem.w / h` and `socket_slots` (`socket_slots()`: GGG's ItemSocket `group` / `sColour` / `type`, and each `socketedItems[]` entry placed by its `socket` index, else the first free socket; name, art (`is_item_art_url`), implicit / explicit / enchant lines); test `socketed_items_land_in_their_sockets`. Checked in a preview with real GGG art (PoE2 2-socket helmet with a rune, PoE1 6-socket R-G-B B-W W, a 1x3 item). **Untested with real listings:** PoE1 gem fields (no PoE1 socketed listing in the logs yet), PoE2 jewel / gem sockets, and the `socket` index's presence.
- **The deal panel fits its content (Dec 5 2026, user: unused space between Purchase and the price):** `listFit.ts` (was `dealFit.ts`; now also fits the item and item-stat columns) measures the list's widest price line, Purchase button and header label (each `width: max-content`, so no feedback) and sets `--rc-deal-fit` on the list; the `.rc` grid uses it before the fixed `--rc-deal-w`. Purchase sits right beside the widest price, prices and buttons still line up. Re-measured on list / price / button resize and on new rows (Mutation + ResizeObserver, one rAF). **Bug the same day (user: the price column grew without end on a price check):** the header's sort button is `width: 100%` of the panel and was measured, so every fit widened it and the next fit widened the panel. Now only content-sized elements are measured (the header's label + arrow spans, "Price" `flex-shrink: 0`). **Never measure an element sized by what you're sizing.** **Second loop the same day:** the item column grew to all the free room in Relaxed, because `fitItem` measured tag lines with their margins, and the beaten mark is pushed right by `margin-left: auto` (its margin = the column's free space). Tag lines are now measured without margins. **Never count an auto margin.**
- **Hybrid affixes in the expanded view (Dec 5 2026, user: "Heavenly" = 35% increased ES + 32 max Mana showed as two P2 rows and read as two mods; the "3 of 3" count was already right):** in Prefixes / Suffixes, lines fed by the same named affix(es) (`affix_names`) are put together (`withRuns`) and drawn as one run: the tier badge once on the first line, a connector down the tier column (└ on the last), a "Hybrid" tag, a tooltip naming the affix ("One affix, "Heavenly" (P2), gives several lines: it counts once"), "(same affix)" for screen readers. A line made of two affixes ("P4 + P2") groups with the other line those same affixes feed.
- **Expanded view** (`TradeResultDetail.tsx`, from `TradeResultItem.mod_details` = `trade_api::mod_details`): one meta line with nothing the card shows; Enchant / Implicit / Augment; **Prefixes / Suffixes with "n of max"** (magic 1, rare 3, jewels 2; a hybrid affix counts once via `affix_name`); per line the tier, the **roll range of its tier** and a mark on searched stats. Ranges come from `magnitudes` (object format: the entry's `mods[]`; PoE1 strings: `extended.mods[<category>][i]` via `extended.hashes`), summed over the affixes feeding a line, and **kept only when every number in the line falls inside its range** (`checked_ranges`): some stats are stored per minute or negated. Desecrated is tagged per line only when the item mixes desecrated and plain mods.
- **Live feed:** columns only when the visible feed comes from one search (different searches filter on different stats); otherwise the searched lines are listed as text. No "beaten" marks there (the feed is a sample, not price-sorted).
- The price shows **≈ value in the game's base unit** (PoE2 ex, PoE1 c, `priceInBase` from the live currency rates, `CURRENCY_NAMES` maps trade currency ids).

**Detail level (Dec 3 2026, user's request)** (`utils/resultDensity.ts`, `DensitySwitch.tsx`): three icon buttons right of the summary line above the list (`.rc-toolbar`; a radio group, arrow keys), the list gets `rc-list--<density>`, so the header and every card change together. **Trade results and the Live feed each have their own switch and choice** (`localStorage` `agora.results.density` / `agora.live.density`; `DensitySwitch list="live"` at the end of the feed's tool row). In the Live feed's Compact, the search name / age / deal badge move from the line above the card to the start of its meta line (`TradeResultRow` `metaLead`).
- **The deal panel (Dec 3 2026, user feedback: "the price, refresh and purchase buttons make sense together, but they should be clearly set apart from the stats", and Price sort had disappeared):** every card is `[lead | name, meta, values | deal]`. `.rc__deal` holds the price over ↻ + Purchase, is its own grid column on every card at every width and detail level (`--rc-deal-w` 132 px × text scale + 12), reaches the card's edges (negative margins = `--rc-pad-y` / `--rc-pad-x`) with a divider and its own tint, and **the stat values never run under it**. The header's `rc__deal rc-head__price` holds **Price ▲ / ▼, always shown** (it was hidden whenever the list stacked, so stacked lists couldn't be sorted by price). History the same day: buttons under the price (a whole row each) → their own column left of the price, with the values spanning under both when stacked (stats and price ran together) → this.
- **Three columns (user's layout, Dec 3 2026):** from 560 px every card is **item | searched stats | deal**: the item column (`clamp(170px, 32%, 300px)`: name, base, facts, chips, age, wrapping inside it), the stat columns (overflow stats listed under them, `splitColumns`), the deal panel. `rc-list--wide` = `listLayout.ts` `fitsWide` (width ≥ 560); narrower lists stack (name + meta, then values, beside the deal). Replaced the same-day rule "wide only when every column fits beside the name", which stacked a 6-stat search even at 1,100 px.
- **Consistency pass (Dec 3 2026, user's requests):** the item column has a **full-height divider** like the deal panel's (item | stats | deal; header and cards line up). The item's details (ES, Corrupted, Beaten …) are **always on the second line**, in every mode: Compact used to put them on the name's line and wrap only long names, so cards differed. **The listing's age moved to the expanded details** (with the seller: it informs, it doesn't decide). **"Purchase Now" → "Purchase"** (other states shortened too: Traveling…, Log in, Retry; the tooltip has the full text). The deal panel is 104 px × text scale + 12 (price over the buttons); **lists 900 px and wider put the price beside the buttons** (188 px × text scale + 12, container query), decided per list so every card matches. Where ↻ belongs was left open for the user.
- **Re-checking (Dec 3 2026):** ↻ left the cards; "Check if still listed" is in a listing's expanded details (`TradeResultDetail` `onRefresh`, beside seller / listed), and **its result is shown there too** ("✓ Still listed · 14:32" / "Couldn't check"; on the card it took the one-line item column's room and folded the ES value). Only **"No longer listed"** stays on the card (it decides whether you can buy). A "↻ Re-check listings" button above the list (every loaded listing, 10 per request) was added and **removed the same day**: the user found it redundant with re-running the search (the Search tab) and it cost item-column room. Purchase already detects a gone listing.
- **Compact is a table (Dec 3 2026; user: Relaxed and Compact looked almost the same):** one line per listing on every row (28 px at 100% text): rows touch with zebra stripes, the name and its details share the line (the details never shrink, the name gives way with "…"), critical tags use short labels (`StatusChip.short`: Corr., Mirr., Sanct., Unmod., Unid.; tooltip full), stats that aren't columns become a "+N" marker in padding reserved after the last column (header too, so columns align; `columnFit` measures the content width), stat cells 58 px (`COMPACT_CELL_MIN_PX`), price beside Purchase at every width (deal 140 px × text scale + 12), item column `clamp(220px, 34%, 340px)` × text scale, three columns from `480 × text scale + 70` px (`fitsWide`). Relaxed keeps cards with gaps, two lines, base type, full tags, "≈" / "was" lines, overflow stats as text. Stacked Compact (narrow lists) wraps its details rather than clipping a tag.
- **Compact puts the stats first (Dec 5 2026, user: rare names are random, the mods always matter; the item column took 34% and cut the header labels with two stats at ~680 px):** the item column gets what the searched stats leave: `clamp(--rc-item-min 100 px × scale (was 170, then 140: still too wide, the stats were squeezed first; 100 fits a few letters + one short tag, "Corr." / "Beaten"), 100% − --rc-stats-want − 14px, 340 px × scale)`, where the stats want 120 px × scale + 12 per **searched** column (at least two) + the "+N" room. It uses the total searched count (`--rc-total-cols` on the list), not the shown count, so `columnFit` can't feed back into it. **Then Purchase gives way:** when the name is at its minimum and the stats still get less than they want (or the list is stacked), the list gets `rc-list--buy-icon` (`listLayout.ts` `compactBuyIcon`, numbers kept in step with the CSS) and Purchase shows only a cart icon (`PurchaseButton`: icon + label span, the label kept for screen readers; tooltip and state colours unchanged), deal 108 px × scale + 12. Compact only; the Compare tab's button keeps its label. **Compact stays three columns down to ~370 px × text scale + 80** (`fitsWide`; was max(560, 480 × scale + 70); Dec 5 2026, user: at ~560 px the list stacked, squeezing the stats under the name with the space before the price empty): the name gives way ("…", the tooltip has it), the stats keep their columns. Checked in a temporary preview: 2 / 3 / 5 stats at 500, 700, 760, 1300 px and 150% text (labels whole at 700 px with two stats; the icon from ~684 px with two stats at 100%). **Untested in the app.** **One-stat searches (fixed Dec 5 2026, user screenshots: a body armour search on one stat, with AR / EV / ES):** (1) the stats wanted at least two columns' worth (`--rc-stats-want`, `statsWant`), which with the AR / EV / ES sub-columns squeezed the names to their minimum ("Plague Cur…") beside a half-empty stat column; now one column's worth per searched stat (the item column is capped at its names' need anyway, `--rc-item-fit`). (2) `fitsWide` counted two stat columns for any search and ~40 px a fact, so that list stacked at ~560 px (name, then the values on a line of their own); now it counts the searched columns (at most two) and ~32 px a fact (`createListLayout`'s third argument): one stat + AR / EV / ES keeps three columns from ~525 px (was ~607). (3) `fitFacts` counted the column gap of Compact's hidden "AR" label in every sub-column (+6 px each); now only the parts shown. **Untested in the app.** **Then measured (same day, user: at the narrowest three-column width the stat column still had ~120 px free):** `createListLayout` measures, while Compact is in three columns, how much the item column (down to 100 × scale) and the stats (down to one column, two when two or more are searched, + the "+N" room) could still shrink, and stacks only below that width (`measured`, keyed by columns / facts / text scale; the estimate, now 214 × scale + 80 + the stats + the facts, only until a first measure). Stable: once stacked nothing is re-measured until the list is wide enough again. **Sort reset:** the sort note above the list ("Sorted by EV, highest first …") has a **Cheapest first** button (= a Price header click, which from any other sort goes back to cheapest first), and names an item-stat sort by its label ("EV", was the raw key "ev"). **Untested in the app.** **The "+N" room only when a stat is folded (same day, user: an empty strip before the price with one searched stat):** Compact reserved 30 px × scale after the last stat column on every list; now only while some searched stat doesn't fit as a column (`rc-list--more`, TradeResults / LiveView). The stats' wanted width counts it only with two or more searched stats (`--rc-more-room`, `statsWant`, the layout measure), so it never depends on what columnFit fitted (no loop). **Untested in the app.**
- **Compare star redesign:** an SVG star (was a ☆ glyph in a circle that read as a radio button): outlined, gold-filled on a bronze tile with a short pop when starred; **starred rows get a gold bar on their left edge** (`.rc--starred::before`).
- **Checked** on a temporary page with a script over 3 text sizes × 6 widths × 3 modes (54 combinations): no stat under the deal or over the item column, no tag clipped by any ancestor (the first check only compared with the item column and missed tags clipped by a shrinking details line), headers aligned. Known limit: changing the text size doesn't re-evaluate the three-column switch until the list next resizes.
- **No expand arrow** (user's request): the lead column holds only the **compare star**, now a 24 px round button (bronze plate + gold star when on). Expanding is a click on the card; on hover a tab with a chevron slides out of the card's bottom edge (`.rc__expand`, straddling the gap to the next card so it covers no text) and a bronze line grows along the edge (`.rc::after`). The tab is a real button: the keyboard control (shown on `:focus-visible`), `aria-expanded`, pointing up while open.
- **Relaxed** (default): stacked = name + meta, then the values, beside the panel (price top, buttons bottom); wide = name/meta and values side by side.
- **Resizing (fixed Dec 3 2026, user screenshot at ~560 px):** (1) **the list could get stuck at one column**: `.rc__cells` was capped at `columns × 130px`, and that capped header area is what `columnFit.ts` measures; one column = 130 px never measured room for a second (82 px), so after any narrow moment (a resize) it stayed at one column at every width. Cap is now `max(columns, 2) × 130px`. (2) Compact in narrow lists put the values beside the buttons and showed fewer columns than Relaxed (3 vs 5 at 560 px): narrow Compact is now "name + meta | buttons | price" over full-width values; under 460 px the buttons drop under the values. (3) Prices from 1,000 showed "1.0k" / "1.1k" (`formatPrice`), hiding up to 50 of the unit and disagreeing with the summary's "1,075": whole numbers now, "k" only from 100,000. Checked on a temporary page: column counts after narrowing and widening again (560 → 250 → 560 → 1000 px: 3, 1, 3, 4).
- **Overlaps (fixed Dec 3 2026, second screenshot, Compact at ~810 px with a long desecrated stat):**
  - **Wide vs stacked is measured, not a breakpoint** (`listLayout.ts` `fitsWide`, class `rc-list--wide`, Trade results and Live feed): values sit beside the name only when **every** searched column fits there (name column `clamp(190px, 44%, 400px)` + buttons + price). The old 680 px container query, with the button column added, gave 3 columns + text lines at 810 px where stacked fits all 6–7. Keep `fitsWide`'s numbers in step with the CSS widths. With 6 stats: stacked up to ~1,200 px.
  - Stats that don't fit as columns (`.rc__extra`) are capped at the values area: the text wraps (Compact: cut with "…", the tooltip has it), the category tag never goes. A long trade wording ran under ↻ / Purchase.
  - The "Sort by +N more" select is capped at its column (`min(220px × scale, 100%)`): a native select is as wide as its longest option.
  - Compact said only "Beaten" (the name in the tooltip); since Dec 5 2026 every density shows a symbol instead (see "Beaten by X").
  - Checked on a temporary page with a script measuring overlaps (extras / meta / cells vs buttons, buttons vs price, sort menu vs labels) at 420–1400 px in all three modes: none.
- **Compact**: stacked = two lines (name + meta, values) beside the panel's two (price, buttons); wide = one line, the panel's buttons and price side by side (price at the right end under the header's Price, fixed width so the buttons line up). Lead buttons side by side, name + meta on one line (the meta **wraps under the name instead of being cut** when it doesn't fit: critical chips must show; seen at 150% text). Base type, "≈" and "was" move to the name's / price's tooltips; "✓ Still available · checked 14:32" becomes "✓ 14:32".
- **Detailed: the detail panel IS the card** (Dec 5 2026, user: the summary row above it repeated what the panel shows, confusing to scan): no summary row (`TradeResultRow` skips `.rc` when detailed) and no column header (nothing to line up with); `TradeResultDetail` gets `title` (the name in its rarity colour, **the lock tags right after it** (Corrupted …; the base line drops them then), "No longer listed", the beaten mark at the right), `deal` (price + Purchase, `.rd__deal` at the panel's right: `.rd__item--deal` lays out art | stats | deal) and `lead` (the compare star, above ↻ in the gutter). Starred = a gold bar on the card (`.rc-wrap--starred`), gone = the name struck through, Purchase lights up on the card's hover. **Sorting** moves to a bar in place of the header (`DetailedSortBar` in TradeResults: "Sort by" Price / the item stats / every searched stat, and a direction button; the same re-sort as a header click). The searched stats' values are the mod list's marked lines. The stats grid's column minimum is capped at the room (`min(150px × scale, 100%)`; it overflowed beside the art and deal at 520 px / 150%). Checked in a preview by measurement (layout, sort bar choices and reversing, 520 px at 150% with nothing overflowing); screenshots timed out. **Untested in the app.**
- **Detailed**: every card's `TradeResultDetail` is open (no expand button, the card doesn't toggle, no slide-in animation); wide lists put **Prefixes and Suffixes side by side** (`rd__group--<key>`, other groups full width), ~280 px per card instead of ~380. Applies to every loaded listing, not only the first ten.
- Checked by mounting the real `TradeResults` with sample listings on a temporary Vite page: all three at 1000 px, 520 px and 150% text; no console errors.

**Comparison (starred listings, Dec 1 2026)** (`ComparisonPanel.tsx`, built by `utils/compareMatrix.ts` `buildMatrix`): its own **Compare tab** in the Trade view (Filters / Search / Trade Site / Compare, badge = starred count). **While starred listings wait** (and another tab is open) the Compare tab glows softly: accent edge, a light accent fill, a soft outer glow (never behind the text) and the count as a gold pill (`trade-tabs__tab--waiting`, TradeView `compareWaiting`); it **pings once** (0.9 s) each time a listing is starred (`--ping`, restarted per star), no always-on motion (user, Dec 5 2026: the count alone was easy to miss in some themes). Contrast >= 7.3:1 in four themes. It used to sit above the results and pushed them down. Each listing's column has **Purchase Now** (`PurchaseButton.tsx`, shared with the cards: one purchase at a time), Show (switches to Search without re-searching, **expands the listing** and scrolls it to the top, below the sticky column header via `scroll-margin-top`; offered only while the card is loaded) and remove. Stars are cleared by a new search (as before) and kept by a re-sort. A decision matrix, one column per starred listing, rows grouped as:
- **Verdict:** "Beaten by" with the list's rule (`findBeaten`) among the compared listings;
- **Listing:** price (≈ base unit when currencies differ; best = cheapest), age, seller;
- **Searched stats:** every searched stat, including those that aren't list columns, with tier and category tag; best respects max-only filters;
- **Defences & properties:** DPS…item level (best = highest);
- **Affixes:** prefixes / suffixes "n of max" (open slots), T1 / T2 counts. Counted over **every source of every line** (`ModDetail.affix_names`): one line can come from two affixes (Victory Curtain: "+85 max ES" = Dazzling P4 + Archon's P2) and a hybrid affix feeds two lines. Only the first source name was kept before, so Archon's was missed ("2 of 3" instead of "3 of 3"). Each source counts on **its own side** (`ModDetail.affix_tiers`, `lineAffixes`): a line can be fed by a prefix and a suffix (PoE1 flat accuracy: prefix + "of Shining" suffix), and is then listed under both;
- **Status:** only states some listing has; **a state that locks the item** (`LOCK_STATES`: Corrupted, Mirrored, Sanctified, Unmodifiable, Unmodifiable except Chaos; not Split / Unidentified, which can still be modified) reads **"Locked"** in the warning colour on its tint, its row label too, and stays listed under "Only differences". Each locked listing's column head also has a red block with a lock icon, its states and "Can't be modified" (`.cmp__lock`, `lockChips`; user, Dec 5 2026: it must stand out). Contrast >= 5.4:1 in four themes;
- **Other mods:** every unsearched mod, aligned by `ModDetail.stat` (+ section), labelled with the trade template when the line matches it. Ranked by `modDirection` (Dec 1 2026; first shipped unranked): higher is better, except costs / requirements / reservation / damage taken / effects "on you" ("increased …" of those: lower is better) and downsides ("reduced X" of anything else, e.g. Movement Speed: lower is better). "reduced" of a harmful target (Attribute Requirements, Mana Cost) is good.

**Ranking rule (`row`):** highlighted only when listings differ. For "higher", a listing **without** the value counts as worse (20% quality beats none; it was skipped before, so a row like 20% / — / 20% showed no best). For "lower", missing values aren't ranked.

**Values at the template's "#" positions** (`trade_api::template_values` + `stat_template`, from the filter DB): "16% chance for Spell Skills to fire 2 additional Projectiles" is [16], not [16, 2] (it showed "16–2%" and compared the average). Used for `MatchedMod.values` and `ModDetail.values` / `template`. A line that doesn't match its template (e.g. "reduced" vs the template's "increased") falls back to every number.

Best cells are marked by colour, weight and a tint (not colour alone). "Only differences" hides rows where every listing is the same; group titles collapse. **Group titles are header bands** (Dec 5 2026, user: they looked like data rows apart from the arrow): the whole row is the button, a light tint of the theme's accent over the header's ground (`color-mix(--accent 10%, --surface-solid)`: no neutral surface token stands apart from the rows in every theme), strong edges above and below, a hover, a chevron that turns when folded, the label sticky when the table scrolls sideways. Label >= 4.69:1 in four themes. The table uses a fixed layout: labels 170 px, the listings share the rest equally and names wrap (2 lines). It scrolls sideways only below 100 px per listing (`--cmp-n`); before, names never wrapped and the table scrolled even with room to spare. Values from desecrated mods say "desecrated" under the tier. The tab bar wraps in narrow windows (4 tabs + Save / Live / Clear).

**`tsc` does not catch Solid compile errors.** A nested `<>` fragment inside an element passed `tsc --noEmit` but failed vite-plugin-solid ("Fragments can only be used top level in JSX"), which breaks the whole app. After JSX changes, also load the changed modules through the Vite dev server (each must return 200). Affix helpers (`maxAffixes`, `affixCount`, `affixLines`) and `comparablePrice` live in `resultColumns.ts`, shared with the expanded view and the list.

**Matched mods** (`trade_api::matched_mods`): searched keys come from the cached last request (`searched_stat_keys`: enabled stats of enabled, non-`not` groups). They are compared by the part after the category (`stat_key`), so an explicit search matches desecrated/fractured rolls. Line stat ids come from the object `hash`, or for plain strings from `extended.hashes.<category>[i][0]` (display order). `pseudoMods` are included. Each carries `id`, `stat` and the line's numbers (`values`) for the cells. **Pseudo values need `&pseudos[]=pseudo.<key>` on the fetch URL** (`pseudos_param`, added Dec 1 2026; verified: without it the fetch has no `pseudoMods` at all), so before that pseudo stats never reached the cards.

### Quick Price Check (Implemented Dec 3 2026)

For "what is this worth?" without the filter step. **Ctrl+D** (`quickcheck` hotkey; Ctrl+Shift+D before Dec 5 2026 and still for configs from before) runs the same item setup as the Filters price check (`run`, Ctrl+Shift+D) (`handleItemCopied`: smart defaults, Settings → Search defaults, item flags), then searches at once and opens on the Search tab (`runQuickCheck`). The Filters price check is unchanged. The Filters tab holds exactly what was searched: adjust and search again as usual.
- **Not searched on its own** (`quickCheckBlocker`, toast, stays on Filters): nothing copied, or a non-unique, non-gem item with nothing item-specific selected (no mods, base type, stat / pseudo / added filters), which would list every rare of the category. Currency and divination cards go to the Currency view as before. **No listings:** back to Filters with a toast.
- **Price summary** (`components/results/PriceSummary.tsx`, maths in `utils/priceSummary.ts`), above the results of **every** search. **Its price row is a filled band** (Dec 5 2026, user's request: the first check before scanning the listings): `.price-summary__prices` on `--accent-soft` with an `--accent-line` edge, prices 22 px bold in `--accent-text`, labels `--text-2` on the fill (`--text-3` was 4.49:1 there in Agora Dark); "Searched with" and the buttons stay plain below. Audit clean in four themes; wraps at 460 px. **Item art (same day, user's request):** every fetched listing carries GGG's `icon` (web.poecdn.com), which Agora used to drop; `TradeResultItem.icon` (only https on web.poecdn.com, `is_item_art_url`, the CSP's only image host) and `base_type`. The band shows the searched item's art from a listing of the same unique (query `name`) or, for a rare, the same base (query `type`); a search by category alone gets none (its listings may be other bases). The cards show each listing's art beside the compare star in Relaxed / Detailed (`.rc__art`; the lead column widens to 66 px × text scale for every `.rc` of the list, the header included, so columns stay aligned); Compact keeps its narrow lead and no art. The Live feed's cards get it too. Images come from GGG's image server, not the trade API: no rate-limit cost, ~5–20 KB each, cached by WebView2. The price check itself has no art (the item copy carries no image; the game files only give paths, not CDN addresses). Cheapest (the listing's own price), Typical (median of the 10 cheapest; mixed currencies compared in the base unit with live rates and said in the currency most of them use; none with < 3 priced or an unknown rate), N listed, and "Few listings: a rough guess" under 5. Price figures only when sorted cheapest first. Then "Searched with: <`summarizeQuery` line>" (tooltip: the other filters) and **Adjust filters** (→ Filters tab). Data comes from `SearchResult.query` / `searched_at`, kept in `searchInfo`.
- **Reuse:** a quick check reuses an identical search (same request JSON, game, league) answered within 3 min, **except a second press on the item just looked up, which searches afresh (Dec 5 2026)** (`QUICK_CHECK_REUSE`, `RECENT_SEARCHES` ≤ 20 in `trade_api`): no search spent, the first page is still fetched fresh. The summary then says "Search from N min ago" with **Search again** (a normal, fresh search). `LAST_TRADE_REQUEST` is set to the reused request, so purchase / re-sort / matching follow it.
- **Hotkey:** default enabled. `get_hotkeys` adds a new default **switched off** when an enabled hotkey already uses its combination (`merge_default_hotkeys`): poe.ninja's old default was Ctrl+Shift+D (disabled), now Ctrl+Alt+N for new installs. Settings lists Quick Price Check, Price Check, Quick Map Check, Map Check first (`HOTKEY_ORDER`). `copy_item_from_game` releases a held Shift before Ctrl+Alt+C (`release_shift_if_held`), and the released main key is now the configured one (was hard-coded D / X).

- **Lore behind an "i" on the Filters tab (Dec 5 2026, user's request):** a unique's whole description (it's all lore; unquoted lore is tagged `detail`, so the category can't tell it) and any item's `flavor` lines go into an `InfoTip` right after the name in `ItemHeader` (`lore` prop, 13 px × text scale); what isn't lore (a gem's description, a divination card's reward, a currency's effect) stays in the block under the mods (TradeView `descriptionLines`). As in the Currency view.

### Search Defaults (Settings → Search, reworked Dec 2 2026)

How each price check's search starts (`config_service::SearchDefaults`, frontend `utils/searchDefaults.ts`; every value can still be changed per search in the Filters tab).
- **Listing Type** (`listing_status`: securable = Instant Buyout (default), available, onlineleague, online, any; labels are GGG's): where the session's Listing choice starts. Changing it in Settings also changes the search on screen (`applySearchDefaults`).
- **One Listing per Seller** (`collapse_by_account`, default off): GGG's `trade_filters.collapse` ("Collapse Listings by Account"), set as a generic selection by `withCollapseDefault`, so it shows (and can be switched off) in the Trade Filters section. **`set_purchase_target` removes it**: the purchase search is narrowed to the seller and must list every one of their listings. *Unverified against the live API:* that GGG applies it to the search's result ids (the filter is in GGG's definitions for both games; untested from Agora).
- **Base Type** (`base_type_mode`: always / normal_magic (default) / never; `defaultBaseType`): maps and waystones always use their base; uniques search by name in the backend either way. Replaced the on/off `include_base_type`, which is still read for files without a mode (true → normal_magic, false → never) and kept in step on save (`SearchDefaults::normalized`, which also repairs unknown values).
- Include Category, Include Rarity, Search Fractured as Fractured: unchanged.
- **Search Desecrated as Desecrated** (`search_desecrated_as_desecrated`, default on, Dec 3 2026, user's request): off = every revealed desecrated mod starts searched as Explicit (any source), like Search Fractured as Fractured; set in `handleItemCopied` into the same `fracturedAsExplicit` set. Unlike fractured there is no item-level toggle to clear (Agora doesn't pre-set `misc_filters.desecrated`).
- **Considered and dropped:** a "Listed within" (`trade_filters.indexed`) default. The user: with Instant Buyout listings, how long an item has been listed doesn't matter.
- **Bugs fixed (Dec 2 2026):**
  - **Include Base Type did nothing for rares and jewels** (the items checked most): the lookup cleared their base type whatever the setting said. Now the three-way choice decides.
  - **"Search Fractured as Fractured" off still returned only fractured items:** the fractured mods were switched to Explicit, but the item-level "Fractured: Yes" toggle (set from the item) was left on. It's now "Any" when the setting is off, as when the mods are switched by hand.
- **Mods group (Dec 3 2026, user's choice: keep `smartDefaults.ts` as the engine, expose only real preferences).** `computeSmartDefaults(item, searchability, smartOptionsFrom(defaults))`; `handleItemCopied` now loads the search defaults **before** choosing mods (it used to fetch them after). Applies from the next price check, not to the item on screen.
  - **Rare Mods** (`rare_max_tier` 1–3, default 2): prefixes / suffixes / influence mods up to that tier start enabled.
  - **Best Mods When None Qualify** (`rare_best_mods_fallback`, default on): a rare with none gets its best-tier affixes (`RARE_FALLBACK_MODS` = 3, `bestTierAffixes`; ties in item order; never crafted / enchant / implicit / tierless). Before Dec 3 2026 nothing was enabled and the search matched every rare of the category.
  - **Starting Minimum** (`min_mode`: `tier_floor` default / `own_value` / `below_own` + `min_below_pct` 1–50, default 10): rares, magic, flasks, jewels (where the tier floor applied). Own / below also cover enabled mods without tier data. `ownValueBound`: two-number mods take the % off their **average** (the backend searches the average and shifts the first value by `value_offset`), rounded towards a looser search (whole numbers stay whole). Skipped: exact values (Timeless seeds), a tablet's uses. Uniques and maps unchanged.
  - **Life and Resistances** (`life_res_mode`: `mods` default / `totals`): enabled flat-life lines → `pseudo_total_life`, enabled resistance lines → `pseudo_total_resistance` if the item's chaos res is positive, else `pseudo_total_elemental_resistance`; the row's min is the item's total (less the % with `below_own`). Lines come from the backend (`PseudoStats.life_mods` / `resistance_mods`, indices into `all_mods`; Strength lines aren't listed). Kept as lines: fractured ones and lines of a multi-line mod. A total is only enabled if one of its lines was.
  - Not settings (correctness, always on): unsearchable never, fractured / essence / corrupted implicits / tablet uses on, never stricter than the item's roll, uniques by name.
- **Uniques group (Dec 5 2026, user's request, after comparing with Awakened PoE Trade / Exiled Exchange 2):** both tools (read on GitHub, master) hide constant rolls and a unique's base implicits, and **enable every rolled mod only when 3 or fewer are visible** (`countVisible <= 3`), the same rule as Agora's; they pre-fill the item's roll **less a % of the roll's range** (one side only; a perfect roll = exact), from a "±%" setting (0-50; default not found in their code); Exiled Exchange 2 also has "Default all selected". Agora now has: **Filter Every Roll** (`unique_filter_all_rolls`, default off: enables every rolled mod, not only up to 3) and **Roll Tolerance** (`unique_roll_tolerance` 0-50, default 10: `uniqueToleranceBound` = the roll less that % of its range (`rollRange`: the copied range, else its tier's), never past the range's weak end, rounded looser, a maximum for negative rolls, none for a perfect roll or 0%). Not taken: Awakened's "variant" rule (enable mods only some copies have): it needs a per-unique list of fixed stats, which Agora doesn't have. Getting Started's filters step tip and Help's Quick answers mention them. Checked: Rust test `test_search_defaults_unique_choices`, `tsc`, a node run of the rule (4 rolls off / all, 10% / 0%, negative and perfect rolls). **Untested in the app.**
- Other defaults suggested to the user, not built yet: the starting minimum (tier floor), pseudo totals instead of single life / resistance lines, defences / DPS on armour and weapons, item level on normal / magic bases.

### Saved Searches (Implemented Nov 30 2026)

- **Format:** GGG's own trade `query` object, so a saved search runs exactly as saved and matches the trade site. `services/saved_search_service.rs` stores `SavedSearches.json` (`id`, `name`, `is_poe2`, `league` (informational), `query`, timestamps). Writes are atomic; an unreadable file is backed up and saves are refused if the backup failed. Limits: 500 searches, name ≤ 100 chars, query ≤ 256 KB.
- **Save** (Trade tab bar, `SaveSearchButton`): `build_trade_query` builds the exact request a Search would send (`trade_api::build_full_request`), so the item's enabled mods are stored as stat filters and the search no longer needs the item. When a saved search is loaded via Edit, Save offers Update or "Save as a new search".
- **Run** (`search_trade_query`): sends the stored query as-is (sorted by price) through `trade_api::send_search_json` (shared with normal searches; rate-limited, cached for the purchase flow), in the currently selected league; it switches game first (`loadLeagues(isPoe2, true)`) if needed. Results use the same `applySearchResult` path as Search.
- **Edit:** `utils/savedSearches.ts` `queryToEditorState` maps the query back into the editor. Filters use the same bindings as the UI; the first `and` stat group becomes Add Stat Filters and the other groups become stat groups. Stat texts come from `get_stat_texts`. What can't be shown (gem discriminators, unknown group types) is listed in a toast and dropped when saving changes.
- **Import:** `decode_trade_url`: trade-site query ids `H4sI…` are **base64url(gzip(query JSON))**, decoded offline (`base64` + `flate2`). Older short ids are server-side; `GET /api/trade2/search/<league>/<id>` returns 404, so they can't be imported (clear message).
- **Purchase flow:** `LAST_TRADE_REQUEST` holds the request **JSON** (not `TradeRequest`); `set_purchase_target` sets status `any` + the seller account on it (handles GGG's `"filters": []`).
- **Saved view** (nav 🔖 "Saved"; was "Searches"): import box, current-game / both-games filter, Run / Edit / Rename / Duplicate / Delete (inline confirm).
- **Groups** (e.g. per build): `SavedSearch.group` ("" = ungrouped; `#[serde(default)]`, so older files load). Normalised (whitespace collapsed, ≤ 60 chars). The Save form has a Group field with suggestions from existing groups; the default is the edited search's group or the last group saved into. The Searches view lists collapsible sections (named groups A–Z, then Ungrouped; collapsed state in `localStorage` `agora.savedSearchGroups.collapsed`), a per-search "Move to…" menu (existing groups / New group… / Ungrouped), and group Rename / Ungroup (`rename_saved_search_group(from, to)`, case-insensitive; renaming onto an existing group merges; `to = ""` ungroups, nothing is deleted). Searches can also be **dragged** onto a group; while dragging, "+ New group" (then type the name inline) and "Ungrouped" drop zones appear. **This needs `"dragDropEnabled": false` on the main window** (`tauri.conf.json`): Tauri's default OS file-drop handling swallows HTML5 drag & drop inside the webview on Windows. Agora uses no file drops; if one is ever needed, use the webview's own events instead of re-enabling it.

### PoE1 Stash List: Value Score, Compact Rows (Dec 5 2026)

The user's first real scan (one quad tab, 62 rares) showed the old list didn't help find what's worth selling: 20 of 62 were maps (their "T1" mods make a map harder, not more valuable), 41 were "flagged" (score = count of T1/T2 mods, so T1 Light Radius counted like T1 Life; accuracy was the second most common "good" mod), every T1 mod's text was red, and ~9 tall cards fit on a screen. Rebuilt (user's choice of the six proposed changes; "maps out entirely"):
- **Maps and other non-gear out** (`stash_service::is_non_gear_base`: a base with no gear slot named "… Map", "Map (…)", Contract / Blueprint / Logbook / Invitation): never analysed, and dropped from older caches on load. Test `maps_and_other_non_gear_are_left_out`.
- **`StashItem.slot`** (`base_service::get_item_tag`: "ring", "body_armour", "sword", "jewel" …), re-derived on load for older caches (`with_slot`).
- **Value score** (`utils/stashValue.ts`): Σ mod weight for the slot × tier factor (T1 1, T2 0.7, T3 0.35, T4 0.2, lower 0.1, unknown 0.25). Weights are Agora's own rule of thumb (`RULES`, first match wins): life, resistances, ES, gem levels, crit, attack / cast speed, added damage and % physical on weapons, movement speed on boots count fully; accuracy outside weapons, light radius, stun, thorns, per-kill gains, mana regen, ES recovery rate count little. **Key mods** = weight ≥ 0.5 and T1/T2; they're the row's headline and bold in the details. The score's tooltip lists each mod's points. Band: ≥ 3 gold fill, ≥ 2 gold outline. **Min value** (Any / 1+ / 2+ / 3+) reuses the `min_score` preference.
- **Compact rows** (`StashItemRow`, `.stash-row*` in views.css): [score | name (Fontin, rare colour) + base / slot · ilvl · tab | up to 3 key mods with tier chips, "+N more" | Find, ✕]; click (or Enter) expands to Implicit / Explicit (tier, roll range) / Crafted. Lists under 620 px put the mods under the item (container query `stashrows`); the config bar wraps under 640 px (`stashview`; its buttons ran past the edge at 460 px).
- **Colours:** mod text is never red; minor mods recede (`--text-3`). Tier chips use **Agora's one tier style** (`tier-badge tier-badge--t1 / -t2 / -t3plus`, as in trade results and the Filters tab; user, Dec 5 2026: the first version's gold chips weren't consistent with the rest of Agora).
- **Find** copies `"<item name>"` (`stashSearchFor`) and says where to paste it (the tab, Ctrl+F).
- **Slot filter** (`SLOT_FILTERS`, `agora.stash.slot`), **Sort** Value / Item level / Tab (`agora.stash.sort`; jewels: best search match), **Not interested** (✕: hidden by item id, `agora.stash.hidden`, ids no longer in the stash forgotten; "Show N not interested" brings them back, tagged).
- Jewels keep their mod search (matches are the headline), no score shown.
- **Prefix / suffix from GGG's data (Dec 5 2026, user's request; consistent with the Filters tab and trade results, which already showed sides):** the PoE1 stash's explicit / crafted / fractured mods are parsed whole with PoE2's `poe2_listings_service::parse_mod_entry` (now `pub(crate)`, `ParsedMod.affix` + each source's side; `affix_word`). In `analyze_item_tiers` **GGG's tier and side win over the text match** for each line (`api_line`; a disagreement is logged "GGG tier S1 (text match said …)"), `ModTierResult.affix` = "prefix" / "suffix". `StashItem.affixes` = `count_affixes` (each affix once by side + name, crafted and fractured included; None when any source lacks a side or a name, or the item has unrevealed `veiledMods`). `StashItem.analysis` = `ANALYSIS_VERSION` (1): a scan re-analyses cached items from before (cache keys are recomputed on load, so a key change wouldn't). The first record's shape is logged once per session ("Mod record shape: keys …; mods[0] keys …; tier …", no item text). UI: chips "P1" / "S2" (tooltip "Prefix, tier 1 (1 = best)"), "T1" where the side is unknown; the expanded view groups **Prefixes · 2 of 3 / Suffixes · 3 of 3** (`maxAffixes`: 3, jewels 2); the row's meta says **"1 open suffix"** (`openAffixText`, `--status-ok`). Tests `affixes_are_counted_once_per_affix_on_their_own_side`, `ggg_tier_and_side_win_over_the_text_match`. Checked in the preview with synthetic sides (audit clean in four themes). **Checked on the user's rescan: PoE1 stash records carry ONLY the text** (`Mod record shape: keys ["description"]; mods[0] keys []; tier none`): GGG gives no tier, affix name or side for PoE1, so this path only helps the PoE2 view.
- **Sides from the game data (Dec 5 2026, user's go-ahead):** Agora.Json now reads mods.dat `GenerationType` (ModGenerationType, 1-based: 1 prefix, 2 suffix) and `StatTiers*.json` families carry **`affix`** ("prefix" / "suffix" when every tier of the family agrees; omitted otherwise). Checked on the user's PoE1 files: life, mana, ES, movement speed prefixes; strength, resistances, attack speed, accuracy suffixes; 4,696 prefix / 4,579 suffix / 653 none. Rebuilt and reinstalled in `src-tauri/resources/tools/` (only `Agora.Json.exe` changed). Rust: `StatTierFamily.affix`, `TierMatch.affix`, `BRIDGE_VERSION` 3, `stat_tier_service::affix_for_stat_id` (the stat's player families on the item class must agree); stash: `text_affix_count` (explicit lines once per matched family, crafted / fractured lines one each via `line_side`; more than 3 (jewels 2) per side = no count), `StashItem.veiled`, `ANALYSIS_VERSION` 2. The user's PoE1 `StatTiers.json` was replaced by hand with the new extraction (backup `StatTiers.json.before-affix.bak`) because PoE was running (Agora skips extraction then).
- **But text-derived sides are OFF (`TEXT_SIDES_TRUSTED = false`):** the real-data check (`real_stash_sides`, `#[ignore]`: `cargo test real_stash_sides -- --ignored --nocapture`, the user's cached items with the real data files) showed wrong sides on a few lines per item even when restricted to exact-stat matches whose families agree: **`build_bridge` links trade stats to game stats by shared words (score >= 0.4)** and linked "#% increased Attack Speed" on a ring to the weapon-jewel attack-speed families (prefix, 6-8: the tier shown, T1 6-8, was already wrong) and flat life regeneration to a prefix family; one ring came to 4 prefixes. **Next step proposed to the user: an exact trade stat → game stat id map** (the bridge's weak link; it would fix tiers as well as sides).
- **Exact stat links (Dec 5 2026, user's go-ahead; `services/repoe_stats_service.rs`):** RePoE's stat translations list each game stat set with the trade stats that search it (`trade_stats`) and how values are shown (`index_handlers`). PoE1 `stat_translations.min.json` (~4.5 MB, 7,026 of 10,960 entries with trade stats), PoE2 `poe2/stat_translations/stat_descriptions.min.json` (~3.3 MB, 1,851). Cached reduced in `Data/RepoeTradeStats[Two].json` (trade stat number → game ids + handlers), loaded before `stat_tier_service::init` (`load_tier_data_for`), re-checked at most daily in the background with conditional requests (a changed map rebuilds the bridge; under 500 links = a broken download, the old map stays). **`build_bridge` uses the exact link first** (`index.families` by game stat id), word matching only for the rest; `EXACT_POE1/2`, `is_exact`, `BridgeCache.exact`, the fingerprint includes `repoe_stats_service::fingerprint`, `BRIDGE_VERSION` 4. **Values are converted to the game's unit** before comparing with tiers (`display_to_game`: per minute shown per second ×60, ÷100 / ÷1000 shown, ms, metres …): "Regenerate 76.8 Life per second" was compared with per-minute ranges. Coverage measured on the user's data: the word match disagreed with the exact link for **620 of 1,728** PoE1 stats both cover (Movement Speed → minion movement speed, weapon % Physical Damage → physical damage reduction, Chaos Resistance, life regeneration, attack speed, crit multiplier …) and missed 284; every explicit line of the user's stash that matched a trade stat (237 of 241) has an exact link. `affix_for_stat_id(…, crafted)` only answers for exact links, ignores families with no item class (grafts, abyss-jewel stats) and, for explicit lines, Jun's veiled crafts (`JunMaster…`, crafted-only: a veiled mana + regen prefix made life regen ambiguous). **Sides are on again** (`TEXT_SIDES_TRUSTED` removed; `ANALYSIS_VERSION` 3). Real-data check (`REPOE_ST=<file> cargo test real_stash_sides -- --ignored --nocapture`): **173 of 241 lines get a side, 19 of 55 items a full count, no impossible totals**; spot checks right (attack speed on a ring S1, life regen a suffix, gem levels / added damage prefixes). Lines without certainty stay "T". Only the stash uses this lookup (Ctrl+D tiers come from the advanced copy).
- **Ground truth from the game (Dec 5 2026):** the user copied 15 items from their stash with Ctrl+Alt+C (advanced: each mod's real side and tier). Test `advanced_copy_ground_truth` (`#[ignore]`; `AGORA_ADV=<copies file> REPOE_ST=<RePoE file> cargo test advanced_copy_ground_truth -- --ignored --nocapture`) runs the stash analysis on the text the stash sent for each rare (the cached lines; else the advanced lines merged as the stash merges them: one template, values summed; the simulation matched the cache for all 10 cached items) and compares every side, tier and the totals. First run: sides 36 right / 0 wrong / 11 missing, tiers 44 / 2 wrong / 1 missing, totals 4 / 0 / 7. Fixed from it: (1) **StatTiers' `available_on` misses classes** (spell suppression lists body armour only, though shields and helmets roll it: the extractor doesn't map tags like dex_shield), so `affix_for_stat_id` uses every family of the stat when none is listed for the item's class (grafts and, for explicit lines, Jun's veiled crafts excluded); (2) the side no longer needs the exact tier lookup to have matched (a right tier can come from the text fallback); (3) **negative ranges**: "32% reduced Attribute Requirements" is −32 in the game (`local_attribute_requirements_+%`), compared as such (was T11, now T1); (4) RePoE's obsolete `old_do_not_use_…` ids are dropped (the leech stat got their handler: 0.31% wasn't ×100). Now: **sides 46 / 0 / 1, tiers 47 / 0 / 0, totals 9 / 0 / 2**; on the whole stash 247 of 260 lines have a side and 44 of 59 items a full count, none impossible. **Known limit: a line the stash merges from two affixes** (Gloom Hide's "42% increased Stun and Block Recovery" = a hybrid prefix's 15% + a suffix's 27%) gets a meaningless tier from the text fallback (T10) and sometimes a side; its item's totals were right or absent in both cases seen. Not fixed: removing the `available_on` filter from tier matching would number tiers across every class's ladder (the quiver leech is T1 only with it). **Also untested:** class-specific tier numbering where `available_on` is incomplete, PoE2. **Untested in the app:** the first download and the background bridge rebuild; PoE2's StatTiersTwo.json gets `affix` only after the next extraction (with the game closed).
- Checked in the preview with the user's real cached items (maps dropped, slots guessed by name in the mock): ranking (Empyrean Skin 3.3, Loath Impaler 3.1 …), expand, Find (clipboard + note), hide / show / restore, slot filter, By Tab, 460 px and full width, 150% text, the contrast audit clean in all four themes. **Untested in the app:** real slots from the game data, a scan with the new rows, and whether the weights match what actually sells (tune `RULES` from the user's feedback).

### PoE2 Stash View — Listings & Sold History (BACKLOGGED Nov 30 2026 — code kept, UI disabled)

**Status:** the Stash nav item is hidden in PoE2 (`hiddenNavItems` in `AppRefactored.tsx`; switching to PoE2 while on Stash goes to Trade). `POE2_STASH_ENABLED = false` in `StashView.tsx` would show a notice instead of this view. To re-enable, do both. (The History nav item, a "Soon" placeholder with no implementation, was removed Nov 30 2026.) Why it was shelved:
- Full listing scans hit an **undocumented GGG limit twice in two attempts**: 429, error code 3, Retry-After 600, and **no X-Rate-Limit headers** (published-rule 429s always carry them). Both times it was the first fetches right after a long run of account-filtered searches, while every published rule had room (search 17/30 per 300 s; 1 fetch in 40 min). Each one blocked price checks for 10 min.
- The split scan cost 58 searches for 447 listings: dense dumps cluster at ilvl 79–82.
- The trade site shows 324 listings for the account where the API search reports 447 (Status "Any" on both). Unexplained.
- Goal was dump-tab value analysis (quad tabs, ~100–500 items each). Tier data itself is reliable (see Tiers below).

**Before re-enabling:** understand the hidden limit (`rate_limit_log.txt` logs every 429), or use a real PoE2 stash API if GGG ships one. A cheap fallback that was proposed and not built: scan only the newest 100 listings (1 search + 10 fetches) and work in batches of ≤100 dumped items.

PoE2 has no stash API, so the Stash tab for PoE2 (`src/components/views/Poe2StashView.tsx`) is built on the trade API (`src-tauri/src/services/poe2_listings_service.rs`). PoE1 keeps the character-window stash view (`Poe1StashView` in `StashView.tsx`).

- **Scan (manual button):** `POST /api/trade2/search/poe2/{league}` with `trade_filters.account.input`, `status: any`, `sale_type: any`, `sort.indexed desc` matches ALL of the account's listings, incl. **unpriced** public-tab items — **but a search returns at most 100 ids in `result` however large `total` is.** So the scan splits (`Partition::split`): all → rarity → item-level range halved (1–74 / 75–100, then halves) until it fits → at a single item level, top category → leaf subcategory. Items without a rarity (gems, currency, fragments) are searched via `NO_RARITY_CATEGORIES` (category only) only if the rarity split leaves listings missing. ids are de-duplicated, each fetched with its own search's query id (`GET /api/trade2/fetch/{10 ids}?query=`). Found < total → `truncated` + UI note. Capped at 1000 items. **Split by dense dimensions first:** the original category-first order cost ~45 searches for 447 listings, mostly empty (19 weapon subcategories), and found 0 listings in its first 7 searches. Progress event `poe2-listings-progress`; `cancel_poe2_listings_scan` (or a new scan / league change) stops a running scan.
- **Kinds:** all listings are `method: "psapi"`; a listing with `fee` (gold) = **Market** (Instant Buyout), without = **Public stash tab** (price may be null). Every listing has `stash {name, x, y}` → grouped by tab name.
- **Tiers:** from the item's mod objects (`mods[].tier` "P1"/"S3", best tier per line; `extended` fallback for string mods); markup `[Key|Display]` stripped. `tier_score` = explicit **mods** (not lines) at T1/T2. PoE2 entries are per stat line, so a hybrid mod (e.g. Cerberus' = % Armour and Evasion + Mana, verified in game: T1 of its own ladder) appears under 2 lines and is deduped by affix name (`top_tier_mod_count`); it was counted twice until Nov 30 2026. T1 = best, as in PoE1. Identified rares without API tiers fall back to `stash_service::analyze_item_tiers(item, true)`.
- **Sold:** `GET /api/trade2/history/poe2/{league}` with POESESSID → 100 most recent sales (`time`, `price`, full item, **no tier data** → text-based tiers). Limit is per ACCOUNT: `5:60:60,10:600:120,15:10800:3600`. `EndpointType::TradeHistory`; refuses instead of waiting when `peek_wait_ms` > 3s; 10-min cache unless forced. **Explicit user action only — never auto-poll.**
- **Rate limits:** all requests via `rate_limit_service::send_limited()` (acquire → HTTP → record/clear/429). StashFetch and TradeHistory have **isolated stops** (`is_isolated_endpoint`): their 429s/penalties pause only that endpoint, never price checks. Trade search/fetch keep the global emergency stop. A scan costs its searches + 1 fetch per 10 items from the same IP budget as price checks, so **scans use `send_limited_background()`** (see "Split Scan Hit the 60s Search Limit" below). Accepted partitions are saved in `Poe2ListingsCache.partitions` and seed the next scan (full split only if they miss listings).
- **Partial scans:** a scan that stops during the fetch phase (429, Stop, error) saves what it fetched with `partial: true` (shown as "Partial scan: X of Y"), and the view reloads the cache on failure. A scan within 1 h (`RESUME_MAX_AGE_SECS`) re-uses those items when their `listing_id` (the fetch result id, not `item.id`) is still found by its searches, and fetches only the rest (`resumable_items`). Complete caches are never resumed, so prices stay fresh. Partitions are saved before fetching starts. **Note:** `tauri dev` restarts the app when a Rust file changes, which kills a running scan silently.
- **Caches:** `Data/Poe2Listings_<league>.json`, `Data/Poe2SoldHistory_<league>.json` (`fs_util::write_atomic`, league-checked, corrupt file ignored).
- **Needs:** Market/Public — account name only (Name#1234); Sold — also POESESSID. `set_poe_session` with an empty session id keeps the saved one.
- **Commands:** `scan_poe2_listings`, `cancel_poe2_listings_scan`, `get_cached_poe2_listings`, `fetch_poe2_sold_history`, `get_cached_poe2_sold_history`.

### Live Search (Implemented Dec 1 2026; verified live with a PoE2 account)

The trade site's "Live search": new listings matching a search appear the moment they are listed.

- **Protocol** (`services/live_search_service.rs`; from current community clients, not GGG docs):
  - `wss://www.pathofexile.com/api/trade2/live/<league>/<query id>` (PoE2 league = `poe2/<name>`, each path segment URL-encoded); PoE1 `/api/trade/live/…`.
  - Handshake headers: `Cookie: POESESSID=…`, `Origin: https://www.pathofexile.com`, Agora's `USER_AGENT`.
  - Server messages: `{"auth":true}` (accepted), `{"new":[listing ids]}`, `{"error":{"message"}}`.
  - **Speed first** (user's requirement: timing matters for high-value items). New listings are fetched **immediately at foreground priority**, like a price check; the limiter still keeps every request within GGG's limits. Background priority (idle-only, 1.5 s gaps, 40% headroom; `fetch_items_as` still accepts it) was tried and rejected because it delayed listings by seconds. Don't run the same live search on the trade site at the same time: both fetch every listing.
  - Fetches reuse the session the live connection was accepted with (`Entry.session`), so there is no webview cookie lookup per listing.
  - **Never send websocket pings.** The server closes the socket with **1008 (policy violation)** when the client pings (browsers can't). Seen Dec 1 2026: every connection died exactly at Agora's 25 s ping. Server pings are answered automatically while reading. If nothing at all arrives for 10 min (`IDLE_RECONNECT`), Agora reconnects quietly.
- **Session:** the hidden `trade-browser` webview's POESESSID cookie (`cookies_for_url`, the session used for purchases) first, then the one saved in Settings. It is never stored or sent anywhere but pathofexile.com.
- **Connection outcomes:**
  - closed before `auth:true`, or 401/403: try the next session, else error "not logged in";
  - 429 on connect, or close code **1013** ("try again later"): wait (Retry-After / 60 s);
  - refused (401/403/closed before auth) **after this search was accepted once**: GGG throttling, not a logout. Seen Dec 1 2026: a burst → 429s → 1013 → 401 on reconnect while logged in. It retries with a ≥ 30 s backoff (8 tries); only a refusal on the very first connect is "not logged in";
  - 400/404/410: the query id expired, so search again once (1 search) and reconnect;
  - other drops: backoff 2, 4, 8 … 60 s, error after 8 attempts (Restart button).
  - Everything is logged to `live_search_log.txt`.
- **Limits:**
  - at most `MAX_LIVE_SEARCHES` = 10 running (GGG publishes no number);
  - 50 ids per message;
  - **batching without delay:** new listings go into a per-search queue (`enqueue`/`drain`). The first is fetched at once; arrivals during an in-flight fetch go together in the next request (up to 10), one fetch at a time per search. Whether several tokens per request work is checked on the first burst and remembered (`TOKEN_BATCH`; a 400 means one at a time).
  - at most 40 queued listings (`MAX_QUEUED`). Beyond that a search drops listings and says "narrow the search".
- **Starting** (`start_live_search`, 1 search via `trade_api::post_search_as`, which does NOT replace `LAST_TRADE_REQUEST`, so the Trade tab's pagination/purchase stay on its own search):
  - Trade tab bar "⚡ Live" (current filters via `build_trade_query`);
  - Searches view "⚡ Live" (the stored query, in the selected league of its game).
  - The same query+league is never opened twice (a running one is returned, a stopped one restarted).
- **Other commands:** `stop_live_search`, `restart_live_search` (same query id), `remove_live_search`, `list_live_searches`.
- **Events:** `live-search-status` (`LiveSearchInfo`) and `live-search-items` (`{search_id, items}`), sent to `main` only (`emit_to`).
- **Frontend:** `utils/liveSearch.ts` (state, feed of up to 200 listings with relists replacing their older entry, unseen count for the nav badge, alerts, desktop toast via `show_desktop_toast` only while Agora is hidden) and `components/views/LiveView.tsx` (nav item ⚡ Live; search list with status dot + text, Stop/Restart/Remove, click a search to filter the feed; result cards with Purchase).
- **Getting to the Live tab while playing:**
  - the `live` hotkey (Ctrl+Alt+L, `open_live_view`);
  - the tray menu "Live Searches";
  - clicking a desktop alert. `show_desktop_toast` takes `action: "live"`; `TOAST_ACTION` holds (toast generation, action), and the toast page calls `toast_clicked`, which only acts for the newest toast. The toast capability grants just `allow-toast-clicked` plus hide.

  All three emit `open-live` to `main`.
- **Alerts** ("Alert settings" in the Live tab, all in `localStorage` `agora.live.*`):
  - sound on/off, default sound, volume 0–100, "only while Agora is hidden", desktop notification while hidden;
  - per-search sound (Default / None = muted / a specific sound), remembered by `searchSettingsKey` (saved-search id, else game + league + FNV of the query JSON), so it survives restarts;
  - sounds are synthesized with WebAudio (`utils/liveSounds.ts`, no audio files); at most one sound per second.
  - **The sounds are original retro / chiptune designs** (pulse waves at 12.5%/25% duty, triangle bass, noise, arpeggios, sweeps, vibrato, echo): Treasure Chest (default), Level Up, Power-Up, Loot Sparkle, Quest Complete, Crystal Chime, Menu Blip, Soft Bell, Retro Alarm. **Never recreate a specific game's sound or jingle** (copyrighted). The first set's "Coin" was too close to a famous coin sound and was dropped. Old stored ids are mapped by `toSoundId`.
  - **Your own sounds** (`services/alert_sound_service.rs`):
    - "Add sound file…" copies a WAV/MP3/OGG/M4A file (≤ 5 MB, ≤ 50 files) into `%APPDATA%\Agora\Sounds\` (sanitized, unique name). It appears as `custom:<file name>` in the default and per-search pickers.
    - `read_alert_sound` returns raw bytes (`tauri::ipc::Response`); WebAudio decodes them, and at most 5 s are played (fade-out).
    - A file that can't be played falls back to the default built-in sound. Removing one resets the default/searches that used it.
    - Names are validated, so nothing outside the Sounds folder can be read.
    - Agora ships no such files; that is how users can use any sound without Agora distributing it.
- **Previews:** ▶ buttons become ■ while playing. There is one preview at a time (`playPreview`/`togglePreview`/`livePreviewKey` in `liveSearch.ts`), and `playSound`/`playAlertSound` return a stoppable `Playback`, so clicks can't stack overlapping sounds. Live alerts themselves aren't previews.
- **Edit** (Live tab):
  - `loadQueryIntoEditor` fills the Trade editor and sets `editingLive`. The tab bar's Live button becomes "⚡ Update live search" (✕ cancels). A new lookup or Clear also ends the edit.
  - Update calls `update_live_search(id, name, query)`, which searches again (1 search), keeps the id and its listings, and reconnects.
  - The per-search sound setting moves to the new query's key. Saved-search live searches keep their name; others are renamed after the new query (`queryTitle`).
- **Feed sort/filter** (`LiveView`):
  - Sort: Newest (default, remembered in `agora.live.feedSort`) / Cheapest / Best tiers (T1, then T2, then price).
  - Filters: Max price in the base unit (`priceInBase`), minimum T1 mods, Deals only. "Showing X of Y" and Reset.
  - **Deal** = at least 25% below the median price of the same search's listings in the feed, once it has ≥ 5 priced listings. It's shown as a "−N% vs. median" badge. It's a sample of recent listings, not the whole market.
- **Purchase** of a live listing passes `liveSearchId`: the direct path uses the live search's trade URL (query id), and the click fallback searches by seller with that live search's request (`PurchaseCtx.base_request`).
- **The search is created logged in** (`trade_api::post_search_as` with the first session candidate), as the trade site does.
- **Actual format (verified Dec 1 2026, PoE2):** new listings arrive as `{"result": "<JWT>"}`, **not** `{"new": [ids]}`.
  - The token's claims are `d` (opaque), `exp` and `iss` (the gzipped query JSON). There is no listing id in it.
  - Fetch with **`fetch/<token>?query=<search id>`, logged in** (`fetch_token`, one token per request). The same request without the POESESSID fails with 400 "Invalid query; Token is invalid". That was the bug.
  - Logged-in fetches also return the `hideout_token`, so live listings use the fast direct purchase.
  - `{"new": [...]}` (plain ids, fetched 10 per request) is still accepted.
- **Diagnostics:** the first 3 messages of each connection, every unrecognised message and binary frames are written to `live_search_log.txt` (truncated, ≤ 25 per connection).
- **Live tab:** each search shows a summary of its query (`utils/querySummary.ts`: item, category, rarity, stat/other filter counts, listing type). "Details" lists the stat filters in trade wording (`get_stat_texts`) and the other filters.
- **Default names** (live and Save) use the base type for non-uniques. A rare's own name is random.
- **Bug history (Dec 1 2026):** (1) closed with 1008 every 25 s: client pings. (2) Connected but no listings: messages were `{"result": JWT}`, which were ignored, and the search was created anonymously. (3) "Token is invalid": the token was fetched without the session.
- **Live names** come from the query (`queryTitle`: item name/base, else e.g. "Rare Ring"), not from the price-checked item: the base type is only in the query when "Base type" is on.

### Listing Availability (Implemented Dec 1 2026)

Like the trade site's live view: check that a listing is still up, and cross out the ones that are gone.
- **How (verified Dec 1 2026, PoE2, direct requests):** fetch the listing again by its id. A gone/unknown id comes back as **`null` in its slot**, HTTP 200, request order kept (`fetch/<unknown>,<real>` → `[null, {...}]`). The `query=` parameter is **not** checked against the listing (any or no query returns it), so live listings are re-fetched by their listing id with the live search's query id. A still-listed listing comes back with its current price (repricing keeps the id).
- **The live websocket does not announce removals**: only `auth`, `result` and `error` were ever seen (unrecognised messages are logged).
- **Backend:** `trade_api::fetch_items_checked` → `ListingRefresh { items, gone }` (`gone_ids`: the null slots; falls back to "not returned" if the lengths differ). Command `refresh_listings(ids ≤ 10, is_poe2, query_id?, live_search_id?, background?)`: live listings via `live_search_service::refresh` (logged in, so the hideout token comes back fresh), Trade tab listings via `trade_api::refresh_trade_listings` (anonymous, the last search's searched keys). Ids are validated (`valid_listing_ids`: alphanumeric only, they go into a URL).
- **Frontend state:** `utils/listingStatus.ts`, keyed by listing id and shared by the Trade tab, Compare tab and Live feed: `checking` / `available` (+ `was`: the price before a reprice) / `gone` (+ `via` check or purchase) / `error`. `refreshListings` returns fresh copies; callers swap them into their list (`setTradeResults`, `applyRefreshed` in `liveSearch.ts`).
- **Card** (`TradeResultRow` `onRefresh`): ↻ button left of Purchase. "✓ Still available · checked 14:32" after a check (first worded "✓ Listed 14:32", which read as the listing time: user feedback, Dec 2 2026), "Couldn't check" on error, "was 5 ex" under a changed price. **Gone:** name and price struck through (still readable: no opacity fade), a red "NO LONGER LISTED" tag, and `PurchaseButton` (reads the store itself, so the Compare tab too) says "No longer listed" and is disabled.
- **Purchase finds it gone for free:** the direct purchase script's fetch answering `[null]` now reports `AGORA_PURCHASE_GONE` instead of `DIRECT_FAILED` (which fell back to the slow click method, which can't find a sold listing either). `purchase-result` "GONE" → `markListingGone`. With a known hideout token (live listings) the page skips its fetch, so a failed whisper first checks the listing once through the limiter (`purchase_listing_gone`): `null` → GONE, otherwise the click fallback as before.
- **Background check (Live feed, "Cross out sold listings", on by default, `agora.live.recheck`):** every 3 min while at least one live search runs, ONE fetch of ≤ 10 listings (`pickRecheckBatch`: among the feed's newest 30, not gone, not checked in the last 2 min; never-checked first, then the longest unchecked; all from one live search). **Background priority** (`send_limited_background`: idle-only, 40% headroom, gives up after 30 s), so price checks and new live listings always go first. Failures are silent (next tick). At most 20 fetches an hour. Don't make it check the whole feed: fetches already hit GGG's undocumented limit once (see "PoE2 Stash View").
- A listing the live search announces again (relisted) loses its gone mark (`forgetListingStatus`).

**Fixed alongside:** the purchase click fallback (`search_for_purchase`) got the bare league name, so PoE2 targeted searches went to `/api/trade2/search/<league>` without `poe2/`. It now adds the prefix itself.

### Tablet Mods (Implemented Dec 2 2026)

PoE2 Precursor Tablets carry a map's upside mods, and some are worth a lot. Mods view → **Tablets** (a Waystones / Tablets switch, PoE2 only, remembered in `agora.mods.section`; a checked item switches to its own section) lists every tablet mod. The user marks wanted ones (★), and a stash search highlights tablets that have one.
- **Data** (`area_mod_service.rs`, cache v12 `poe2_tablets`): RePoE `domain: "tablet"` mods. Listed: prefix / suffix. Not listed: generation `unique` (unique tablets and the built-in "Adds Abysses to a Map" / "# uses remaining" lines), which go to `other_lines` so the search never matches them.
  - **Tablet type** from the spawn tags: `default` = every tablet ("Any tablet" badge); `tower_augment_<type>` = that type. Labels (`utils/tabletMods.ts`): abyss, breach, delirium, expedition, ritual, incursion = **Temple**, map_boss = **Overseer**, generic = **Irradiated** (the 8 bases in RePoE and the trade data, Dec 2 2026; no "Precursor Tablet" base exists any more).
  - **Colours** (`components.css`, `.tablet-type--<type>` sets `--tablet-rgb`, used by the badges and the type filter chips' dots; **Agora Light has its own deeper shade per type** right after them: a colour built from a variable isn't derived): Abyss sickly green, Breach violet, Delirium fog white, Expedition Verisium teal, Ritual blood red, Temple Vaal gold, Overseer boss orange, Irradiated tower blue, "Any tablet" parchment (no fill). Each is ≥ 4.9:1 on its own 12% tint over every row surface, marked rows included. Don't set `--tablet-rgb` on `.tier-badge--tablet` itself: same specificity and later in the file, so it overrode every type colour (caught by a render). Use the `var()` fallback instead.
  - **Legacy** (in the "?" tooltip) = a prefix / suffix with no positive spawn weight. It no longer rolls, but older tablets can still have it (4 mods, e.g. "Rare Monsters in Map have a Surpassing chance to have an additional Modifier").
  - **Wordings:** RePoE's mod `text` shows one form, but the game words a line by its value ("Map contains an additional Essence" for 1, "# additional Essences" for 2). `tablet_wordings` reads `poe2/stat_translations/tablet_stat_descriptions.min.json` (~55 KB, fetched with every pool download). For each stat the mod rolls (hidden 0..0 stats show no line) it takes **the variant the game picks: the first whose condition the value meets**, for every integer in the roll range. A catch-all "reduced" variant listed after "increased" therefore never appears for a 5–7% roll. If the translations can't be downloaded, the previous list is kept, or RePoE's text alone is used.
- **Marks:** config `poe2_tablet_mods` (`id` = "tablet.<RePoE mod id>", text fallback). **Kept apart from the waystone tiers**, because tablet and waystone lines can share a trade stat ("Map / Area contains an additional Essence"). Commands `get_tablet_mods(is_poe2)` → `{mods, other_lines}`, `set_tablet_mod_marked(id, text, marked)`.
- **Stash search** (`generateTabletRegex` in `stashRegex.ts`): one OR group, `"a|b|c"`. Same snippet rules as the waystone search: game wordings only, within one tooltip line, only `[a-z ',%-]`, every wording of a marked mod covered, self-checked, nothing dropped silently. It must be unique against the unmarked tablet mods, `other_lines`, the waystone pool (tablets share tabs with waystones), tablet metadata and **tablet names** (`tabletNameTexts`: "<prefix> <base>", "<base> of", suffix names; magic tablets are named after their affixes).
  - **Unlike the waystone "require Good" group, a mod with no unique snippet still gets one** (`mostSpecificRun`: the run that matches the fewest other lines, then shortened without matching more), shown on that mod's row. Highlighting a few extra tablets is better than missing a valuable one.
  - **Details: an "i" icon right after the mod's text** (`components/InfoTip.tsx`; the Waystones list uses it too, see "Stash Regex Could Miss Dangerous Waystone Mods"). It's an SVG, so the glyph is exactly centred at any text scale (a text "?" in a CSS circle sat off-centre with the PoE font). The tooltip shows **at once** on hover / focus (a native `title` waits ~0.5–1 s, which read as "no tooltip": user feedback, Dec 2 2026), in the Currency item tooltip's style (dark panel, bronze border, small-caps section titles, mod texts as a list). It's positioned below the icon (flipped above / shifted left near the window edges) and hidden on scroll. Escape closes it; clicking it neither toggles the row nor dies with it. The icon sets `title=""`, so the row's own native hint doesn't stack on top. Shown on **every** mod with something to say, marked or not: what the stash search would do with it marked alone (`intrinsicNotes`: other mods it reads the same as, or no searchable text; ~60 ms for all 90, recomputed only when the list or the waystone pool changes, not on a mark), whether the current search leaves it out (250 characters: the icon turns red, warning section first), and Legacy. The type badge is pinned to the row's right edge, so badges line up with or without an icon. History (Dec 2 2026): a warning block above the search (not tied to a mod), then tags on marked rows only (shifted the type badges), then a text "?" with a native tooltip (off-centre, slow). Because a missed wanted mod matters, the search row also shows "N not in search" (click: shows the wanted mods). Only a self-check failure stays in the block (Copy is disabled then).
  - **Verified Dec 2 2026** with a node harness: the bundled `stashRegex.ts` against the real RePoE list (90 mods) and 149,400 simulated magic tablets (random base, affix names, rolled numbers, built-in lines), with 498 markings (random sets of 1–10, every mod alone, every type's whole list). **0 missed wanted tablets, 0 false highlights not reported as overlaps**, longest search 110 characters for up to 10 marks. Marking all 90 overflows 250 characters; the dropped ones are listed.
- **Bug fixed the same day (both lists):** marking a mod made the list vanish whenever the search showed a warning. `.mods-view__regex-warnings` had `flex-basis: 100%`, from when it sat inside the wrapping search row. As a direct child of the column-flex section, that meant 100% of the section's **height**, so the list (`flex: 1; min-height: 0`) shrank to zero. The waystone list had the same bug. Now `flex: 0 0 auto`, capped at 130 px × text scale with a scrollbar. **In a column flex container, `flex-basis` is a height: never give a child `flex-basis: 100%` there.**
- **Ctrl+X on a tablet** (PoE2) opens the Tablets section with the tablet's mods (`TabletCheck`). Lines are matched to known mods by normalised text (`matchTabletLine`); the advanced copy's affix name decides when two mods read the same. Clicking a line marks it.
- **No value or roll-rarity data exists** (researched Dec 2 2026): RePoE's PoE2 spawn weights are **1 for every mod in every domain** (tablet 86, area 108, item 3,329, desecrated 660), so they are placeholders, not odds. poe.ninja only prices unique tablets (its `Tablets` type returns nothing). The trade site can search ~109 of the 149 tablet lines directly (the rest differ only in wording), which is the only market signal, at the cost of searches.

### Quick Map Check (Ctrl+X, Implemented Dec 5 2026)

The Mods view (`mapcheck`, Ctrl+Shift+X) shows the item's mods + the full pool, which is too much for "is this waystone safe for my build?". **Ctrl+X** (`mapquickcheck`, default on; Ctrl+Shift+X for configs from before Dec 5 2026, whose Map Check has Ctrl+X: see the hotkey defaults) shows only the map / waystone / PoE2 tablet's mod lines in a small popup **beside the cursor**, coloured by the user's marks, with a verdict ("2 Dangerous · 1 Warning", "★ 1 wanted", "No marked mods"). Clicking a line marks it there (waystones / maps: Good → Warning → Dangerous → none; tablets: wanted). **Open in Agora** sends the item to the main window as a Mods view check (`mapcheck`). It stays until a mouse press outside it, Escape (the close hotkey), the next check, or Agora's window showing (user's choice: stay until clicking elsewhere).
- **Built for speed** (users go through a stash tab item after item):
  - The popup is its own window (`mapcheck`, `mapcheck.html` → `src/mapcheck/`, `styles/mapcheck.css`; a second Vite input in `vite.config.ts`), created hidden at startup, so its page is loaded before the first check.
  - `handle_item_lookup` parses on the copy worker and calls `map_popup::present` (`src-tauri/src/map_popup.rs`): ONE `map-check` event to the popup with the item, each line's saved mark (`config_service::get_mod_tiers`: one config read for all lines), theme, text size and `marks_rev`. The page renders, measures itself synchronously (no frame or timer wait: a hidden page may not get them promptly) and calls `map_check_show(seq, w, h)` once, which places (`place`: below right of the cursor as it was at the key press, flipped at the work area's edges; unit-tested) and shows it. An answer for an older check is ignored (`SEQ`).
  - Tablets: the page caches `get_tablet_mods` and refetches only when `marks_rev` changed (`map_popup::marks_changed`: every mark command, pool refreshes, new seen lines); lines are matched with `matchTabletLine` as in the Mods view.
  - Agora's main window is left as it is (like pinned); only if the popup somehow has the focus is it handed back to PoE first.
- **Never takes the focus:** `WS_EX_NOACTIVATE` + `WS_EX_TOOLWINDOW` (`win32::set_no_activate`), shown with `SW_SHOWNA` / `SWP_NOACTIVATE`. Each mark command also calls `give_focus_back` in case a click activated it anyway (WebView2's child window).
- **Closing:** a watcher thread (16 ms, only while shown) hides it on a new mouse press outside its rect. The close hotkey is registered while it's shown (`close_hotkey_needed_by_main`: the main window's hide doesn't unregister it while the popup is up, and vice versa); "close" hides the popup first. On hide the page is told to clear (`map-check-clear`) and the window hides 40 ms later, so the next show can't flash the previous item. Every main-window show hides the popup (`show_window_internal`).
- **Notes:** nothing copied → "No item under the cursor", another item → "Not a map, waystone or tablet", hidden after 1.5 s.
- **Marks** go through `map_check_set_tier` / `map_check_set_tablet_mark` (the same storage as `set_mod_tier` / `set_tablet_mod_marked`), which emit `map-marks-changed` to the main window (reloads the pool and the checked item's marks). New pool lines are recorded as with Ctrl+X (`record_seen_lines`, in the background; `area-mods-updated` on a change).
- **Permissions:** `capabilities/mapcheck.json` grants the popup only `map-check-commands` (show, the two mark commands, open in Agora, `get_tablet_mods`) and event listen / unlisten.
- **Only the user's marks colour a line** (fixed Dec 5 2026, user report: "-7% maximum Player Resistances" showed red with "No marked mods"). The popup coloured lines with a negative value (`is_negative`) in `--poe-corrupted`, and the Mods view gave them a red wash (`mod-row--negative`, now deleted) that looked like the Dangerous highlight. On a map every mod is a downside, so the sign says nothing about danger. Don't colour map / waystone lines by their value. **The Mods view still drew the checked item's text red** (`mod-row__text--negative` in `ModsView.tsx`; seen in the website screenshots, fixed Dec 6 2026: the class and its rule are gone).
- Shown lines: waystones / maps all but augmented property lines; tablets all but the built-in implicit lines (unknown lines muted, not clickable). The verdict pills use a lighter wash than the rows (Dangerous red on the row wash was 4.4:1 in Agora Dark).

### Help: Report a Problem (Implemented Dec 4 2026)

A **Help** item in the nav, above Settings (`HelpIcon` in `Navigation.tsx`; a normal view, `ViewType` `'help'`, so the trade webview hides like for any other view), opens `components/views/HelpView.tsx` (built from the Settings blocks). Reports become GitHub issues on Agora's repo `Sweigh/Agora` (until Dec 6 2026 the separate public releases repo `Sweigh/Agora-releases`, while the source was private).
- **In Agora (the main path, user's request: the GitHub form was "too overwhelming" for most users):** a short form (Something's wrong / I have an idea, "What happened?", optional "What were you doing?", Include my setup (on), Include the item I last checked (off; `ItemData.raw_text`)) → **Send report** → `send_report` posts it to **Agora's report relay**, a Cloudflare Worker (`tools/report-worker/`), which creates the issue through a **GitHub App limited to Issues on Sweigh/Agora** ("Agora Reports [bot]", labels `bug`/`enhancement` + `from-app`). No GitHub account needed. Answer: "Thanks! … sent as #42" with View it on GitHub.
- **Why a relay:** creating issues needs a GitHub token, and a token shipped in a public app can be extracted and abused (spam, editing / closing issues), and revoking it breaks every installed copy. The App's private key lives only on the Worker as a secret. The Worker checks the report, caps lengths, removes 32-hex strings (look like a POESESSID) and @mentions, and limits **5 reports per connection per hour** (IP hashed with `RATE_SALT`, KV) and **100 a day in total**. Agora also caps lengths and removes session-id-like strings before sending (`prepare_report`).
- **`REPORT_ENDPOINT`** (`support_service.rs`) = `https://agora-reports.poeagora.workers.dev/report` (deployed by the user Dec 4 2026 on the Sweigh Cloudflare account; setup: `tools/report-worker/README.md`; `wrangler.toml` `GITHUB_REPO` = `Agora` since Dec 6 2026, which takes effect at the next `npx wrangler deploy`, once the GitHub App's installation includes Sweigh/Agora). Empty = `get_support_info().reports_in_app` false and the page shows only **Report on GitHub…**. **Confirmed working by the user (Dec 4 2026): a test report via curl and one sent from the Help page in `tauri dev` both became issues.** A new `workers.dev` subdomain failed TLS handshakes (`SEC_E_ILLEGAL_MESSAGE`) for a few minutes after the first deploy: the certificate was still being issued.
- **Report on GitHub instead** (fallback; also for attaching files): opens GitHub's issue form in the browser with the user's text and setup filled in (`open_issue_page`; form field ids `what-happened`, `steps`, `item`, `idea`, `why`, `version`, `game`, `environment`; a link that would exceed 6,000 characters drops `item`, then `steps` …). **The URL is built in Rust from a fixed base**: kinds `bug` / `feature` / `list` / `issue` (number, digits only) and the field ids are whitelisted, so the page can't make Agora open anything else (a general "open URL" command was removed earlier for security).
- **Your Setup** (shown, sent when ticked, Copy diagnostics): Agora version, Windows (`sysinfo`), WebView2, game, league, text size, transparency, pinned. No account names, items or searches.
- **Logs are never sent automatically:** they can contain item text, sellers' account names and the league (never the POESESSID). **Open logs folder** + "Report on GitHub instead" to attach one.
- **Issue forms** (for the GitHub path): `.github/ISSUE_TEMPLATE/` `bug.yml`, `feature.yml`, `config.yml` (blank issues off). Keep their field ids in step with `FIELDS`.
- **Tests:** Rust `support_service` (link whitelist, dropping long fields, report checks); Worker `npm test` in `tools/report-worker` (checks, issue text, the GitHub `.pem` (PKCS#1) wrapped to PKCS#8 and signing in WebCrypto, the full request flow with stubbed GitHub and KV: token exchange, issue, retry without labels on 422, the 6th report in an hour refused).

### Guided Tours (Help → Guides; phase 1 Dec 4 2026, phase 2 the same day)

Step-by-step tours that open each part of Agora, point at one element, explain it and (where it makes sense) wait until the user has done it. Phase 1: the engine, **Getting Started**, Help → Guides, first-run detection. Planned (user, Dec 4 2026): Trade (filters / search / live / trade site / compare / save), Currency & market, Maps (waystones / tablets / stash search).
- **Engine** `src/utils/guides.ts`: a `Guide` is a list of `GuideStep`s (`id`, `title`, `body(host)`, `anchor` = a `data-guide="…"` id, `goTo(host)` opens the right view / tab / Settings section, `done(host)` reactive check → moves on 700 ms after it's true, `skip(host)`, `optional` → "Skip this step", `recheck(host)` every 4 s, `letHide`, `placement: "dock"`). Polish pass (Dec 4 2026): `chapter` (ids from `Guide.chapters`, a step without one inherits the previous step's), `success(host)` (shown with a drawn check once `done` is true, then **carried to the top of the next step**, `guideCarriedSuccess`; the guide moves on after 0.35 s. It first paused 1.9 s on the message, which the user read as a delay after the price check), `tip(host)` (a "TIP" line under the body), `noDim` (no backdrop: steps about the whole window), `hero` (the medallion: first step), `celebrate` (medallion with a one-shot glow, wider box: last step). `setGuideSpotlight(id)` moves only the frame (not the box) to another element for a moment, cleared on every step change. Steps reach the app only through the **`GuideHost`** registered in `AppRefactored` (`registerGuideHost`: view / Settings / trade tab, item kind, example item, search done, results, trade login…), never component internals. Guides register on import (`src/guides/index.ts`; `defineGuide`).
- **Motion (Dec 4 2026, user: the box "pops around between steps"; make each click easy to follow with the eyes):** the box, the frame and the dimming's cut-out are **one element each for the whole guide** and glide to the next place (`--guide-glide` 0.42 s, `.guide-pop--placed` only after the first placement, so it doesn't fly in from 0,0; SVG `x / y / width / height` transition as CSS properties); the step's content is keyed and fades in; the frame pings once when it lands on a new element (`GLIDE_MS` later); while the next step's element isn't found yet the box stays put and the frame fades (no detour through the centre), and the element is looked for on every frame for up to 1.2 s. **Don't put the box back inside a per-step `<For>`/keyed block: it would be recreated and stop gliding.** Width doesn't transition (`placeBox` measures it). All motion is off with reduced motion.
- **Look ("shiny and captivating", user: "like finding a brand new car"):** gold gradient frame (`--guide-gold`, the box's 1 px padding; content scrolls in `.guide-pop__scroll` so the frame stays), gold corner brackets, warm light from the top, gold-gradient titles (`background-clip: text`, darkest stop 7.2:1), a polished gold Next / Finish (`.guide-btn-next`, dark text ≥ 5.4:1), gold progress track, gold frame with a soft glow on the element. **The frame's light** (`FrameLight` in GuideLayer, `@property --guide-angle` + a conic highlight over the gold): every 3.5–9 s, at random, the highlight drifts a random distance (sometimes backwards) round the frame over 1.8–3.2 s, and ~60% of the time a small four-point glint twinkles where it arrives (last step: every 2–4.5 s, 90%). Not while Agora is hidden, none with reduced motion. **Replaced a light sweep across the box on every step** (user: obtrusive and too predictable over 13 steps): keep the shine random and off the step changes.
- **Overlay** `components/guide/GuideLayer.tsx` (mounted once at the end of `.app-shell`): an SVG dim with a cut-out around the element (`pointer-events: none`: the user can click what the step asks), a bronze frame, and the step box in the InfoTip style (below the element, else above / right / left, else the window's bottom-right corner for large elements; centred without an element). A tall element at the left edge (the nav) with no room beside it at full width: the box narrows to fit on its right (≥ 260 px) before falling back to the corner. The head shows the chapter, "n of m" and a **progress track** (`guideTrack()`: one segment per step, grouped by chapter, passed and skipped steps filled). The footer is sticky (opaque) so Next / Finish stay in view when a step scrolls (150% text in a 460×600 window). Shared step parts in `components/guide/GuideParts.tsx`: `Key`, `Choice` (buttons, `aria-pressed`, `stacked` / `grid`, `onPreview` while pointed at or focused), `GuideOutline` (the chapters, numbered), `Checklist` (done = green check, open = dashed ring + hint; staggered entrance), `CheckIcon`. `GuidePoints` (lines that move the frame onto a part of the screen: Around Agora, the listings, the price table …). **Made obvious (Dec 4 2026, user: nothing said to hover, and "Point at one to see it" came after the lines and was missed):** the hint comes first in accent colour ("Hover over a line, or click it, to light up that part of the screen."), each line is a button with a locate icon and a hover state, the lit line has a gold edge, a click keeps its part lit (`aria-pressed`), and when the step opens the frame visits each part once by itself (0.9 s, then 1.5 s each, skipping parts not on screen; stops at the first hover, focus or click). Use them in new guides rather than hand-styled controls. A `data-guide` id may sit on a repeated element (each listing's Purchase): the overlay frames the **first one on screen** (the Live view's cards may be hidden earlier in the page). Step numbers leave out steps skipped on the way (`skipped` in the active state; "11 of 14" → "12 of 13" when the login is skipped: a gap read as a missing step), and the track drops their segments. The guide's Next / Finish **brightens on hover** (`.guide-btn-next…:hover:not(:disabled)`: Settings' own primary hover, which darkens, outranked it at first). An element not found within 1.2 s → "This part of Agora isn't on screen right now. Show me" (re-runs `goTo`). Styles `styles/guides.css` (z 8990–9000, under the tooltip layer's 10000 so InfoTips inside a highlighted group still show).
- **The native Trade Site webview can't be covered by HTML:** a box step makes it step aside (`guideCoversPage()` in `webviewShouldBeVisible`); a `"dock"` step is a bar **in the page's flow** at the bottom of `.app-shell`, so the content (and the webview, re-sized on `guideDocked` changes) shrinks and the trade site stays usable (login step).
- **While a guide is open:** Agora is solid (`setGuiding` in `utils/transparency.ts`) and clicking elsewhere doesn't hide it (`guideKeepsWindowOpen` in the blur handler), except in `letHide` steps that wait for something in the game (first price check). Escape (the global close hotkey) still hides it; the guide stays open and shows again with the window.
- **Progress** in `AgoraTauri.json` `guides` (`config_service::GuidesConfig`: `new_install`, `offered`, `progress[id] = {step, completed, dismissed, updated_at}`), commands `get_guide_state` (+ which game folders are known), `set_guide_progress` (ids `[a-z0-9-]{1,40}`, ≤ 32 guides). Saved on every step; ✕ / "Not now" = `dismissed` (resumable from Help, never auto-started again); Finish = `completed`.
- **First run** (`config_service::load_state`): a missing `AgoraTauri.json` sets `guides = Some({new_install: true})` **at load**, before the startup's game-folder auto-detection writes the file. A config **without** a `guides` key = a user from before the guides (`None`, and it stays absent when saved), so an update never starts a guide by surprise.
- **Startup** (lib.rs, after the splash): `should_autostart_getting_started()` (pure `autostart_getting_started`: not completed / dismissed, and a fresh install **or no game folder for either game**; never on a quiet start with Windows) → `request_guide` (`PENDING_GUIDE` + `start-guide` event, taken with `take_pending_guide`, like the reveal request) and the window is shown **with the focus** (a new user otherwise only saw a toast: the window stays hidden until a hotkey). Otherwise, users from before the guides (`offer_guides`) get **one** toast in place of the "ready" toast, "New in Agora: guided tours" (12 s), whose click (`help:guides` toast action) opens Help → Guides (`open-guides` event); marked `offered` when shown. A startup with warnings shows the warnings and keeps the offer for the next start. (User's choice, Dec 4 2026: offer once by toast.)
- **Getting Started** (`src/guides/gettingStarted.tsx`, 14 steps in 3 chapters; polish pass Dec 4 2026, the user's brief: new users should feel they're making progress and succeeding, with real choices and at-a-glance tips):
  - **Set up:** Welcome (medallion + the chapters outline) → **game and league** (PoE1 / PoE2 buttons, then the game's leagues as a grid; there's no other game switch in the UI: the game follows the last price check) → game folder (Settings → System, found or Browse; read at the next start) → **make it easy to read** (text size Standard / Larger / Largest = 100 / 115 / 130; transparency Solid / A little / More = 0 / 15 / 30, **shown while pointed at** via `setGuideTransparencyPreview`, which overrides every "solid" reason but resizing; both saved at once, as Settings → Display does) → **one screen or two** (two = the pin on; anchored at the pin) → hotkeys (the user's own keys via `hotkeyText`, shared formatter `utils/hotkeys.ts`).
  - **Your first price check:** first price check (waits for gear from Ctrl+D or the example item; success "Agora read your Storm Loop, Ruby Ring") → filters → Search tab (success "Found 230 listings") → what it's worth (the typical price large, cheapest beside it: `GuideHost.priceSummary`, the same `summarizePrices` as the summary, only when sorted cheapest first) → **the listings** (Dec 4 2026, user: the step talked about listings and Purchase without showing them; anchored at the list, `data-guide="trade.results"`; `GuidePoints` lines Your stats / Price and Purchase / Compare move the frame onto `trade.columns` (the header), `trade.deal` and `trade.star` of the first listing on screen) → **trade site login, optional** (dock; the trade home page, no search; done when `trade-auth-status` is TRUE, polled with `check_trade_auth`).
  - **Find your way:** **Around Agora** (anchored at the nav, `data-guide="nav"`; pointing at or focusing a line lights up its nav item; Stash only in PoE1) → **You're set**: a recap checklist built from the app's state (game + league, game folder, one / two screens + text size, the item checked, what it's worth, trade login), then **Where next** cards: Trading / Currency & market / Maps (PoE2: Waystones & tablets), the last tagged **ENDGAME** with "Once you reach the endgame's waystones / maps" (user: new players may not know what waystones and tablets are; the Mods line in Around Agora says "For the endgame" too). A card starts the guide with that id when one is registered (`hasGuide`), else finishes and opens the view.
  - Every step has a tip where there's something worth knowing beyond the step (quick check, live hotkey, Settings → Search, column sort / compare …). Tips must stay true to the features: check them when a feature changes.
- **Example items** (user's choice: yes): `services/example_items.rs`, an advanced copy of a plain rare ring per game (life, resistances; based on real copies), command `get_example_item(is_poe2)` → the same `ItemCopiedPayload` as Ctrl+D, so it goes through `handleItemCopied`. The Trade view marks it ("Example item from the guide…", `isExampleItem`); a real copy clears the mark. Searching with it is a real search (1 of the rate limit), started by the user.
- **Phase 2 guides** (`src/guides/trading.tsx`, `currency.tsx`, `maps.tsx`; shared parts in `src/guides/shared.tsx`: `FirstCheck`, `WhereNext` (the other guides, finished ones last, "Run again"), `gameName`, `plural`):
  - **Trading** (14 steps): an item (skipped when one is loaded) → every filter (`trade.filters`; points: Listing, Show all filters, Search Items) → Add Stat Filters / stat groups → Search (waits) → star two listings (`starredCount() >= 2`) → Compare tab → the matrix (Only differences) → Trade Site tab (pointed at, not opened: loading it costs a search) → Save (`trade.saved`) → the Saved view (Run, groups, Import) → ⚡ Live (`live.started`; logged in) → the Live view (list, feed tools, alert settings) → recap.
  - **Currency & market** (11 steps): the price table (Category, Signal, a row) → pick a currency (`currency.selected`) → its chart and flip calculator → 🔔 Set alert (`currency.alert-saved`) → watchlist / right-click menu → What changed → Alerts tab (`currency.tab.alerts`) → the alerts → Portfolio → recap (alerts, watchlists and trades counted from the market store, `utils/market.ts`).
  - **Maps** (PoE1 8 steps, PoE2 up to 12; endgame): mark mods (waits for a **Dangerous** mark, `mods.marked.3`: the first click only makes Good) → Show chips → the three search modes → Copy (`mods.copied`; Ctrl+F, Ctrl+V in the stash) → PoE2 Tablets: the section (`mods.section.tablets`), ★ wanted (`tablets.marked`), their search (`tablets.copied`) → check a map / waystone / tablet with Ctrl+X → its lines (`mods.checked` / `tablets.checked`) → recap.
- **Stash guide (Path of Exile 1, Dec 5 2026, user's request)** (`src/guides/stash.tsx`, `poe1Only`: Help → Guides and the "Where next" cards leave it out in PoE2; 10 steps): Connect (the trade site login, docked like Getting Started's, skipped when logged in or connected; the account name, `stash.connect`) → Read your tabs (choose tabs `stash.tabs`, Scan Once `stash.scan`, waits for `stash.scanned`) → What's worth selling (the rows `stash.list`: value score `stash.score`, key mods `stash.keymods`, ✕ `stash.hide`; Find `stash.find`, waits for `stash.found`, tip: price check it with the quick check key; the toolbar `stash.toolbar`: `stash.kind` / `stash.slot` / `stash.min`) → recap. The view's state reaches the guide through `utils/stashStatus.ts` (connected, account, tabs, chosen, items; set by StashView in an effect, kept after it unmounts); the intro opens the Stash view, so the state is known before `skip`s are decided. A step never scans (stash reads count against the ACCOUNT's limit).
- **Audit of every guide (Dec 5 2026, user's request), against what changed since Dec 4:** reversed hotkeys (texts follow the user's keys: `hotkeyText`), the quick map check (Maps: a new "at the cursor" step waiting for `mods.quickcheck`, which AppRefactored notes on the backend's `map-quick-checked` event; the Mods view check is now "The whole picture"), themes (Getting Started's comfort step offers them: `GuideHost.theme / setTheme` → `chooseTheme`), Settings → System's **Find** button (game folder step), result cards (detail level: `trade.density` via `DensitySwitch guide=`; Check if still listed in a listing's details; a new Trading step "Read the listings"), filter sections that open / tick themselves when used and stay muted otherwise (Trading's filters step), poe.ninja's wider coverage and a checked stack's value (Currency), the stash using the trade site login (Getting Started's login step and recap, Around Agora's Stash line). Help → Quick answers gained: where the filters are after a quick check, the map check popup that doesn't close, the Stash can't read my tabs; the price-check question names both keys. Checked: `tsc`, `check:guides` (83 anchors), a Vite transform of every changed module. **Not run in the app or a preview** (the steps themselves).
- **Guides reviewed for the Dec 5 2026 results / Compare / currency changes (user's request):** both "read the listings" steps (Getting Started, Trading) describe the item-stat column (DPS or defences before the searched stats, its values sort), Detailed's "Sort by" bar (the sort bar carries `trade.columns` there, since Detailed has no column header), Detailed as "each listing a full card: the item with its sockets and every mod", ↻ (seller in its tooltip, click to re-check; Trading still named "Check if still listed"), mods best tier first and the source letters (F / D / C). Trading: the Compare tab's glow (star step tip), locked listings flagged in Compare. Currency: the description behind the "i" by a currency's name. Help: the rate-limit answer mentions the trade site's own up-to-10-minute blocks. Checked: `tsc`, `check:guides` (83 anchors), Vite transforms. **Not run step by step in the app.**
- **Guide events** (`noteGuideEvent(name)` / `guideEventSince(name)` since the step opened / `guideEventCount(name)` this session): for actions that live inside a view and aren't otherwise exposed. Sent by: ModsView (`mods.section.<s>` on a click, `mods.mode`, `mods.copied`), TabletModsPanel (`tablets.copied`), CurrencyView (`currency.tab.<t>`, `currency.selected`, `currency.flip`, `currency.ctxmenu`), AlertEditor (`currency.alert-saved`), AppRefactored (`mods.marked` + `mods.marked.<tier>`, `tablets.marked`, `trade.saved`, `saved.run`, `live.started`, `mods.quickcheck`), StashView (`stash.scanned`, `stash.found`). **A new guide that waits for an in-view action adds an event at the control, not a host method.**
- **Views a guide opens on a tab / section:** `requestCurrencyTab(tab)` (CurrencyView) and `requestModsSection(section)` (ModsView) are module-level requests the view acts on when it mounts or is open (each request handled once, `handled…Request`), since those tabs are local to the views. Host: `openCurrency(tab)`, `openMods(section)`, `openTradeTab(tab)` (never "browser": loading the trade site costs a search).
- **`include: [ids]`** on a step (Dec 4 2026, user report: the Save step's box covered the Save form): elements framed together with the anchor while on screen (a dropdown / form the step's control opens); the frame, the cut-out and the box's place use the area around all of them. Used for the Save form (`trade.save-form`) and the watchlist menu (`currency.watchlist-menu`). The alert editor needs none: its modal sits above the guide box. **`placement` can be a function**: the Trade Site step is a box until the user opens the tab, then the docked bar (a box there hid the native trade site, so clicking the tab showed an empty page; user report). The step only invites the click (it runs the search on the trade site). **Docking glides:** the bar appearing at the bottom while the user looked at the tab they'd just clicked went unnoticed (user report), and nothing can be drawn across the trade site in between. So a step that docks first glides its box to the bottom centre (`guideWantsDock` → GuideLayer → `setGuideDockShown` after `GLIDE_MS`), the trade site staying hidden meanwhile (`guideDocked()` = the bar is actually up, which `guideCoversPage` / `webviewShouldBeVisible` follow); the bar then rises in with a fading gold glow (`guide-dock-in`). Getting Started's login step does the same.
- **`only(host)`** on a step: it applies only here (PoE2-only tablet steps): left out of the count, the track and the welcome outline (`applicableChapters`) from the start, unlike `skip`, which is decided on arrival.
- **Help page (polish pass Dec 4 2026, user's request: more intuitive):** a main column (Guides, Quick answers, Report a problem) and, from 820 px (container query on `.help-page`), a side column (Your setup, Log files; sticky); stacked below. Styles in `views.css` ("HELP VIEW").
  - **Guides are cards** (`GuideCard`): icon (`Guide.icon`), title, tag (`Guide.tag`, Maps "Endgame"), the summary **visible** (it was behind an "i"), length · step count (`stepCount`: steps that apply here) or a progress bar "5 of 14 done", one main action (Start / Resume / Run again) and "Start over" as a link. Getting Started is marked **Start here** (gold ribbon) until done. A guide closed on its first step (Welcome → "Not now") counts as not started: it showed "Step 1 of 14" with an empty bar.
  - **Quick answers** (`<details>`): the price check keys do nothing (the user's own keys), where the filters are after a quick check, how to get fresh listings (a second quick check of the same item searches again; Search again; ⚡ Live; Dec 5 2026), why a unique's mods aren't switched on (the 3-roll rule, columns, Settings → Search → Uniques; same day), the map check popup doesn't close, Agora hides when I click the game, a search waits / rate limited, Purchase says Log in, the Stash can't read my tabs, mod tiers missing, the browser check banner; each with a button to the fix where there is one (through the guide host: Settings → Hotkeys / System, the Trade Site tab). **Keep the answers true to the app; check them when a feature changes.**
  - **Report form:** two cards (🐞 Something's wrong / 💡 I have an idea, with a line each), "(optional)" muted, "Include my setup (Agora version, Windows, game, league)", a lock before the privacy line, a visible "Describe it in a few words to send." while Send is disabled (a `title` on a disabled button never shows), "Report on GitHub instead" and "See open reports →" as links.
  - **Messages appear next to what they're about** (form, Copy → "Copied ✓", logs), not at the top of the page where they were scrolled away.
  - **Your setup** is a compact two-column list with Copy in its header.
  - Checked by rendering the real HelpView in Chrome with mocked commands at 1100 px and 460 px, 100% / 150% text (nothing overflows; the guide cards first spilled at 150%: grid minimums are `min(100%, …)` now). **Seen by the user in `tauri dev` (Dec 4 2026, wide window): approved ("a solid improvement").** Not yet tried there: the Quick answers' buttons, Copy, the narrow layout.
- **Adding a step or guide:** put `data-guide="area.thing"` on the element (SettingsGroup takes `guide="…"`; nav items are `nav.<view>`), and run **`npm run check:guides`** (`scripts/check-guide-anchors.mjs`: fails when a step's anchor no longer exists in `src/`). New `GuideHost` needs go in the interface and `AppRefactored`'s registration, not in the step (polish pass added: leagues / setLeague, pinned / setPinned, textScale / setTextScale, transparency / setTransparency, itemName, priceSummary; Dec 5 2026: theme / setTheme; `AppRefactored` keeps `textScalePct` / `transparencyPct` signals for them). Never let a step start a search or other rate-limited request on its own: the user clicks.

### Project Page & GitHub Presence (Dec 6 2026)

- **Repo settings** (`gh repo edit`): description "Price checker, trade overlay and market tool for Path of Exile 1 & 2 (Windows)", website https://sweigh.github.io/Agora/, 19 topics (`pathofexile`, `path-of-exile`, `poe`, `poe2`, `path-of-exile-2`, `pathofexile2`, `poe-trade`, `price-checker`, …; the first ones are what popular PoE tools use), Discussions on, wiki off. The issue chooser (`.github/ISSUE_TEMPLATE/config.yml`) sends questions to Discussions.
- **Project page** `site/` (static HTML / CSS / JS; **light editorial design since Dec 6 2026, user's request**: the first version's dark + gold + Fontin was the look most PoE tools share. Paper `#f6f2ea`, ink `#17140f`, one ember accent `#b0400f` (5.2:1), contrast measured for every text colour; Cormorant Garamond for headings and IBM Plex Sans for text, both OFL, subset to WOFF2 in `site/fonts/` with their `OFL-*.txt`; Fontin only for in-game text, with the exljbris attribution. Hero: "What's it worth, *exile?*", a live constellation (Dec 6 2026, replaced a static SVG web the user found simplistic: a canvas in `site.js`, stars drifting and twinkling, links forming between near stars, a few ember stars, an ember cluster lighting up every few seconds, stars reaching for the pointer; paused off screen / in a hidden tab, one still frame under reduced motion, kept inside the hero so its fade ends before the edge) and a drop of in-game-style loot labels falling in, each priced (real example prices from the cached poe.ninja data, captioned as examples). Then the "One key" stage: `demo-quick-check.webp` large in a window frame with four numbered notes (absolute on wide screens, a list below 1180 px). Animations end in their final state under reduced motion. **Why Agora** (after the stage, user's request: users need to see why Agora beats the in-game market and other apps, saved searches above all): "The market forgets your searches. *Agora doesn't.*" with `demo-saved.webp`, four ticks, then a six-point grid. **Claims rule:** about the in-game market say only what's confirmed (the user: it can't save a search; PoE2 0.5 patch notes: Shift+Alt+click fills its search, mods can be toggled); don't name or knock competing apps (their READMEs only show price checks / map warnings), say what Agora adds. **Pictures open in a viewer** (`<dialog class="lightbox">`, `a.zoom` links, site.js: arrows, Esc, backdrop click, focus back to the link, scroll locked; without JS the link opens the picture). **No install steps section** (removed Dec 6 2026, user's request): the header's Install goes to `#top` (the hero's Download button, `.js-download`, which site.js points at the latest installer); the "Windows protected your PC" explanation is a FAQ entry. Checked: renders at 1440 px and 390 px; no horizontal overflow at 390 / 820 (the constellation is clipped by `.hero { overflow-x: clip }`, not on body: a body clip goes to the viewport), published by `.github/workflows/pages.yml` on every push touching `site/` or `docs/images/screenshots/` (Pages source: GitHub Actions). The download button asks GitHub's API for the latest release's `_x64-setup.exe` (falls back to the releases page). The hero is an illustrated price check (a rare ring, a price band), marked "illustration". SEO: canonical, Open Graph (`site/og.png`), JSON-LD SoftwareApplication, `sitemap.xml` (no robots.txt: it only counts at a domain's root). Checked by rendering it with headless Edge at 1280 px and in a 390 px frame (no horizontal overflow).
- **Screenshots (Dec 6 2026, made by Claude, no game in them; overlay-over-the-game shots deferred by the user):** WebP in `docs/images/screenshots/` (its `README.md` lists them): stills at 1.5× of each primary function (price check, results, Detailed, Compare, Saved, Live, Currency, Portfolio, Alerts, map check, map popup, tablets, the four themes, a guide step) and four animations (`demo-price-check`, `demo-compare`, `demo-map-marks`, `demo-themes`; ~15 fps, a drawn cursor with a click pulse; the price check opens on its result frame). The homepage shows them in its feature rows (`site/index.html` `.feat`: text beside the picture, alternating sides, extra shots as thumbnails; animations swap to a still under reduced motion), the README under each feature. The publish workflow copies the folder into `site/screenshots/` (git-ignored; copy it there by hand to preview `site/` locally). **How they were made** (the harness was temporary, in the session's scratch folder, not committed): Agora's real frontend (`npx vite --port 1437`) in headless Edge (`playwright-core`, channel msedge) with a stand-in Tauri IPC (`window.__TAURI_INTERNALS__`: invoke, transformCallback, metadata; events through `plugin:event|listen`), fed by fixtures from a temporary `#[ignore]` Rust test run in-crate on real data: `get_example_item`, a parsed rare waystone, ONE real PoE2 trade search + fetch per result set (rings, body armours) converted by `trade_api::result_item_from_fetch` (split out of `fetch_items_checked` for this, no behaviour change; 105 trade tests pass) **with seller names replaced by invented ones and the raw responses deleted**, `result_columns`, the area / tablet pools, the cached poe.ninja snapshot and daily histories. Portfolio, alerts, saved and live searches are invented samples. Animations: the browser's screencast frames → Pillow animated WebP. To redo after a UI change, rebuild such a harness the same way (never put real account names, the user's own stash / ledger / sessions in shots).
- **Brand images** `tools/brand/` (`banner.html`, `social-preview.html`, `brand.css`): `render.ps1` renders them with headless Edge into `docs/images/banner.png` (README top, 1600×480) and `docs/images/social-preview.png` (1280×640) and copies the latter to `site/og.png`. **The social preview must be uploaded by hand** (GitHub has no API for it): Settings → General → Social preview. Uploaded Dec 6 2026 (via Claude in Chrome with the user's login; the repo reports `usesCustomOpenGraphImage: true`); re-upload after changing `social-preview.html`.
- **What the page and README claim must stay true:** default hotkeys (Ctrl+D quick check, Ctrl+Shift+D filters, Ctrl+X map check), the installer isn't Authenticode-signed (hence the SmartScreen note; updates are minisign-checked), "What does Agora do with the game" (copy keys once per hotkey, reads the game's data files, no memory access). Check them when those change.

### In-App Updater (Implemented — Nov 30 2026)

**How it works:** `tauri-plugin-updater`, driven entirely from Rust (`services/updater_service.rs`). The webview gets no updater-plugin permissions, only Agora's own commands: `check_for_update`, `get_update_status`, `install_update`.
- **Startup:** release builds only, 8 s after the startup toast. One GET of `latest.json` from Agora's latest release (`https://github.com/Sweigh/Agora/releases/latest/download/latest.json`; `plugins.updater.endpoints` takes a list, tried in order until one answers: tauri-plugin-updater 2.9 `updater.rs`). Copies up to 0.11.2 only know `Sweigh/Agora-releases`' address. No personal data is sent. If a newer version exists: the `update-available` event, a toast, and an "Update X.Y.Z" pill in the title bar that opens Settings → Updates.
- **Settings → Updates** (`components/settings/UpdatesSection.tsx`): installed version, "Check for updates", and "Update now" with download progress (`update-progress` event).
- **Release notes ("What's new", Dec 2 2026):** `latest.json` `notes` is the GitHub release's Markdown. `utils/releaseNotes.ts` parses the subset the notes use (`#` headings or a line that is only `**x**`, `-`/`*` bullets, paragraphs, inline `**bold**` / `` `code` ``) into blocks rendered as **elements, never `innerHTML`** (the notes are downloaded). Shown at the base font size on a solid panel, up to `min(60vh, 520px)` before scrolling. Before, they were a raw `<pre>` at 10 px in a 160 px box, with the Markdown symbols showing. Write notes in that subset.
- **Notes file encoding:** `release.ps1` reads `-NotesFile` with `-Encoding UTF8`. Windows PowerShell 5.1 reads a BOM-less file as ANSI, which published "Settings â†’ Display" in the 0.5.0 notes (fixed Dec 2 2026; 0.5.0's `latest.json` still has it). Keep `release.ps1` itself ASCII-only for the same reason (it has no BOM).
- **Install:** download → verify the minisign signature against `plugins.updater.pubkey` → run the installer with `/UPDATE /P /R` (passive). The custom NSIS template updates in place in `/UPDATE` mode and relaunches Agora. On Windows, Agora exits when the installer starts.
- **Missing config:** the plugin is registered only when `plugins.updater` exists in `tauri.conf.json` (`updater_configured` in `run()`), because its config is mandatory once registered. Without it Agora runs without updates; the Settings tab says so.

**Portable copies (Dec 6 2026, user's request):** `release.ps1` writes a `portable` file into the publish folder's `Agora_<version>_portable` (Agora.exe + `resources\tools`), zips it to `Agora_<version>_portable.zip` (~15 MB) and uploads the zip with the release. `updater_service::is_portable()` = that file next to the exe (`PORTABLE_MARKER`; test `portable_copies_are_recognised_by_their_marker_file`): `UpdateStatus.portable`, `install()` refuses (the installer would put a second, regular copy into Program Files, with an admin prompt), and Settings → Updates shows **Download the new version** (`open_download_page`, a fixed `RELEASES_URL`). What else differs, checked in the code: Start with Windows works (it registers the running exe; breaks if the folder moves), WebView2 must already be installed (the installer bootstraps it), settings / caches / the trade-site login / a saved POESESSID still live in `%APPDATA%\Agora`, `%LOCALAPPDATA%\com.agora.poe-overlay` and Credential Manager (deleting the folder leaves them), no shortcuts or Apps & features entry, the unsigned exe can trigger SmartScreen, an installed and a portable copy can't run at once (single instance). 1.0.0 has no zip on purpose: its updater would run the installer. The project page shows **Portable (.zip)** under the download button only when the latest release has a zip (`site.js`); FAQ and README say "from 1.0.1".

**Signing key:** generated by the user (`npx tauri signer generate -w "%USERPROFILE%\.tauri\agora-updater.key"`, password-protected). **Never commit the private key or its password.** Only the public key goes into `tauri.conf.json`. Losing the private key means installed copies can't be updated any more: they would need a manual reinstall of a build with a new pubkey. Keep a backup.

**Releasing** (`scripts/release.ps1`): bump the version in `package.json` (`npm version X --no-git-tag-version`), `src-tauri/Cargo.toml` and `tauri.conf.json`, and commit. Then run `.\scripts\release.ps1 -Notes "..."` in your own terminal; it prompts for the key password. It builds with `createUpdaterArtifacts` (signed installer + `.sig`), writes `latest.json`, and copies everything plus a portable folder to the publish folder. Add `-Publish` to create GitHub release `vX` on `Sweigh/Agora` with the installer, `.sig` and `latest.json` (the script refuses while the repo isn't public: a private repo's release files need a login). It also refuses to build without `src-tauri/resources/tools/oo2core.dll` (not in git) and refuses to publish an exe that contains the home folder's path (see the rule at the top). Releases up to 0.11.2 were published on `Sweigh/Agora-releases`; 0.3.0–0.11.1 were deleted Dec 6 2026 (their exe had the build machine's user path). **Plain `npm run tauri build` fails without the signing key** once `createUpdaterArtifacts` is on.

**First release with the updater** must be installed manually; versions before it have no updater.

### Purchase ("Travel to Hideout") (Direct request added Nov 30 2026)

`initiate_purchase` (lib.rs) has two paths:
- **Direct (fast):** if the hidden `trade-browser` webview is on a pathofexile.com page (it usually sits on the trade home page after the auth check, logged in), `build_direct_purchase_js` runs there with the user's own session:
  1. `GET /api/trade2/fetch/<listing>?query=<queryId>` to read `listing.hideout_token`. **The token is only included for logged-in fetches** (it is tied to the buyer), so Agora's own anonymous fetches never carry it. One `TradeFetch` slot is reserved first.
  2. `POST /api/trade2/whisper` with `{"token": hideout_token}` → `{"success":true}`. This format was **verified Nov 30 2026** from the real button (`purchase_log.txt`: `xhr POST /api/trade2/whisper {"token":"<1223 chars>"}` → `200 {"success":true}`).

  It reports via `document.title` `AGORA_PURCHASE_DIRECT_SUCCESS` or `…DIRECT_FAILED:<why>`. The query id comes from the search's trade URL (`query_id_from_trade_url`). PoE1 uses `/api/trade/…`.
- **Click (fallback):** `run_click_purchase`: a targeted search by seller, then the search page is loaded hidden and the listing's `button.direct-btn` is clicked. It runs when the trade page isn't loaded, on any `DIRECT_FAILED`, or when there's no answer within 8 s (`PENDING_FALLBACK` is taken at most once). The click script is injected on the page-load event and polls every 150 ms.
- **Login check ("Checking…"):** `check_trade_auth` runs when a search starts while the status is unknown (first search of the session), and after every search. A newly created webview runs the check on its first page load (`PENDING_AUTH_JS`; it used to wait a fixed 3 s), and an existing one runs it immediately. It only ever loads the trade home page.
- **Diagnostics:** `%APPDATA%\Agora\purchase_log.txt` logs which path ran, why the direct path failed (incl. the listing's field names if the token is missing), and, on the click path, the request the real button sent plus its answer (`PURCHASE_REQ/RESP`, long values shortened). If GGG changes the endpoint, read this log and update `build_direct_purchase_js`.

### Transparent Splash Screen (Implemented)

**Feature:** A floating, borderless splash screen that displays just the logo, spinner, and status text with no visible window frame or background.

**Critical Configuration (`tauri.conf.json`):**
```json
{
  "label": "splashscreen",
  "width": 550,
  "height": 550,
  "decorations": false,
  "transparent": true,
  "shadow": false,
  "backgroundColor": "#00000000",
  "alwaysOnTop": true,
  "skipTaskbar": true,
  "center": true,
  "visible": true,
  "resizable": false,
  "url": "splashscreen.html"
}
```

**Key Settings Explained:**
- `transparent: true` - Enables window transparency
- `shadow: false` - **CRITICAL** - Removes rectangular window shadow that reveals the invisible border
- `backgroundColor: "#00000000"` - Prevents WebView2 white flash during initialization

**CSS Requirements (`splashscreen.html`):**
```css
html, body {
  background-color: transparent; /* CRITICAL - no background */
}
```

**Visibility Without JavaScript Dependency:**
- Elements use CSS animations that start immediately (no JS needed for initial display)
- `animation: fadeIn 0.4s ease-out forwards, pulse 2s ease-in-out 0.4s infinite;`
- Tauri API listeners are optional enhancement, wrapped in try-catch with retry loop

**Glow Effect Sizing:**
- Logo glow must not exceed window bounds (reveals invisible border)
- Current: 225px logo with 30px max glow radius in 550px window
- Formula: `window_size > logo_size + (glow_radius * 2) + buffer`

**Key Files:**
- `src-tauri/tauri.conf.json` - Splash window configuration
- `public/splashscreen.html` - Splash screen HTML/CSS/JS
- `src-tauri/src/lib.rs` - `emit_splash_status()` and `close_splash_with_fade()`

**Common Pitfalls:**
1. Missing `shadow: false` -> rectangular shadow reveals window bounds
2. Missing `backgroundColor: "#00000000"` -> white flash on startup
3. JS crashing before fallback -> elements stay at `opacity: 0` (use CSS animations)
4. Glow hitting window edge -> reveals invisible border (increase window size or reduce glow)

---

## Fixed Issues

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

### Mod Text Normalization: "reduced" <-> "increased" (Fixed)

**Issue:** Mods like "20% reduced Attribute Requirements" don't match the filter database.

**Root Cause:** PoE uses the same stat ID for both "increased" and "reduced" variants. The filter database (`FiltersTwo.json`) only stores the "increased" form. When the value is negative, PoE displays "reduced" instead.

**Solution:** Implemented extensible normalization in `trade_api.rs`:

```rust
// Static arrays define text substitutions
static REDUCED_TO_INCREASED: &[(&str, &str)] = &[
    ("reduced Attribute Requirements", "increased Attribute Requirements"),
    // ADD NEW PATTERNS HERE as they are discovered
];
```

**How it works:**
1. `normalize_mod_text_for_matching()` converts display text to canonical form
2. Matching uses normalized text; original preserved for display
3. Log shows: `Normalized: '20% reduced ...' -> '20% increased ...'`

**Adding New Patterns:**
1. Check `%APPDATA%\Agora\api_trade_log.txt` for "NOT FOUND" entries
2. Search `FiltersTwo.json` for the canonical wording (usually "increased" or "more")
3. Add tuple to appropriate static array in `trade_api.rs`
4. Verify with `cargo test` / `npm run tauri dev`; ship via `scripts/release.ps1`

**Key File:** `src-tauri/src/services/trade_api.rs`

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

### Magic Item Base Type Extraction (Fixed)

**Issue:** Searching for magic items like "Breach Ring of Archaeology" resulted in "400 Bad Request: Unknown item base type" from the trade API.

**Root Cause:** For Magic rarity items, the parser stored the full magic name (e.g., "Breach Ring of Archaeology") in `type_line` instead of extracting just the base type ("Breach Ring"). The trade API expects only the base type, not magic prefixes/suffixes.

In `item_data.rs`:
```rust
} else if i == 2 && lines.len() == 3 {
    // Normal/Magic: this is the type
    self.type_line = line.to_string();  // Stored "Breach Ring of Archaeology" - WRONG
}
```

**Fix Applied:**
Ported the C# logic that extracts base types from magic item names:

1. **Created `base_service.rs`:** New service to load and cache base type data from `BasesTwo.json`
2. **Base type extraction function:** Finds all base types contained in the magic name, returns the longest match
3. **Updated `item_data.rs`:** After parsing magic items, extracts the base type before building the trade request

```rust
// In item_data.rs parse() function:
if item.flag.magic && !item.flag.map && !item.flag.waystones && item.flag.identified {
    if let Some(base_type) = base_service::extract_base_type_from_magic_name(&item.type_line) {
        item.type_line = base_type;  // "Breach Ring of Archaeology" -> "Breach Ring"
    }
}
```

**Key Files:**
- `src-tauri/src/services/base_service.rs` - Base type data loading and extraction
- `src-tauri/src/services/mod.rs` - Added `base_service` module
- `src-tauri/src/parser/item_data.rs` - Added base type extraction for magic items
- `src-tauri/src/lib.rs` - Loads base data on startup

**Prevention:**
- Magic item names include prefixes and suffixes that must be stripped before sending to trade API
- Use longest match algorithm when multiple base types could match (e.g., "Ring" vs "Breach Ring")
- Load base types from `BasesTwo.json` which contains all valid base types

---

### Implicit Mods Searched as Explicit (Fixed)

**Issue:** When an item has an implicit mod (e.g., `+22% Chance to Block Attack Damage while wielding a Staff (implicit)`), the filters tab correctly labels it as "Implicit", but the trade API search uses the wrong stat ID (`explicit.stat_1778298516` instead of `implicit.stat_1001829678`), showing "unavailable stat" and returning 0 results.

**Root Cause:** The filter database has implicit versions of mods with extra qualifier text that the clipboard doesn't include:
- Clipboard (after `(implicit)` removal): `+22% Chance to Block Attack Damage while wielding a Staff`
- Filter DB implicit entry: `+#% Chance to Block Attack Damage while wielding a Staff (Staves)` → `implicit.stat_1001829678`
- Filter DB explicit entry: `+#% Chance to Block Attack Damage while wielding a Staff` → `explicit.stat_1778298516`

The HashMap lookup only found the explicit entry (matching text) because the implicit entry had the extra `(Staves)` suffix. These are **different stat IDs** — the stat numbers differ between implicit and explicit versions.

The filter service already handled one such qualifier — `(Local)` — with a specific `strip_suffix` check. But `(Staves)`, `(Shields)`, `(Legacy)`, and other qualifiers were not handled.

**Fix Applied:**
Generalized the qualifier stripping in `filter_service.rs` `cache_filter_data()` to handle ALL trailing parenthetical qualifiers containing only letters/spaces. Uses regex `\s+\([a-zA-Z][a-zA-Z ]*\)\s*$` to catch qualifiers like `(Staves)`, `(Shields)`, `(Legacy)`, `(Charm)`, `(Jewel)`, etc. while safely excluding parameter-containing qualifiers like `(#)`, `(Tier 14+)`.

Entries with qualifiers are now indexed under BOTH the full key and the stripped key, so the category preference logic finds the correct implicit entry.

**Key File:** `src-tauri/src/services/filter_service.rs` — `TRAILING_QUALIFIER` regex and its use in `cache_filter_data()`

**Prevention:**
- Filter DB entries may have trailing qualifiers (e.g., `(Staves)`, `(Local)`) that don't appear in clipboard text
- Different categories can have completely different stat IDs for the same mod text — do NOT assume prefix-swapping works
- Always index filter entries under both full text and qualifier-stripped text for reliable matching

### Local Mods Searched as Global on Staves/Warstaves (Fixed)

**Issue:** Mods like "Adds # to # Physical Damage" on Staves, Warstaves, and Quarterstaves weapons were searched using the global stat ID instead of the local (weapon) stat ID. This caused incorrect or zero trade results because the trade API distinguishes between local weapon mods and global mods.

**Root Cause:** The weapon detection in `item_flag.rs` uses substring matching against an array of weapon class names. The array used singular forms ("staff", "warstaff", "quarterstaff") but PoE item classes use irregular plurals ("Staves", "Warstaves", "Quarterstaves"). Since "staves" does NOT contain "staff" (different word forms), these classes were not detected as weapons. This caused `flag.weapon = false`, which made `select_best_candidate()` prefer the global mod variant instead of the `(Local)` variant.

Similarly, "Focii" (PoE2 plural of Focus) was not detected as armour because "focii" does not contain "focus".

**Fix Applied:**
Added `"staves"` to the `weapon_classes` array and `"focii"` to the `armour_classes` array in `src-tauri/src/parser/item_flag.rs`. Since all three failing weapon classes contain "staves" as a substring, this single addition fixes Staves, Warstaves, and Quarterstaves detection.

**Key File:** `src-tauri/src/parser/item_flag.rs` — `detect_equipment_category()`

**Prevention:**
- When adding weapon/armour class detection, always account for irregular plurals (e.g., staff→staves, not staffs)
- The `weapon_classes` array uses substring matching via `.contains()`, so adding a common suffix like "staves" covers all variants
- Test detection against actual PoE item class names (plural forms from the game clipboard)

---

### Transfigured Gems Return "Unknown item base type" (Fixed)

**Issue:** Price-checking transfigured gems (e.g., "Summon Stone Golem of Safeguarding") returned `400 Bad Request: Unknown item base type` from the trade API.

**Root Cause:** The parser stored the full transfigured gem name in `type_line` (e.g., "Summon Stone Golem of Safeguarding") and sent it directly as the `type` field in the trade request. The PoE trade API only recognizes base gem names as valid types. Transfigured variants share their base gem's type and are distinguished by a `disc` (discriminator) field:
```json
{"type": "Summon Stone Golem"}
{"type": "Summon Stone Golem", "text": "Summon Stone Golem of Safeguarding", "disc": "alt_y"}
```

The correct query format for a specific transfigured variant is:
```json
{ "type": { "discriminator": "alt_y", "option": "Summon Stone Golem" } }
```

**Fix Applied:**
1. **New service `gem_data_service.rs`**: Downloads items data from the PoE trade API (`/api/trade/data/items` for PoE1, `/api/trade2/data/items` for PoE2) on startup, extracts gem entries with `disc` fields, and caches them as `GemData.json`/`GemDataTwo.json` in AppData.
2. **`TypeQuery` enum in `trade_api.rs`**: Supports both `Simple(String)` and `WithDisc { discriminator, option }` serialization for the `type` field, using `#[serde(untagged)]`.
3. **Transfigured gem branch in `trade_api.rs`**: When `flag.gem && flag.transfigured`, looks up the discriminator via `gem_data_service::get_gem_disc_info()`. Falls back to stripping " of \<Variant\>" suffix via `rfind(" of ")` if disc data unavailable.

**Key Files:**
- `src-tauri/src/services/gem_data_service.rs` — Download, cache, and serve gem disc data
- `src-tauri/src/services/trade_api.rs` — `TypeQuery` enum and transfigured gem query building
- `src-tauri/src/lib.rs` — Gem data refresh on startup

**Prevention:**
- The PoE trade API's `type` field only accepts values from its items data endpoint — not the display names of variants
- Transfigured gems (and potentially other variant items) require a `{ discriminator, option }` object in the `type` field
- Always check the items data endpoint (`/api/trade/data/items`) to verify valid type values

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

**PoE1 categories are discovered, not listed by hand (Dec 5 2026, user report: 3.30 Covens' Threads, Astrolabes … never appeared; Beasts, Wombgifts, Maps showed "No poe.ninja data").** Causes: the trade site's "Fragments, Threads & Mapping" was mapped to poe.ninja's Fragment + Scarab only (Scarabs are gone), Allflame Embers lost their own trade category, and Beasts / Wombgifts / Corpses / Viscera / Invitations / Maps are poe.ninja **item lists** (`stash/current/item/overview`), which Agora never read. Now `fetch_poe1_pricing` asks every candidate once a day per league (`poe1_candidates`: the trade categories' known types, `POE1_EXTRA_EXCHANGE`, the old fallback list, and **guesses from the trade site's own labels**, `label_guesses`: "Fragments, Threads & Mapping" → Fragment / Thread / Mapping, so a new league's kinds are tried without an update; exchange and item lists both) and keeps those that answered with prices in `Data/NinjaTypes_<league>_poe1.json` (re-checked after 24 h; a failure is kept to retry; a 4xx from the item endpoint = no such category; an item list that adds no new names isn't kept). Item lists: one row per name, the most-listed line (`item_rows`: Wombgifts come in four item levels, one Viscera item in 296 mod variants), no exchange history or volume. Checked live on Covens (`live_poe1_discovery`, `#[ignore]`): Threads 10, Astrolabes 10, Ducats 1, Allflame Embers 11, Beasts 51, Wombgifts 4, Invitations 4, Corpses 102, Viscera 421, Maps 35, Unique Maps 26, Blighted Maps 16 priced; kept item lists exactly the 8 real ones. Still "No poe.ninja data", correctly: Heist contracts / Sanctum tomes (the trade site lists them per level), Reliquary Keys, Blessings, shards, legacy orbs. **PoE2 discovers its exchange categories the same way** (same day, user's request): `poe2_candidates` = `POE2_EXCHANGE_TYPES` + the trade site's PoE2 category ids (poe.ninja uses the same names for most) + plural label guesses (`label_guesses_as(…, false)`: "Abyssal Bones" → AbyssalBones), kept in `Data/NinjaTypes_<league>_poe2.json`. Exchange only: PoE2's poe.ninja item lists hold only uniques (UniqueTablets, UniqueCharms …; Waystones / Tablets / Talismans 404), which the unique price card covers. Checked live on Runes of Aldur (`live_poe2_discovery`, `#[ignore]`): the same 14 categories as the fixed list, nothing new this league.

**The category dropdown lists only categories with a price** (`priced_categories`, used by the PoE1 / PoE2 builds and `remerge_unpriced`; user, Dec 5 2026: "several categories listed without any values"): Heist Contracts, Sanctum Tomes, Legacy Items have none in Covens; their items stay under All and in the search, and a price check of one opens All (`focusCurrency`). **A split trade category's unmatched items join the sibling named first in its label** (`sibling_category`: Reliquary Keys / Blessings in "Fragments, Threads & Mapping" → Fragments; there was a "Fragments, Threads & Mapping" category of only unpriced rows next to Threads). Agora's own wording wins over a trade id used as a name ("EnshroudingCrystals" → "Enshrouding Crystals").

**Known gap:** the Poe2Scout fallback is still broken (its API moved; new location unknown).

**Prevention:**
- Check `core.primary` — never assume Exchange API values are in chaos
- Never cache a snapshot that priced nothing; a transient failure then sticks for the cache lifetime
- When prices look empty, curl the endpoint first — external APIs drift between leagues

### Trade Webview Stayed Visible Over Settings (Fixed)

**Issue:** Opening Settings while on the Trade Site tab left the pathofexile.com webview drawn over the settings panel.

**Root Cause:** The trade webview is a **native child webview** layered above the page — `<Show>`/CSS can't hide it. The show/hide effect in `AppRefactored.tsx` tracked view/tab/url but not `showSettings()`. Also, `show_trade_webview` can wait on the rate limiter; if the user switched away meanwhile, the late show put the webview back on screen.

**Fix Applied:** `webviewShouldBeVisible()` (settings closed + trade view + browser tab + url) drives the effect and `resizeTradeWebview`; `showTradeWebview` re-hides after its await if visibility no longer applies.

**Prevention:** Any new overlay/panel/view that can cover the Trade view must be added to `webviewShouldBeVisible()`. Popups too: the header's rate breakdown (hover) hides the webview via `ratesPopupOpen` (`WindowChrome` `onRatesPopup`), and the browser placeholder then explains why (`TradeView` `browserCovered`). HTML can never be drawn above the native webview.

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

### Game Data Extraction Silently Failed After Patches (Fixed — Nov 30 2026)

**Issue:** PoE1 base types and mod tiers were stuck on March 2026 data. PoE2's `BasesTwo/ModsTwo/WordsTwo.json` had never been generated, so PoE2 relied on the trade-API base list and had no generated tier data. Every launch re-ran the PoE2 extraction, which failed again.

**Root causes:**
1. Agora.Json's LibDat2 table definitions (`DatDefinitions*.json`) were hand-written. GGG patches change `.datc64` record layouts (PoE1 Nov 2026: BaseItemTypes 310→373 bytes, Mods 653→692, MonsterVarieties 778→794), so LibDat2 refused those tables.
2. Agora.Json logged `[LibDat2 error]`, skipped the tables, wrote only Words/Gems, and **exited 0**. Agora saved the fingerprint as "up to date", so PoE1 never retried. PoE2 had no data files at all, so it retried every launch.
3. The bundled `Agora.Json.exe` was older than its source (see the Agora.Json section).
4. **PoE2 tables never found.** PoE2 keeps its tables under `data/balance/` (`data/balance/<language>/` for translations); PoE1 uses `data/`. The extractor only looked in `data/` and logged "Not found in GGPK" in silent mode. Also, `if (file.Path is null) break;` dropped the rest of a bundle after the first undecodable path. PoE2 has 5 such paths, which hid 18,374 files; PoE1 has none. Fixed: `continue`, plus an exact-path `FindDat()` that tries `data/balance/` then `data/`. A missing required table also exits 2.

**Fix:**
- **Failures are visible.** `update_game_data` requires `Bases`/`Mods` (`…Two` for PoE2) to have been written by this run (`missing_outputs`). Otherwise it is an error with the unreadable tables named (`dat_table_errors`), shown in the startup toast as "Game data failed: PoE1: game files changed format (could not read baseitemtypes, mods) …". A failure is stored in `GameDataFailed[Two].json` and not retried for 6 h (`FAILED_RETRY_SECS`) unless the game files, the extractor or the definitions change (`should_skip_after_failure`); `data_status()` → `FailedForThisVersion` keeps the toast warning. Agora.Json now exits **2** when a required table fails.
- **Self-updating definitions** (`services/dat_schema_service.rs`). Before an extraction runs, `current_dat_definitions()` downloads `schema.min.json` from [poe-tool-dev/dat-schema](https://github.com/poe-tool-dev/dat-schema) "latest" release if the cached copy is over 1 h old (cached copy on failure, bundled defs if none). It converts it per game and passes it as `--definitions`. Conversion rules are in the module header: `validFor` filter, lowercase table names, `Unknown{i}`, `enumrow`→`i32`, `u16`→`i16`, unknown-element arrays→`array|i32`, PoE2 interval `StatNValue`→`StatNMin/Max`, `StatN`→`StatsKeyN`, `SpawnWeight_Tags`→`SpawnWeight_TagsKeys`. Column order is preserved: the JSON is rendered by hand.
- **Fingerprint** now includes `defs_hash` (FNV-1a of the definitions in use), so new definitions regenerate once and retry failures. Old fingerprints lack it, so the first launch after this change regenerates.

**Verified (Nov 30 2026):**
- PoE1 with the schema: record lengths 373/692/794 match exactly. All outputs written: Bases, Mods, ModTiers, StatTiers, EldritchTiers, Monsters, Words, Gems.
- PoE2: BasesTwo, ModsTwo, WordsTwo, ModTiersTwo and StatTiersTwo written for the first time ever; PoE2 bases such as Warlock Leggings and Champion Helm are present. The PoE2 Mods interval conversion parses.
- The Rust converter's output is identical to the Python prototype for both games (999 / 1,312 tables).

**Not used:** LibDat2's built-in `DatContainer.DownloadSchemaMin()` / `SchemaMin: true`. It predates PoE2 and ignores `validFor`, so the same table name defined for both games collides. It also re-downloads on every run.

**Prevention:**
- Never trust an extractor's exit code alone; check that the files the app needs were written.
- Don't hand-maintain dat layouts; use the community schema.
- After a big patch, if the toast says "game files changed format", the schema probably hasn't caught up yet. It retries automatically within 6 h (or immediately once the game updates again).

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

**Why:** the user's rule (top of this file): no personal name anywhere, also in git history, before the repo goes public.

**What was done:** `git filter-repo` (installed in a throwaway venv: the Windows Store Python disables user site-packages) on a `--mirror` clone, then force-pushed by the user; the working copy was moved with `git fetch` + `git reset --mixed origin/master` (files untouched: the HEAD tree was identical, `175b4be`).
- `--mailmap`: every author / committer name that was the user's real name or a short form of it → `Sweigh` (the noreply address; `sweigh@gmail.com` kept where it was the address). maxensas's commits untouched.
- `--replace-text` / `--replace-message`: the Windows user name in old file contents (home-folder paths, the Cargo author) → `user`.
- Paths removed from every commit: `oo2core.dll`, `reference/`, `.claude/settings.local.json`, `LibDat2_old.dll`.
- Stripped: the 20 binary blobs over 1 MB that HEAD doesn't use (Xiletrade's updater exes, old Agora.Json.exe builds, archives; 321 MB raw).
- Result: 1,418 commits (4 that only touched removed files dropped), pack 238 MB → 65 MB; a scan of every blob for the name found none (one hit inside a game image's ICC colour profile is a standard four-letter tag, not text).

**Commit hashes in this file written before the history rewrites of Dec 6 2026 refer to the old history.** There were two: this one, then removing the 139 `Co-Authored-By: Claude` lines the same day (same tool, `--message-callback`; files unchanged, `v1.0.0` moved with its commit, force-pushed by the user, local reflogs pruned). Old hashes can't be looked up (the backup was deleted, user's request): find a change by its date or commit message (`git log --since` / `--grep`).

**Not done:** GitHub keeps the old commits reachable by their exact hash until its garbage collection runs; GitHub Support can run it on request. **The user decided to leave them (Dec 6 2026): don't suggest it again.**

**Prevention:** the repo's `user.name` is `Sweigh` (the global one isn't); `release.ps1` remaps the home folder out of the Rust exe and refuses to publish one that still contains it.

### No Way to Update an Expired POESESSID (Fixed — Dec 5 2026)

**Issue (user report, PoE1 Stash):** Load Tabs answered "Session expired or invalid. Please update your POESESSID.", but the Stash view had no place to enter one: the session form showed only before connecting, so the only way was Disconnect, then connect again. (Settings has no POESESSID field: the Stash view is the only place it's entered.)

**Fix (`StashView.tsx`):** an **Update Session** button beside Disconnect opens an update form under the config bar (account name prefilled, a new POESESSID, Save / Cancel), and the form **opens by itself** when pathofexile.com refuses the saved session (the backend's 403 error, also inside "Error scanning …", which keeps its "Session expired" prefix for this). It then explains why (expired: it changes when you sign out or in; or another account than the one named) and says **Save and Retry**, which re-runs what failed (the tab list, else the scan of the chosen tabs). Both forms share the fields and the "To find it" steps (F12 → Application / Storage → Cookies → POESESSID). The session hint, label and error text went from 10 px to 11 px (read text). Checked in the preview with a mocked 403: the form opens prefilled, Cancel / Update Session / Save work. **Untested in the app** against the real 403.

**Prevention:** an error that asks the user to change something must offer the control to change it right there.

**The stash now uses the Trade Site login first (Dec 5 2026, user's request).** `services/poe_session.rs` reads the POESESSID cookie of the WebView2 profile (`trade_site_session`: the `trade-browser`, `trade-bridge` or **`main`** webview: every Agora webview shares one profile, so a login from an earlier session is found before the Trade Site tab is opened) and lists the candidates (Trade Site login, then the saved one); live search's `session_candidates` now calls it too. `stash_service::get_stash_page_any` tries each for every stash request (tab list, tab items, the portfolio's stacks): a 403 costs one request and moves on, and the session that worked last goes first next time (`LAST_GOOD_SESSION`, memory only). Errors say what was tried (`session_error`: "Not signed in: …" or "Session expired or invalid: neither your Trade Site login nor the saved POESESSID can read X's stash."; test `session_errors_name_what_was_tried`). The webview's cookie is never stored. New command `get_poe_session_status` → `{trade_site, saved, account}` (never a session id). Stash view: **connected = the account name is known** (POESESSID optional: "Optional: you're signed in on the Trade Site"), the status line says which session is used, the form's "Easiest: sign in on the Trade Site tab" with a **Sign in on the Trade Site** button (`onOpenTradeSite` = AppRefactored `openTradeLogin`, the trade home page: no search), and the status is re-read on window focus and before Load Tabs. Disconnect forgets the account and the saved POESESSID, not the Trade Site login. Checked: `cargo test`, `tsc`, the preview (both refused messages, the button). **Untested in the app:** that `cookies_for_url` on the main webview returns the trade site's cookie, and a real stash read with the Trade Site login.
- **First try in the app (Dec 5 2026):** the Trade Site login was found and accepted (the status line said "using your Trade Site login"), but Load Tabs failed with "Failed to parse stash tab response: error decoding response body": reqwest's `.json()` hides the cause. Now `get_stash_page` reads the body as text and `parse_stash_page` parses it **leniently** (an item or tab that doesn't fit `CharWindowItem` / `CharWindowTab` is skipped and logged, not a lost tab; test `stash_page_parse_skips_odd_items_and_rejects_web_pages`); an unreadable answer logs its HTTP status, content type, size, serde's error and its first 400 characters to `stash_tier_log.txt` ("Unreadable stash answer …"); a web page gets its own message; a redirect off `/character-window/` (e.g. to the login page) counts as a refused session, so the next candidate is tried. With that, the tab list loaded (in the game's order), and the log showed the cause: **"Skipped 87 stash items: invalid type: map, expected a string"**: GGG moved PoE1's character-window items to the object form of mod lines (`{"description": "...", ...}`), as PoE2's trade fetch did in Nov 2026 (see "Trade Results Showed 'No mods'"). The four mod lists now go through `mod_lines` (strings or objects with `description` / `text`, markup stripped; test `mod_lines_accept_strings_and_objects`), and a skipped item's log line lists its fields and their kinds (`json_kind`), since serde doesn't name the field. **Unverified:** that the mod lists were the only changed fields (scan a tab and check the log for "Skipped"), and whether the objects carry tiers (`mods[].tier`, as in PoE2) that could replace the text-based tier analysis.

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

### Repeated Quick Check Hit GGG's Unpublished Fetch Limit (Mitigated — Dec 5 2026)

**Issue (user testing the limiter):** price checking one item over and over got 429 + Retry-After 600 (code 3) on a fetch, **with no X-Rate-Limit headers**, instead of Agora making the user wait. Agora's limiter did nothing wrong by GGG's published rules: the quick check reused its search (`QUICK_CHECK_REUSE`), so each check only fetched the same 10 listings again: 13 fetches in ~14 s, and GGG's last reported state was 11/16 per 12 s and 4/12 per 4 s. The same header-less 429 hit twice before on fetches (PoE2 listing scans, Nov 30 2026: 6 fetches in 1.2 s). **GGG enforces a fetch limit it doesn't publish**; its shape is unknown (sustained rate, repeated identical requests, items per window …).

**Mitigation:**
- **Trade fetches keep ~40% of every published rule free, also in the foreground** (`FOREGROUND_FETCH_RESERVE_FRACTION`; background 0.55): 16/12 s → 9, 12/4 s → 7, 50/300 s → 30. A price check needs one fetch, so normal use never waits; searches keep the published limits (one slot of headroom). Test `foreground_fetches_stay_well_under_the_published_rules`.
- **The very same page is answered from memory for 60 s** (`fetch_trade_results`, `RECENT_FETCHES`, key = search id + listing ids + game + searched stats; test `only_the_very_same_page_is_reused_and_only_briefly`). A repeated quick check now costs no request. **Every real search clears it** (`forget_recent_fetches` in `post_search_inner`): GGG's search id is the query itself (gzip + base64), so a fresh search of the same filters gets the SAME id and, with the same listings on top, would have been answered from memory (first version, corrected the same day). Fresh results: click the Search tab again (↻) or **Search again** in the price summary; each is 1 search + 1 fetch, and the search limits (14 a minute with Agora's one slot of headroom) bind long before the fetch margin. **The quick check hotkey pressed again on the item just looked up searches afresh** (user's request, same day): `handleItemCopied` compares the copied text with the previous lookup's (`lastLookupText`, any hotkey) and `runQuickCheck(fresh)` then runs a real search (no `reuseRecent`). Checking a different item, or going back to an earlier one, still reuses an identical search from the last 3 min (stash runs keep their savings).

**Unverified:** that this keeps clear of the hidden limit (it's unknown). If a header-less 429 shows up again, read `rate_limit_log.txt` and the fetch hit times in `RateLimitState.json` before changing the margin.

**Then a search (Dec 5 2026, 18:35, user report):** 429, Retry-After 600, code 3, no X-Rate-Limit headers, on a search while GGG's own counters said 2/5 per 10 s, 4/15 per 60 s, 8/30 per 5 min. Read from `api_trade_log.txt` (request JSONs hashed): Kraken Curtain's **identical** search had been sent at 18:29:03 and 18:34:15, and the blocked one was the third (18:35:47, 92 s later); Hate Spell's was sent at 18:29:15, 18:35:23 and 18:35:27 (the quick check pressed twice on the same item, which since that morning searched afresh). Six DIFFERENT searches in 30 s at 18:04 went through. With the 15:16 fetch block (one page fetched 13 times in 14 s), the evidence points at **repeated identical requests**, not volume (GGG doesn't say; unverified). Every 429 logged since Dec 1 was header-less: Dec 1 = Cloudflare challenges, Dec 3 = an existing block (Retry-After 479, the ad-hoc searches), Dec 5 = these two fresh 600 s blocks.

**Fix: an identical search waits longer each time it's repeated** (`trade_api::repeat_wait`, `SEARCH_SENDS`, every search through `send_search_json_with`: Search, Search again, quick checks, saved searches; not live searches, re-sorts or purchase searches): counting the sends of the same request (game + league + JSON) in the last 10 min. **A search started on purpose** (Search, the Search tab, Search again, a saved search's Run) may repeat every **30 s** (`DELIBERATE_REPEAT_GAP`; user's decision: high-turnover items need refreshes about every 30 s, accepting that GGG's threshold is unknown and 20 identical searches in 10 min may still be blocked). **A repeat from the quick check hotkey** (`SearchOptions.accidental`, `from_hotkey` on `search_trade`: both of the Dec 5 repeats came from it) waits 1 min after the first send, 2 after the second, 4, then 5. Sends of either kind count. Sooner, the last answer is reused (no request; its first page is fetched as usual, at most once a minute by `FETCH_REUSE`), with `SearchResult.fresh_after` (unix secs); the price summary then says "Search from …" with a tooltip on why, and "Fresh search in 1:12" instead of Search again. A search that gave up unsent (superseded) isn't counted. Tests `repeated_identical_searches_wait_longer_each_time` (replays the user's send times), `searches_started_on_purpose_repeat_every_30_seconds`. If a header-less 429 comes back with deliberate 30 s refreshes, that's the data point for this threshold. Changing any filter makes a new search. **Untested in the app.** The quick check's "pressed again on the same item searches afresh" stays, within this rule.

**Prevention:** GGG's published rules aren't the whole story: keep a margin, and never send the same request again and again, however far under the published limits.

### Trade Results Showed "No mods" (Fixed — external API change, Nov 30 2026)

**Issue:** Expanded PoE2 trade results showed "No mods" for every item, and the Tiers column was empty.

**Root Cause:** GGG changed the PoE2 fetch format. `explicitMods` / `implicitMods` / `runeMods` / … used to be arrays of strings, and are now arrays of objects: `{"description": "+85 to maximum [EnergyShield|Energy Shield]", "domain": "desecrated", "hash": "stat.desecrated.stat_…", "mods": [{"name": "Dazzling", "tier": "P4", …}, {"name": "Archon's", "tier": "P2", …}]}`. `fetch_trade_results` kept only strings, so it got nothing. Tiers are now inline per mod, not in `extended`.

**Fix (`trade_api.rs`):** `parse_mod_array` accepts both formats (strips markup, one row per description line, tier label `"P4 + P2"` for hybrids). `inline_tier_data` builds the per-line labels and the T1/T2/T3+ counts from the inline tiers, counting affixes rather than lines (a hybrid affix on two lines counts once), and falls back to `parse_tier_data` (`extended`) for string responses. The frontend `getTierBadgeClass` colours hybrid labels by their best tier.

**Desecrated mods** arrive inside `explicitMods` and are marked only by the entry's `domain: "desecrated"` (or `flags.desecrated`). `ModLine.domain` keeps it, and `TradeResultItem.explicit_mod_domains` (set only when a line isn't plain explicit) drives a "Desec" badge and a green row tint in the detail view, as on the trade site. The detail view orders sections like the site (augments above explicits) and labels runes "Augment" for PoE2 (`TradeResultItem.is_poe2`).

**Prevention:** Fetch item fields can change shape without notice. Parse leniently (accept strings and objects) and log the parsed result (`[TierDiag] explicitMods`) so an empty parse shows up in `api_trade_log.txt`. `poe2_listings_service` already handled the object form (`parse_mod_entry`); share helpers rather than writing a second parser.

### Dropdowns Opened on the Wrong Option / "Move to" Did Nothing (Fixed — Nov 30 2026)

**Issue:** The saved-search "Move to…" dropdown showed "New group…" and choosing it did nothing.

**Root Cause:** Solid applies `<select value={…}>` **before** the `<For>` options exist, so nothing matches and the browser selects the first enabled option. The placeholder was `disabled`, so "New group…" became the selected value, and picking an already-selected option fires no `change` event. The same mechanism can show the wrong initial option in any select whose options come from `<For>`.

**Fix:** set `selected={…}` on each `<option>`, which is applied as each option is created. A placeholder is `selected hidden`, not `disabled`. Applied to the trade filter dropdowns and Listing type, the stat-group type, the "Add stat group" and Move to menus, the league picker and the currency category.

**Prevention:** Never rely on `<select value>` alone when options are rendered with `<For>`/`<Show>`; also mark the option `selected`. Action menus built on a select need a hidden, selected placeholder so every real choice is a change.

### Stash Regex Could Miss Dangerous Waystone Mods (Fixed — Nov 30 2026)

The Mods-view "Copy" regex (`utils/stashRegex.ts`) is what players rely on to keep dangerous maps/waystones out of their stash search, so a miss gets people killed. An audit found four ways it could miss a marked mod:
1. **Silent truncation:** over PoE's 250-character limit, Dangerous entries were dropped without telling anyone.
2. **Wrong text source:** snippets came from the list text, which for filter-matched mods was the **trade-site wording**. Two PoE2 lines read "more" on the trade site but "**less**" in game (Cooldown Recovery Rate; Movement and Skill Speed), so a snippet containing "more" never matches.
3. **Snippets spanning a line break:** joined continuation lines ("…Marked for Death for # seconds" / "after killing a Rare or Unique monster" are two tooltip lines), and search doesn't span lines.
4. **Regex specials:** PoE's search is a real regex (`. + * ? ( ) [ ] …`), and snippets weren't restricted.

**Fix:**
- **Backend:** `CachedAreaLine.parts` keeps each joined line's physical tooltip lines (cache v9). `AreaModEntry.game_lines` lists every game wording that maps to the entry (e.g. increased and reduced), each as its physical lines. The list now shows the game's wording.
- **Snippets:** chosen per game wording, inside one physical line, only `[a-z ',%-]`, no leading or trailing space, and unique against every other entry's lines plus PoE1/PoE2 property and flavour text (`ITEM_METADATA_STRINGS`). An excluded mod with no unique snippet falls back to its longest safe run (over-filtering is safe, and it is reported as an overlap). Good mods never fall back: they are reported as `unrequirable`.
- **Nothing silent:** `generateStashRegex` returns `{ regex, droppedExcluded, droppedGood, unmatchable, unrequirable, overlaps, problems }`. The view lists every item, and `verifyRegex` re-checks the finished regex against every known line. Any self-check problem disables Copy.

**Verified Nov 30 2026** with a harness: the compiled `stashRegex.ts` against the 73 real PoE2 waystone lines, evaluated with a real regex engine (`#` replaced by real numbers):
- 1,874 runs (600 random markings × 3 modes, every mod alone, all marked): **0 misses, 0 unreported over-exclusions**, metadata never matched.
- All 73 marked Dangerous fit in 164 characters.
- A forced overflow (70 Dangerous + 20 Good, random words) dropped Good first and reported every dropped Dangerous mod.

**UI (Dec 2 2026):** the stash search has its own row under the "Show" filter chips: a three-way switch with counts ("Hide Dangerous (n)" | "Hide Dangerous & Warning (n)" | "…and require Good (n)", `role="radiogroup"`, remembered in `agora.mods.regexMode`), the search text in a box, and Copy. **It's always shown.** It used to be one cycling button inside the chip row, rendered only when the chosen mode produced a regex: with only Warning or Good marks under the default "Dangerous" mode, the whole control (including the button to change mode) disappeared, and the button looked like a fourth filter chip. When a mode has nothing to search for, a hint says which choice would use the marks (`regexEmptyHint`).

**Per-mod notes (Dec 2 2026):** the warning block above the list was replaced by an `InfoTip` "i" after each mod's text, like the Tablets list. Every mod gets what the search would do with it marked alone (`waystoneModNotes`: as Dangerous, which other mods it also hides or that it can't be hidden; as Good, whether it can be required; 16 ms for the pool, recomputed only when the pool changes). Marked mods also get what the current search misses: **"NOT filtered out"** (past 250 characters or no safe text: the icon turns red) or "Not required" (a Good mod left out for length). Because a missed Dangerous mod can kill, the search row also shows a red **"N not filtered"** (click: shows the Dangerous and Warning mods). Only a self-check failure stays as a block (Copy disabled). Real PoE2 pool: one mod with a standing note ("Rare Monsters have # additional Modifier" also hides the Surpassing-chance line and can't be required).

**Known limit:** rare item names aren't in the uniqueness corpus. A short snippet can occur in a random rare name and exclude a safe map (over-filtering, never a miss).

**Prevention:** build stash-search text only from game text (`game_lines`), never from trade wording. Keep snippets within a line and free of regex specials. Never drop anything without reporting it.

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

### Sanctified Items (Fixed — Dec 1 2026)

A PoE2 item ending in "Sanctified" has rerolled values that can lie **outside their tier range** ("187(189-208)% increased Spell Damage", "63(49-54)%"), and it can't be modified any more. It wasn't recognised at all.
- `ItemFlag.sanctified`; `initialSelections` pre-sets `misc_filters.sanctified` (PoE2), like Corrupted.
- Tier validation (`lib.rs` `try_augment_with_group`, `is_sanctified`): an out-of-range value is not a "value out of range" error (which dropped the tier data) but `sanctified_beyond_range`, shown as an **S** badge (like mirrored's **K**).
- **Search default never stricter than the item itself** (`smartDefaults.applyTierBoundaryAdjustments`): the default was the tier's weakest roll (189), which excluded the item being priced (187). Now `min(tier floor, own value)` (negative stats: `max`). For normal items the value is inside its tier, so nothing changes.
- **Slider track includes the item's own value** (`ModSlider` `withOwn`), so an out-of-range roll isn't clamped by the browser.
- Test `poe2_sanctified_staff` (also covers crafted suffixes with tiers, a crafted hybrid and a desecrated prefix).

### Revealed Desecrated Mods, Inverted Ranges, Hinekora's Lock (Fixed — Dec 1 2026)

From one PoE2 jacket (advanced copy):
- **`{ Desecrated Prefix Modifier "Queen's" (Tier: 1) }`** wasn't flagged desecrated: "Desecrated" was an unknown header word. The new `[Descriptor] unrecognised` log caught it on its first real item. `DESECRATED_DESCRIPTOR_REGEX` sets `affix_flag.desecrated` (→ Desecrated search category, same as the "(desecrated)" line marker); "desecrated" is now a known word.
- **The Filters tab didn't show it (fixed Dec 3 2026):** a desecrated prefix / suffix with a tier showed only "Tier 2 Suffix" while the search used `desecrated.stat_…` (user: "I don't see that in the search filter"). `TierBadge` (which says Desecrated) is skipped for mods with a kind label, so `ModRow` now shows its own Desecrated badge next to the kind. **A search category must always be visible on the mod row.**
- **Desecrated or Explicit, per mod (Dec 3 2026, user's request; the trade site offers both: PoE2's stat list has a Desecrated category beside Explicit and Fractured):** the badge is a switch like Fractured's. On (default) = `desecrated.stat_…`, only items with that mod desecrated; off (struck through) = `explicit.stat_…`, the stat from any source. **An Explicit filter matches desecrated rolls (verified live, PoE2 Forbidden Rites, rare body armours: desecrated fire res ≥ 36 alone and with explicit fire res ≥ 36 both 7,473)**, so off is the wider search. Same index set and backend parameter as fractured (`fracturedAsExplicit` / `fractured_as_explicit_indices`; `trade_api::has_explicit_alternative` = fractured or revealed desecrated). Test `desecrated_mods_can_be_searched_as_explicit`. Default: Settings → Search → Search Desecrated as Desecrated. Only the Fractured switch resets the item-level Fractured toggle.
- **Crafted / essence mods too (PoE2, Dec 3 2026, user's request):** the **Crafted** badge of a crafted prefix / suffix is the same switch (Crafted = `crafted.stat_…`, only items with it crafted; off = Explicit, any source). **Verified live:** crafted fire res ≥ 1 on rare body armours, alone and with explicit fire res ≥ 1, both 9,335 (a first try on all armour hit the trade API's 10,000 cap both ways: inconclusive; narrow until the total is under 10,000). **PoE1 crafted mods are unverified and stay Crafted** (`has_explicit_alternative(m, is_poe2)`; badge not clickable in PoE1). No setting (crafted mods start off on rares anyway, except essences). Test `poe2_crafted_mods_can_be_searched_as_explicit`.
- **"50(50-5)% reduced Duration of Ailments on You"**: not a broken range. Game data (RePoE `SoulInfluenceReducedAilmentDurationAgainstYou`): stat `base_all_ailment_duration_on_self_+%` **−50..−5** (5% to 50% reduced). On "reduced"/"less" lines the copy prints the **magnitudes in the stat's order**, so min > max. `order_copied_range` swaps them to 5..50 (Agora shows magnitudes). On other lines min > max is unreadable and dropped. A range crossing zero is printed with signs ("25(-30-30)% increased"). (The first fix dropped the range; corrected the same day after the user pointed out the real range.)
- **"Hinekora's Lock"** (footer line): the item foresees its next currency result; the trade site calls this **Foreseeing** (`misc_filters.foreseeing`; a live search returned items with `"foreseeing": true`, none mentioning Hinekora). The line now sets `ItemFlag.foreseeing`, so the Foreseeing toggle is pre-set.

### Fractured Mods Showed Two "Fractured" Badges (Fixed — Dec 1 2026)

`{ Fractured Prefix Modifier ... }` set `mod_kind = Fractured`, so the kind badge said FRACTURED next to the clickable Fractured toggle (search as fractured / explicit), and the side was lost. Fracturing **locks** an existing prefix/suffix, so the kind now stays Prefix/Suffix and `affix_flag.fractured` carries the fractured part (search category, toggle badge, `smartDefaults`). Side effects (intended): fractured mods get tier data (`lib.rs` tier augmentation skipped every non-Prefix/Suffix kind) and count in the T1/T2/T3+ summary (`ModList`). The non-advanced "(fractured)" line marker has no side, so it stays `ModKind::Fractured`.

### "ffi" Disappeared in Bold / Italic / Small-Caps Text (Fixed — Dec 1 2026)

"Desecrated Suffix" rendered as "Desecrated Su  x" (and "Efficiency" as "E  ciency"). **Fontin Bold, Italic and SmallCaps map "ffi" to an empty ligature glyph**; Regular has no such ligature. It was verified in a browser by rendering each style with ligatures on and off. Fix: `font-variant-ligatures: no-common-ligatures` on `*` in `base.css`. "ffi" is the only ligature these fonts apply, so nothing else changes. **Don't re-enable ligatures** (e.g. `font-variant-ligatures: normal` on a component) while the app uses these font files.

Also: the price check's unrevealed / veiled mod row now has its own UNREVEALED (PoE1: VEILED) badge next to SUFFIX/PREFIX. `TierBadge` only shows when a mod has no kind label.

### Unrevealed Desecrated Mods, Essence Mods, "Runic Ward" (Fixed — Dec 1 2026)

Found with an advanced copy of a PoE2 Runeforged Vile Robe; the trade formats were verified with live fetches.
- **"Runic Ward: 387" was read as a mod.** The property-line list didn't know Runic Ward (a Runeforged base property). Added it, and any line that is only "Label: number[%] [(augmented|unmet)]" is now a property (`PROPERTY_VALUE_LINE`).
- **Essence mods** have the header `{ Crafted Prefix Modifier "Essences" — Life }`. The header regex only knew "Crafted Modifier", so the mod was a plain prefix searched as **explicit**. Trade data files it as `domain: "crafted"`, `crafted.stat_…`, tier **"P0"**. `CRAFTED_DESCRIPTOR_REGEX` sets `affix_flag.crafted` → Crafted category; `tier_number` ignores tier 0, so essence mods aren't counted as T3+. Results tag them "Crafted".
- **Unrevealed desecrated mods:** the clipboard shows `{ Suffix Modifier "of the Veil" }` + `Desecrated Suffix`; trade data has a separate `veiledMods: [{"description": "Suffix05"}]` (only the side). The trade filter is **"Unrevealed" = `misc_filters.veiled`** (PoE1's veiled id; PoE1 veiled mods are stats, PoE2's have none).
  - Clipboard: "Desecrated Prefix/Suffix" → `affix_flag.veiled` + `desecrated`, `ItemFlag.veiled`. Not searched as a stat; `initialSelections` pre-sets Unrevealed: Yes (PoE2). Badge "Unrevealed" (PoE1: "Veiled").
  - Results: `veiledMods` → `ModDetail` section `veiled` ("Unrevealed desecrated suffix", affix side from the id). It fills its slot in the prefix/suffix counts; chip "Unrevealed".

### PoE2 Corruption Enhancements Searched as Explicit (Fixed — Dec 1 2026)

A Vaal Orb can add a **corruption enhancement**. Its advanced-copy header has no "Modifier" and no kind word: `{ Corruption Enhancement — Caster, Speed }` (verified with a copied corrupted staff). `ModKind::from_descriptor` found no kind word, so the mod was Unknown and searched as an **explicit** stat, which only matches items with an explicit roll of that stat. The trade site files it under **Enchant** (`enchantMods`, `enchant.stat_2891184298`, same 10–15 range; verified with a live fetch). "corruption enhancement" now maps to `ModKind::Enchant` → `affix_flag.enchant` → Enchant category. Tests: `corruption_enhancement_is_an_enchant`, `poe2_corruption_enhancement_is_an_enchant` (full clipboard). The game data has 108 such `Corruption*` item mods (generation `corrupted`).

`unknown_descriptor_words` now stops at the first of "Modifier", "—", a quoted name or "(", since not every header says "Modifier".

**Twice Corrupted (fixed the same day):** a PoE2 item corrupted twice ends with "Twice Corrupted" instead of "Corrupted". `ItemFlag.corrupted` only matched a line that was exactly "corrupted", so such items counted as **not corrupted** (Corrupted toggle off in the search). Now `twice_corrupted` is detected and implies `corrupted`; `initialSelections` pre-sets the trade filter `misc_filters.twice_corrupted`. Test `poe2_twice_corrupted_ring` (full clipboard: 2 corruption enhancements, the "-1 Prefix / +1 Suffix Modifier allowed" implicits, 6 explicits).

### Mutated Mods (PoE2 Corruption) Shown as Unique / "Foulborn" (Fixed — Dec 1 2026)

PoE2 corruption can mutate a unique's mod (Snakepit: "25% increased Mana Cost Efficiency", range −30–30). GGG calls it **mutated**, the same word as PoE1's Foulborn mods.
- **Trade data (verified with a live fetch):** the mod stays in `explicitMods`, domain "explicit", with `"flags": {"mutated": true}`; the item has `"mutated": true`. **There is no "Mutated" filter category in PoE2** (FiltersTwo.json), so the mod is searched as its explicit stat (`explicit.stat_4101445926`), which returns mutated listings. The search was already right; only the labels were wrong.
- **Results:** `ModLine` / `ModDetail` / `MatchedMod.mutated` from `flags.mutated`. Expanded view and Compare tab tag the mod; the item chip says **"Mutated" in PoE2 and "Foulborn" in PoE1** (`mutatedLabel`). It said "Foulborn" in PoE2.
- **Clipboard (Filters tab):** PoE1 marks the line "(mutated)" (`AffixFlag`). PoE2's value line has no marker; the descriptor says **`{ Vaal Unique Modifier — Mana }`** (verified with an advanced copy of a corrupted Snakepit; test `poe2_vaal_unique_modifier_is_mutated`). `MUTATED_DESCRIPTOR_REGEX` (`item_modifier.rs`) matches "Vaal Unique Modifier" or the word "Mutated" and sets `affix_flag.mutated`. The first fix guessed "Mutated" in the header and didn't match: get the real clipboard text before writing a parser rule.
- Mod rows / badges get `isPoe2` (ModList → ModRow → TierBadge) for the label.
- **What they are (researched Dec 1 2026):** Vaal **cultivation modifiers**, from the PoE2 0.4 league *Fate of the Vaal*. A Vaal Cultivation Orb (from the Temple of Atziri's Alchemy Lab) or the Temple's Altar of Sacrifice replaces 1–2 mods of a corrupted *Vaal unique* with cultivation mods (poe2wiki: "Vaal cultivation modifier"; trade filter "Cultivated Vaal Unique"). Game data (RePoE `poe2/mods.min.json`): **204 `UniqueMutatedVaal*` mods (generation unique) + 28 `HandWrapsUniqueMutatedVaal*` (generation prefix / suffix)**, so the parser also accepts "Vaal Prefix/Suffix Modifier" (the hand-wrap header is unverified). 207 of their 236 lines match an Explicit trade stat; the rest aren't offered by the trade site (or are worded differently), and Agora shows them as not searchable.
- **Detection doesn't depend on a mod list:** any "{ Vaal Unique/Prefix/Suffix Modifier }" header (clipboard) and every `flags.mutated` (trade data) is marked, so future cultivation mods are covered. PoE1's 365 `MutatedUnique*` mods are Foulborn ("(mutated)" on the line).
- **New header words are logged:** a descriptor word not in `KNOWN_DESCRIPTOR_WORDS` (`parser/item_modifier.rs`) goes into `ItemModifier.descriptor_unknown` and is logged as `[Descriptor] unrecognised: '…'` in `api_trade_log.txt` with each search. "Vaal" went unnoticed because unknown words were silently ignored and the mod read as its base kind. When a new league adds a mechanic, check that log.

### Hybrid Mods Miscounted (Fixed — Dec 1 2026)

Affixes are not display lines: one hybrid affix can feed two lines, one line can come from two affixes (Victory Curtain "+85 max ES" = Dazzling P4 + Archon's P2), and a line can come from a prefix and a suffix (PoE1 accuracy).
- **Prefix / suffix counts** used each line's first source and its side → counted over every source, each on its own side (`affix_names` + `affix_tiers`).
- **PoE1 T1/T2/T3+ counts** (`parse_tier_data`) counted display lines with only their first affix (a hybrid twice, a second affix never) → counts every `extended.mods` entry once (each entry is one affix); line labels list all sources ("P1 + P2").
- PoE2 counts (`inline_tier_data`) and the stash scan score already counted every source, deduped by affix name.
- **Known limit:** a source without a name can't be recognised on its second line, so an unnamed hybrid would count twice. No unnamed source has been seen in real data.

**Prevention:** count affixes over sources (name + own tier letter), never over lines.

### Purchase Stuck on "Checking..." (Fixed — Dec 1 2026)

**Issue:** every Purchase Now button (Search and Compare tabs) stayed on "Checking..." for the whole session, so nothing could be bought.

**Root cause:** the trade webview's injected scripts answer through `document.title` (`AGORA_AUTH_TRUE`, `AGORA_PURCHASE_…`) and **restored the original title after 150 ms**. Agora's `on_document_title_changed` handler reads the title *when it runs* on the main thread, not the title that fired the event. Whenever the main thread was busy for more than 150 ms (rendering a large result list or the comparison table), the handler read the restored title and the answer was lost. The login status stayed `null` ("Checking...", buttons disabled) for the rest of the session. Purchase answers had the same race and showed up as a 30 s timeout "Failed" even after a successful purchase.

**Fix:** every message stays **3 s** and ends in a unique `@@<time>` (a repeated identical answer is still a title change); `strip_title_nonce` removes it before the handler parses the message. The frontend re-runs the login check once if no answer arrives within 15 s (`triggerAuthCheck`).

**Prevention:** never pass state through the page title with a short-lived value. The reader runs late on a busy main thread, so keep the message for seconds and make it unique.

### Tablet "Uses Remaining" Not Searchable (Fixed — Dec 2 2026)

A PoE2 tablet's implicit is two lines, "Adds Irradiated to a Map" + "7 uses remaining", and showed as not searchable, so a search couldn't ask for the uses left (a 1-use tablet sold as a full one is a common scam). The trade stat is **`Adds Irradiated to a Map \n# use remaining`** (one per tablet type: Abysses, Breach, Delirium, Expedition, Ritual, Vaal Beacons): a **stray space before the line break** and the **singular "use"**. The joined clipboard key was `adds irradiated to a map\n# uses remaining`.
- `filter_service::cache_filter_data` also indexes multi-line entries with each line trimmed (`trim_lines`), for this and any future entry with stray spaces.
- `swap_plural_singular` has `("# uses", "# use")` (last in the list: "# use" also starts "# used").
- `smartDefaults`: a rare tablet's implicit starts enabled (minimum = its own uses; magic / normal tablets already enabled everything).
- **The uses get a slider, 1–10** (same day; Min / Max boxes were tried first, then the user asked whether a slider would be better): every tablet base starts with **10 uses** (RePoE poe2 `Tower*ToMapsImplicit`, `tower_add_*_to_X_maps` = 10..10, all 8 bases). The parser sets the uses line's `all_tier_min` = 1, `all_tier_max` = max(10, its value) (`TABLET_MAX_USES` in `item_data.rs`), and `ModRow` shows a slider for any line with a known overall range (`hasKnownOverallRange`). The default stays at the tablet's own uses (that range isn't tier data, so `applyTierBoundaryAdjustments` ignores it). Buyers only want "at least N uses"; the boxes allowed impossible values (a max of 11).
- **Min / Max boxes** remain for a line with a number but **no known range** (no tier data, no range in the copy; `isOpenRangeValue` in `ModRow.tsx`) gets typed Min / Max boxes when enabled, instead of nothing (it counted as "fixed" and showed no control). This applies to every such line, not just tablets (e.g. implicits copied without ranges). An empty Min means the item's own value (its placeholder); a Max alone keeps that min (`modAdjustmentsForSend`). Lines with a real fixed value (range min = max) still show no control.
- **Combined multi-line stats read the edit from any of their lines** (`build_stat_filters`): before, only the first line's adjustment counted, and the tablet's number is on the second line.
- Test `poe2_tablet_uses_remaining_is_searchable` (the user's clipboard; fails without the plural pair; also checks Min / Max typed on the second line). There's also `pseudo.pseudo_number_of_uses_remaining` ("# uses remaining (Tablets)"), not used.

### Belt Charm Slots "Not searchable" (Fixed — Dec 1 2026)

The PoE2 belt implicit "Has 2 Charm Slots" was greyed out as "mod not in trade API database". The game writes the plural, but the trade stat is always singular: **"Has # Charm Slot"** (`implicit.stat_1416292992`), so the normalised lookup found nothing.
- Explicit aliases in `TEXT_ALIASES` (`trade_api.rs`): "has # charm slots" / "# charm slots" → singular.
- A general fallback in `try_text_alias_fallback`: after the exact and alias lookups fail, it retries with the last word's plural "s" removed or added (`plural_variants`; words ending in "ss" such as "loss" are left alone). Both the search and the searchability check use it, so the UI and the search agree.
- Test `poe2_charm_slots_plural_finds_the_singular_stat` (the user's Ingenuity belt, advanced copy). It also covers "7(10--10)% reduced Charm Charges used": a range crossing zero on a "reduced" line is printed negated, and `order_copied_range` swaps it to -10..10.

**Prevention:** when a mod reads "Not searchable" but the trade site offers it, compare the wording with the filter DB: singular/plural and "+" are the usual differences.

### Runeforged Items Shown as Normal (Fixed — Dec 1 2026)

PoE2 Runeforged bases arrive with a `frameType` Agora didn't know, so rares showed white with "3" instead of "3 of 3" affixes. `TradeResultItem.rarity` now carries GGG's `rarity` text, and `itemFrame(item)` prefers it over `frame_type` (name colour, `maxAffixes`). Gem / currency checks still use `frame_type` (4 = gem).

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

### Map/Waystone Mod Pool Frozen on Old Data (Fixed — Nov 30 2026)

**Issue:** The PoE2 waystone mod list showed 54 lines from March 2026. After the waystone rework RePoE has 45, and 17 of the March lines no longer exist (e.g. "additional packs of …", "increased Pack size").

**Root Cause:** `area_mod_service` loaded `MapModTexts.json` whenever it existed and never re-downloaded it. Only a `CACHE_VERSION` bump refreshed it.

**Fix:** The cache stores `poe1_fetched`/`poe2_fetched` (last check) and the HTTP validators (`ETag` / `Last-Modified`). The pool is re-checked when the last check is over 3 h old (`MAX_CACHE_AGE_SECS`): at startup in the background (never holding up the splash), and by a **background loop every 3 h while Agora runs**. Checks are conditional, so an unchanged pool costs a `304 Not Modified` (`touch_cache` only updates the check time), not a 9–20 MB download. The old pool is kept on failure. On success the backend emits `area-mods-updated` and the UI reloads the list. Cache v7 also includes `instilled` (Delirium) area mods. Cache writes are atomic.

**Desecrated waystone mods (cache v8):** PoE2 desecrated waystone mods (applied with Preserved Vertebrae: the Abyss mods, Grasping Vines, Mana Siphoning Ground, Marked for Death, …) are domain **`desecrated`**, not `area`, in RePoE, so they were missing. `RePoEMod::is_map_pool_mod` takes `area` prefix/suffix/instilled, plus `desecrated` prefix/suffix that **spawn on maps** (`spawn_weights` tag `map` / `map_key*` with weight > 0). The spawn check matters because desecrated equipment mods share the domain.

**Verified Nov 30 2026 against poe2db (v0.5):**
- 35 regular waystone mods = 45 distinct stat lines (threat lines + shared reward lines like "#% more Waystones found in Area"), which matches RePoE exactly.
- 19 desecrated waystone mods = 17 with visible text (2 "of Union" mods carry only hidden stats) = 20 lines.
- 8 instilled lines.
- Pool: **73** lines.

**Line kinds (cache v10, Dec 1 2026):** not every pool line is a natural threat roll. `CachedAreaLine.kind`:
- `reward`: PoE2 waystone **reward lines** ("#% more Pack size", "#% more Waystones found in Area", "#% more Rarity of Items found in this Area", "Monsters have #% more Effectiveness", "#% more Magic and Rare Monsters", "Rare Monsters have #% more chance of Monster Modifiers"). Every waystone mod carries one of these `*_final_from_map` stats; the game sums them into the waystone's **properties** and never shows them as mod lines. Detected as lines shared by ≥ `REWARD_MIN_GROUPS` (3) mod groups among mods with `_final_from_map` stats (real data: 5–32 groups; threat lines: 1). **Hidden** from the list and the regex, but kept in the pool so seeing one doesn't make it "New".
- `delirium`: instilled mods (Delirium instilling adds "Players in Area are #% Delirious" plus a reward such as "#% increased Tablets found in Area" or Simulacrum Splinters). Badge "Delirium". They are **not** natural rolls and don't come from tablets.
- `desecrated`: badge "Desecrated".
PoE2 Nov 2026: 39 regular + 21 desecrated + 8 delirium listed, 6 reward hidden.

**Negative roll ranges (fixed Dec 1 2026):** advanced copy shows `-7(-8--6)% maximum Player Resistances`. `INLINE_TIER_RANGE_REGEX`/`INLINE_TIER_SINGLE_REGEX` (`item_modifier.rs`) and the area normalisers (`VALUE_RANGE_RE` in `normalize_for_matching` / `clean_line_for_display`) didn't accept negative bounds, so the line became a bogus "New" entry `#(#-#)% maximum Player Resistances`. Seen lines are re-normalised on load, so old bogus entries merge back into the pool. **Every value/range regex must accept a leading `-` on each bound.**

**Also fixed:** `config_service::get_mod_tier` matched saved tiers with `id.contains(stat_id)`, so `explicit.stat_123` picked up the tier saved for `explicit.stat_1234567`. It is now an exact match.

**Tier text matching (fixed Nov 30 2026):** a tier set on a waystone line ("Monsters have +21% Critical Damage Bonus") didn't highlight the pool entry ("Monsters have #% Critical Damage Bonus"): the pool's display text drops the sign, and the tier comparison kept it. Tier functions in `config_service` now use `normalize_tier_text` (sign before a number dropped, whitespace collapsed). **Don't change `normalize_mod_text` for this:** trade_api uses it for stat matching, where the sign matters.

**New-league mods before RePoE has them:** when a map/waystone is checked, the frontend sends its own mod lines (not augmented, implicit, enchant or rune lines) to `record_area_mod_lines`. `area_mod_service::record_seen_lines` keeps the ones the pool doesn't know (same normalisation and fuzzy variants as the pool; capped at 300 per game) in `Data/SeenAreaMods.json`. `get_area_mods` lists them with `seen: true` (key `seen.<FNV-1a>`), so they show in the list with a "New" badge, can be tiered, and are part of the stash regex. `prune_seen` drops them once a refreshed pool contains them. Tiers carry over because tier matching is by normalised text. Pure helpers `new_seen_lines` / `pool_has` are unit-tested.

**Tablet mods and price notes shown as "New" (fixed Dec 2 2026):** the Mods view listed tablet lines ("#% increased Experience gain in Map", "Map contains # additional Azmeri Spirit", "Ritual Favours in Map …", "#% increased Quantity of Waystones found in Map") and two "Note: ~b/o # …" lines as New waystone mods. Causes:
- **A PoE2 item was a waystone if "waystone" appeared anywhere in its text** (`item_flag.rs`), mods included, so a Precursor Tablet with "… Quantity of Waystones found in Map" was a waystone and its mods were recorded. Now by item class (Tablet wins); the text fallback only looks at the header block, and only when there's no class line.
- **The seller's price note ("Note: ~b/o 46 vaal") was parsed as a mod** (also shown as an Explicit mod in the Filters tab). `note:` is now a property-line prefix (`item_modifier.rs`).
- Defence in depth (`area_mod_service.rs`): the pool cache (v11) also keeps RePoE `domain: "tablet"` lines as `kind: "tablet"` (hidden like reward lines, but known, so never New), and `never_a_pool_line` rejects price notes and PoE2 tablet wording ("in Map", "Map has / contains", "to a Map": 0 of the PoE2 waystone pool lines use it, 99 of 149 tablet lines do; waystones say "in Area"). Bad lines already stored in `SeenAreaMods.json` are dropped when it loads. Tests: `poe2_tablet_with_a_waystone_mod_is_not_a_waystone`, `poe2_price_note_is_not_a_mod`, `tablet_lines_and_price_notes_are_never_new_waystone_mods`.
- **Prevention:** never set an item-type flag from the whole clipboard text; mods can contain any word. Use the item class.

**Desecrated tag colour (Dec 2 2026):** `tier-badge--desecrated` (Mods view, Filters tab) was magenta `#d02090` on dark magenta, 2.3:1 and hard on the eyes. It now uses the trade site's green, like the result cards' DESECRATED tag (`--poe-tier-desecrated` #b6d14a, 7.4:1).

**Note:** highlight tiers are saved by stat id (or text-hash id) **and** text. A tier set on a mod that no longer exists stays in the config, but its line no longer appears in the list.

---

### Low Opacity Sometimes Showed a White Window (Fix applied, unverified — Nov 30 2026)

**Issue:** Lowering Background Opacity sometimes gave proper transparency and sometimes a white UI. (The setting is now **Transparency**, Dec 2 2026: one `opacity` on `<body>`. It relies on the same transparent window, so this issue applies to it too.)

**Likely cause:** The main window is `transparent: true` but, unlike splash/toast, had no `backgroundColor`. tao then leaves `WM_ERASEBKGND` to Windows, and a semi-transparent webview shows whatever the native window painted underneath. The window also gets `WS_EX_LAYERED` (click-through) without `SetLayeredWindowAttributes`, which makes compositing behaviour less predictable.

**Fix applied:** `"backgroundColor": "#00000000"` on the main window, as on splash/toast (tao then erases to transparent black). If white still appears, investigate the `WS_EX_LAYERED` style next (`win32::setup_overlay_window`, `mouse_tracker.rs`).

**Still white on the first show (reported Dec 3 2026, 0.6.0):** with Transparency set, the pinned window shown after the splash was white behind the UI; after closing it and showing it again with Ctrl+D it was right. The surface behind the page is the culprit: `setup_overlay_window` adds `WS_EX_LAYERED` to the existing (hidden) window, which gives it a new surface, but never sent `SWP_FRAMECHANGED` (required after style changes via `SetWindowLongPtr`) or repainted. The first show composed Agora over that unpainted surface; a hide/show repaints it with tao's transparent erase. **Fix (confirmed by the user in `tauri dev`, Dec 3 2026):** `setup_overlay_window` ends with `SetWindowPos(… SWP_FRAMECHANGED)`, and `show_window_internal` calls `win32::repaint` (`RedrawWindow` with erase, frame, all children, update now) on every show. Ruled out: WebView2's background (wry creates the controller with a transparent default, tao's `WM_ERASEBKGND` fills black = transparent) and the trade / bridge child webviews (parked at −10000). If it's still white, next try a hidden warm-up show/hide off-screen during setup, then `SetLayeredWindowAttributes` (risky: constant-alpha layering may drop per-pixel alpha).

**Prevention:** Every `transparent: true` window needs `backgroundColor: "#00000000"`. After changing a window's extended style with `SetWindowLongPtr`, send `SWP_FRAMECHANGED` and repaint before it is shown.

---

## Development Commands

```bash
# Development mode (hot reload)
npm run tauri dev

# Release build + publish (user runs it: prompts for the signing key password;
# bump the version in package.json, Cargo.toml and tauri.conf.json first)
.\scripts\release.ps1 -Notes "..." -Publish

# Check Rust compilation only
cargo check --manifest-path src-tauri/Cargo.toml

# Run Rust tests
cargo test --manifest-path src-tauri/Cargo.toml
```

## Debugging

**API Log:** Check `%APPDATA%\Agora\api_trade_log.txt` for:
- Mod parsing details
- Filter matching attempts
- Final JSON request sent to trade API

**League Debug Log:** Check `%APPDATA%\Agora\league_debug.txt` for:
- League loading diagnostics
- JSON parsing issues

**Console:** Rust prints to stdout, visible in terminal during `npm run tauri dev`
