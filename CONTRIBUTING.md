# Contributing to Agora

Thanks for helping. Bugs and ideas: open an [issue](https://github.com/Sweigh/Agora/issues) or use **Help → Report a problem** inside Agora; questions go to [Discussions](https://github.com/Sweigh/Agora/discussions).

## Building

Built with **Rust**, **Tauri v2**, **SolidJS** and **TypeScript**. You need Node.js, Rust (stable, MSVC) and the WebView2 runtime (part of Windows 11).

```bash
npm install
npm run tauri dev      # development, with hot reload
cargo test --manifest-path src-tauri/Cargo.toml
npx tsc --noEmit
npm run check:colours  # every colour a theme token, text contrast >= 4.5:1
npm run check:guides   # every guide step's anchor still exists
```

**Game data.** Agora reads base types and mods from the game's files with `Agora.Json.exe` (`tools/Agora.Json`, bundled from `src-tauri/resources/tools/`). Reading the game's bundles needs Oodle's `oo2core.dll`, which is proprietary and **not in this repo**: put a copy in `src-tauri/resources/tools/` (and in `tools/Agora.Json/Resources/` to build Agora.Json). Without it Agora still runs; it just can't generate those data files.

**Releases** are signed for the in-app updater; see `scripts/release.ps1`.

**The project page** lives in `site/` and publishes itself on every change (`.github/workflows/pages.yml`); its screenshots are in `docs/images/screenshots/`.

`docs/dev-notes/` holds the project's detailed notes: how each feature works, decisions and fixed bugs (`CLAUDE.md` is the index and the short rules).
