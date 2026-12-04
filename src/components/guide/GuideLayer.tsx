/**
 * The guided-tour overlay (utils/guides.ts). Mounted once, at the end of the
 * app shell. For the current step it:
 * - dims the page around the element it's about (`data-guide="…"`), with a
 *   gold frame on that element; the dimming lets clicks through, so the user
 *   can do what the step asks;
 * - shows the step in a box next to it, or centred when the step has no
 *   element / the element isn't on screen ("Show me" re-opens it);
 * - "dock" steps (the Trade Site tab) are a bar at the bottom of the window
 *   instead, in the page's flow: the trade site is a native webview above the
 *   page that no HTML can cover, so the page shrinks to make room.
 *
 * Motion (Dec 4 2026, so the eye can follow each step): the box, the frame
 * and the dimming's cut-out are ONE element each for the whole guide and
 * glide to their next place; the step's text fades in; the frame pings once
 * when it lands on a new element. All of it is off with reduced motion
 * (base.css).
 *
 * Shine (FrameLight): a highlight on the box's gold frame drifts to a new
 * place at random moments, and now and then a glint twinkles where it
 * arrives. Not tied to steps: the first version swept a light across the box
 * on every step, which the user found obtrusive and predictable over 13 steps.
 *
 * Steps with `done` move on by themselves a moment after it becomes true; what
 * the user achieved (`success`) shows at once and is carried to the top of the
 * next step (guideCarriedSuccess), so the guide doesn't pause on it.
 */

import { Index, Show, createEffect, createSignal, createUniqueId, on, onCleanup } from "solid-js";
import { Portal } from "solid-js/web";
import {
  activeGuide, closeGuide, currentStep, getGuideHost, guideCarriedSuccess, guideDocked, guideTarget, guideTrack,
  guideWantsDock, nextStep, prevStep, setGuideDockShown, showCurrentStep, stepPosition, type GuideStep,
} from "../../utils/guides";
import { CheckIcon } from "./GuideParts";
import medallion from "../../assets/agora/logo-medallion@2x.png";

/** How long the element may take to appear before the box says it isn't on screen */
const MISSING_AFTER_MS = 1200;
/** Pause between "done" and the next step (the success message is carried over) */
const ADVANCE_AFTER_MS = 350;
/** Re-measure the element this often (it moves with scrolling, layout, resizes) */
const MEASURE_EVERY_MS = 200;
/** How often a step's `recheck` runs (the trade site login: one page script, no API calls) */
const RECHECK_EVERY_MS = 4000;
/** Space around the element inside the frame */
const RING_PAD = 4;
/** The glide's length (guides.css --guide-glide); the frame pings after it */
const GLIDE_MS = 420;
/** Narrowest the box may get to fit beside a tall element (the nav) */
const MIN_SIDE_WIDTH = 260;

interface Box { left: number; top: number; width: number; height: number }

function sameRect(a: DOMRect | null, b: DOMRect | null): boolean {
  if (!a || !b) return a === b;
  return a.left === b.left && a.top === b.top && a.width === b.width && a.height === b.height;
}

/** Where the box goes: below the element, else above, right, left; else
 *  narrowed to fit on the right (a tall element at the left edge: the nav);
 *  else the window's bottom-right corner. Centred without an element. */
