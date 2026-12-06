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
  <a href="https://sweigh.github.io/Agora/demo/"><b>Try it in your browser</b></a>
  ·
  <a href="https://sweigh.github.io/Agora/">Website</a>
  ·
  <a href="https://github.com/Sweigh/Agora/discussions">Discussions</a>
  ·
  <a href="https://github.com/Sweigh/Agora/issues">Report a problem</a>
</p>

---

**Agora sits over the game and tells you what an item is worth.** Hover an item, press <kbd>Ctrl</kbd>+<kbd>D</kbd>, and see the cheapest and typical price from the trade site's live listings. Then search, compare listings and travel to the seller without leaving Path of Exile. Free, open source, for Path of Exile 1 and 2.

<p align="center"><img src="docs/images/screenshots/demo-quick-check.webp" alt="Agora, empty, then Ctrl+D: the cheapest and typical price of a rare ring appear above its listings" width="820"></p>

<p align="center"><a href="https://sweigh.github.io/Agora/demo/"><b>Try Agora in your browser</b></a>: the real interface on sample data, nothing to install.</p>

## Why Agora

- **Saved searches.** The in-game market can't save a search. Agora keeps every one you build: group them by build, run one in a click, paste a trade-site link to keep a shared search, or turn it live and hear the moment a match is listed, even mid-map.
- **One key, not a form.** Agora reads the item and fills the filters for you: its mods by tier, sensible minimums, the right base.
- **Listings side by side.** The stats you searched become sortable columns; star a few to compare every mod, tier and open affix.
- **The market's memory.** Price history, buy and sell signals, price alerts and a portfolio of your trades.
- **Maps you can trust.** Mark the mods you fear once; every waystone, map and tablet is checked against them.
- **Both games, free.** Path of Exile 1 and 2 in one app. Open source, no Agora account, no ads.

<p align="center"><img src="docs/images/screenshots/demo-saved.webp" alt="Saved searches grouped by build; one is run in a click and its listings appear" width="820"></p>

## Features

### Price checks in one key
<kbd>Ctrl</kbd>+<kbd>D</kbd> copies the item under your cursor, searches the trade site with sensible filters and shows the cheapest and typical price. <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>D</kbd> opens the filters first. Uniques also show poe.ninja's price. Currency and divination cards open the market view instead.

### A complete trade search
Every filter the trade site offers, stat groups, columns for the stats you searched, three detail levels, sorting by any column, a side-by-side comparison of the listings you star, and **Purchase** to travel to the seller's hideout.

<img src="docs/images/screenshots/results.webp" alt="Trade results for rare rings: life and resistance columns, prices and Purchase buttons" width="49%"> <img src="docs/images/screenshots/detailed.webp" alt="Detailed view: body armours with their art, runes in their sockets, prefixes and suffixes with tiers" width="49%">

Star the listings you like and compare them side by side:

<p align="center"><img src="docs/images/screenshots/demo-compare.webp" alt="Three listings starred, then the Compare tab showing them side by side" width="820"></p>

### Saved and live searches
Keep searches in groups, import trade-site links, and get a sound and a desktop alert the moment a new listing matches, even while you play.

<img src="docs/images/screenshots/live.webp" alt="Two live searches running, with new listings arriving in the feed" width="49%"> <img src="docs/images/screenshots/saved.webp" alt="Saved searches in groups, each with Run, Live and Edit" width="49%">

### Currency and market
poe.ninja prices with history charts, buy and sell signals, price alerts, a flip calculator and a portfolio of your trades.

<img src="docs/images/screenshots/currency.webp" alt="The Currency view: today's risers, fallers and signals, and a 30-day price chart" width="49%"> <img src="docs/images/screenshots/portfolio.webp" alt="Portfolio: holdings, profit and value over the league" width="49%">

### Maps, waystones and tablets
Mark the mods you fear or want. <kbd>Ctrl</kbd>+<kbd>X</kbd> shows a map's, waystone's or tablet's mods right beside the cursor, coloured by your marks, and one click copies a stash search that highlights them.

<p align="center"><img src="docs/images/screenshots/demo-map-marks.webp" alt="A waystone's mods clicked to Dangerous, Warning and Good, and the stash search they make" width="820"></p>

### Made to live over the game
See-through when you want it, pinned on a second screen, four themes, larger text, guided tours for every part, and updates that install themselves. In Path of Exile 1, Agora can also rank the rares in your stash tabs.

<p align="center"><img src="docs/images/screenshots/themes.webp" alt="The same listings in Agora's four themes: Agora Dark, Agora Light, Obsidian and Scholar's Ledger" width="820"></p>

## Install

1. Download `Agora_<version>_x64-setup.exe` from the [latest release](https://github.com/Sweigh/Agora/releases/latest).
2. Run it. Your browser may first warn that the file isn't commonly downloaded (Agora is new and its installer isn't signed with a paid code-signing certificate): keep it. If Windows shows *"Windows protected your PC"* when you run it, choose **More info**, then **Run anyway**. Every update after that is signed and checked by Agora before it installs.
3. Start Agora; a short guide finds your game folder. In the game, hover an item and press <kbd>Ctrl</kbd>+<kbd>D</kbd>.

**No installer?** From 1.0.1, each release also has `Agora_<version>_portable.zip`: unzip it anywhere and run `Agora.exe`. It needs Microsoft's WebView2 runtime (part of Windows 11; Windows 10 usually has it through Edge), keeps its settings in your Windows user folder like the installed version, and doesn't update itself: Agora tells you when a new version is out, and you download the new zip.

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
