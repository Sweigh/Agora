// Agora web demo: sets each scene up the way it looks after using Agora for a
// while, so nothing needs a hotkey or the game: an item already looked up, three
// listings starred for Compare, live searches finding listings, map mods marked.
// Where the app would act outside its window (the trade site, a purchase, Help,
// Settings), a short note or a picture says what happens in Agora.
import { emit, data, S, setMark } from "./mock.js";
import "./demo.css";

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const $ = (sel, root = document) => root.querySelector(sel);
const $$ = (sel, root = document) => [...root.querySelectorAll(sel)];
async function waitFor(sel, ms = 15000) {
  for (let t = 0; t < ms; t += 100) {
    const el = $(sel);
    if (el) return el;
    await sleep(100);
  }
  return null;
}
const clone = (v) => JSON.parse(JSON.stringify(v));
const params = new URLSearchParams(location.search);

// ---------------------------------------------------------------- sound
// Live searches chime when a listing arrives. In the demo the sound starts off
// (?sound=on, or the project page's button, turns it on): every sound the app
// makes goes through one gain node per AudioContext, set to 0 while muted.
let muted = params.get("sound") !== "on";
const outputs = new Set();
const RealAudioContext = window.AudioContext || window.webkitAudioContext;
if (RealAudioContext) {
  class DemoAudioContext extends RealAudioContext {
    constructor(...args) {
      super(...args);
      this._demoOut = super.createGain();
      this._demoOut.gain.value = muted ? 0 : 1;
      this._demoOut.connect(super.destination);
      outputs.add(this._demoOut);
    }
    get destination() { return this._demoOut; }
  }
  window.AudioContext = DemoAudioContext;
  if (window.webkitAudioContext) window.webkitAudioContext = DemoAudioContext;
}
function setMuted(m) {
  muted = m;
  for (const g of outputs) g.gain.value = m ? 0 : 1;
}

// ---------------------------------------------------------------- map marks
// The marks a player would have set: the example map's worst lines Dangerous,
// some Warning, a few Good.
function premark() {
  for (const t of ["-7% maximum Player Resistances", "Players are periodically Cursed with Enfeeble"]) setMark("poe2", t, 3);
  for (const t of ["Monsters deal 26% of Damage as Extra Lightning", "Area has patches of Ignited Ground"]) setMark("poe2", t, 2);
  for (const t of ["Rare Monsters have 1 additional Modifier", "#% increased Pack size", "#% increased Rarity of Items found in this Area"]) setMark("poe2", t, 1);
  for (const t of ["Players are Cursed with Temporal Chains", "Players have -12% to all maximum Resistances"]) setMark("poe1", t, 3);
  for (const t of ["Area has patches of Burning Ground", "+45% to Monster Critical Strike Multiplier"]) setMark("poe1", t, 2);
  for (const t of ["#% increased Pack size", "#% increased Rarity of Items found in this Area"]) setMark("poe1", t, 1);
}

// ---------------------------------------------------------------- the trade scene
let game = params.get("game") === "poe1" ? "poe1" : "poe2";
const mapChecked = { poe1: false, poe2: false };

/** Look up the game's example item (as Ctrl+D over it would), then star three
    listings so Compare has something to compare */
async function lookUp(g) {
  game = g;
  const ex = clone(await data(g, "example_item"));
  emit("item-copied", { ...ex, hotkey: "quickcheck" });
  tellParent();
  const first = await waitFor(".rc, .rd", 15000);
  if (!first) return;
  await sleep(600);
  const stars = $$('[data-guide="trade.star"], .rc__star');
  for (const i of [0, 2, 4]) {
    const s = stars[i];
    if (s && s.getAttribute("aria-pressed") !== "true") { s.click(); await sleep(60); }
  }
}

