/**
 * Getting Started (Dec 4 2026; polish pass the same day): runs on its own at a
 * fresh install, or when no game folder is known for either game
 * (config_service::autostart_getting_started). Also in Help → Guides.
 *
 * Three chapters:
 * - Set up: game + league, game folder, text size / transparency, one or two
 *   screens, hotkeys. Choices take effect at once (and are saved).
 * - Your first price check: an item from the game (or the example item), its
 *   filters, a search, what it's worth, (optional) the trade site login. Each
 *   step that waits for the user says what they achieved before moving on.
 * - Find your way: every part of Agora at a glance (the nav item lights up
 *   while its line is pointed at), then a recap of what they did and where to
 *   go next (a later guide when it exists, else the view).
 *
 * Every step's `anchor` must exist as a `data-guide="…"` in src/
 * (scripts/check-guide-anchors.mjs).
 */

import { For, Show, onCleanup } from "solid-js";
import {
  defineGuide, finishGuide, hasGamePath, hasGuide, hotkeyText, loadGuideState, startGuide,
  type GuideHost,
} from "../utils/guides";
import { setGuideTransparencyPreview } from "../utils/transparency";
import { CheckIcon, Checklist, Choice, GuideOutline, GuidePoints, Key } from "../components/guide/GuideParts";
import type { ViewType } from "../types";

const gameName = (h: GuideHost) => (h.isPoe2() ? "Path of Exile 2" : "Path of Exile 1");
const plural = (n: number, one: string, many = `${one}s`) => `${n.toLocaleString()} ${n === 1 ? one : many}`;

function GameAndLeague(props: { host: GuideHost }) {
  const h = props.host;
  return (
    <>
      <Choice
        label="Game"
        options={[
          { value: false, label: "Path of Exile 1" },
          { value: true, label: "Path of Exile 2" },
        ]}
        value={h.isPoe2()}
        onChange={(isPoe2) => { if (h.isPoe2() !== isPoe2) void h.setGame(isPoe2); }}
      />
      <p class="guide-label">League</p>
      <Show when={h.leagues().length > 0} fallback={<p class="guide-muted">Loading the leagues…</p>}>
        <Choice
          label="League"
          grid
          options={h.leagues().map((l) => ({ value: l.id, label: l.text }))}
          value={h.selectedLeague()}
          onChange={(id) => h.setLeague(id)}
        />
      </Show>
    </>
  );
}

function Comfort(props: { host: GuideHost }) {
  const h = props.host;
  onCleanup(() => setGuideTransparencyPreview(null));
  return (
    <>
      <p class="guide-label">Text size</p>
      <Choice
        label="Text size"
        options={[
          { value: 100, label: "Standard" },
          { value: 115, label: "Larger" },
          { value: 130, label: "Largest" },
        ]}
        value={h.textScale()}
        onChange={(v) => h.setTextScale(v)}
      />
      <p class="guide-label">See the game through Agora</p>
      <Choice
        label="Transparency"
        options={[
          { value: 0, label: "Solid" },
          { value: 15, label: "A little" },
          { value: 30, label: "More" },
        ]}
        value={h.transparency()}
        onChange={(v) => h.setTransparency(v)}
        onPreview={(v) => setGuideTransparencyPreview(v)}
      />
      <p class="guide-muted">
        Point at a transparency to try it. Agora turns solid while your mouse is over it, and while a guide is open.
      </p>
    </>
  );
}

