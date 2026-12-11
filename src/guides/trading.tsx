/**
 * Trading (phase 2, Dec 4 2026). Trade view (Filters / Search / Trade Site /
 * Compare, Save, ⚡ Live), the Saved and Live views.
 *
 * - Search like the trade site: an item (a price check or the example), every filter
 *   the trade site has, added stat filters and stat groups, a search.
 * - Decide what to buy: read the listings (columns, detail level, Purchase),
 *   star two listings (starredCount), the Compare tab and
 *   its matrix, the Trade Site tab.
 * - Keep watching: save the search (`trade.saved`), the Saved view, a live
 *   search (`live.started`; logged in, one search), the Live view.
 *
 * Never start a search or a live search from a step: the user clicks (rate
 * limits). Every step's `anchor` must exist as a `data-guide="…"` in src/
 * (scripts/check-guide-anchors.mjs).
 */

import { Show } from "solid-js";
import { defineGuide, guideEventCount, guideEventSince, guideProgress, hotkeyText, type GuideHost } from "../utils/guides";
import { Checklist, GuideOutline, GuidePoints, Key } from "../components/guide/GuideParts";
import { runningLiveCount } from "../utils/liveSearch";
import { FirstCheck, WhereNext, plural } from "./shared";
import { BeatenIcon } from "../components/results/TradeResultRow";

const hasItem = (h: GuideHost) => h.itemKind() === "trade";
const hasResults = (h: GuideHost) => h.searchDone() && h.resultCount() > 0;

function Recap(props: { host: GuideHost }) {
  const h = props.host;
  return (
    <Checklist
      entries={[
        {
          done: h.searchDone(),
          label: h.searchDone() ? `Searched: ${plural(h.resultCount(), "listing")}` : "A search",
          detail: h.searchDone() ? undefined : "The Search tab, after a price check",
        },
        {
          done: h.starredCount() >= 2,
          label: h.starredCount() >= 2 ? `Compared ${h.starredCount()} listings` : "Compare listings",
          detail: h.starredCount() >= 2 ? undefined : "Star two in the results, then the Compare tab",
        },
        {
          done: guideEventCount("trade.saved") > 0 || h.savedCount() > 0,
          label: h.savedCount() > 0 ? `${plural(h.savedCount(), "saved search", "saved searches")}` : "A saved search",
          detail: h.savedCount() > 0 ? "In the Saved view" : "🔖 Save, in the Trade tab bar",
        },
        {
          done: runningLiveCount() > 0 || guideEventCount("live.started") > 0,
          label: runningLiveCount() > 0
            ? `${plural(runningLiveCount(), "live search", "live searches")} running`
            : guideEventCount("live.started") > 0 ? "Started a live search" : "A live search",
          detail: runningLiveCount() > 0 || guideEventCount("live.started") > 0
            ? "New listings arrive in the Live view"
            : "⚡ Live, in the Trade tab bar",
        },
      ]}
    />
  );
}

