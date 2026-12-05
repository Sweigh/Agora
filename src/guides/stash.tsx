/**
 * Stash (Path of Exile 1 only, Dec 5 2026): the Stash view
 * (components/views/StashView.tsx `Poe1StashView`). PoE2 has no stash API, so
 * the guide is hidden there (`poe1Only`).
 *
 * - Connect: the trade site login (docked: the trade site is a native view no
 *   box can cover), then the account name (`stashStatus().connected`).
 * - Read your tabs: choose tabs (`chosen`), Scan Once (guide event
 *   `stash.scanned`). Stash requests count against the ACCOUNT's limit: the
 *   user clicks, a step never scans.
 * - What's worth selling: the ranked rows (score, key mods, Find, ✕), Find
 *   (`stash.found`), the toolbar.
 *
 * The view's state comes from utils/stashStatus.ts (set by StashView). Every
 * step's `anchor` must exist as a `data-guide="…"` in src/
 * (scripts/check-guide-anchors.mjs).
 */

import { defineGuide, guideEventCount, guideEventSince, guideProgress, hotkeyText, type GuideHost } from "../utils/guides";
import { Checklist, GuideOutline, GuidePoints, Key } from "../components/guide/GuideParts";
import { stashStatus } from "../utils/stashStatus";
import { WhereNext, plural } from "./shared";

const connected = () => stashStatus().connected;
const hasItems = () => stashStatus().items > 0;

function Recap(props: { host: GuideHost }) {
  const h = props.host;
  const s = () => stashStatus();
  return (
    <Checklist
      entries={[
        {
          done: s().connected,
          label: s().connected ? `Connected as ${s().account}` : "Connect your account",
          detail: s().connected
            ? h.tradeAuthed() ? "Reading with your trade site login" : "Reading with your saved POESESSID"
            : "Stash view: your account name, and the trade site login",
        },
        {
          done: s().items > 0,
          label: s().items > 0 ? `Read ${plural(s().chosen, "tab")}: ${plural(s().items, "item")}` : "Read your tabs",
          detail: s().items > 0 ? undefined : "Choose tabs, then Scan Once",
        },
        {
          done: guideEventCount("stash.found") > 0,
          label: "Found an item in your stash",
          detail: guideEventCount("stash.found") > 0 ? undefined : "Find on a row, then Ctrl+F and Ctrl+V in the game",
        },
      ]}
    />
  );
}

