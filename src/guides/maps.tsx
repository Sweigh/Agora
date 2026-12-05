/**
 * Maps (phase 2, Dec 4 2026): the endgame's map / waystone mods and, in PoE2,
 * tablets. Mods view (components/views/ModsView.tsx, TabletModsPanel.tsx).
 *
 * - Mark your mods: click a mod to cycle ✓ Good → ! Warning → ✗ Dangerous;
 *   the step waits for a Dangerous mark (guide event `mods.marked.3`, not
 *   any mark: a first click only makes it Good).
 * - Your stash search: the three modes, Copy (`mods.copied`), how to use it
 *   in game.
 * - Check a map: the quick check at the cursor (guide event `mods.quickcheck`,
 *   sent when the popup shows), then the Mods view check (Ctrl+Shift+X).
 * - Tablets (PoE2, once the list has loaded): the section, ★ wanted mods
 *   (`tablets.marked`), their search (`tablets.copied`).
 *
 * Every step's `anchor` must exist as a `data-guide="…"` in src/
 * (scripts/check-guide-anchors.mjs).
 */

import { defineGuide, guideEventCount, guideEventSince, guideProgress, hotkeyText, type GuideHost } from "../utils/guides";
import { Checklist, GuideOutline, GuidePoints, Key } from "../components/guide/GuideParts";
import { WhereNext, plural } from "./shared";

const maps = (h: GuideHost) => (h.isPoe2() ? "waystones" : "maps");
const map = (h: GuideHost) => (h.isPoe2() ? "waystone" : "map");
const noTablets = (h: GuideHost) => !h.isPoe2() || !h.hasTablets();

function marksText(h: GuideHost): string {
  const m = h.areaMarks();
  const parts = [
    m.dangerous ? `${m.dangerous} Dangerous` : "",
    m.warning ? `${m.warning} Warning` : "",
    m.good ? `${m.good} Good` : "",
  ].filter(Boolean);
  return parts.length ? parts.join(", ") : "none yet";
}

/** The mark a click gives, as on the rows */
function Mark(props: { tier: "good" | "warning" | "dangerous" }) {
  const label = { good: "✓ Good", warning: "! Warning", dangerous: "✗ Dangerous" }[props.tier];
  return <span class={`guide-mark guide-mark--${props.tier}`}>{label}</span>;
}

function Recap(props: { host: GuideHost }) {
  const h = props.host;
  const m = () => h.areaMarks();
  return (
    <Checklist
      entries={[
        {
          done: m().dangerous + m().warning + m().good > 0,
          label: <>Marked your {map(h)} mods</>,
          detail: marksText(h),
        },
        {
          done: guideEventCount("mods.copied") > 0,
          label: "Copied your stash search",
          detail: guideEventCount("mods.copied") > 0 ? undefined : "Mods view → Copy, then Ctrl+F and Ctrl+V in your stash",
        },
        {
          done: h.checkedMapKind() !== null || guideEventCount("mods.quickcheck") > 0,
          label: <>Checked a {map(h)}{h.isPoe2() ? " or tablet" : ""}</>,
          detail: h.checkedMapKind() !== null
            ? h.itemName()
            : guideEventCount("mods.quickcheck") > 0
              ? "At the cursor"
              : <>Press <Key>{hotkeyText("mapquickcheck", "Ctrl+X")}</Key> on one in the game</>,
        },
        ...(noTablets(h)
          ? []
          : [{
              done: h.tabletMarks() > 0,
              label: "Picked the tablet mods you want",
              detail: h.tabletMarks() > 0 ? plural(h.tabletMarks(), "mod") + " wanted" : "Mods view → Tablets, click a mod",
            }]),
      ]}
    />
  );
}