/** One line per part of Agora; pointing at it lights up its nav item */
const AROUND: { view: ViewType; title: string; text: (h: GuideHost) => string; poe1Only?: boolean }[] = [
  { view: "trade", title: "Trade", text: () => "Price checks, their filters and searches, and the trade site." },
  { view: "live", title: "Live", text: () => "New listings the moment they're listed, with a sound." },
  { view: "searches", title: "Saved", text: () => "Searches you keep, in groups. Paste a trade site link to import one." },
  { view: "currency", title: "Currency", text: () => "Currency prices and charts, price alerts and a ledger of your trades." },
  {
    view: "mods",
    title: "Mods",
    text: (h) =>
      h.isPoe2()
        ? "For the endgame: waystone mods to avoid, tablet mods you want, and a stash search for both."
        : "For the endgame: map mods to avoid, and a stash search that hides those maps.",
  },
  { view: "stash", title: "Stash", text: () => "A stash tab's items and their mod tiers.", poe1Only: true },
  { view: "help", title: "Help", text: () => "These guides, and a way to report a problem or suggest an idea." },
  { view: "settings", title: "Settings", text: () => "Hotkeys, display, search defaults and updates." },
];

function AroundAgora(props: { host: GuideHost }) {
  const h = props.host;
  return (
    <GuidePoints
      hint="Point at one to find it on the left."
      points={AROUND.filter((a) => !(a.poe1Only && h.isPoe2())).map((a) => ({
        anchor: `nav.${a.view}`,
        title: a.title,
        text: a.text(h),
      }))}
    />
  );
}

/** Where to go after Getting Started: a later guide once it exists, else the view */
const NEXT: {
  guide: string;
  view: ViewType;
  icon: string;
  title: (h: GuideHost) => string;
  text: (h: GuideHost) => string;
  /** When it matters, for features a new player won't need yet */
  tag?: string;
}[] = [
  {
    guide: "trading",
    view: "live",
    icon: "⚡",
    title: () => "Trading",
    text: () => "Live searches, the trade site, comparing listings and saving searches.",
  },
  {
    guide: "currency",
    view: "currency",
    icon: "💰",
    title: () => "Currency & market",
    text: () => "Prices, charts, alerts and your portfolio.",
  },
  {
    guide: "maps",
    view: "mods",
    icon: "🗺️",
    title: (h) => (h.isPoe2() ? "Waystones & tablets" : "Maps"),
    text: (h) =>
      `Once you reach the endgame's ${h.isPoe2() ? "waystones" : "maps"}: mark the mods you don't want, and copy a stash search that hides them.`,
    tag: "Endgame",
  },
];

function Recap(props: { host: GuideHost }) {
  const h = props.host;
  const checked = () => h.itemKind() === "trade";
  const searched = () => checked() && h.searchDone();
  return (
    <Checklist
      entries={[
        { done: true, label: <>{gameName(h)}, {h.leagueName()}</> },
        {
          done: hasGamePath(h.isPoe2()),
          label: "Game folder",
          detail: hasGamePath(h.isPoe2())
            ? "Mod tiers come from your game files"
            : "Not set yet: Settings → System, for mod tiers",
        },
        {
          done: true,
          label: h.pinned() ? "Set up for two screens" : "Set up for one screen",
          detail: `Text size ${h.textScale()}%${h.transparency() > 0 ? ` · ${h.transparency()}% transparent` : ""}`,
        },
        {
          done: checked(),
          label: checked() ? <>Price checked {h.itemName()}{h.isExampleItem() ? " (example)" : ""}</> : "Your first price check",
          detail: checked() ? undefined : <>Press <Key>{hotkeyText("run", "Ctrl+D")}</Key> on an item in the game</>,
        },
        {
          done: searched(),
          label: searched()
            ? (() => {
                const p = h.priceSummary();
                if (p?.typical) return <>Found what it's worth: about <b>{p.typical}</b></>;
                if (p) return <>Found what it's worth: from <b>{p.cheapest}</b></>;
                return <>Searched the trade site: {plural(h.resultCount(), "listing")}</>;
              })()
            : "Search the trade site",
          detail: searched() ? undefined : "Search on the Trade tab after a price check",
        },
        {
          done: h.tradeAuthed(),
          label: h.tradeAuthed() ? "Logged in to the trade site" : "Trade site login",
          detail: h.tradeAuthed() ? undefined : "For Purchase and live searches: the Trade Site tab",
        },
      ]}
    />
  );
}

