# Agora Tauri

Rust + SolidJS + Tauri v2 overlay for Path of Exile item lookups.

This is an experimental rewrite of Agora using Rust and Tauri instead of C#/WPF/Blazor.

## Status

**In Development** - Not yet feature-complete with the main Blazor version.

## Prerequisites

- [Node.js](https://nodejs.org/) (v18+)
- [Rust](https://rustup.rs/) (latest stable)
- Windows 10/11 (for WebView2 runtime)

## Development

```bash
# Install dependencies
npm install

# Run in development mode (hot reload)
npm run tauri dev

# Build for production
npm run tauri build
```

The production build outputs to `src-tauri/target/release/agoratauri.exe`.

## Architecture

| Component | Technology | Location |
|-----------|------------|----------|
| Frontend | SolidJS + TypeScript + TailwindCSS | `src/` |
| Backend | Rust + Tauri v2 | `src-tauri/` |

## Key Files

### Frontend
- `src/App.tsx` - Main UI component

### Backend (Rust)
- `src-tauri/src/lib.rs` - Tauri commands and window management
- `src-tauri/src/parser/` - Item parsing logic
- `src-tauri/src/services/` - Trade API, filters, leagues, config

## Data Files

Uses the same data files as the main Agora application:

- `%APPDATA%\Agora\Data\FiltersTwo.json` - Trade API filter database
- `%APPDATA%\Agora\Data\LeaguesTwo.json` - Available leagues
- `%APPDATA%\Agora\AgoraTauri.json` - Tauri-specific config

## Differences from Blazor Version

| Feature | Blazor | Tauri |
|---------|--------|-------|
| Language | C# | Rust |
| UI Framework | Blazor WebView2 | SolidJS + WebView2 |
| Bundle Size | ~40MB | ~15MB |
| Startup Time | ~2s | ~0.5s |
| Memory Usage | ~150MB | ~50MB |

## Documentation

See the main [CLAUDE.md](../CLAUDE.md) for detailed development notes, including the "Tauri Version" section.
