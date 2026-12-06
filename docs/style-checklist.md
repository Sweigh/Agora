# Style and theme checklist

Answer these before designing a new theme, a redesign or a new view's look. Each question shows **Agora's current answer**, so the work starts from what was already decided and why. Answer sections 1 and 3 first: context defines what "right" means, and readability can't be traded away.

How to add a theme, step by step: `docs/dev-notes/styling.md`, "Adding a theme". The tokens: `src/styles/tokens.css`.

## 1. Context

- [ ] **Where does the screen live, and what's around it?** Agora floats over a dark, busy game, sometimes see-through (Transparency). Nothing bright and no texture behind data.
- [ ] **How long is a session?** Hours of play, so tune for eye strain, not first impressions.
- [ ] **What is the user doing?** Scanning and comparing listings, deciding fast. Readable numbers and aligned columns come before decoration.
- [ ] **What will it be compared with?** The in-game Market. Measured against it, the old Trade tab was more tiring (Dec 2 2026 eye-strain pass).

## 2. Identity

- [ ] **What does it feel like, in 3–4 words?** "Modern structure, Greek accents"; light theme: "polished, creamy, comfortable".
- [ ] **Where exactly does the brand live?** The "AGORA" title, the hourglass, the Settings medallion and one Greek-key hairline under the title bar. Not everywhere: Classic's ornament on every surface got heavy.
- [ ] **What do we deliberately not do?** Selection is never a coloured underline. No glow behind text. No always-on motion.
- [ ] **Which character axes does it change beyond colour?** Shape (`--radius-scale`, `--radius-pill`), surface (`--canvas-image`, `--glass-blur`), ornament (`--key-*`), headings and labels (`--font-display`, `--font-label`, `--label-case`, `--label-variant`), motion (`--motion-scale`). Agora Dark / Light change none; Scholar's Ledger changes all five.
- [ ] **Real artwork or drawn shapes?** Real public-domain / CC0 art or Agora's own logo, recorded in `src/assets/agora/CREDITS.md`. Code-drawn ornament looked "system generated".

## 3. Readability and accessibility (non-negotiable)

- [ ] **Contrast minimum, measured on which surface?** Text >= 4.5:1 on the theme's `--contrast-ground` (the lightest surface of a dark theme, the darkest of a light one). Form outlines >= 3:1. Checked by `npm run check:colours`.
- [ ] **Smallest text size, and for what?** 10 px (× text scale) only for tags, badges and uppercase labels; 11 px for anything read; 13 px for main content.
- [ ] **Is meaning ever carried by colour alone?** No. Value sources are coloured and underlined; the best cells get colour, weight and a tint.
- [ ] **Keyboard focus, reduced motion, text scaling?** A visible focus ring everywhere; reduced motion turns every animation off; every font size runs through `--text-scale`.
- [ ] **Faded content?** Never fade readable content with opacity; show state with borders, colour and icons.

## 4. Colour

- [ ] **Which colours have fixed meanings?** Game colours (`--poe-*`: rarity, mod kinds, tiers, sockets), status (`--status-*`), and one accent (gold).
- [ ] **Which colours carry no meaning?** The `--hue-*` palette, for chips and tags.
- [ ] **How many accents?** One. Eight vivid hues measurably tired the eyes.
- [ ] **How do tints, borders and glows relate to their colour?** `color-mix(in srgb, var(--token) N%, transparent)`: one token per colour, never a new literal.
- [ ] **What must look the same in every theme?** Only rules marked `/* same in both themes */` (the guide's gold button and glints), plus the shared block in `tokens.css`.

## 5. Typography

- [ ] **Which font does which job?** Fontin for game text (item names, mods, currencies); Fontin SmallCaps for in-game-style headings; `--font-ui` (Segoe) for controls, labels and every number; `--font-display` for view titles; monospace only for typed text. Roles live in `typography.css`.
- [ ] **How are numbers set?** Segoe with `tabular-nums` where values line up.
- [ ] **Does the type scale follow the user?** Yes, `--text-scale`. Never scale `em` sizes, or they scale twice.

## 6. Surfaces, depth and density

- [ ] **How is depth shown?** Flat layered surfaces (`--surface-1/2/3`) with hairline edges; glass only where something floats over content (title bar, Trade tab bar, result column header); `--surface-solid` for popovers and sticky rows.
- [ ] **What sits on what?** Data always sits on a panel, never on texture or the bare background.
- [ ] **How dense, and can the user choose?** Results have three detail levels (Relaxed, Compact, Detailed).

## 7. States and interaction

- [ ] **What do hover, focus, selected, disabled, loading, error and empty look like for each component?** Define all of them.
- [ ] **Can a state change a control's shape?** No (selected tabs keep their size; labels never wrap on selection).
- [ ] **Can hover hide selection?** No: `--active:hover` keeps the selection.
- [ ] **How do off and on differ, beyond colour?** Off: a dark track with a grey knob. On: the gold track. Never "bronze" in both states.
- [ ] **Do neighbouring controls look like a family?** Buttons side by side share one outline; the primary action is the gold fill.

## 8. Motion

- [ ] **What moves, and does it help the eye follow?** The guide's glide (0.42 s), the theme cross-fade (420 ms), panel reveals.
- [ ] **Does anything move all the time?** Nothing should, apart from progress indicators.
- [ ] **Is there an off switch?** `prefers-reduced-motion` turns every animation off.

## 9. Themes and maintainability

- [ ] **One source of truth per colour?** Yes: `tokens.css`. Two sources once hid the dark theme's warm values (inline styles beat the stylesheet).
- [ ] **What must each theme set?** Every token the default theme sets, plus `--scheme` and `--contrast-ground`; never a fixed shared token. It may override the adjustable ones (its character).
- [ ] **Does it change fonts or add a ground image?** Then run the two browser checks (contrast over the texture, no new clipped text at 460–full width and 150%) and record them in its block (`/* checked in the preview: … */`); `check:colours` asks for it.
- [ ] **How is a theme added?** `scripts/theme-palette.mjs`, then a block in `tokens.css`, `src/themes/registry.ts`, `config_service::THEMES`, then `npm run check:colours`. See CLAUDE.md, "Adding a theme".
- [ ] **What stops drift?** `npm run check:colours`: no literal colours, themes in step, every theme complete and readable. `cargo test` also checks the theme lists match.

## 10. Verification

- [ ] **Measured, not judged by eye?** A contrast audit of every visible text element in each view and each theme; fingerprints of computed colours before and after a refactor; window widths 460–1100 px; text at 100% and 150%.
- [ ] **What can only be checked in the real app?** Over the game, in WebView2, with Transparency on, at 150% text, native menus. Keep this list in CLAUDE.md's TODO until each item is checked.
- [ ] **Who approves, from what?** The owner, from rendered before-and-after comparisons, not descriptions.
