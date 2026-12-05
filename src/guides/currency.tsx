/**
 * Currency & market (phase 2, Dec 4 2026). Currency view
 * (components/views/CurrencyView.tsx and components/currency/*).
 *
 * - Read the market: the table (category, Signal, a row), picking a currency
 *   (guide event `currency.selected`), its chart and tools.
 * - Keep track: a price alert (`currency.alert-saved`), watchlists and the
 *   flip calculator, "What changed", the Alerts tab.
 * - Your trades: the Portfolio tab.
 *
 * The view's tab is local to CurrencyView: `openCurrency(tab)` asks for it
 * (requestCurrencyTab). Alerts, watchlists and the ledger are read from the
 * market store (utils/market.ts) for the recap.
 *
 * Every step's `anchor` must exist as a `data-guide="…"` in src/
 * (scripts/check-guide-anchors.mjs).
 */

import { defineGuide, guideEventCount, guideEventSince, guideProgress, hotkeyText, type GuideHost } from "../utils/guides";
import { Checklist, GuideOutline, GuidePoints, Key } from "../components/guide/GuideParts";
import { marketData, watchlistsFor } from "../utils/market";
import { WhereNext, plural } from "./shared";

const unit = (h: GuideHost) => (h.isPoe2() ? "exalted orbs and divines" : "chaos and divines");
const picked = (h: GuideHost) => !!h.highlightedCurrency();

function Recap(props: { host: GuideHost }) {
  const h = props.host;
  const alerts = () => marketData().alerts.filter((a) => a.is_poe2 === h.isPoe2()).length;
  const trades = () => marketData().ledger.filter((e) => e.is_poe2 === h.isPoe2()).length;
  const lists = () => watchlistsFor(h.isPoe2()).length;
  return (
    <Checklist
      entries={[
        {
          done: guideEventCount("currency.selected") > 0 || picked(h),
          label: "Looked up a currency",
          detail: h.highlightedCurrency() ?? "Click a row in the Currency view",
        },
        {
          done: alerts() > 0 || guideEventCount("currency.alert-saved") > 0,
          label: alerts() > 0 ? `${plural(alerts(), "price alert")} set` : guideEventCount("currency.alert-saved") > 0 ? "A price alert set" : "A price alert",
          detail: alerts() > 0 ? "Agora tells you, even while it's hidden" : "🔔 Set alert, under a currency's name",
        },
        {
          done: lists() > 0,
          label: lists() > 0 ? `${plural(lists(), "watchlist")}` : "A watchlist",
          detail: lists() > 0 ? undefined : "☆ Watchlist, under a currency's name",
        },
        {
          done: trades() > 0,
          label: trades() > 0 ? `${plural(trades(), "trade")} in your portfolio` : "Your portfolio",
          detail: trades() > 0 ? undefined : "Portfolio tab → Log a trade",
        },
      ]}
    />
  );
}