export const stashGuide = defineGuide({
  id: "stash",
  title: "Your stash",
  summary: "Read your stash tabs, see which rares are worth selling, and find them in the game.",
  length: "3 min",
  icon: "🧰",
  poe1Only: true,
  chapters: [
    { id: "connect", title: "Connect", summary: "Let Agora read your stash." },
    { id: "scan", title: "Read your tabs", summary: "Pick the tabs to read: dump tabs work best." },
    { id: "sell", title: "What's worth selling", summary: "The best rares first, and where they are." },
  ],
  steps: [
    {
      id: "intro",
      chapter: "connect",
      hero: true,
      title: "Your stash",
      goTo: (h) => h.openView("stash"),
      body: () => (
        <>
          <p>
            Agora reads the rares in your stash tabs and puts the ones with mods that sell (life, resistances,
            gem levels, attack and cast speed …) first, so a full dump tab takes a minute instead of an evening.
          </p>
          <GuideOutline />
          <p class="guide-muted">
            Agora only reads your stash: it never moves or changes an item. Maps and other non-gear are left out.
          </p>
        </>
      ),
      nextLabel: "Let's start",
      closeLabel: "Not now",
    },
    {
      id: "login",
      title: "Log in to the trade site",
      anchor: "trade.tab.site",
      placement: "dock",
      goTo: (h) => h.openTradeLogin(),
      skip: (h) => h.tradeAuthed() || connected(),
      body: () => (
        <>
          <p>
            Agora reads your stash with your trade site login. Click <b>Log in</b> at the top of the trade site above
            and sign in with your Path of Exile account.
          </p>
          <p class="guide-muted">
            Your password goes to pathofexile.com only. Rather not? Skip this step and paste a POESESSID in the next one.
          </p>
        </>
      ),
      done: (h) => h.tradeAuthed(),
      success: () => "You're logged in",
      recheck: (h) => h.checkTradeAuth(),
      optional: true,
    },
    {
      id: "account",
      title: "Your account name",
      anchor: "stash.connect",
      goTo: (h) => h.openView("stash"),
      skip: () => connected(),
      body: (h) => (
        <>
          <p>
            Type your account name as on your pathofexile.com profile, with its <b>#1234</b>, and click <b>Connect</b>.
          </p>
          <p class="guide-muted">
            {h.tradeAuthed()
              ? "Leave POESESSID empty: Agora uses your trade site login."
              : "Without the trade site login, paste your POESESSID too: the box below says where to find it."}
          </p>
        </>
      ),
      done: () => connected(),
      success: () => `Connected as ${stashStatus().account}`,
      optional: true,
    },
    {
      id: "tabs",
      chapter: "scan",
      title: "Choose your tabs",
      anchor: "stash.tabs",
      goTo: (h) => h.openView("stash"),
      skip: () => !connected(),
      body: () => (
        <>
          <p>
            Click <b>Load Tabs</b>, then click the tabs Agora should read: they light up. Dump tabs and quad tabs full
            of rares are the ones worth it.
          </p>
          <p class="guide-muted">Agora remembers your choice.</p>
        </>
      ),
      done: () => stashStatus().chosen > 0,
      success: () => `${plural(stashStatus().chosen, "tab")} chosen`,
      optional: true,
    },
    {
      id: "scan",
      title: "Read them",
      anchor: "stash.scan",
      goTo: (h) => h.openView("stash"),
      skip: () => !connected() || stashStatus().chosen === 0,
      body: () => (
        <>
          <p>
            Click <b>Scan Once</b>. Agora reads each chosen tab, one after the other.
          </p>
          <p class="guide-muted">
            pathofexile.com limits how often your account can read its stash, so Agora takes its time between tabs.
            <b> Auto Scan</b> reads them again every 5 minutes while Agora runs.
          </p>
        </>
      ),
      done: () => guideEventSince("stash.scanned") > 0,
      success: () => `Read ${plural(stashStatus().items, "item")}`,
      optional: true,
    },
    {
      id: "list",
      chapter: "sell",
      title: "Best first",
      anchor: "stash.list",
      goTo: (h) => h.openView("stash"),
      skip: () => !hasItems(),
      body: () => (
        <>
          <p>Your rares, the most promising first. Each row:</p>
          <GuidePoints
            points={[
              {
                anchor: "stash.score",
                title: "Value score",
                text: "Each mod counts by how well it sells on that kind of item, and by its tier. 3 or more is gold: worth a price check. Point at it to see what counted.",
              },
              {
                anchor: "stash.keymods",
                title: "Key mods",
                text: "The mods that make it worth something. P1 / S1 is the best prefix / suffix tier; \"1 open suffix\" means room to craft.",
              },
              {
                anchor: "stash.hide",
                title: "✕ Not interested",
                text: "Hides it from the list. \"Show N not interested\" brings it back.",
              },
            ]}
          />
        </>
      ),
      tip: () => <>Click a row to see every mod, grouped as prefixes and suffixes, with their tiers and roll ranges.</>,
    },
    {
      id: "find",
      title: "Find it in the game",
      anchor: "stash.find",
      goTo: (h) => h.openView("stash"),
      skip: () => !hasItems(),
      body: () => (
        <p>
          Click <b>Find</b> on an item you'd sell. In the game, open the tab it names, press <Key>Ctrl+F</Key> and paste
          with <Key>Ctrl+V</Key>: the item lights up.
        </p>
      ),
      done: () => guideEventSince("stash.found") > 0,
      success: () => "Copied: Ctrl+F and Ctrl+V in your stash",
      tip: () => (
        <>
          Then hover over it and press <Key>{hotkeyText("quickcheck", "Ctrl+D")}</Key>: Agora searches the trade
          site for its price.
        </>
      ),
      optional: true,
    },
    {
      id: "toolbar",
      title: "Narrow it down",
      anchor: "stash.toolbar",
      goTo: (h) => h.openView("stash"),
      skip: () => !connected(),
      body: () => (
        <GuidePoints
          points={[
            {
              anchor: "stash.kind",
              title: "Equipment or Jewels",
              text: "Jewels have no score: search their mods by a few words instead.",
            },
            { anchor: "stash.slot", title: "Slot", text: "Only rings, only boots …: the slot you're selling for." },
            {
              anchor: "stash.min",
              title: "Min value",
              text: "Hides lower scores (2+ at first). Any shows everything Agora read.",
            },
          ]}
        />
      ),
      tip: () => <>Sort by item level or by tab, or group by tab, to work through one tab at a time.</>,
    },
    {
      id: "done",
      title: "Your stash is sorted",
      celebrate: true,
      goTo: (h) => h.openView("stash"),
      body: (h) => (
        <>
          <Recap host={h} />
          <WhereNext host={h} current="stash" progress={guideProgress()} />
          <p class="guide-muted">Run this guide again from Help → Guides.</p>
        </>
      ),
      nextLabel: "Finish",
    },
  ],
});
