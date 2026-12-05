/** @type {import('tailwindcss').Config} */
export default {
  content: [
    "./index.html",
    "./src/**/*.{js,ts,jsx,tsx}",
  ],
  theme: {
    extend: {
      colors: {
        // Every colour is a token (src/styles/tokens.css), so the utilities
        // follow the theme; never a literal colour here.
        'poe': {
          'bg': 'var(--canvas)',
          'bg-dark': 'var(--color-bg-dark)',
          'border': 'var(--line-strong)',
          'border-light': 'var(--field-line)',
          'text': 'var(--text-2)',
          'muted': 'var(--color-text-muted)',
          'accent': 'var(--color-accent)',
          'accent-text': 'var(--color-accent-text)',
          'unique': 'var(--poe-rarity-unique)',
          'rare': 'var(--poe-rarity-rare)',
          'magic': 'var(--poe-rarity-magic)',
          'normal': 'var(--poe-rarity-normal)',
          'currency': 'var(--poe-rarity-currency)',
          'gem': 'var(--poe-rarity-gem)',
          'divination': 'var(--poe-rarity-divination)',
          'corrupted': 'var(--poe-corrupted)',
          'crafted': 'var(--poe-crafted)',
          'fractured': 'var(--poe-fractured)',
          'dangerous': 'var(--poe-tier-dangerous)',
          'warning': 'var(--poe-tier-warning)',
          'good': 'var(--poe-tier-good)',
          'hover': 'var(--hover)',
          'selected': 'var(--surface-3)',
        }
      },
      fontFamily: {
        'poe': ['Fontin', 'Georgia', 'serif'],
      }
    },
  },
  plugins: [],
}