export const currencyGuide = defineGuide({
  id: "currency",
  title: "Currency & market",
  summary: "Read currency prices and signals, set price alerts, and track your trades.",
  length: "4 min",
  icon: "💰",
  chapters: [
    { id: "read", title: "Read the market", summary: "Prices, what's cheap right now, and a currency's chart." },
    { id: "track", title: "Keep track", summary: "Alerts, watchlists and what changed since last time." },
    { id: "trades", title: "Your trades", summary: "What you bought and sold, and your profit." },
  ],
  steps: [
    {
      id: "intro",
      chapter: "read",
      hero: true,
      title: "Currency & market",
      goTo: (h) => h.openCurrency("prices"),
      body: (h) => (
        <>
          <p>
            Every currency, fragment, essence, divination card and more that poe.ninja prices, in {unit(h)},
            refreshed through the day.
          </p>
          <GuideOutline />
        </>
      ),
      nextLabel: "Let's start",
      closeLabel: "Not now",
    },
    {
      id: "table",
      title: "The price table",
      anchor: "currency.table",
      goTo: (h) => h.openCurrency("prices"),
      body: () => (
        <GuidePoints
          points={[
            {
              anchor: "currency.category",
              title: "Category",
              text: "Essences, fragments, omens … or All. The search box beside it finds one by name.",
            },
            {
              anchor: "currency.signal",
              title: "Signal",
              text: "Its price against its own 7-day median: green is cheaper than usual, amber dearer. Muted ones trade too little to trust.",
            },
            { anchor: "currency.row", title: "A row", text: "Its prices, its 24-hour and 7-day change, and how much trades." },
          ]}
        />
      ),
      tip: () => (
        <>
          A price check (<Key>{hotkeyText("quickcheck", "Ctrl+D")}</Key>) on a currency in the game opens it here, among
          its category, with the value of the whole stack.
        </>
      ),
    },
    {
      id: "pick",
      title: "Pick a currency",
      anchor: "currency.table",
      goTo: (h) => h.openCurrency("prices"),
      body: () => <p>Click a row to see that currency's chart and tools above the table.</p>,
      done: () => guideEventSince("currency.selected") > 0,
      success: (h) => `${h.highlightedCurrency() ?? "Currency"} selected`,
      optional: true,
    },
    {
      id: "detail",
      title: (h) => h.highlightedCurrency() ?? "Its chart",
      anchor: "currency.detail",
      goTo: (h) => h.openCurrency("prices"),
      skip: (h) => !picked(h),
      body: () => (
        <>
          <p>
            Its price now (and a checked stack's value), its rank in the category, and its history. A checked item's
            description is behind the "i" by its name.
          </p>
          <GuidePoints
            points={[
              {
                anchor: "currency.chart-controls",
                title: "Range and unit",
                text: "From today to the whole league, in the unit you pick. Bars under the line show how much traded.",
              },
              {
                anchor: "currency.tools",
                title: "Flip calculator",
                text: "Buy here, sell there: the profit, and how long the market needs to take that many.",
              },
            ]}
          />
        </>
      ),
    },
    {
      id: "alert",
      chapter: "track",
      title: "Set a price alert",
      anchor: "currency.alert-btn",
      goTo: (h) => h.openCurrency("prices"),
      skip: (h) => !picked(h),
      body: () => (
        <>
          <p>
            Click <b>🔔 Set alert</b>: a price at or below / above a value, a rise or fall within a time, a buy or sell
            signal, or trading volume. Then <b>Save</b>.
          </p>
          <p class="guide-muted">Alerts play a sound, and show a desktop notification while Agora is hidden.</p>
        </>
      ),
      done: () => guideEventSince("currency.alert-saved") > 0,
      success: () => "Alert saved",
      optional: true,
    },
    {
      id: "watch",
      title: "Follow a few closely",
      anchor: "currency.actions",
      include: ["currency.watchlist-menu"],
      goTo: (h) => h.openCurrency("prices"),
      skip: (h) => !picked(h),
      body: () => (
        <GuidePoints
          points={[
            {
              anchor: "currency.watchlist",
              title: "☆ Watchlist",
              text: "Group the currencies you follow; the table can then show just that list.",
            },
          ]}
        />
      ),
      tip: () => <>Right-click any row for the same tools: alert, log a trade, compare, watchlist.</>,
    },
    {
      id: "summary",
      title: "What changed",
      anchor: "currency.summary",
      goTo: (h) => h.openCurrency("prices"),
      body: () => (
        <p>
          The biggest risers and fallers, strong signals, what trades most, and your watched currencies since your
          last visit. Click any line to open it.
        </p>
      ),
      tip: () => <>Prices of rarely traded items jump around; Agora leaves those out of the movers.</>,
    },
    {
      id: "alerts-tab",
      title: "All your alerts",
      anchor: "currency.tab.alerts",
      goTo: (h) => h.openCurrency("prices"),
      body: () => <p>Click <b>Alerts</b>: every alert, and the ones that fired.</p>,
      done: () => guideEventSince("currency.tab.alerts") > 0,
      optional: true,
    },
    {
      id: "alerts",
      title: "Your alerts",
      anchor: "currency.alerts",
      goTo: (h) => h.openCurrency("alerts"),
      body: () => (
        <>
          <p>Switch an alert on or off, snooze it for a while, or edit it. Fired alerts are listed below.</p>
          <p class="guide-muted">Alerts work for both games, whichever one is on screen.</p>
        </>
      ),
    },
    {
      id: "portfolio",
      chapter: "trades",
      title: "Your portfolio",
      anchor: "currency.portfolio",
      goTo: (h) => h.openCurrency("portfolio"),
      body: (h) => (
        <>
          <p>
            Log what you buy and sell (<b>+ Log a trade</b>): Agora shows what you hold, what it's worth now, and your
            profit over the league.
          </p>
          {h.isPoe2() ? null : <p class="guide-muted">Value a stash tab fills it from one of your tabs.</p>}
        </>
      ),
      tip: () => <>Export CSV saves your trades for a spreadsheet.</>,
    },
    {
      id: "done",
      title: "You know the market",
      celebrate: true,
      goTo: (h) => h.openCurrency("prices"),
      body: (h) => (
        <>
          <Recap host={h} />
          <WhereNext host={h} current="currency" progress={guideProgress()} />
          <p class="guide-muted">Run this guide again from Help → Guides.</p>
        </>
      ),
      nextLabel: "Finish",
    },
  ],
});