function placeBox(box: HTMLElement, r: DOMRect | null): void {
  const gap = 12;
  const m = 8;
  const vw = window.innerWidth;
  const vh = window.innerHeight;
  box.style.width = ""; // its CSS width, unless narrowed below
  let w = box.offsetWidth;
  let h = box.offsetHeight;
  const roomRight = r ? vw - (r.right + RING_PAD + gap) - m : 0;
  let left: number;
  let top: number;
  if (!r) {
    left = (vw - w) / 2;
    top = (vh - h) / 2;
  } else if (r.bottom + RING_PAD + gap + h <= vh - m) {
    top = r.bottom + RING_PAD + gap;
    left = r.left + r.width / 2 - w / 2;
  } else if (r.top - RING_PAD - gap - h >= m) {
    top = r.top - RING_PAD - gap - h;
    left = r.left + r.width / 2 - w / 2;
  } else if (r.right + RING_PAD + gap + w <= vw - m) {
    left = r.right + RING_PAD + gap;
    top = r.top + r.height / 2 - h / 2;
  } else if (r.left - RING_PAD - gap - w >= m) {
    left = r.left - RING_PAD - gap - w;
    top = r.top + r.height / 2 - h / 2;
  } else if (roomRight >= MIN_SIDE_WIDTH) {
    box.style.width = `${Math.floor(roomRight)}px`;
    w = box.offsetWidth;
    h = box.offsetHeight;
    left = r.right + RING_PAD + gap;
    top = r.top + r.height / 2 - h / 2;
  } else {
    // A large element (a whole list): the corner, over its lower part
    left = vw - w - m - 8;
    top = vh - h - m - 8;
  }
  left = Math.max(m, Math.min(left, vw - w - m));
  top = Math.max(m, Math.min(top, vh - h - m));
  box.style.left = `${Math.round(left)}px`;
  box.style.top = `${Math.round(top)}px`;
  if (box.style.visibility !== "visible") {
    // First placement: appear in place; glide from the next one on
    box.style.visibility = "visible";
    requestAnimationFrame(() => box.classList.add("guide-pop--placed"));
  }
}

function stepTitle(s: GuideStep): string {
  const h = getGuideHost();
  return typeof s.title === "function" ? (h ? s.title(h) : "") : s.title;
}

/** Chapter, "n of m", close, and the progress track: stays put between steps */
function StepHead() {
  const pos = () => stepPosition();
  const closeLabel = () => currentStep()?.closeLabel ?? "Close guide";
  const chapterTitle = () => guideTrack().find((c) => c.current)?.title || activeGuide()?.guide.title;
  return (
    <>
      <div class="guide-pop__head">
        <span class="guide-pop__progress">
          {chapterTitle()}
          <Show when={pos()}>{(p) => <span class="guide-pop__count"> · {p().n} of {p().of}</span>}</Show>
        </span>
        <button
          type="button"
          class="guide-pop__close"
          onClick={closeGuide}
          aria-label={`${closeLabel()} (resume from Help → Guides)`}
          data-tip={`${closeLabel()}. Help → Guides picks it up again.`}
        >
          <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true">
            <path stroke-linecap="round" d="M6 18L18 6M6 6l12 12" />
          </svg>
        </button>
      </div>
      <ProgressTrack />
    </>
  );
}

/** The step's text and buttons (shared by the box and the docked bar); made
 *  anew for each step, so it fades in */
function StepContent(props: { step: GuideStep; missing: boolean; onHeading: (el: HTMLHeadingElement) => void; ids: { title: string; body: string } }) {
  const host = getGuideHost()!;
  const pos = () => stepPosition();
  const isFirst = () => (pos()?.n ?? 1) === 1;
  const isLast = () => !!pos() && pos()!.n === pos()!.of;
  const achieved = () => !!props.step.done && props.step.done(host);
  const waiting = () => !!props.step.done && !achieved();
  const closeLabel = () => props.step.closeLabel ?? "Close guide";
  // Read once: the message belongs to the moment this step opened
  const carried = guideCarriedSuccess();

  return (
    <div class="guide-pop__content">
      <Show when={carried}>
        <p class="guide-success guide-success--carried" role="status">
          <CheckIcon class="guide-success__icon" />
          <span>{carried}</span>
        </p>
      </Show>
      <Show when={props.step.celebrate || props.step.hero}>
        <div class="guide-pop__medallion" classList={{ "guide-pop__medallion--glow": !!props.step.celebrate }} aria-hidden="true">
          <img src={medallion} alt="" draggable={false} />
        </div>
      </Show>
      <h2 class="guide-pop__title" id={props.ids.title} tabindex="-1" ref={props.onHeading}>
        {stepTitle(props.step)}
      </h2>
      <div class="guide-pop__body" id={props.ids.body}>
        {props.step.body(host)}
      </div>
      <Show when={achieved() && props.step.success}>
        <p class="guide-success" role="status">
          <CheckIcon class="guide-success__icon" />
          <span>{props.step.success!(host)}</span>
        </p>
      </Show>
      <Show when={props.step.tip?.(host)}>
        {(tip) => (
          <div class="guide-tip">
            <span class="guide-tip__label">Tip</span>
            <span class="guide-tip__text">{tip()}</span>
          </div>
        )}
      </Show>
      <Show when={props.missing}>
        <p class="guide-note guide-note--missing">
          This part of Agora isn't on screen right now.{" "}
          <button type="button" class="guide-link" onClick={showCurrentStep}>Show me</button>
        </p>
      </Show>
      <div class="guide-pop__foot">
        <Show when={!isFirst()}>
          <button type="button" class="settings-btn" onClick={prevStep}>Back</button>
        </Show>
        <Show when={isFirst()}>
          <button type="button" class="settings-btn" onClick={closeGuide}>{closeLabel()}</button>
        </Show>
        <span class="guide-pop__spacer" />
        <Show
          when={waiting()}
          fallback={
            <button type="button" class="settings-btn settings-btn--primary guide-btn-next" onClick={nextStep}>
              {props.step.nextLabel ?? (isLast() ? "Finish" : "Next")}
            </button>
          }
        >
          <span class="guide-pop__waiting" role="status">Waiting for you…</span>
          <Show when={props.step.optional}>
            <button type="button" class="settings-btn" onClick={nextStep}>Skip this step</button>
          </Show>
        </Show>
      </div>
    </div>
  );
}

