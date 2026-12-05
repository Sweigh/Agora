import tailwindcss from '@tailwindcss/postcss'

// Colours are themed by tokens (src/styles/tokens.css): nothing is derived at
// build time. (Until Dec 4 2026 a second plugin derived Agora Light from
// literal colours; check with `npm run check:colours` instead.)
export default {
  plugins: [tailwindcss()],
}
