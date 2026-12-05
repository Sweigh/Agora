/**
 * The themes: the ONE list of them (ids, names, the Settings cards).
 *
 * Adding a theme (see CLAUDE.md "Adding a theme"):
 * 1. its values: a [data-theme="<id>"] block in styles/tokens.css (start from
 *    `node scripts/theme-palette.mjs --ground <hex>`);
 * 2. an entry here;
 * 3. the id in src-tauri config_service::THEMES (the saved choice is checked);
 * 4. `npm run check:colours`: every theme block complete, its text readable,
 *    and this list, the blocks and the Rust list in step.
 * Nothing else names a theme: the Settings swatches, the charts and the native
 * controls' colour scheme all read the theme's tokens.
 */

export const THEMES = [
  {
    id: 'agora-dark',
    name: 'Agora Dark',
    description: 'Black marble and bronze by brazier light. Easiest on the eyes in a dark room.',
  },
  {
    id: 'agora-light',
    name: 'Agora Light',
    description: 'Cream marble and sepia ink in warm daylight. Soft, never glaring.',
  },
  {
    id: 'obsidian',
    name: 'Obsidian',
    description: 'Polished black glass and thin bright-gold rules: flat, sharp-cornered, crisp.',
  },
  {
    id: 'scholars-ledger',
    name: "Scholar's Ledger",
    description: 'Ruled ledger paper and iron-gall ink: square corners, serif headings, an oxblood accent.',
  },
] as const;

export type ThemeId = (typeof THEMES)[number]['id'];

/** The theme a new install starts with; its values are also the base (:root) */
export const DEFAULT_THEME: ThemeId = 'agora-dark';