// ---------------------------------------------------------------- live searches
// Listings arrive now and then for each running live search, as they would
// from the trade site's live feed.
let n = 0;
const cursor = {}; // per search: the next sample listing to send
async function feed(searchId, count) {
  const l = S.live.find((x) => x.id === searchId);
  if (!l || l.status !== "live") return;
  const g = l.is_poe2 ? "poe2" : "poe1";
  const kind = /armour|body/i.test(JSON.stringify(l.query)) && (await data(g, "armour_items")) ? "armour" : "ring";
  const pool = (await data(g, `${kind}_items`)) || [];
  if (!pool.length) return;
  const items = [];
  for (let i = 0; i < count; i++) {
    cursor[searchId] = ((cursor[searchId] ?? (searchId.length * 3)) + 1) % pool.length;
    const it = clone(pool[cursor[searchId]]);
    it.id = `${it.id.slice(0, 40)}-${++n}`;
    it.listed_time = new Date().toISOString();
    // (the samples predate mod_details.stat_id: rebuilt as the mock's listings() does)
    for (const m of it.mod_details ?? []) {
      if (!m.stat_id && m.stat) m.stat_id = `${m.domain || (m.section === "utility" ? "explicit" : m.section)}.${m.stat}`;
    }
    items.push(it);
  }
  emit("live-search-items", { search_id: searchId, items });
}
async function liveLoop() {
  await waitFor('[data-guide="nav.live"]');
  await sleep(2500);
  await feed("l2", 2);
  await sleep(400);
  await feed("l1", 4);
  for (;;) {
    await sleep(22000 + Math.random() * 16000);
    if (document.hidden) continue;
    const running = S.live.filter((l) => l.status === "live");
    if (running.length) await feed(running[Math.floor(Math.random() * running.length)].id, 1);
  }
}
// A live search the visitor starts finds its first listing soon after
window.addEventListener("agora-demo", (e) => {
  if (e.detail.kind === "live-started") setTimeout(() => feed(e.detail.id, 2), 4000);
});

// ---------------------------------------------------------------- notes & pictures
function note(html, ms = 5200) {
  let box = $(".demo-note");
  if (!box) {
    box = document.createElement("div");
    box.className = "demo-note";
    box.setAttribute("role", "status");
    document.body.appendChild(box);
  }
  box.innerHTML = `<span class="demo-note__tag">Demo</span><span>${html}</span>`;
  box.classList.add("is-on");
  clearTimeout(box._t);
  box._t = setTimeout(() => box.classList.remove("is-on"), ms);
}

window.addEventListener("agora-demo", (e) => {
  const d = e.detail;
  if (d.kind === "purchase") {
    note(`In Agora, <b>Purchase</b> asks the trade site to send you to <b>${escapeHtml(d.seller || "the seller")}</b>'s hideout in the game, to buy the item.`);
  } else if (d.kind === "trade-site") {
    tradeSite(d);
  }
});

const escapeHtml = (s) => String(s).replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));

/** The Trade Site tab: in Agora, the official trade site inside the window,
    signed in, on the search you made. Here: a note in its place. */
function tradeSite(d) {
  let panel = $(".demo-site");
  if (!d.show) { if (panel) panel.hidden = true; return; }
  if (!panel) {
    panel = document.createElement("div");
    panel.className = "demo-site";
    panel.innerHTML = `
      <div class="demo-site__card">
        <p class="demo-site__eyebrow">Trade Site</p>
        <h2>The official trade site, inside Agora</h2>
        <p>In the app, this tab is pathofexile.com's trade site, opened on the search you just made, with every filter in place. Sign in here once and Agora's purchases, live searches and stash use your login.</p>
        <p class="demo-site__muted">The demo doesn't contact the trade site.</p>
      </div>`;
    document.body.appendChild(panel);
  }
  Object.assign(panel.style, { left: d.x + "px", top: d.y + "px", width: d.width + "px", height: d.height + "px" });
  panel.hidden = false;
}