export const mapsGuide = defineGuide({
  id: "maps",
  title: "Maps",
  summary: "Endgame: mark the map mods you don't want, copy a stash search that hides those maps, and check one at the cursor.",
  length: "4 min",
  icon: "🗺️",
  tag: "Endgame",
  chapters: [
    { id: "mark", title: "Mark your mods", summary: "The mods you never want to run, and the ones you like." },
    { id: "search", title: "Your stash search", summary: "One search that hides the dangerous ones in your stash." },
    { id: "tablets", title: "Tablets", summary: "Path of Exile 2: the tablet mods worth keeping." },
    { id: "check", title: "Check a map", summary: "What a map you're holding rolled." },
  ],
  steps: [
    {
      id: "intro",
      chapter: "mark",
      hero: true,
      title: (h) => (h.isPoe2() ? "Waystones and tablets" : "Maps"),
      goTo: (h) => h.openMods("waystones"),
      body: (h) => (
        <>
          <p>
            For the endgame. Some {map(h)} mods can end a run; Agora remembers the ones you never want, and builds a
            search that hides those {maps(h)} in your stash.
          </p>
          <GuideOutline />
        </>
      ),
      nextLabel: "Let's start",
      closeLabel: "Not now",
    },
    {
      id: "mark",
      title: "Mark the mods you don't want",
      anchor: "mods.list",
      goTo: (h) => h.openMods("waystones"),
      body: (h) => (
        <>
          <p>
            These are all the mods a {map(h)} can roll. Click a mod to mark it; each click moves it on:
          </p>
          <p class="guide-marks">
            <Mark tier="good" /> <span aria-hidden="true">→</span> <Mark tier="warning" />{" "}
            <span aria-hidden="true">→</span> <Mark tier="dangerous" /> <span aria-hidden="true">→</span>{" "}
            <span class="guide-muted">none</span>
          </p>
          <p>Mark one you never want to run as <b>Dangerous</b>: three clicks.</p>
          <p class="guide-muted">Marked so far: {marksText(h)}.</p>
        </>
      ),
      done: () => guideEventSince("mods.marked.3") > 0,
      success: (h) => `Marked: ${marksText(h)}`,
      tip: () => <>The "i" after a mod says what the stash search does with it, and which other mods read the same.</>,
      optional: true,
    },
    {
      id: "filters",
      title: "Your marks at a glance",
      anchor: "mods.filters",
      goTo: (h) => h.openMods("waystones"),
      body: () => (
        <>
          <p>Show only the mods you marked Good, Warning or Dangerous. Click again to show everything.</p>
          <p class="guide-muted">The search box below the stash search finds a mod by its words.</p>
        </>
      ),
    },
    {
      id: "mode",
      chapter: "search",
      title: "What the search does",
      anchor: "mods.search-mode",
      goTo: (h) => h.openMods("waystones"),
      body: (h) => (
        <>
          <p>Pick what your stash search hides:</p>
          <ul class="guide-list">
            <li><b>Hide Dangerous:</b> {maps(h)} with a Dangerous mod.</li>
            <li><b>Dangerous &amp; Warning:</b> those with either.</li>
            <li><b>…and require Good:</b> also only {maps(h)} with at least one Good mod.</li>
          </ul>
          <p class="guide-muted">The numbers say how many of your marks each one uses.</p>
        </>
      ),
    },
    {
      id: "copy",
      title: "Copy it into your stash",
      anchor: "mods.copy",
      goTo: (h) => h.openMods("waystones"),
      body: (h) => (
        <>
          <p>
            Click <b>Copy</b>. In the game, open your stash, press <Key>Ctrl+F</Key> and paste with <Key>Ctrl+V</Key>:
            the {maps(h)} that are safe to run light up, the rest stay dark.
          </p>
          <p class="guide-muted">Nothing to copy yet? Mark a mod Dangerous first.</p>
        </>
      ),
      done: () => guideEventSince("mods.copied") > 0,
      success: () => "Copied: paste it into your stash's search",
      tip: () => (
        <>
          The game's search takes 250 characters. If your marks don't fit, a red "not filtered" count says which mods
          were left out.
        </>
      ),
      optional: true,
    },
    {
      id: "tablets",
      chapter: "tablets",
      title: "Tablets",
      anchor: "mods.sections",
      goTo: (h) => h.openMods("waystones"),
      only: (h) => h.isPoe2(),
      skip: noTablets,
      body: () => (
        <>
          <p>
            Precursor tablets add a map's upside, and some mods are worth a lot. Click <b>Tablets</b> to see every
            tablet mod.
          </p>
        </>
      ),
      done: () => guideEventSince("mods.section.tablets") > 0,
      optional: true,
    },
    {
      id: "tablet-marks",
      title: "Star the tablet mods you want",
      anchor: "tablets.list",
      goTo: (h) => h.openMods("tablets"),
      only: (h) => h.isPoe2(),
      skip: noTablets,
      body: () => (
        <GuidePoints
          points={[
            { anchor: "tablets.row", title: "A mod", text: "Click it to mark it wanted (★); click again to unmark." },
            {
              anchor: "tablets.filters",
              title: "Show",
              text: "Only your wanted mods, or one tablet type (each type has its own colour).",
            },
          ]}
        />
      ),
      done: () => guideEventSince("tablets.marked") > 0,
      success: (h) => `${plural(h.tabletMarks(), "tablet mod")} wanted`,
      optional: true,
    },
    {
      id: "tablet-copy",
      title: "Find them in your stash",
      anchor: "tablets.copy",
      goTo: (h) => h.openMods("tablets"),
      only: (h) => h.isPoe2(),
      skip: noTablets,
      body: () => (
        <p>
          <b>Copy</b> and paste it into your stash's search: tablets with at least one wanted mod light up. A
          tablet checked with {hotkeyText("mapquickcheck", "Ctrl+X")} shows its wanted mods with a ★.
        </p>
      ),
      done: () => guideEventSince("tablets.copied") > 0,
      success: () => "Copied: paste it into your stash's search",
      optional: true,
    },
    {
      id: "quick",
      chapter: "check",
      title: (h) => `Check a ${map(h)} at the cursor`,
      goTo: (h) => h.openMods("waystones"),
      body: (h) => (
        <>
          <p>
            In the game, hover over a {map(h)}{h.isPoe2() ? " (or a tablet)" : ""} and press{" "}
            <Key>{hotkeyText("mapquickcheck", "Ctrl+X")}</Key>. Its mods appear beside the cursor in the colours of your
            marks, with what it holds at the top: "2 Dangerous", "No marked mods" …
          </p>
          <p>
            Click a mod there to mark it. Click anywhere else, or press <Key>{hotkeyText("close", "Escape")}</Key>, to
            close it.
          </p>
          <p class="guide-muted">Agora stays open while this guide runs: move it aside if it covers your stash.</p>
        </>
      ),
      done: () => guideEventSince("mods.quickcheck") > 0,
      success: () => "Checked at the cursor",
      tip: () => <>Made for going through a stash tab: hover, press, look, next.</>,
      optional: true,
    },
    {
      id: "check",
      title: "The whole picture",
      goTo: (h) => h.openMods("waystones"),
      body: (h) => (
        <>
          <p>
            <Key>{hotkeyText("mapcheck", "Ctrl+Shift+X")}</Key> on a {map(h)}{h.isPoe2() ? " or tablet" : ""} opens it
            here in Agora instead: its mods above the full list, to mark more at once.
          </p>
          <p class="guide-muted">Agora may hide when you click into the game. The check brings it back.</p>
        </>
      ),
      done: (h) => h.itemKind() === "map" && h.checkedMapKind() !== null,
      success: (h) => `Checked: ${h.itemName()}`,
      letHide: true,
      optional: true,
    },
    {
      id: "checked",
      title: (h) => `Your ${map(h)}'s mods`,
      anchor: "mods.checked",
      goTo: (h) => h.openMods("waystones"),
      skip: (h) => h.checkedMapKind() !== "map",
      body: () => (
        <>
          <p>Its mods, in the colours of your marks. Click one to mark it right here; the list below follows.</p>
          <p class="guide-muted">A mod Agora hasn't seen before is added to the list with a "New" badge.</p>
        </>
      ),
    },
    {
      id: "checked-tablet",
      title: "Your tablet's mods",
      anchor: "tablets.checked",
      goTo: (h) => h.openMods("tablets"),
      only: (h) => h.isPoe2(),
      skip: (h) => h.checkedMapKind() !== "tablet",
      body: () => (
        <p>Its mods, the wanted ones with a ★. Click a line to mark it wanted, or to unmark it.</p>
      ),
    },
    {
      id: "done",
      title: (h) => `Your ${maps(h)} are covered`,
      celebrate: true,
      goTo: (h) => h.openMods("waystones"),
      body: (h) => (
        <>
          <Recap host={h} />
          <WhereNext host={h} current="maps" progress={guideProgress()} />
          <p class="guide-muted">Run this guide again from Help → Guides.</p>
        </>
      ),
      nextLabel: "Finish",
    },
  ],
});
