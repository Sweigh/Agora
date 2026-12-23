/**
 * HelpView - Help: guided tours, quick answers, report a problem (Dec 4 2026;
 * polish pass the same day).
 *
 * Layout: a main column (Guides, Quick answers, Report a problem) and, in a
 * wide window, a side column (Your setup, Log files); stacked when narrow
 * (container query on .help-page). Messages appear next to what caused them,
 * not at the top of the page.
 *
 * Guides: a card per guide (utils/guides.ts, src/guides) with its icon,
 * summary, length or progress and one main action. Getting Started is marked
 * "Start here" until it's done. A guide only closed on its first step counts
 * as not started.
 *
 * Quick answers: the problems users hit most, each with a button to the fix
 * (through the guide host: Settings sections, the Trade Site tab). Keep every
 * answer true to the app; check them when a feature changes.
 *
 * The report form is sent from inside Agora (`send_report`) to Agora's report
 * relay, a Cloudflare Worker that creates the GitHub issue on Agora's repo
 * (Sweigh/Agora); no GitHub account needed. "Report on GitHub instead" opens
 * GitHub's issue form in the browser with the same text filled in
 * (`open_issue_page`): the fallback when the relay isn't set up or fails, and
 * the way to attach files. Logs are never sent automatically: they can contain
 * item text, sellers' account names and the league.
 * See services/support_service.rs and tools/report-worker/.
 */

import { createResource, createSignal, For, Show, type JSX } from "solid-js";
import { invoke } from "@tauri-apps/api/core";
import { SectionTitle } from "../settings/SettingHelp";
import {
  allGuides, getGuideHost, guideProgress, hotkeyText, loadGuideState, startGuide, stepCount, type Guide,
} from "../../utils/guides";
import "../../guides";

interface SupportInfo {
  app_version: string;
  os: string;
  webview: string;
  debug_build: boolean;
  /** the report relay is configured in this build */
  reports_in_app: boolean;
}

interface ReportResult {
  number: number;
  url: string;
}

type Kind = "bug" | "feature";

interface HelpViewProps {
  isPoe2: boolean;
  league: string;
  /** The last price-checked item (its copied text), offered as an attachment */
  itemText?: string;
  itemName?: string;
}

const MIN_WORDS_CHARS = 5;
const GETTING_STARTED = "getting-started";

/** A message next to the control it's about */
function Note(props: { text: string; error?: boolean }) {
  return (
    <p class={props.error ? "settings-alert help-note" : "help-note help-note--ok"} role={props.error ? "alert" : "status"}>
      {props.text}
    </p>
  );
}

/** One guide's card: icon, summary, progress, its main action */
function GuideCard(props: { guide: Guide; featured: boolean }) {
  const g = props.guide;
  const p = () => guideProgress()[g.id];
  const total = () => stepCount(g);
  /** Index of the saved step (-1: none) */
  const at = () => g.steps.findIndex((s) => s.id === p()?.step);
  const state = (): "done" | "started" | "new" => {
    const pr = p();
    if (pr?.completed) return "done";
    // Closed on the first step ("Not now") isn't progress
    if (pr && at() > 0) return "started";
    return "new";
  };
  /** Steps done so far, counting only those that apply here */
  const doneSteps = () => {
    const h = getGuideHost();
    return g.steps.slice(0, Math.max(0, at())).filter((s) => !(h && s.only && !s.only(h))).length;
  };
  const pct = () => Math.round((doneSteps() / Math.max(1, total())) * 100);

  return (
    <article
      class="help-guide"
      classList={{
        "help-guide--featured": props.featured,
        "help-guide--done": state() === "done",
      }}
      aria-label={g.title}
    >
      <Show when={props.featured}>
        <span class="help-guide__ribbon">Start here</span>
      </Show>
      <div class="help-guide__head">
        <span class="help-guide__icon" aria-hidden="true">{g.icon ?? "📘"}</span>
        <span class="help-guide__title">
          {g.title}
          <Show when={g.tag}>
            <span class="help-tag">{g.tag}</span>
          </Show>
        </span>
        <Show when={state() === "done"}>
          <span class="help-guide__done">✓ Done</span>
        </Show>
      </div>
      <p class="help-guide__summary">{g.summary}</p>
      <div class="help-guide__foot">
        <Show
          when={state() === "started"}
          fallback={<span class="help-guide__meta">{g.length} · {total()} steps</span>}
        >
          <span class="help-guide__meta">
            <span class="help-guide__bar" aria-hidden="true"><span style={{ width: `${pct()}%` }} /></span>
            {doneSteps()} of {total()} done
          </span>
        </Show>
        <span class="help-guide__actions">
          <Show when={state() === "started"}>
            <button type="button" class="help-link" onClick={() => void startGuide(g.id, { restart: true })}>
              Start over
            </button>
          </Show>
          <button
            type="button"
            class="settings-btn"
            classList={{ "settings-btn--primary": state() !== "done" }}
            onClick={() => void startGuide(g.id, { restart: state() !== "started" })}
          >
            {state() === "started" ? "Resume" : state() === "done" ? "Run again" : "Start"}
          </button>
        </span>
      </div>
    </article>
  );
}