const PICTURES = {
  help: { src: new URL("./images/help.webp", import.meta.url).href, title: "Help", text: "Guided tours of every view, and a way to report a problem or suggest a feature from inside Agora." },
  settings: { src: new URL("./images/settings.webp", import.meta.url).href, title: "Settings", text: "Your hotkeys, themes and text size, how searches start out, alerts and sounds, and updates." },
};
function picture(which) {
  const p = PICTURES[which];
  let box = $(".demo-pic");
  if (!box) {
    box = document.createElement("div");
    box.className = "demo-pic";
    box.setAttribute("role", "dialog");
    box.setAttribute("aria-modal", "true");
    box.innerHTML = `<div class="demo-pic__frame"><div class="demo-pic__head"><div><p class="demo-pic__title"></p><p class="demo-pic__text"></p></div><button type="button" class="demo-pic__close" aria-label="Close">×</button></div><img alt=""></div>`;
    document.body.appendChild(box);
    box.addEventListener("click", (e) => { if (e.target === box || e.target.closest(".demo-pic__close")) close(); });
    document.addEventListener("keydown", (e) => { if (e.key === "Escape" && !box.hidden) close(); });
  }
  function close() { box.hidden = true; }
  $(".demo-pic__title", box).textContent = p.title;
  $(".demo-pic__text", box).textContent = p.text;
  const img = $("img", box);
  img.src = p.src;
  img.alt = `Agora's ${p.title}`;
  box.hidden = false;
  $(".demo-pic__close", box).focus();
}

// Clicks the demo answers itself: Help and Settings as pictures, the first look
// at Mods with a map already checked, the window buttons with a note.
document.addEventListener("click", (e) => {
  const t = e.target.closest?.("button, a");
  if (!t || params.has("capture")) return; // ?capture: the real views, for making the pictures
  const guide = t.getAttribute("data-guide");
  if (guide === "nav.help" || guide === "nav.settings") {
    e.preventDefault(); e.stopPropagation();
    picture(guide === "nav.help" ? "help" : "settings");
  } else if (guide === "nav.mods" && !mapChecked[game]) {
    e.preventDefault(); e.stopPropagation();
    mapChecked[game] = true;
    data(game, game === "poe2" ? "waystone_item" : "map_item").then((m) => emit("item-copied", clone(m)));
  } else if (t.matches(".window-chrome__btn") && !t.matches(".window-chrome__btn--pin")) {
    e.preventDefault(); e.stopPropagation();
    const close = /close/i.test(t.getAttribute("aria-label") || "");
    note(close
      ? "In Agora, <b>Close</b> hides the window. Press <b>Ctrl+D</b> over an item in the game and it comes back with the price."
      : "In Agora, this makes the window fill the screen. Its size and place are remembered.");
  } else if (t.matches(".window-chrome__btn--pin")) {
    setTimeout(() => note(S.pinned === false
      ? "Unpinned: Agora hides when you click back into the game."
      : "Pinned: Agora stays on top of the game while you play."), 50);
  }
}, true);

// ---------------------------------------------------------------- header tips
const TIPS = [
  [".window-chrome__league-select", "League: the one your searches, prices and history use. Agora picks the current one for you."],
  [".window-chrome__title", "Agora: press Ctrl+D over an item in the game and it opens here, already priced"],
];
function tips() {
  for (const [sel, tip] of TIPS) for (const el of $$(sel)) if (!el.hasAttribute("data-tip")) el.setAttribute("data-tip", tip);
}
new MutationObserver(tips).observe(document.documentElement, { childList: true, subtree: true });

// ---------------------------------------------------------------- the page around it
// The project page's switch (PoE2 / PoE1) asks for the other game's example item
function tellParent() {
  if (window.parent !== window) window.parent.postMessage({ type: "agora-demo-game", game }, "*");
}
window.addEventListener("message", (e) => {
  if (e.source !== window.parent || !e.data) return;
  if (e.data.type === "agora-demo-sound") { setMuted(!e.data.on); return; }
  if (e.data.type !== "agora-demo-set-game") return;
  const g = e.data.game === "poe1" ? "poe1" : "poe2";
  if (g === game) return;
  const nav = $('[data-guide="nav.trade"]');
  if (nav) nav.click();
  lookUp(g);
});

async function start() {
  premark();
  await waitFor('[data-guide="nav.trade"]');
  await sleep(500);
  if (params.has("empty")) return; // ?empty: the Trade view before any lookup
  await lookUp(game);
}
start();
liveLoop();
