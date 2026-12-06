<p align="center">
  <img src="docs/images/banner.png" alt="Agora: price checker, trade overlay and market tool for Path of Exile 1 and 2" width="100%">
</p>

<p align="center">
  <a href="https://github.com/Sweigh/Agora/releases/latest"><img alt="Latest release" src="https://img.shields.io/github/v/release/Sweigh/Agora?style=flat-square&label=release&color=e2b35a"></a>
  <a href="https://github.com/Sweigh/Agora/releases"><img alt="Downloads" src="https://img.shields.io/github/downloads/Sweigh/Agora/total?style=flat-square&color=c58b36"></a>
  <img alt="Windows 10 and 11" src="https://img.shields.io/badge/platform-Windows%2010%20%7C%2011-5a4a30?style=flat-square">
  <img alt="Path of Exile 1 and 2" src="https://img.shields.io/badge/Path%20of%20Exile-1%20%26%202-8a5a22?style=flat-square">
  <a href="LICENSE"><img alt="Licence: GPLv3" src="https://img.shields.io/github/license/Sweigh/Agora?style=flat-square&color=6b5a3a"></a>
</p>

<p align="center">
  <a href="https://github.com/Sweigh/Agora/releases/latest"><b>Download for Windows</b></a>
  ·
  <a href="https://sweigh.github.io/Agora/">Website</a>
  ·
  <a href="https://github.com/Sweigh/Agora/discussions">Discussions</a>
  ·
  <a href="https://github.com/Sweigh/Agora/issues">Report a problem</a>
</p>

---

**Agora sits over the game and tells you what an item is worth.** Hover an item, press <kbd>Ctrl</kbd>+<kbd>D</kbd>, and see the cheapest and typical price from the trade site's live listings. Then search, compare listings and travel to the seller without leaving Path of Exile. Free, open source, for Path of Exile 1 and 2.

<!-- SCREENSHOT: docs/images/screenshots/price-check.png (a quick price check over the game). See docs/images/screenshots/README.md. -->

## Features

### Price checks in one key
<kbd>Ctrl</kbd>+<kbd>D</kbd> copies the item under your cursor, searches the trade site with sensible filters and shows the cheapest and typical price. <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>D</kbd> opens the filters first. Uniques also show poe.ninja's price. Currency and divination cards open the market view instead.

### A complete trade search
Every filter the trade site offers, stat groups, columns for the stats you searched, three detail levels, sorting by any column, a side-by-side comparison of the listings you star, and **Purchase** to travel to the seller's hideout.

<!-- SCREENSHOT: docs/images/screenshots/results.png (listings with the searched stats as columns) -->
<!-- SCREENSHOT: docs/images/screenshots/compare.png (the Compare tab) -->

### Saved and live searches
Keep searches in groups, import trade-site links, and get a sound and a desktop alert the moment a new listing matches, even while you play.

### Currency and market
poe.ninja prices with history charts, buy and sell signals, price alerts, a flip calculator and a portfolio of your trades.

<!-- SCREENSHOT: docs/images/screenshots/currency.png (the Currency view with a chart) -->

### Maps, waystones and tablets
Mark the mods you fear or want. <kbd>Ctrl</kbd>+<kbd>X</kbd> shows a map's, waystone's or tablet's mods right beside the cursor, coloured by your marks, and one click copies a stash search that highlights them.

<!-- SCREENSHOT: docs/images/screenshots/map-check.png (the quick map check popup) -->

### Made to live over the game
See-through when you want it, pinned on a second screen, four themes, larger text, guided tours for every part, and updates that install themselves. In Path of Exile 1, Agora can also rank the rares in your stash tabs.

<!-- SCREENSHOT: docs/images/screenshots/themes.png (two or more themes) -->

## Install

1. Download `Agora_<version>_x64-setup.exe` from the [latest release](https://github.com/Sweigh/Agora/releases/latest).
2. Run it. Windows may say *"Windows protected your PC"*: the installer isn't signed with a paid code-signing certificate. Choose **More info**, then **Run anyway**. Every update after that is signed and checked by Agora before it installs.
3. Start Agora; a short guide finds your game folder. In the game, hover an item and press <kbd>Ctrl</kbd>+<kbd>D</kbd>.

## Questions

<details>
<summary><b>What does Agora do with the game?</b></summary>

It doesn't read or change the game's memory and plays nothing for you. Each hotkey does one thing: a price check sends the game's own copy keys once, then reads the copied item. Agora also reads the game's data files on disk, without changing them, to know every mod's tiers. Grinding Gear Games doesn't endorse third-party tools, so the choice to use one is yours.
</details>

<details>
<summary><b>Do I have to log in?</b></summary>

Not for price checks. Signing in to the trade site inside Agora (the Trade Site tab) lets you use Purchase, live searches and, in Path of Exile 1, your stash. Your session stays on your PC and goes only to pathofexile.com.
</details>

<details>
<summary><b>Where do the prices come from?</b></summary>

Item prices come from the official trade site's live listings, searched when you ask. Currency and unique prices come from [poe.ninja](https://poe.ninja).
</details>

<details>
<summary><b>How do I report a problem or suggest an idea?</b></summary>

Inside Agora: **Help → Report a problem** (no GitHub account needed). Or open an [issue](https://github.com/Sweigh/Agora/issues), or ask in [Discussions](https://github.com/Sweigh/Agora/discussions).
</details>

## Building

Built with **Rust**, **Tauri v2**, **SolidJS** and **TypeScript**. You need Node.js, Rust (stable, MSVC) and the WebView2 runtime (part of Windows 11).

```bash
npm install
npm run tauri dev      # development, with hot reload
cargo test --manifest-path src-tauri/Cargo.toml
```

**Game data.** Agora reads base types and mods from the game's files with `Agora.Json.exe` (`tools/Agora.Json`, bundled from `src-tauri/resources/tools/`). Reading the game's bundles needs Oodle's `oo2core.dll`, which is proprietary and **not in this repo**: put a copy in `src-tauri/resources/tools/` (and in `tools/Agora.Json/Resources/` to build Agora.Json). Without it Agora still runs; it just can't generate those data files.

Release builds are signed for the in-app updater; see `scripts/release.ps1`. The project page lives in `site/` and publishes itself on every change (`.github/workflows/pages.yml`).

## Licences

| Part | Licence |
|------|---------|
| Agora (the app) | [GPLv3](LICENSE) |
| [Agora.Library](tools/Agora.Library) | [LGPLv3](licenses/LICENSE_AgoraLibrary) |
| [Agora.Json](tools/Agora.Json) (game data generator) | [MIT](licenses/LICENSE_AgoraJson) |

`Agora.Json.exe` is built with [LibGGPK3](https://github.com/aianlinb/LibGGPK3) and LibDat2 from [LibGGPK2](https://github.com/aianlinb/VisualGGPK2) by aianlinb, both AGPL-3.0, so the executable as distributed is covered by the AGPL-3.0; its full source is in `tools/`.

## Credits

- Agora began as a fork of [Xiletrade](https://github.com/maxensas/xiletrade) by maxensas, whose library and game data generator it still builds on.
- Item and price data: the Path of Exile trade site, [poe.ninja](https://poe.ninja), [RePoE](https://github.com/repoe-fork/repoe) and [dat-schema](https://github.com/poe-tool-dev/dat-schema).
- The Fontin typefaces are by Jos Buivenga ([exljbris](https://www.exljbris.com)).

Agora isn't affiliated with or endorsed by Grinding Gear Games in any way.