interface Answer {
  q: string;
  a: () => JSX.Element;
  action?: { label: string; run: () => void };
}

export function HelpView(props: HelpViewProps) {
  const [info] = createResource(() => invoke<SupportInfo>("get_support_info").catch(() => null));
  const [setup] = createResource(async () => {
    const [scale, transparency, pinned] = await Promise.all([
      invoke<number>("get_text_scale").catch(() => null),
      invoke<number>("get_ui_transparency").catch(() => null),
      invoke<boolean>("get_window_pinned").catch(() => null),
    ]);
    return { scale, transparency, pinned };
  });
  // Guide progress and hotkeys: fresh each time the page opens
  void loadGuideState();

  // Messages, each beside its own section
  const [formStatus, setFormStatus] = createSignal<{ text: string; error?: boolean } | null>(null);
  const [copied, setCopied] = createSignal<"ok" | string | null>(null);
  const [logsError, setLogsError] = createSignal<string | null>(null);

  // The form
  const [kind, setKind] = createSignal<Kind>("bug");
  const [what, setWhat] = createSignal("");
  const [steps, setSteps] = createSignal("");
  const [includeSetup, setIncludeSetup] = createSignal(true);
  const [includeItem, setIncludeItem] = createSignal(false);
  const [sending, setSending] = createSignal(false);
  const [sent, setSent] = createSignal<ReportResult | null>(null);

  const inApp = () => info()?.reports_in_app ?? false;
  const tooShort = () => what().trim().length < MIN_WORDS_CHARS;
  const canSend = () => !sending() && !tooShort();
  const hasItem = () => !!props.itemText?.trim();

  const game = () => (props.isPoe2 ? "Path of Exile 2" : "Path of Exile 1");
  const version = () => {
    const i = info();
    return i ? `${i.app_version}${i.debug_build ? " (development build)" : ""}` : "unknown";
  };

  /** The facts that go into a report, as label / value rows */
  const facts = (): [string, string][] => {
    const i = info();
    const s = setup();
    const rows: [string, string][] = [
      ["Agora", version()],
      ["Windows", i?.os || "unknown"],
      ["WebView2", i?.webview || "unknown"],
      ["Game", game()],
      ["League", props.league || "unknown"],
    ];
    if (s) {
      if (s.scale != null) rows.push(["Text size", `${Math.round(s.scale)}%`]);
      if (s.transparency != null) rows.push(["Transparency", s.transparency > 0 ? `${Math.round(s.transparency)}%` : "Off (solid)"]);
      if (s.pinned != null) rows.push(["Pinned", s.pinned ? "Yes" : "No"]);
    }
    return rows;
  };

  /** Everything but version and game: the report's "Setup" lines */
  const environment = () => facts().filter(([k]) => k !== "Agora" && k !== "Game").map(([k, v]) => `${k}: ${v}`).join("\n");
  const itemForReport = () => (kind() === "bug" && includeItem() && hasItem() ? props.itemText!.trim() : "");

  const send = async () => {
    if (!canSend()) return;
    setFormStatus(null);
    setSending(true);
    try {
      const result = await invoke<ReportResult>("send_report", {
        report: {
          kind: kind(),
          what: what(),
          steps: steps(),
          item: itemForReport(),
          environment: includeSetup() ? environment() : "",
          version: includeSetup() ? version() : "",
          game: includeSetup() ? game() : "",
        },
      });
      setSent(result);
      setWhat("");
      setSteps("");
      setIncludeItem(false);
    } catch (e) {
      setFormStatus({ text: `${e}`, error: true });
    } finally {
      setSending(false);
    }
  };

  /** The same report on GitHub's form, in the browser (text carried over) */
  const openOnGitHub = async () => {
    setFormStatus(null);
    const text = kind() === "bug"
      ? { "what-happened": what(), steps: steps(), item: itemForReport() }
      : { idea: what(), why: steps() };
    const setupFields = includeSetup() ? { version: version(), game: game(), environment: environment() } : {};
    try {
      await invoke("open_issue_page", { kind: kind(), fields: { ...setupFields, ...text } });
      setFormStatus({ text: "Opened in your browser. Check the form there and press Create." });
    } catch (e) {
      setFormStatus({ text: `Couldn't open GitHub: ${e}`, error: true });
    }
  };

  const openPage = async (pageKind: "list" | "issue", number?: number) => {
    setFormStatus(null);
    try {
      await invoke("open_issue_page", { kind: pageKind, fields: number != null ? { number: String(number) } : {} });
    } catch (e) {
      setFormStatus({ text: `Couldn't open GitHub: ${e}`, error: true });
    }
  };

  const copyDiagnostics = async () => {
    try {
      await navigator.clipboard.writeText(facts().map(([k, v]) => `${k}: ${v}`).join("\n"));
      setCopied("ok");
      setTimeout(() => setCopied((c) => (c === "ok" ? null : c)), 2000);
    } catch (e) {
      setCopied(`Couldn't copy: ${e}`);
    }
  };

  const openLogs = async () => {
    setLogsError(null);
    try {
      await invoke("open_logs_folder");
    } catch (e) {
      setLogsError(`${e}`);
    }
  };

  const guides = () => allGuides().filter((g) => (!g.poe2Only || props.isPoe2) && (!g.poe1Only || !props.isPoe2));
  const featured = (g: Guide) => g.id === GETTING_STARTED && !guideProgress()[GETTING_STARTED]?.completed;

  const host = () => getGuideHost();
  const answers = (): Answer[] => [
    {
      q: `${hotkeyText("quickcheck", "Ctrl+D")} or ${hotkeyText("run", "Ctrl+Shift+D")} does nothing`,
      a: () => (
        <>
          Hover over the item in the game first: Agora copies the item under the cursor. If another program uses the
          same keys, Settings → Hotkeys says so; pick other keys there.
        </>
      ),
      action: { label: "Open Hotkeys", run: () => host()?.openSettings("hotkeys") },
    },
    {
      q: "Where are the filters after a quick check?",
      a: () => (
        <>
          {hotkeyText("quickcheck", "Ctrl+D")} searches at once with your default filters. <b>Adjust filters</b>,
          above the results, opens them on the Filters tab to change and search again; or check the item with{" "}
          {hotkeyText("run", "Ctrl+Shift+D")}, which opens the filters first. Settings → Search sets the defaults.
        </>
      ),
      action: { label: "Open Search settings", run: () => host()?.openSettings("search") },
    },
    {
      q: "How do I get fresh listings?",
      a: () => (
        <>
          Check the same item again with {hotkeyText("quickcheck", "Ctrl+D")}: a second check of the item you just
          checked searches again. (Checking other items reuses a search from the last few minutes, to save your search
          limit.) <b>Search again</b> above the results, or clicking the Search tab, does the same. For items that sell
          in seconds, a <b>⚡ Live</b> search shows new listings the moment they're listed.
        </>
      ),
    },
    {
      q: "Why aren't a unique's mods switched on?",
      a: () => (
        <>
          A unique searches by name. Its rolls are filtered when it has 3 or fewer of them; with more, none are, since a
          listing would have to beat yours on every roll and few would be left. Every roll is still a column in the
          results, so you can compare and sort by it. Settings → Search → Uniques can filter every roll, and sets how
          far below your roll a filtered one starts (Roll Tolerance: 10% of the roll's range).
        </>
      ),
      action: { label: "Open Search settings", run: () => host()?.openSettings("search") },
    },
    {
      q: "The map check popup doesn't close",
      a: () => (
        <>
          It stays until you click anywhere outside it, press {hotkeyText("close", "Escape")}, or check another item, so
          you can mark mods in it. {hotkeyText("mapcheck", "Ctrl+Shift+X")} opens the map in Agora's Mods view instead.
        </>
      ),
    },
    {
      q: "Agora hides when I click the game",
      a: () => (
        <>
          That's on purpose, so it stays out of your way; your next price check brings it back. To keep it open, click
          the pin in the title bar, or switch off Hide When You Click the Game in Settings → System.
        </>
      ),
      action: { label: "Open System settings", run: () => host()?.openSettings("system") },
    },
    {
      q: "A search waits, or says rate limited",
      a: () => (
        <>
          The trade site limits how often anyone can search. Agora waits for a free slot rather than risk a long block;
          the API bar at the top left shows how close you are. Now and then the trade site blocks for up to 10 minutes
          on its own; Agora then waits it out and shows the countdown.
        </>
      ),
    },
    {
      q: "Purchase says Log in",
      a: () => (
        <>
          Purchase and live searches use your trade site login. Open the Trade Site tab and log in at the top of the
          page.
        </>
      ),
      action: { label: "Open the Trade Site tab", run: () => host()?.openTradeLogin() },
    },
    {
      q: "The Stash can't read my tabs",
      a: () => (
        <>
          Path of Exile 1: Agora reads your stash with your trade site login (or a POESESSID you pasted), for the
          account name you entered. Log in on the Trade Site tab, and check the account name, with its #1234, under
          Update Session in the Stash view.
        </>
      ),
      action: { label: "Open the Trade Site tab", run: () => host()?.openTradeLogin() },
    },
    {
      q: "Mod tiers are missing",
      a: () => (
        <>
          Agora reads tiers from your game files. Check that your game folder is set in Settings → System; after a
          game patch, the data updates by itself the next time Agora starts.
        </>
      ),
      action: { label: "Open System settings", run: () => host()?.openSettings("system") },
    },
    {
      q: "A \"browser check\" banner appeared",
      a: () => (
        <>
          pathofexile.com sometimes asks for a quick check. Click <b>Open the check</b> in the banner, pass it on the
          trade site, and Agora carries on where you were. Agora searches in its own logged-out view, so you may be
          asked even if you already passed the check in the Trade Site tab.
        </>
      ),
    },
  ];

  return (
    <div class="settings-panel help-view flex flex-col flex-1 h-full overflow-hidden">
      <div class="settings-header help-view__header">
        <h2 class="settings-title">Help</h2>
        <p class="help-view__intro">Learn your way around Agora, fix a problem, or tell us what you'd like.</p>
      </div>

      <div class="settings-content flex-1 overflow-auto">
        <div class="help-page">
          <div class="help-layout">
            <div class="help-layout__main">
              {/* Guides */}
              <section class="help-section" data-guide="help.guides">
                <SectionTitle
                  title="Guides"
                  tip={[
                    { text: "Step-by-step tours that point at each part of Agora and wait while you try it. Leave one any time: it picks up where you left off." },
                  ]}
                />
                <div class="help-guides">
                  <For each={guides()}>{(g) => <GuideCard guide={g} featured={featured(g)} />}</For>
                </div>
              </section>

              {/* Quick answers */}
              <section class="help-section">
                <SectionTitle
                  title="Quick Answers"
                  tip={[{ text: "The questions people ask most. Not here? Report it below." }]}
                />
                <div class="help-faq">
                  <For each={answers()}>
                    {(x) => (
                      <details class="help-faq__item">
                        <summary class="help-faq__q">
                          <svg class="help-faq__chevron" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.8" aria-hidden="true">
                            <path stroke-linecap="round" stroke-linejoin="round" d="M6 4l4 4-4 4" />
                          </svg>
                          {x.q}
                        </summary>
                        <div class="help-faq__a">
                          <p>{x.a()}</p>
                          <Show when={x.action}>
                            {(act) => (
                              <button type="button" class="settings-btn" onClick={() => act().run()}>
                                {act().label}
                              </button>
                            )}
                          </Show>
                        </div>
                      </details>
                    )}
                  </For>
                </div>
              </section>

              {/* Report a problem */}
              <section class="help-section">
                <SectionTitle
                  title="Report a Problem"
                  tip={[
                    { text: "Tell us what went wrong or what you'd like, and press Send. Agora posts it to its public list of reports on GitHub, without your name. No GitHub account needed." },
                    { title: "Good to know", items: [
                      "For a problem with an item, tick \"Include the item\": its copied text helps most.",
                      "\"Report on GitHub instead\" opens the same report in your browser (GitHub account needed), where you can also attach screenshots or logs.",
                    ] },
                  ]}
                />
                <div class="help-card">
                  <Show
                    when={!sent()}
                    fallback={
                      <div class="help-form help-form--sent" role="status">
                        <p class="help-form__thanks">
                          <span class="help-form__thanks-mark" aria-hidden="true">✓</span>
                          Thanks! Your report was sent as <strong>#{sent()!.number}</strong>.
                        </p>
                        <div class="help-form__actions">
                          <button type="button" class="settings-btn" onClick={() => openPage("issue", sent()!.number)}>View it on GitHub</button>
                          <button type="button" class="settings-btn" onClick={() => setSent(null)}>Send another</button>
                        </div>
                      </div>
                    }
                  >
                    <div class="help-form">
                      <div class="help-form__kinds" role="radiogroup" aria-label="Type of report">
                        <For each={[
                          ["bug", "🐞", "Something's wrong", "A bug, a wrong result, a crash"],
                          ["feature", "💡", "I have an idea", "Something new, or a better way"],
                        ] as [Kind, string, string, string][]}>
                          {([k, icon, label, sub]) => (
                            <button
                              type="button"
                              role="radio"
                              aria-checked={kind() === k}
                              class="help-form__kind"
                              classList={{ "help-form__kind--on": kind() === k }}
                              onClick={() => setKind(k)}
                            >
                              <span class="help-form__kind-icon" aria-hidden="true">{icon}</span>
                              <span>
                                <span class="help-form__kind-label">{label}</span>
                                <span class="help-form__kind-sub">{sub}</span>
                              </span>
                            </button>
                          )}
                        </For>
                      </div>

                      <label class="help-form__label" for="help-what">{kind() === "bug" ? "What happened?" : "Your idea"}</label>
                      <textarea
                        id="help-what"
                        class="tf-input help-form__text"
                        rows={4}
                        maxLength={4000}
                        placeholder={kind() === "bug" ? "e.g. A quick price check on a unique shows no stat columns" : "e.g. Show the price trend of a unique"}
                        value={what()}
                        onInput={(e) => setWhat(e.currentTarget.value)}
                      />

                      <label class="help-form__label" for="help-steps">
                        {kind() === "bug" ? "What were you doing?" : "What would it help with?"}{" "}
                        <span class="help-form__muted">(optional)</span>
                      </label>
                      <textarea
                        id="help-steps"
                        class="tf-input help-form__text"
                        rows={3}
                        maxLength={4000}
                        value={steps()}
                        onInput={(e) => setSteps(e.currentTarget.value)}
                      />

                      <div class="help-form__checks">
                        <label class="help-form__check">
                          <input type="checkbox" checked={includeSetup()} onChange={(e) => setIncludeSetup(e.currentTarget.checked)} />
                          <span>Include my setup <span class="help-form__muted">(Agora version, Windows, game, league)</span></span>
                        </label>
                        <Show when={kind() === "bug" && hasItem()}>
                          <label class="help-form__check">
                            <input type="checkbox" checked={includeItem()} onChange={(e) => setIncludeItem(e.currentTarget.checked)} />
                            <span>Include the item I last checked <Show when={props.itemName}><span class="help-form__muted">({props.itemName})</span></Show></span>
                          </label>
                        </Show>
                      </div>

                      <p class="help-form__privacy">
                        <svg class="help-form__lock" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" aria-hidden="true">
                          <rect x="3" y="7" width="10" height="7" rx="1.5" />
                          <path d="M5.5 7V5a2.5 2.5 0 015 0v2" />
                        </svg>
                        Reports are public on GitHub, without your name. Never include your POESESSID.
                      </p>

                      <Show when={formStatus()}>{(s) => <Note text={s().text} error={s().error} />}</Show>

                      <div class="help-form__actions">
                        <Show
                          when={inApp()}
                          fallback={
                            <button type="button" class="settings-btn settings-btn--primary" onClick={openOnGitHub}>Report on GitHub…</button>
                          }
                        >
                          <button
                            type="button"
                            class="settings-btn settings-btn--primary"
                            onClick={send}
                            disabled={!canSend()}
                          >
                            {sending() ? "Sending…" : "Send report"}
                          </button>
                          <Show when={tooShort() && !sending()}>
                            <span class="help-form__hint">Describe it in a few words to send.</span>
                          </Show>
                          <span class="help-form__spacer" />
                          <button type="button" class="help-link" onClick={openOnGitHub}>Report on GitHub instead</button>
                        </Show>
                      </div>
                    </div>
                  </Show>
                  <div class="help-card__foot">
                    <span class="help-form__muted">Already reported?</span>
                    <button type="button" class="help-link" onClick={() => openPage("list")}>See open reports →</button>
                  </div>
                </div>
              </section>
            </div>

            <aside class="help-layout__side">
              {/* Your setup */}
              <section class="help-section">
                <div class="help-section__head">
                  <SectionTitle
                    title="Your Setup"
                    tip={[{ text: "Sent with a report when \"Include my setup\" is ticked. No account names, items or searches." }]}
                  />
                  <button type="button" class="settings-btn help-section__btn" onClick={copyDiagnostics}>
                    {copied() === "ok" ? "Copied ✓" : "Copy"}
                  </button>
                </div>
                <dl class="help-card help-facts">
                  <For each={facts()}>
                    {([label, value]) => (
                      <>
                        <dt>{label}</dt>
                        <dd>{value}</dd>
                      </>
                    )}
                  </For>
                </dl>
                <Show when={copied() && copied() !== "ok"}>
                  <Note text={copied()!} error />
                </Show>
                <p class="help-section__note">Copy pastes these lines into a message or a report made elsewhere.</p>
              </section>

              {/* Logs */}
              <section class="help-section">
                <SectionTitle
                  title="Log Files"
                  tip={[
                    { text: "api_trade_log.txt (searches), purchase_log.txt (Purchase), live_search_log.txt (Live), rate_limit_log.txt (rate limits)." },
                  ]}
                />
                <div class="help-card help-card--padded">
                  <p class="help-section__text">
                    Never sent by themselves. If you're asked for one, use "Report on GitHub instead" and drag the file in.
                  </p>
                  <p class="help-section__note">
                    They can hold item text, sellers' names and your league, never your POESESSID. Reports are public.
                  </p>
                  <button type="button" class="settings-btn" onClick={openLogs}>Open logs folder</button>
                  <Show when={logsError()}>{(e) => <Note text={e()} error />}</Show>
                </div>
              </section>
            </aside>
          </div>
        </div>
      </div>
    </div>
  );
}
