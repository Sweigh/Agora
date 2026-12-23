# Architecture, data, tools and commands

Project layout, the Agora.Json game-data tool, where data lives (AppData), key files, development commands, debugging logs.

_Moved from CLAUDE.md on Dec 6 2026; sections unchanged. Index: `CLAUDE.md`._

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
├── request_log.txt      (one line per trade request: route, status, GGG's counters; since Dec 22 2026)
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

## Architecture

- **Frontend:** SolidJS + TypeScript + TailwindCSS (`src/`)
- **Backend:** Rust + Tauri v2 (`src-tauri/`)
- **Release build:** `.\scripts\release.ps1 -Notes "..." [-Publish]`, run by the user (it needs the updater signing key password). Output: `src-tauri/target/release/agoratauri.exe` + signed NSIS installer. Plain `npm run tauri build` fails without the key because `createUpdaterArtifacts` is on. See "In-App Updater".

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
