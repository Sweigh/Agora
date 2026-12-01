/**
 * Agora Dark Theme - Default theme
 * Dark gothic aesthetic with gold accents, inspired by PoE2
 */

import type { Theme } from '../types';

export const agoraDark: Theme = {
  id: 'agora-dark',
  name: 'Agora Dark',
  colors: {
    // Background layers (dark to light)
    bgDeepest: '#050505',
    bgDark: '#0c0c0c',
    bgPanel: '#121214',
    bgElevated: '#1a1a1c',
    bgHover: '#222226',
    bgActive: '#2a2a30',

    // Border colors
    borderDark: '#1a1a1a',
    border: '#2a2a2a',
    borderLight: '#3a3a3a',
    borderAccent: 'rgba(175, 96, 37, 0.6)',

    // Text colors
    textPrimary: '#e0e0e0',
    textSecondary: '#a0a0a0',
    textMuted: '#8f8f8f', // >= 4.4:1 on every surface (was #666)

    // Agora's gold accent
    accent: '#af6025',
    accentLight: '#d4a84b',
    accentBright: '#f0c674',
    accentText: '#d4843f', // accent used as text: >= 4.9:1 (see variables.css)
    borderInput: '#666666', // form control outlines, 3:1

    // Semantic colors
    success: '#22c55e',
    warning: '#f97316',
    error: '#ef4444',
  },
  poe: {
    // Item rarities (fixed for game accuracy)
    rarityUnique: '#af6025',
    rarityRare: '#ffff77',
    rarityMagic: '#8888ff',
    rarityNormal: '#c8c8c8',
    rarityCurrency: '#aa9e82',
    rarityGem: '#1ba29b',
    rarityDivination: '#0ebaff',

    // Mod types
    corrupted: '#d20000',
    crafted: '#b4b4ff',
    fractured: '#a29162',
    implicit: '#9090ff',
    enchant: '#b4b4ff',
    scourge: '#ff6600',
    desecrated: '#7fff00',

    // Tier badge colors
    tierPrefix: '#6baed6',
    tierSuffix: '#a6d96a',
    tierImplicit: '#9090ff',

    // Tier highlighting (maps/waystones)
    tierDangerous: '#ff4444',
    tierWarning: '#ffa500',
    tierGood: '#32cd32',
  },
};
