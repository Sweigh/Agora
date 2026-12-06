<h1 align="center"><img src="src-tauri/icons/128x128.png" width="32" height="32" alt=""> Agora</h1>
<h3 align="center">Price checker and trade companion for Path of Exile and Path of Exile 2</h3>

<p align="center">
<a href="https://github.com/Sweigh/Agora/releases/latest">Download the latest release</a>
·
<a href="https://github.com/Sweigh/Agora/issues">Report a problem</a>
</p>

---

Agora sits over the game and answers "what is this worth?" with one key press.

- **Price checks:** hover an item and press Ctrl+D. Agora searches the trade site with sensible filters and shows the cheapest and typical prices; Ctrl+Shift+D opens the filters first. Uniques also show poe.ninja's price.
- **Trade search:** every filter the trade site offers, stat groups, result columns for the stats you searched, sorting, a side-by-side comparison of listings, and Purchase (travel to the seller's hideout).
- **Saved and live searches:** save searches in groups, import trade-site links, and get an alert the moment a new listing matches.
- **Currency and market:** poe.ninja prices with history charts, buy / sell signals, price alerts, a flip calculator and a trade portfolio.
- **Maps, waystones and tablets:** mark the mods you fear or want, check an item at the cursor with Ctrl+X, and copy a stash search that highlights them.
- **Comfort:** transparency over the game, pinning on a second screen, text size, four themes, guided tours, in-app updates.

Agora runs on Windows. Download the installer from the [releases page](https://github.com/Sweigh/Agora/releases); it updates itself after that.

## Building

Built with **Rust**, **Tauri v2**, **SolidJS** and **TypeScript**. You need Node.js, Rust (stable, MSVC) and the WebView2 runtime (part of Windows 11).

```bash
npm install
npm run tauri dev      # development, with hot reload
cargo test --manifest-path src-tauri/Cargo.toml
```

**Game data.** Agora reads base types and mods from the game's files with `Agora.Json.exe` (`tools/Agora.Json`, bundled from `src-tauri/resources/tools/`). Reading the game's bundles needs Oodle's `oo2core.dll`, which is proprietary and **not in this repo**: put a copy in `src-tauri/resources/tools/` (and in `tools/Agora.Json/Resources/` to build Agora.Json). Without it Agora still runs; it just can't generate those data files.

Release builds are signed for the in-app updater; see `scripts/release.ps1`.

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