function WhereNext(props: { host: GuideHost }) {
  const h = props.host;
  const go = (n: (typeof NEXT)[number]) => {
    finishGuide();
    if (hasGuide(n.guide)) void startGuide(n.guide, { restart: true });
    else h.openView(n.view);
  };
  return (
    <>
      <p class="guide-label">Where next</p>
      <div class="guide-next">
        <For each={NEXT}>
          {(n) => (
            <button type="button" class="guide-next__card" onClick={() => go(n)}>
              <span class="guide-next__icon" aria-hidden="true">{n.icon}</span>
              <span class="guide-next__body">
                <span class="guide-next__head">
                  <span class="guide-next__title">
                    {n.title(h)}
                    <Show when={n.tag}>
                      <span class="guide-next__tag">{n.tag}</span>
                    </Show>
                  </span>
                  <span class="guide-next__go">{hasGuide(n.guide) ? "Start the guide →" : "Take a look →"}</span>
                </span>
                <span class="guide-next__text">{n.text(h)}</span>
              </span>
            </button>
          )}
        </For>
      </div>
    </>
  );
}

function FirstCheck(props: { host: GuideHost }) {
  const h = props.host;
  return (
    <>
      <p>
        In the game, hover over a piece of gear and press <Key>{hotkeyText("run", "Ctrl+D")}</Key>. Agora reads the
        item and opens here with its search filters.
      </p>
      <Show when={h.itemKind() === "currency"}>
        <p class="guide-note">
          That was currency: its price is in the Currency view. For this guide, check a piece of gear, or use the
          example item.
        </p>
      </Show>
      <Show when={h.itemKind() === "map"}>
        <p class="guide-note">
          That was a map check. For this guide, check a piece of gear with {hotkeyText("run", "Ctrl+D")}, or use the
          example item.
        </p>
      </Show>
      <p class="guide-muted">
        Agora may hide when you click into the game. Your price check brings it back.
      </p>
      <div class="guide-actions">
        <span class="guide-muted">Game not open?</span>
        <button type="button" class="settings-btn" onClick={() => void h.loadExampleItem()}>
          Use an example item
        </button>
      </div>
    </>
  );
}

