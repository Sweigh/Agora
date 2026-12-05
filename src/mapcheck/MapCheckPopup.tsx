/**
 * Quick map check popup (Ctrl+Shift+X): the mods of the map / waystone / tablet
 * under the cursor, beside the cursor, in its own small window. Click a line to
 * mark it (waystones / maps: Good → Warning → Dangerous → none; tablets: wanted).
 * Ctrl+X still opens Agora's Mods view; "Open in Agora" does the same from here.
 *
 * Speed matters (users go through a stash tab item after item): the backend
 * sends one `map-check` event with everything needed, this page renders, measures
 * itself synchronously and calls `map_check_show` once, which places and shows
 * the window (src-tauri/src/map_popup.rs). Nothing here waits on a timer.
 */

import { For, Show, createMemo, createSignal, batch, onCleanup, onMount } from "solid-js";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { ItemData, ItemModifier, TabletModEntry, TabletModList } from "../types";
import { matchTabletLine } from "../utils/tabletMods";
import { isThemeId, applyThemeById, DEFAULT_THEME } from "../themes";

/** What the backend sends for each check (map_popup.rs `MapCheckPayload`) */
interface MapCheckPayload {
  seq: number;
  is_poe2: boolean;
  item: ItemData | null;
  /** Saved mark of each `item.all_mods` line: 0 none, 1 Good, 2 Warning, 3 Dangerous (not for tablets) */
  tiers: number[];
  note: string | null;
  theme: string | null;
  /** Percent */
  text_scale: number;
  marks_rev: number;
}

/** A short note ("Not a map, waystone or tablet") hides itself after this long */
const NOTE_MS = 1500;

const TIER_NAMES = ["", "Good", "Warning", "Dangerous"];
const TIER_ICONS = ["", "✓", "!", "✗"];

const lineText = (m: ItemModifier) => m.parsed_text || m.raw_text;

/** Waystone / map lines worth marking: not the augmented property lines (Pack Size …) */
const isMarkableAreaLine = (m: ItemModifier) => !m.affix_flag.augmented && lineText(m).trim().length > 0;
/** Tablet lines worth marking: not the built-in ones ("Adds Abysses to a Map", "10 uses remaining") */
const isTabletModLine = (m: ItemModifier) => !m.affix_flag.implicit && !m.affix_flag.enchant && lineText(m).trim().length > 0;

function rarityClass(item: ItemData): string {
  if (item.flag.unique) return "mc-name--unique";
  if (item.flag.rare) return "mc-name--rare";
  if (item.flag.magic) return "mc-name--magic";
  return "mc-name--normal";
}

