/**
 * HelpView - Help: guided tours and report a problem (Dec 4 2026).
 *
 * Guides: every guide in src/guides with its progress, Start / Resume
 * (utils/guides.ts).
 *
 * The short form here is sent from inside Agora (`send_report`) to Agora's
 * report relay, a Cloudflare Worker that creates the GitHub issue on the
 * public releases repo; no GitHub account needed. "Report on GitHub instead"
 * opens GitHub's issue form in the browser with the same text filled in
 * (`open_issue_page`): the fallback when the relay isn't set up or fails, and
 * the way to attach files. Logs are never sent automatically: they can
 * contain item text, sellers' account names and the league.
 * See services/support_service.rs and tools/report-worker/.
 */

import { createResource, createSignal, For, Show } from "solid-js";
import { invoke } from "@tauri-apps/api/core";
import { SettingRow, SettingsGroup } from "../settings/SettingHelp";
import { allGuides, guideProgress, loadGuideState, startGuide } from "../../utils/guides";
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
  // Guide progress (Help → Guides): fresh each time the page opens
  void loadGuideState();
  const [status, setStatus] = createSignal<{ text: string; error?: boolean } | null>(null);

  // The form
  const [kind, setKind] = createSignal<Kind>("bug");
  const [what, setWhat] = createSignal("");
  const [steps, setSteps] = createSignal("");
  const [includeSetup, setIncludeSetup] = createSignal(true);
  const [includeItem, setIncludeItem] = createSignal(false);
  const [sending, setSending] = createSignal(false);
  const [sent, setSent] = createSignal<ReportResult | null>(null);

  const inApp = () => info()?.reports_in_app ?? false;
  const canSend = () => !sending() && what().trim().length >= MIN_WORDS_CHARS;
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
    setStatus(null);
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
      setStatus({ text: `${e}`, error: true });
    } finally {
      setSending(false);
    }
  };

  /** The same report on GitHub's form, in the browser (text carried over) */
  const openOnGitHub = async () => {
    setStatus(null);
    const text = kind() === "bug"
      ? { "what-happened": what(), steps: steps(), item: itemForReport() }
      : { idea: what(), why: steps() };
    const setupFields = includeSetup() ? { version: version(), game: game(), environment: environment() } : {};
    try {
      await invoke("open_issue_page", { kind: kind(), fields: { ...setupFields, ...text } });
      setStatus({ text: "Opened in your browser. Check the form there and press Create." });
    } catch (e) {
      setStatus({ text: `Couldn't open GitHub: ${e}`, error: true });
    }
  };

  const openPage = async (pageKind: "list" | "issue", number?: number) => {
    setStatus(null);
    try {
      await invoke("open_issue_page", { kind: pageKind, fields: number != null ? { number: String(number) } : {} });
    } catch (e) {
      setStatus({ text: `Couldn't open GitHub: ${e}`, error: true });
    }
  };

  const copyDiagnostics = async () => {
    try {
      await navigator.clipboard.writeText(facts().map(([k, v]) => `${k}: ${v}`).join("\n"));
      setStatus({ text: "Diagnostics copied. Paste them with your report." });
    } catch (e) {
      setStatus({ text: `Couldn't copy: ${e}`, error: true });
    }
  };

  const openLogs = async () => {
    setStatus(null);
    try {
      await invoke("open_logs_folder");
    } catch (e) {
      setStatus({ text: `${e}`, error: true });
    }
  };

  return (
    <div class="settings-panel help-view flex flex-col flex-1 h-full overflow-hidden">
      <div class="settings-header">
        <h2 class="settings-title">Help</h2>
      </div>

      <div class="settings-content flex-1 overflow-auto">
        <div class="settings-page">
          <Show when={status()}>
            {(s) => (
              <p class={s().error ? "settings-alert" : "help-view__notice"} role={s().error ? "alert" : "status"}>
                {s().text}
              </p>
            )}
          </Show>

          <SettingsGroup
            title="Guides"
            guide="help.guides"
            tip={[
              { text: "Step-by-step tours that point at each part of Agora and wait while you try it. Leave one any time: it picks up where you left off." },
            ]}
          >
            <For each={allGuides().filter((g) => !g.poe2Only || props.isPoe2)}>
              {(g) => {
                const p = () => guideProgress()[g.id];
                const state = () => {
                  const pr = p();
                  if (pr?.completed) return "done";
                  if (pr && pr.step) return "started";
                  return "new";
                };
                const stepNo = () => {
                  const at = g.steps.findIndex((s) => s.id === p()?.step);
                  return at < 0 ? 1 : at + 1;
                };
                return (
                  <SettingRow
                    label={g.title}
                    tip={g.summary}
                    status={
                      <span class="guides-list__meta" classList={{ "guides-list__done": state() === "done" }}>
                        {state() === "done"
                          ? "✓ Done"
                          : state() === "started"
                            ? `Step ${stepNo()} of ${g.steps.length}`
                            : g.length}
                        <Show when={state() === "started"}>
                          <span class="guides-list__bar" aria-hidden="true">
                            <span style={{ width: `${Math.round(((stepNo() - 1) / g.steps.length) * 100)}%` }} />
                          </span>
                        </Show>
                      </span>
                    }
                  >
                    <Show
                      when={state() === "started"}
                      fallback={
                        <button
                          type="button"
                          class="settings-btn"
                          classList={{ "settings-btn--primary": state() === "new" }}
                          onClick={() => void startGuide(g.id, { restart: true })}
                        >
                          {state() === "done" ? "Run again" : "Start"}
                        </button>
                      }
                    >
                      <button type="button" class="settings-btn settings-btn--primary" onClick={() => void startGuide(g.id)}>
                        Resume
                      </button>
                      <button type="button" class="settings-btn" onClick={() => void startGuide(g.id, { restart: true })}>
                        Start over
                      </button>
                    </Show>
                  </SettingRow>
                );
              }}
            </For>
            <p class="guides-list__meta help-view__guides-more">More guides are on the way: trading, currency and maps.</p>
          </SettingsGroup>

          <SettingsGroup
            title="Report a Problem"
            tip={[
              { text: "Tell us what went wrong or what you'd like, and press Send. Agora posts it to its public list of reports on GitHub, without your name. No GitHub account needed." },
              { title: "Good to know", items: [
                "Reports are public. Never include your POESESSID.",
                "For a problem with an item, tick \"Include the item\": its copied text helps most.",
                "\"Report on GitHub instead\" opens the same report in your browser (GitHub account needed), where you can also attach screenshots or logs.",
              ] },
            ]}
          >
            <Show
              when={!sent()}
              fallback={
                <div class="help-form help-form--sent" role="status">
                  <p class="help-form__thanks">Thanks! Your report was sent as <strong>#{sent()!.number}</strong>.</p>
                  <div class="help-form__actions">
                    <button type="button" class="settings-btn" onClick={() => openPage("issue", sent()!.number)}>View it on GitHub</button>
                    <button type="button" class="settings-btn" onClick={() => setSent(null)}>Send another</button>
                  </div>
                </div>
              }
            >
              <div class="help-form">
                <div class="help-form__kind" role="radiogroup" aria-label="Type of report">
                  <For each={[["bug", "Something's wrong"], ["feature", "I have an idea"]] as [Kind, string][]}>
                    {([k, label]) => (
                      <button
                        type="button"
                        role="radio"
                        aria-checked={kind() === k}
                        class={`help-form__kind-btn${kind() === k ? " help-form__kind-btn--on" : ""}`}
                        onClick={() => setKind(k)}
                      >
                        {label}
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
                  placeholder={kind() === "bug" ? "e.g. Ctrl+Shift+D on a unique shows no stat columns" : "e.g. Show the price trend of a unique"}
                  value={what()}
                  onInput={(e) => setWhat(e.currentTarget.value)}
                />

                <label class="help-form__label" for="help-steps">
                  {kind() === "bug" ? "What were you doing? (optional)" : "What would it help with? (optional)"}
                </label>
                <textarea
                  id="help-steps"
                  class="tf-input help-form__text"
                  rows={3}
                  maxLength={4000}
                  value={steps()}
                  onInput={(e) => setSteps(e.currentTarget.value)}
                />

                <label class="help-form__check">
                  <input type="checkbox" checked={includeSetup()} onChange={(e) => setIncludeSetup(e.currentTarget.checked)} />
                  <span>Include my setup <span class="help-form__muted">(listed below)</span></span>
                </label>
                <Show when={kind() === "bug" && hasItem()}>
                  <label class="help-form__check">
                    <input type="checkbox" checked={includeItem()} onChange={(e) => setIncludeItem(e.currentTarget.checked)} />
                    <span>Include the item I last checked <Show when={props.itemName}><span class="help-form__muted">({props.itemName})</span></Show></span>
                  </label>
                </Show>

                <p class="help-form__muted help-form__privacy">
                  Reports are public on GitHub, without your name. Don't include your POESESSID.
                </p>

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
                      title={what().trim().length < MIN_WORDS_CHARS ? "Describe it in a few words first" : undefined}
                    >
                      {sending() ? "Sending…" : "Send report"}
                    </button>
                    <button type="button" class="settings-btn" onClick={openOnGitHub}>Report on GitHub instead</button>
                  </Show>
                </div>
              </div>
            </Show>
            <SettingRow label="Existing Reports" tip="See what has already been reported.">
              <button type="button" class="settings-btn" onClick={() => openPage("list")}>See open reports</button>
            </SettingRow>
          </SettingsGroup>

          <SettingsGroup
            title="Your Setup"
            tip={[{ text: "Sent with a report when \"Include my setup\" is ticked. No account names, items or searches." }]}
          >
            <For each={facts()}>
              {([label, value]) => (
                <SettingRow label={label}>
                  <span class="help-view__value">{value}</span>
                </SettingRow>
              )}
            </For>
            <SettingRow label="Copy Diagnostics" tip="Copies the lines above, for a report made elsewhere (Discord, a message).">
              <button type="button" class="settings-btn" onClick={copyDiagnostics}>Copy</button>
            </SettingRow>
          </SettingsGroup>

          <SettingsGroup
            title="Log Files"
            tip={[
              { text: "Logs are never sent automatically. If asked for one, use \"Report on GitHub instead\" and drag the file into the report." },
              { title: "Read before attaching", items: [
                "Logs can contain item text, sellers' account names and your league.",
                "Your POESESSID is never written to them.",
                "Reports are public: remove anything you don't want to share.",
              ] },
            ]}
          >
            <SettingRow label="Logs Folder" tip="api_trade_log.txt (searches), purchase_log.txt (Purchase), live_search_log.txt (Live), rate_limit_log.txt (rate limits).">
              <button type="button" class="settings-btn" onClick={openLogs}>Open logs folder</button>
            </SettingRow>
          </SettingsGroup>
        </div>
      </div>
    </div>
  );
}