export const gettingStarted = defineGuide({
  id: "getting-started",
  title: "Getting Started",
  summary: "Set Agora up for your game, price check your first item, and find your way around.",
  length: "4 min",
  chapters: [
    { id: "setup", title: "Set up", summary: "Your game and league, and how Agora sits over the game." },
    { id: "first", title: "Your first price check", summary: "Check an item, search, and see what it's worth." },
    { id: "around", title: "Find your way", summary: "Everything else Agora does, at a glance." },
  ],
  steps: [
    {
      id: "welcome",
      chapter: "setup",
      hero: true,
      title: "Welcome to Agora",
      body: () => (
        <>
          <p>
            Agora prices your Path of Exile items from the official trade site, right over the game. In about four
            minutes you'll:
          </p>
          <GuideOutline />
          <p class="guide-muted">Leave any time: Help → Guides picks it up where you left off.</p>
        </>
      ),
      nextLabel: "Let's start",
      closeLabel: "Not now",
    },
    {
      id: "game",
      title: "Your game and league",
      anchor: "chrome.league",
      goTo: (h) => h.openView("trade"),
      body: (h) => <GameAndLeague host={h} />,
      tip: () => (
        <>
          Agora switches game by itself when you check an item from the other one, and remembers the league for
          each game. The league is also in the title bar.
        </>
      ),
    },
    {
      id: "folder",
      title: (h) => `Your ${gameName(h)} folder`,
      anchor: "settings.game-paths",
      goTo: (h) => {
        h.openSettings("system");
        void loadGuideState();
      },
      body: (h) => (
        <Show
          when={hasGamePath(h.isPoe2())}
          fallback={
            <>
              <p>
                Agora couldn't find your {gameName(h)} folder. Click <b>Browse</b> and pick the folder the game is
                installed in (it holds Content.ggpk, or a Bundles2 folder for Steam and Epic).
              </p>
              <p class="guide-muted">
                Optional, but without it Agora can't show mod tiers. It reads the game files the next time it starts.
              </p>
            </>
          }
        >
          <p class="guide-success guide-success--inline">
            <CheckIcon class="guide-success__icon" />
            <span>Agora found your {gameName(h)} installation.</span>
          </p>
          <p class="guide-muted">
            It reads item bases and mod tiers from the game files, and updates them by itself after each patch.
          </p>
        </Show>
      ),
    },
    {
      id: "comfort",
      title: "Make it easy to read",
      noDim: true,
      goTo: (h) => h.openView("trade"),
      body: (h) => <Comfort host={h} />,
      tip: () => <>Both are in Settings → Display, with finer steps.</>,
    },
    {
      id: "window",
      title: "One screen or two?",
      anchor: "chrome.pin",
      goTo: (h) => h.openView("trade"),
      body: (h) => (
        <>
          <Choice
            label="How you play"
            stacked
            options={[
              {
                value: false,
                label: "One screen",
                detail: "Agora hides when you click back into the game, and comes back with your next price check.",
              },
              {
                value: true,
                label: "Two screens",
                detail: "Agora stays open, for example on a second monitor (the pin is on).",
              },
            ]}
            value={h.pinned()}
            onChange={(v) => h.setPinned(v)}
          />
          <p class="guide-muted">The pin in the title bar changes this any time.</p>
        </>
      ),
      tip: () => (
        <>
          <Key>{hotkeyText("close", "Escape")}</Key> hides Agora while it's not pinned. The × in the title bar always
          does.
        </>
      ),
    },
    {
      id: "hotkeys",
      title: "Your hotkeys",
      anchor: "settings.hotkeys",
      goTo: (h) => h.openSettings("hotkeys"),
      body: () => (
        <>
          <p>These work while you play:</p>
          <ul class="guide-list">
            <li><Key>{hotkeyText("run", "Ctrl+D")}</Key> price check the item under the cursor</li>
            <li><Key>{hotkeyText("quickcheck", "Ctrl+Shift+D")}</Key> price check and search at once</li>
            <li><Key>{hotkeyText("mapcheck", "Ctrl+X")}</Key> check a map or waystone's mods</li>
            <li><Key>{hotkeyText("close", "Escape")}</Key> hide Agora</li>
          </ul>
          <p class="guide-muted">To change one, click its box and press the new keys.</p>
        </>
      ),
      tip: () => (
        <>
          <Key>{hotkeyText("live", "Ctrl+Alt+L")}</Key> opens your live searches from anywhere, even outside the game.
        </>
      ),
    },
    {
      id: "first-check",
      chapter: "first",
      title: "Price check your first item",
      goTo: (h) => h.openView("trade"),
      body: (h) => <FirstCheck host={h} />,
      done: (h) => h.itemKind() === "trade",
      success: (h) => (h.isExampleItem() ? `Example item loaded: ${h.itemName()}` : `Agora read your ${h.itemName()}`),
      letHide: true,
      optional: true,
    },
    {
      id: "filters",
      title: "The item's search filters",
      anchor: "trade.mods",
      goTo: (h) => h.openTradeFilters(),
      skip: (h) => h.itemKind() !== "trade",
      body: (h) => (
        <>
          <Show when={h.isExampleItem()}>
            <p class="guide-note">This is the example item: a rare ring.</p>
          </Show>
          <p>
            These are the item's mods. Agora switched on the ones that matter most for its price.
          </p>
          <p>
            Click a row's switch to search for that mod or not. The slider sets the lowest value a listing needs.
          </p>
        </>
      ),
      tip: () => <>Settings → Search decides which mods start switched on, and where their minimum starts.</>,
    },
    {
      id: "search",
      title: "Search the trade site",
      anchor: "trade.tab.search",
      skip: (h) => h.itemKind() !== "trade",
      body: () => (
        <>
          <p>
            Click <b>Search</b>. Agora asks the trade site for listings like this item.
          </p>
          <p class="guide-muted">
            The trade site limits how often anyone can search. Agora paces searches for you, so one may wait a few
            seconds.
          </p>
        </>
      ),
      done: (h) => h.searchDone(),
      success: (h) => (h.resultCount() > 0 ? `Found ${plural(h.resultCount(), "listing")}` : "Search done"),
      tip: () => (
        <>
          Next time, <Key>{hotkeyText("quickcheck", "Ctrl+Shift+D")}</Key> checks and searches in one go, straight to
          the results.
        </>
      ),
      optional: true,
    },
    {
      id: "results",
      title: (h) => (h.resultCount() > 0 ? "What it's worth" : "Nothing matched"),
      anchor: "trade.price-summary",
      skip: (h) => !h.searchDone(),
      body: (h) => (
        <Show
          when={h.resultCount() > 0}
          fallback={
            <p>
              No listing matched every filter. Switch off a mod or two on the Filters tab and search again.
            </p>
          }
        >
          <Show when={h.priceSummary()}>
            {(p) => (
              <p class="guide-figure">
                <Show when={p().typical} fallback={<>From <b>{p().cheapest}</b></>}>
                  About <b>{p().typical}</b>
                  <span class="guide-figure__aside"> · cheapest {p().cheapest}</span>
                </Show>
              </p>
            )}
          </Show>
          <p>
            That's the typical price of the cheapest few listings, with the cheapest beside it. With only a few
            listings, it's a rough guess.
          </p>
        </Show>
      ),
      tip: (h) =>
        h.resultCount() > 0
          ? <><b>Adjust filters</b> goes back to the item's mods, to search wider or narrower.</>
          : undefined,
    },
    {
      id: "listings",
      title: "The listings",
      anchor: "trade.results",
      skip: (h) => !h.searchDone() || h.resultCount() === 0,
      body: () => (
        <>
          <p>Cheapest first. Here's what's on each one:</p>
          <GuidePoints
            points={[
              {
                anchor: "trade.columns",
                title: "Your stats",
                text: "The stats you searched for, one column each. Click a column's name to sort every listing by it.",
              },
              {
                anchor: "trade.deal",
                title: "Price and Purchase",
                text: "Purchase takes you to the seller's hideout to buy it (you need to be logged in to the trade site).",
              },
              {
                anchor: "trade.star",
                title: "Compare",
                text: "Star a few listings to see them side by side on the Compare tab.",
              },
            ]}
          />
        </>
      ),
      tip: () => (
        <>Click a listing to see all its mods and their tiers. <b>Beaten</b> means another listing is at least as good for no more.</>
      ),
    },
    {
      id: "login",
      title: "Log in to the trade site (optional)",
      anchor: "trade.tab.site",
      placement: "dock",
      goTo: (h) => h.openTradeLogin(),
      skip: (h) => h.tradeAuthed() || h.itemKind() !== "trade",
      body: () => (
        <>
          <p>
            Purchase and live searches need you to be logged in. Click <b>Log in</b> at the top of the trade site
            above and sign in with your Path of Exile account.
          </p>
          <p class="guide-muted">
            Your password goes to pathofexile.com only. Agora never sees it.
          </p>
        </>
      ),
      done: (h) => h.tradeAuthed(),
      success: () => "You're logged in",
      recheck: (h) => h.checkTradeAuth(),
      optional: true,
    },
    {
      id: "around",
      chapter: "around",
      title: "Around Agora",
      anchor: "nav",
      goTo: (h) => h.openView("trade"),
      body: (h) => <AroundAgora host={h} />,
    },
    {
      id: "done",
      title: "You're set",
      celebrate: true,
      goTo: (h) => h.openView("trade"),
      body: (h) => (
        <>
          <Recap host={h} />
          <WhereNext host={h} />
          <p class="guide-muted">Run this guide again from Help → Guides.</p>
        </>
      ),
      nextLabel: "Finish",
    },
  ],
});