export function MapCheckPopup() {
  const [check, setCheck] = createSignal<MapCheckPayload | null>(null);
  const [tiers, setTiers] = createSignal<number[]>([]);
  const [tablets, setTablets] = createSignal<TabletModList | null>(null);
  let tabletsRev = -1;
  let latestSeq = 0;
  let frame: HTMLDivElement | undefined;
  /** Last size sent for the current check (CSS px) */
  let sent = { seq: -1, w: 0, h: 0 };
  let fontsReady = false;
  let themeApplied: string | null = null;

  const item = () => check()?.item ?? null;
  const isTablet = () => !!item()?.flag.tablet;

  /** Waystone / map rows: the line and its index in all_mods */
  const areaRows = createMemo(() => {
    const it = item();
    if (!it || it.flag.tablet) return [];
    return it.all_mods.map((mod, index) => ({ mod, index })).filter(r => isMarkableAreaLine(r.mod));
  });

  /** Tablet rows: the line and the known tablet mods it can be */
  const tabletRows = createMemo(() => {
    const it = item();
    const list = tablets();
    if (!it || !it.flag.tablet) return [];
    return it.all_mods
      .filter(isTabletModLine)
      .map(mod => ({ mod, matches: list ? matchTabletLine(lineText(mod), list.mods, mod.descriptor_name) : [] }));
  });

  /** Waystone verdict: how many lines carry each mark */
  const counts = createMemo(() => {
    const c = [0, 0, 0, 0];
    for (const r of areaRows()) c[tiers()[r.index] ?? 0]++;
    return c;
  });
  const wantedCount = () => tabletRows().filter(r => r.matches.some(m => m.marked)).length;

  /** Size the window to the content and show it (or resize it while shown) */
  const report = (resize: boolean) => {
    const c = check();
    if (!c || !frame) return;
    const rect = frame.getBoundingClientRect();
    const w = Math.ceil(rect.width);
    const h = Math.ceil(rect.height);
    if (resize && sent.seq === c.seq && sent.w === w && sent.h === h) return;
    sent = { seq: c.seq, w, h };
    invoke("map_check_show", {
      seq: c.seq,
      width: w,
      height: h,
      resize,
      autoHideMs: !resize && c.note ? NOTE_MS : null,
    }).catch(e => console.error("map_check_show failed:", e));
  };

  const onCheck = async (p: MapCheckPayload) => {
    latestSeq = Math.max(latestSeq, p.seq);
    // Tablets: the list (with the user's marks) is cached and refetched only
    // when marks or the mod pool changed since
    if (p.item?.flag.tablet && p.marks_rev !== tabletsRev) {
      try {
        const list = await invoke<TabletModList>("get_tablet_mods", { isPoe2: true });
        setTablets(list);
        tabletsRev = p.marks_rev;
      } catch (e) {
        console.error("Failed to load tablet mods:", e);
      }
      if (p.seq !== latestSeq) return; // a newer check arrived meanwhile
    }
    // Fontin must be loaded before measuring, or the size is the fallback font's
    // (once per session; the page is loaded at startup, so usually already done)
    if (!fontsReady) {
      await document.fonts.ready;
      fontsReady = true;
      if (p.seq !== latestSeq) return;
    }
    const theme = p.theme && isThemeId(p.theme) ? p.theme : DEFAULT_THEME;
    if (theme !== themeApplied) {
      applyThemeById(theme);
      themeApplied = theme;
    }
    document.documentElement.style.setProperty("--text-scale", String((p.text_scale || 100) / 100));
    batch(() => {
      setCheck(p);
      setTiers(p.tiers);
    });
    // Solid has updated the DOM synchronously: measure now (no frame wait,
    // which a hidden window's page may not get promptly)
    report(false);
  };

  const cycleTier = (index: number) => {
    const c = check();
    const it = c?.item;
    if (!c || !it) return;
    const current = tiers()[index] ?? 0;
    const next = (current + 1) % 4;
    setTiers(prev => prev.map((t, i) => (i === index ? next : t)));
    invoke("map_check_set_tier", {
      modText: lineText(it.all_mods[index]),
      tier: next,
      isPoe1Map: it.flag.map && !c.is_poe2,
      isPoe2: c.is_poe2,
    }).catch(e => {
      console.error("Failed to save mark:", e);
      if (check() === c) setTiers(prev => prev.map((t, i) => (i === index ? current : t)));
    });
  };

  /** Mark / unmark every known mod the line can be (usually one) */
  const toggleTablet = (matches: TabletModEntry[]) => {
    if (matches.length === 0) return;
    const target = !matches.some(m => m.marked);
    const ids = new Set(matches.filter(m => m.marked !== target).map(m => m.id));
    const setMarks = (value: boolean) => setTablets(prev => prev && {
      ...prev,
      mods: prev.mods.map(m => (ids.has(m.id) ? { ...m, marked: value } : m)),
    });
    setMarks(target);
    for (const m of matches) {
      if (!ids.has(m.id)) continue;
      invoke("map_check_set_tablet_mark", { id: m.id, text: m.text, marked: target })
        .catch(e => {
          console.error("Failed to save tablet mark:", e);
          setMarks(!target);
        });
    }
  };

  const openFull = () => {
    invoke("map_check_open_full").catch(e => console.error("map_check_open_full failed:", e));
  };

  onMount(() => {
    // Warm the fonts up front, so the first check doesn't wait for them
    void document.fonts.load(`13px Fontin`);
    void document.fonts.load(`14px "Fontin SmallCaps"`);

    // A late change of size while shown (a font arriving): resize, keep the place
    const observer = new ResizeObserver(() => report(true));
    if (frame) observer.observe(frame);

    const unlisteners = [
      listen<MapCheckPayload>("map-check", e => void onCheck(e.payload)),
      // Hidden: drop the content first, so the next show can't flash this item
      listen("map-check-clear", () => {
        batch(() => {
          setCheck(null);
          setTiers([]);
        });
      }),
    ];
    onCleanup(() => {
      observer.disconnect();
      for (const u of unlisteners) void u.then(f => f());
    });
  });

  return (
    <div class="mc-frame" ref={frame}>
      <Show when={check()}>
        {(c) => (
          <div class="mc" role="dialog" aria-label="Map check">
            <Show
              when={c().item}
              fallback={<div class="mc-note">{c().note}</div>}
            >
              {(it) => (
                <>
                  <div class="mc-head">
                    <span class={`mc-name ${rarityClass(it())}`}>{it().name || it().type_line}</span>
                    <Show when={it().map_tier}>
                      <span class="mc-maptier">T{it().map_tier}</span>
                    </Show>
                    <span class="mc-verdict">
                      <Show
                        when={!isTablet()}
                        fallback={
                          <Show when={wantedCount() > 0} fallback={<span class="mc-pill mc-pill--none">No wanted mods</span>}>
                            <span class="mc-pill mc-pill--1">&#9733; {wantedCount()} wanted</span>
                          </Show>
                        }
                      >
                        <Show when={counts()[1] + counts()[2] + counts()[3] > 0} fallback={<span class="mc-pill mc-pill--none">No marked mods</span>}>
                          <Show when={counts()[3] > 0}><span class="mc-pill mc-pill--3">{counts()[3]} Dangerous</span></Show>
                          <Show when={counts()[2] > 0}><span class="mc-pill mc-pill--2">{counts()[2]} Warning</span></Show>
                          <Show when={counts()[1] > 0}><span class="mc-pill mc-pill--1">{counts()[1]} Good</span></Show>
                        </Show>
                      </Show>
                    </span>
                  </div>

                  <div class="mc-rows">
                    <Show when={!isTablet()}>
                      <For each={areaRows()} fallback={<div class="mc-empty">No mods</div>}>
                        {(row) => {
                          const tier = () => tiers()[row.index] ?? 0;
                          return (
                            <button
                              type="button"
                              class={`mc-row mc-row--t${tier()}`}
                              onClick={() => cycleTier(row.index)}
                              aria-label={`${lineText(row.mod)}${tier() ? `: ${TIER_NAMES[tier()]}` : ""}. Click to change the mark.`}
                            >
                              <span class={`mc-icon mc-icon--${tier()}`} aria-hidden="true">{TIER_ICONS[tier()]}</span>
                              <span class="mc-text" classList={{ "mc-text--negative": row.mod.is_negative }}>{lineText(row.mod)}</span>
                            </button>
                          );
                        }}
                      </For>
                    </Show>
                    <Show when={isTablet()}>
                      <For each={tabletRows()} fallback={<div class="mc-empty">No mods</div>}>
                        {(row) => {
                          const known = row.matches.length > 0;
                          const wanted = () => row.matches.some(m => m.marked);
                          return (
                            <button
                              type="button"
                              class={`mc-row${wanted() ? " mc-row--t1" : ""}${known ? "" : " mc-row--unknown"}`}
                              disabled={!known}
                              aria-pressed={known ? wanted() : undefined}
                              onClick={() => toggleTablet(row.matches)}
                              title={known ? undefined : "Not in the known tablet mod list"}
                            >
                              <span class="mc-icon mc-icon--1" aria-hidden="true">{wanted() ? "★" : ""}</span>
                              <span class="mc-text">{lineText(row.mod)}</span>
                            </button>
                          );
                        }}
                      </For>
                    </Show>
                  </div>

                  <div class="mc-foot">
                    <span class="mc-hint">
                      {isTablet() ? "Click a mod to mark it wanted" : "Click a mod: Good → Warning → Dangerous"}
                    </span>
                    <button type="button" class="mc-open" onClick={openFull}>Open in Agora</button>
                  </div>
                </>
              )}
            </Show>
          </div>
        )}
      </Show>
    </div>
  );
}