const reducedMotion = () => window.matchMedia("(prefers-reduced-motion: reduce)").matches;
const rand = (a: number, b: number) => a + Math.random() * (b - a);

/**
 * The light on the box's gold frame (guides.css `--guide-angle`, a conic
 * highlight over the gold): every few seconds, at random, it drifts to a new
 * place on the frame (random distance and direction, 1.8–3.2 s), and more
 * often than not a glint twinkles where it arrives. More glints on the last
 * step. Nothing while Agora is hidden or with reduced motion.
 */
function FrameLight() {
  let el: HTMLSpanElement | undefined;
  const [glint, setGlint] = createSignal<{ left: number; top: number; n: number } | null>(null);
  let angle = 135;
  let timer: ReturnType<typeof setTimeout> | undefined;
  let glintTimer: ReturnType<typeof setTimeout> | undefined;

  const drift = () => {
    const box = el?.parentElement;
    const celebrating = !!currentStep()?.celebrate;
    if (box && !document.hidden && !reducedMotion()) {
      const secs = rand(1.8, 3.2);
      angle += rand(70, 200) * (Math.random() < 0.3 ? -1 : 1);
      box.style.setProperty("--guide-drift", `${secs.toFixed(2)}s`);
      box.style.setProperty("--guide-angle", `${angle.toFixed(1)}deg`);
      if (Math.random() < (celebrating ? 0.9 : 0.6)) {
        clearTimeout(glintTimer);
        glintTimer = setTimeout(() => {
          // Where the highlight's ray from the centre meets the frame
          // (0deg = up, clockwise, as in conic-gradient)
          const w = box.offsetWidth;
          const h = box.offsetHeight;
          const a = (angle * Math.PI) / 180;
          const dx = Math.sin(a);
          const dy = -Math.cos(a);
          const t = Math.min(
            Math.abs(dx) > 1e-6 ? w / 2 / Math.abs(dx) : Infinity,
            Math.abs(dy) > 1e-6 ? h / 2 / Math.abs(dy) : Infinity,
          );
          setGlint((g) => ({ left: w / 2 + dx * t, top: h / 2 + dy * t, n: (g?.n ?? 0) + 1 }));
        }, secs * 850);
      }
    }
    timer = setTimeout(drift, celebrating ? rand(2000, 4500) : rand(3500, 9000));
  };
  timer = setTimeout(drift, rand(1200, 2600));
  onCleanup(() => {
    clearTimeout(timer);
    clearTimeout(glintTimer);
  });

  return (
    <span ref={el} class="guide-light" aria-hidden="true">
      <Show when={glint()} keyed>
        {(g) => (
          <span class="guide-glint" style={{ left: `${Math.round(g.left)}px`, top: `${Math.round(g.top)}px` }}>
            <svg viewBox="0 0 24 24">
              <path d="M12 0C12.9 8 16 11.1 24 12C16 12.9 12.9 16 12 24C11.1 16 8 12.9 0 12C8 11.1 11.1 8 12 0Z" />
            </svg>
          </span>
        )}
      </Show>
    </span>
  );
}

