/** @type {import('tailwindcss').Config} */
export default {
  content: [
    "./index.html",
    "./src/**/*.{js,ts,jsx,tsx}",
  ],
  theme: {
    extend: {
      colors: {
        'poe': {
          'bg': '#0c0c0c',
          'bg-dark': '#080808',
          'border': '#3a3a3a',
          'border-light': '#5a5a5a',
          'text': '#cbc0a2', /* warm parchment (eye-strain pass); rarity 'normal' stays #c8c8c8 */
          'muted': '#8f8f8f',
          'accent': '#af6025',
          'accent-text': '#d4843f',
          'unique': '#af6025',
          'rare': '#ffff77',
          'magic': '#8888ff',
          'normal': '#c8c8c8',
          'currency': '#aa9e82',
          'gem': '#1ba29b',
          'divination': '#0ebaff',
          'corrupted': '#d20000',
          'crafted': '#b4b4ff',
          'fractured': '#a29162',
          'dangerous': '#ff4444',
          'warning': '#ffaa00',
          'good': '#44ff44',
          'hover': '#1a1a1a',
          'selected': '#2a2a2a',
        }
      },
      fontFamily: {
        'poe': ['Fontin', 'Georgia', 'serif'],
      }
    },
  },
  plugins: [],
}
