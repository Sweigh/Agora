/**
 * Theme system type definitions. The list of themes is src/themes/registry.ts;
 * a theme's colours are in styles/tokens.css.
 */

import type { ThemeId } from '../themes/registry';

export type { ThemeId };

/** Theme registry entry (the Settings → Display theme cards) */
export interface ThemeEntry {
  id: ThemeId;
  name: string;
  description: string;
}
