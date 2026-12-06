# Agora web demo

Agora's own interface (`src/`) running in a browser on sample data, for the project page:
https://sweigh.github.io/Agora/demo/

- `mock.js` stands in for the Rust backend (Tauri's `invoke` and events) and keeps what a visitor changes in memory.
- `scenario.js` sets the scenes up (and keeps sound off unless `?sound=on` or the page's button): an item already priced, listings starred for Compare, live searches finding listings, map mods marked; notes for what only the app can do (the trade site, purchases).
- `data/` holds the sample data, in Agora's own data shapes: prices and history from poe.ninja, real trade listings with the sellers' names replaced, made-up PoE1 listings and made-up stash rares (real bases and mod lines, combined anew).
- `images/` holds the pictures shown for Help and Settings (taken from `?capture`).

Run it with `npm run demo` (http://localhost:1438/). `npm run build:demo` builds it into `site/demo/`; the project page workflow does that on every push. Nothing in the demo contacts pathofexile.com.

When a view starts relying on a new command or event, answer it in `mock.js`; unknown commands answer `null` and are listed in `window.__DEMO.unknown`. Details: `docs/dev-notes/features-app.md`, "Web Demo".
