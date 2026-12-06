// The web demo: Agora's own frontend (src/) with a stand-in backend (demo/mock.js)
// and sample data (demo/data), built as a static page into site/demo/.
//   npm run demo        (dev server, http://localhost:1438/)
//   npm run build:demo  (site/demo/, done by the Pages workflow on each push)
import { defineConfig } from "vite";
import solid from "vite-plugin-solid";
import { fileURLToPath } from "node:url";
import { rmSync } from "node:fs";

const here = (p) => fileURLToPath(new URL(p, import.meta.url));

export default defineConfig({
  root: here("."),
  base: "./",
  plugins: [solid(), dropAppPages()],
  publicDir: here("../public"),
  build: {
    outDir: here("../site/demo"),
    emptyOutDir: true,
    chunkSizeWarningLimit: 2500,
  },
  server: { port: 1438, strictPort: true, fs: { allow: [here("..")] } },
});

// public/ also holds the app's own windows (splash, toast); the demo needs only its fonts
function dropAppPages() {
  return {
    name: "agora-demo-drop-app-pages",
    apply: "build",
    closeBundle() {
      for (const f of ["splash.png", "splashscreen.html", "toast.html", "tauri.svg", "vite.svg"]) {
        rmSync(here(`../site/demo/${f}`), { force: true });
      }
    },
  };
}