/** One segment per step, grouped by chapter: passed steps filled. Indexed, so
 *  the segments stay and their fill animates as the user goes */
function ProgressTrack() {
  return (
    <div class="guide-track" aria-hidden="true">
      <Index each={guideTrack()}>
        {(c) => (
          <div class="guide-track__chapter" classList={{ "guide-track__chapter--current": c().current }} style={{ "flex-grow": c().steps.length }}>
            <Index each={c().steps}>
              {(st) => <span class={`guide-track__seg guide-track__seg--${st()}`} />}
            </Index>
          </div>
        )}
      </Index>
    </div>
  );
}

export function GuideLayer() {
  const ids = { title: createUniqueId(), body: createUniqueId() };
  /** The step's element: the box is placed next to it */
  const [rect, setRect] = createSignal<DOMRect | null>(null);
  /** What the frame and the cut-out show: the spotlight, else the step's element */
  const [target, setTarget] = createSignal<DOMRect | null>(null);
  /** The frame's last place: kept while it's hidden, so it glides from there */
  const [ringBox, setRingBox] = createSignal<Box | null>(null);
  const [missing, setMissing] = createSignal(false);
  /** Bumped to replay the frame's ping when it lands on a new element */
  const [ping, setPing] = createSignal(0);
  let boxRef: HTMLDivElement | undefined;
  let headingRef: HTMLHeadingElement | undefined;
  let scrolledFor: string | null = null;
  /** The step's element hasn't been found since the step opened: the box stays
   *  where it was (no detour through the centre) until it is, or it's missing */
  let searching = false;
  let pingedFor: string | null = null;
  /** Gliding down to become the docked bar: the box stays at the bottom */
  let toDock = false;
  let dockTimer: ReturnType<typeof setTimeout> | undefined;
  onCleanup(() => clearTimeout(dockTimer));
  let pingTimer: ReturnType<typeof setTimeout> | undefined;
  onCleanup(() => clearTimeout(pingTimer));

  /** The first element with this id that's on screen: ids on repeated parts
   *  (a listing's Purchase) match every card, including the Live view's,
   *  which may be hidden earlier in the page */
  const find = (id: string | null | undefined): HTMLElement | null => {
    if (!id) return null;
    const all = document.querySelectorAll<HTMLElement>(`[data-guide="${CSS.escape(id)}"]`);
    for (const el of all) {
      const r = el.getBoundingClientRect();
      if (r.width > 0 || r.height > 0) return el;
    }
    return all[0] ?? null;
  };
  const shown = (el: HTMLElement | null): DOMRect | null => {
    if (!el) return null;
    const r = el.getBoundingClientRect();
    return r.width === 0 && r.height === 0 ? null : r; // 0×0: in a hidden view
  };

  const updateTarget = (t: DOMRect | null, id: string | null) => {
    setTarget((prev) => (sameRect(prev, t) ? prev : t));
    if (!t) return;
    const b = { left: t.left - RING_PAD, top: t.top - RING_PAD, width: t.width + RING_PAD * 2, height: t.height + RING_PAD * 2 };
    setRingBox((prev) =>
      prev && prev.left === b.left && prev.top === b.top && prev.width === b.width && prev.height === b.height ? prev : b);
    // Landed on a new element: ping once the glide is over
    if (id && id !== pingedFor) {
      pingedFor = id;
      clearTimeout(pingTimer);
      pingTimer = setTimeout(() => setPing((n) => n + 1), GLIDE_MS);
    }
  };

  /** Returns true once the step's element (if it has one) was found */
  const measure = (): boolean => {
    const step = currentStep();
    const el = find(step?.anchor);
    // The spotlight (a nav item while its description is pointed at) moves only the frame
    const spot = guideTarget();
    const spotRect = spot && spot !== step?.anchor ? shown(find(spot)) : null;
    let r = shown(el);
    /** The anchor plus whatever of `include` is on screen (a form it opened) */
    const withIncluded = (base: DOMRect): DOMRect => {
      let { left, top, right, bottom } = base;
      for (const id of step?.include ?? []) {
        const x = shown(find(id));
        if (!x) continue;
        left = Math.min(left, x.left);
        top = Math.min(top, x.top);
        right = Math.max(right, x.right);
        bottom = Math.max(bottom, x.bottom);
      }
      return new DOMRect(left, top, right - left, bottom - top);
    };
    if (!step || !step.anchor) {
      searching = false;
      setRect(null);
      updateTarget(spotRect, spotRect ? spot : null);
      return true;
    }
    if (!r) {
      if (!searching) setRect(null);
      updateTarget(spotRect, spotRect ? spot : null);
      return false;
    }
    // Bring it into view once per step (then leave scrolling to the user)
    if (scrolledFor !== step.id) {
      scrolledFor = step.id;
      el!.scrollIntoView({ block: "nearest", inline: "nearest" });
      r = el!.getBoundingClientRect();
    }
    searching = false;
    setMissing(false);
    const area = withIncluded(r!);
    setRect((prev) => (sameRect(prev, area) ? prev : area));
    updateTarget(spotRect ?? area, spotRect ? spot : step.anchor);
    return true;
  };

  // A new step: find its element on the very next frames (a view it opened
  // renders within a frame or two), focus the title
  createEffect(on(() => [activeGuide()?.guide.id, activeGuide()?.index] as const, ([gid]) => {
    setMissing(false);
    scrolledFor = null;
    pingedFor = null;
    if (!gid) {
      setRect(null);
      setTarget(null);
      setRingBox(null);
      return;
    }
    const step = currentStep();
    searching = !!step?.anchor;
    if (!searching) setTarget(null);
    let frame = 0;
    const started = performance.now();
    const look = () => {
      if (measure()) return;
      if (performance.now() - started >= MISSING_AFTER_MS) {
        searching = false;
        setRect(null);
        setTarget(null);
        setMissing(true);
        return;
      }
      frame = requestAnimationFrame(look);
    };
    frame = requestAnimationFrame(() => {
      look();
      headingRef?.focus({ preventScroll: true });
    });
    onCleanup(() => cancelAnimationFrame(frame));
  }));

  // Follow the element while a guide is open
  createEffect(() => {
    if (!activeGuide()) return;
    const timer = setInterval(measure, MEASURE_EVERY_MS);
    const now = () => measure();
    window.addEventListener("resize", now);
    window.addEventListener("scroll", now, true);
    onCleanup(() => {
      clearInterval(timer);
      window.removeEventListener("resize", now);
      window.removeEventListener("scroll", now, true);
    });
  });

  // The spotlight moved (no step change): measure now, not at the next tick
  createEffect(on(guideTarget, () => measure(), { defer: true }));

  // Steps that wait for the user: move on a moment after it's done
  createEffect(() => {
    const step = currentStep();
    const host = getGuideHost();
    if (!step?.done || !host || !step.done(host)) return;
    const id = step.id;
    const t = setTimeout(() => { if (currentStep()?.id === id) nextStep(); }, ADVANCE_AFTER_MS);
    onCleanup(() => clearTimeout(t));
  });

  // Steps that ask the app for state it only learns by asking
  createEffect(() => {
    const step = currentStep();
    const host = getGuideHost();
    if (!step?.recheck || !host) return;
    const recheck = step.recheck;
    const timer = setInterval(() => recheck(host), RECHECK_EVERY_MS);
    onCleanup(() => clearInterval(timer));
  });

  /** Bottom centre, where the docked bar will be */
  const placeAtBottom = (box: HTMLElement) => {
    box.style.left = `${Math.round((window.innerWidth - box.offsetWidth) / 2)}px`;
    box.style.top = `${Math.round(window.innerHeight - box.offsetHeight - 8)}px`;
  };

  // A step that wants the docked bar: the box glides down first, then becomes
  // the bar (and the trade site shows). Straight to the bar when no box is up
  // yet (a guide resumed on a docked step); back to the box at once.
  createEffect(on(guideWantsDock, (want) => {
    clearTimeout(dockTimer);
    if (!want) {
      toDock = false;
      setGuideDockShown(false);
      return;
    }
    const box = boxRef;
    if (!box || box.style.visibility !== "visible" || guideDocked()) {
      setGuideDockShown(true);
      return;
    }
    toDock = true;
    placeAtBottom(box);
    dockTimer = setTimeout(() => {
      toDock = false;
      setGuideDockShown(true);
    }, GLIDE_MS + 80);
  }));
  onCleanup(() => setGuideDockShown(false));

  // Place the box whenever the element moves or the box changes size
  createEffect(() => {
    rect();
    const step = currentStep();
    if (!step || guideDocked() || !boxRef) return;
    const box = boxRef;
    const place = () => (toDock ? placeAtBottom(box) : placeBox(box, rect()));
    place();
    const again = place;
    const ro = new ResizeObserver(again);
    ro.observe(box);
    // The window resized: a centred box (no element) has nothing else to follow
    window.addEventListener("resize", again);
    onCleanup(() => {
      ro.disconnect();
      window.removeEventListener("resize", again);
    });
  });

  const ringVisible = () => !!target();
  const noDim = () => !!currentStep()?.noDim;
  const px = (n: number) => `${Math.round(n)}px`;

  return (
    <Show when={activeGuide() && getGuideHost()}>
      <Portal>
        {/* The dimming: one cut-out that glides with the frame */}
        <svg class="guide-backdrop" classList={{ "guide-backdrop--off": guideDocked() || noDim() }} aria-hidden="true">
          <defs>
            <mask id="guide-backdrop-mask">
              <rect width="100%" height="100%" fill="white" />
              <Show when={ringBox()}>
                {(g) => (
                  <rect
                    class="guide-backdrop__hole"
                    classList={{ "guide-backdrop__hole--off": !ringVisible() }}
                    rx="6"
                    fill="black"
                    style={{ x: px(g().left), y: px(g().top), width: px(g().width), height: px(g().height) }}
                  />
                )}
              </Show>
            </mask>
          </defs>
          <rect width="100%" height="100%" class="guide-backdrop__dim" mask="url(#guide-backdrop-mask)" />
        </svg>
        {/* The frame: also for docked steps (the tab bar is page HTML) */}
        <Show when={ringBox()}>
          {(g) => (
            <div
              class="guide-ring"
              classList={{ "guide-ring--off": !ringVisible() }}
              aria-hidden="true"
              style={{ left: px(g().left), top: px(g().top), width: px(g().width), height: px(g().height) }}
            >
              <Show when={ping()} keyed>
                {(n) => <span class="guide-ring__ping" data-n={n} />}
              </Show>
            </div>
          )}
        </Show>
        {/* The box: one element for the whole guide, so it glides between steps */}
        <Show when={!guideDocked()}>
          <div
            ref={boxRef}
            class="guide-pop"
            classList={{ "guide-pop--center": !rect(), "guide-pop--celebrate": !!currentStep()?.celebrate }}
            role="dialog"
            aria-modal="false"
            aria-labelledby={ids.title}
            aria-describedby={ids.body}
          >
            <FrameLight />
            <div class="guide-pop__scroll">
              <StepHead />
              <Show when={currentStep()} keyed>
                {(step) => <StepContent step={step} missing={missing()} ids={ids} onHeading={(el) => (headingRef = el)} />}
              </Show>
            </div>
          </div>
        </Show>
      </Portal>
      {/* Docked: in the page's flow, so the page (and the webview) shrink */}
      <Show when={guideDocked()}>
        <div class="guide-dock" role="dialog" aria-modal="false" aria-labelledby={ids.title} aria-describedby={ids.body}>
          <StepHead />
          <Show when={currentStep()} keyed>
            {(step) => <StepContent step={step} missing={missing()} ids={ids} onHeading={(el) => (headingRef = el)} />}
          </Show>
        </div>
      </Show>
    </Show>
  );
}