export const tradingGuide = defineGuide({
  id: "trading",
  title: "Trading",
  summary: "Every filter, reading and comparing listings, the trade site, saving searches and live searches.",
  length: "6 min",
  icon: "⚡",
  chapters: [
    { id: "search", title: "Search like the trade site", summary: "Every filter it has, and stats of your choosing." },
    { id: "decide", title: "Decide what to buy", summary: "Compare listings side by side." },
    { id: "watch", title: "Keep watching", summary: "Saved searches, and new listings the moment they're listed." },
  ],
  steps: [
    {
      id: "intro",
      chapter: "search",
      hero: true,
      title: "Trading",
      goTo: (h) => h.openView("trade"),
      body: () => (
        <>
          <p>Getting Started priced an item. This guide covers the rest of trading in Agora:</p>
          <GuideOutline />
        </>
      ),
      nextLabel: "Let's start",
      closeLabel: "Not now",
    },
    {
      id: "item",
      title: "An item to work with",
      goTo: (h) => h.openView("trade"),
      skip: hasItem,
      body: (h) => <FirstCheck host={h} />,
      done: hasItem,
      success: (h) => (h.isExampleItem() ? `Example item loaded: ${h.itemName()}` : `Agora read your ${h.itemName()}`),
      letHide: true,
      optional: true,
    },
    {
      id: "filters",
      title: "Every filter the trade site has",
      anchor: "trade.filters",
      goTo: (h) => h.openTradeFilters(),
      skip: (h) => !hasItem(h),
      body: () => (
        <>
          <p>
            The same sections as the trade site; each row takes a Min and Max. The filters you use are highlighted, and
            a section opens and ticks itself once one of its filters is set. Sections with nothing set stay muted.
          </p>
          <p class="guide-muted">
            Untick a section to leave it out of the search without losing its values.
          </p>
          <GuidePoints
            points={[
              {
                anchor: "trade.listing",
                title: "Listing",
                text: "Instant Buyout: listings you can buy at once. The others include sellers you whisper.",
              },
              {
                anchor: "trade.showall",
                title: "Show all filters",
                text: "Agora shows the filters that fit this item; this shows every one.",
              },
              {
                anchor: "trade.item-search",
                title: "Search Items",
                text: "Search for a unique or a base by name, instead of this item.",
              },
            ]}
          />
        </>
      ),
      tip: () => <>Click into a number box, and the scroll wheel steps its value.</>,
    },
    {
      id: "stats",
      title: "Stats of your choosing",
      anchor: "trade.add-stats",
      goTo: (h) => h.openTradeFilters(),
      skip: (h) => !hasItem(h),
      body: () => (
        <GuidePoints
          points={[
            {
              anchor: "trade.add-stats",
              title: "Add Stat Filters",
              text: "Type a few words of any stat (\"fire res\", \"spirit\") and add it, with a minimum.",
            },
            {
              anchor: "trade.stat-groups",
              title: "Stat groups",
              text: "Not (exclude), Count (at least N of these), Weighted sum (score stats by how much you value them).",
            },
          ]}
        />
      ),
    },
    {
      id: "search",
      title: "Search",
      anchor: "trade.tab.search",
      skip: (h) => !hasItem(h),
      body: () => (
        <>
          <p>Click <b>Search</b>. Clicking it again later searches again with your changes.</p>
          <p class="guide-muted">Agora paces searches to the trade site's limits, so one may wait a few seconds.</p>
        </>
      ),
      done: (h) => h.searchDone(),
      success: (h) => (h.resultCount() > 0 ? `Found ${plural(h.resultCount(), "listing")}` : "Search done"),
      optional: true,
    },
    {
      id: "read",
      chapter: "decide",
      title: "Read the listings",
      anchor: "trade.results",
      goTo: (h) => h.openTradeTab("results"),
      skip: (h) => !hasResults(h),
      body: () => (
        <>
          <p>The price of the cheapest few is at the top; the listings follow, cheapest first.</p>
          <GuidePoints
            points={[
              {
                anchor: "trade.columns",
                title: "Your stats",
                text: "One column per stat you searched, after the item's DPS or defences. Click a column's name (Detailed: Sort by), or a DPS or defence value, to sort every listing by it; again to reverse.",
              },
              {
                anchor: "trade.density",
                title: "Detail",
                text: "Compact (one line each, like a table), Relaxed, or Detailed (each listing a full card: the item with its sockets and every mod).",
              },
              {
                anchor: "trade.deal",
                title: "Price and Purchase",
                text: "Purchase takes you to the seller's hideout (logged in on the trade site).",
              },
            ]}
          />
        </>
      ),
      tip: () => (
        <>
          Click a listing for the item with its sockets and every mod with its tier and roll range, best first. <b>↻</b>{" "}
          beside it: point at it for the seller, click to check it's still listed. A letter by a value says where it
          came from (F fractured, D desecrated, C crafted).
        </>
      ),
    },
    {
      id: "star",
      title: "Star two listings",
      anchor: "trade.results",
      goTo: (h) => h.openTradeTab("results"),
      skip: (h) => !hasResults(h),
      body: () => (
        <>
          <p>Click the ☆ on two listings you're torn between.</p>
          <GuidePoints points={[{ anchor: "trade.star", title: "☆", text: "Stars a listing for the Compare tab (up to 5)." }]} />
        </>
      ),
      done: (h) => h.starredCount() >= 2,
      success: (h) => `${h.starredCount()} listings starred`,
      tip: () => <>The Compare tab glows while starred listings wait. A new search clears the stars; sorting keeps them.</>,
      optional: true,
    },
    {
      id: "compare-tab",
      title: "Open Compare",
      anchor: "trade.tab.compare",
      skip: (h) => h.starredCount() === 0,
      body: () => <p>Click <b>Compare</b>.</p>,
      done: (h) => h.tradeTab() === "compare",
      optional: true,
    },
    {
      id: "compare",
      title: "Side by side",
      anchor: "compare.panel",
      goTo: (h) => h.openTradeTab("compare"),
      skip: (h) => h.starredCount() === 0,
      body: () => (
        <>
          <p>
            One column per listing: price, every searched stat, defences, open prefix and suffix slots, and the other
            mods lined up. The best value in each row stands out, and a listing that's corrupted, mirrored or
            sanctified says it can't be modified.
          </p>
          <GuidePoints
            points={[
              {
                anchor: "compare.diff",
                title: "Only differences",
                text: "Hides the rows where they're all the same.",
              },
            ]}
          />
        </>
      ),
      tip: () => <><span class="rc-summary__beaten"><BeatenIcon /></span>on a listing: another one is at least as good for no more. Point at it to see which; click it to go there.</>,
    },
    {
      id: "site",
      title: "The trade site, inside Agora",
      anchor: "trade.tab.site",
      // A box would hide the trade site (a native view no HTML can cover):
      // once it's open, the step becomes the bar under it
      placement: (h) => (h.tradeTab() === "browser" ? "dock" : undefined),
      skip: (h) => !hasItem(h),
      body: (h) => (
        <Show
          when={h.tradeTab() === "browser"}
          fallback={
            <>
              <p>
                <b>Trade Site</b> opens this same search on pathofexile.com, inside Agora. Click it to have a look, or
                go on with Next.
              </p>
              <p class="guide-muted">Opening it runs the search once more on the trade site.</p>
            </>
          }
        >
          <p>
            This is the official trade site, with this search: its own layout and filters, whispers, and your trade
            site login. <b>Filters</b> or <b>Search</b> take you back to Agora's side.
          </p>
        </Show>
      ),
    },
    {
      id: "save",
      chapter: "watch",
      title: "Save the search",
      anchor: "trade.save",
      include: ["trade.save-form"],
      goTo: (h) => h.openTradeTab(h.searchDone() ? "results" : "filters"),
      skip: (h) => !hasItem(h),
      body: () => (
        <>
          <p>
            <b>🔖 Save</b> keeps it, with its filters, in a group of your choosing (one per build, for example). It runs
            without the item.
          </p>
          <p class="guide-muted">Give it a name and a group in the form, then click Save there.</p>
        </>
      ),
      done: () => guideEventSince("trade.saved") > 0,
      success: () => "Search saved",
      optional: true,
    },
    {
      id: "saved",
      title: "Your saved searches",
      anchor: "saved.view",
      goTo: (h) => h.openView("searches"),
      body: (h) => (
        <>
          <Show when={h.savedCount() === 0}>
            <p>Your saved searches will be here.</p>
          </Show>
          <GuidePoints
            points={[
              { anchor: "saved.run", title: "Run", text: "Searches it again, now, in the league you're in." },
              { anchor: "saved.row", title: "Groups", text: "Drag a search by its ≡ handle onto a group, or use Move to. Drag a group by its name to reorder." },
              {
                anchor: "saved.import",
                title: "Import",
                text: "Paste a trade site link (from a build guide, a friend) to save that search.",
              },
            ]}
          />
        </>
      ),
    },
    {
      id: "live",
      title: "Watch for new listings",
      anchor: "trade.live",
      goTo: (h) => h.openTradeTab(h.searchDone() ? "results" : "filters"),
      skip: (h) => !hasItem(h),
      body: (h) => (
        <>
          <p>
            <b>⚡ Live</b> watches this search: every new listing appears in the Live view the moment it's listed,
            with a sound. Saved searches have a ⚡ Live button too.
          </p>
          <Show when={!h.tradeAuthed()}>
            <p class="guide-note">Live searches need you to be logged in on the Trade Site tab.</p>
          </Show>
        </>
      ),
      done: () => guideEventSince("live.started") > 0,
      success: () => "Live search started",
      optional: true,
    },
    {
      id: "live-view",
      title: "The Live view",
      anchor: "live.view",
      goTo: (h) => h.openView("live"),
      body: () => (
        <GuidePoints
          points={[
            { anchor: "live.list", title: "Your live searches", text: "Stop, restart or edit each one. The listings below are one search's at a time: click a search to see its own (the others count what arrived meanwhile)." },
            {
              anchor: "live.feed-tools",
              title: "The feed",
              text: "Newest, cheapest or best tiers first; a price cap; a minimum of T1 mods. Sold listings are crossed out.",
            },
            {
              anchor: "live.alerts",
              title: "Alert settings",
              text: "The sound (or your own), its volume, and a desktop notification while Agora is hidden.",
            },
          ]}
        />
      ),
      tip: () => (
        <>
          <Key>{hotkeyText("live", "Ctrl+Alt+L")}</Key> opens the Live view from anywhere, even outside the game.
        </>
      ),
    },
    {
      id: "done",
      title: "You're trading",
      celebrate: true,
      goTo: (h) => h.openView("trade"),
      body: (h) => (
        <>
          <Recap host={h} />
          <WhereNext host={h} current="trading" progress={guideProgress()} />
          <p class="guide-muted">Run this guide again from Help → Guides.</p>
        </>
      ),
      nextLabel: "Finish",
    },
  ],
});
