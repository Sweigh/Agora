/**
 * HelpView - Help → report a problem (Dec 4 2026).
 *
 * Reports go to GitHub issues on the PUBLIC releases repo, through the user's
 * browser: Agora opens the new-issue page with its version and setup filled
 * in (backend `open_issue_page`), and the user describes the problem and
 * submits it. Nothing is sent from Agora itself. Logs are attached by hand on
 * purpose: they can contain item text, sellers' account names and the league.
 * See services/support_service.rs.
 */

import { createResource, createSignal, For, Show } from "solid-js";
import { invoke } from "@tauri-apps/api/core";
import { SettingRow, SettingsGroup } from "../settings/SettingHelp";

interface SupportInfo {
  app_version: string;
  os: string;
  webview: string;
  debug_build: boolean;
}

interface HelpViewProps {
  isPoe2: boolean;
  league: string;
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
  const [status, setStatus] = createSignal<{ text: string; error?: boolean } | null>(null);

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

  /** Everything but version and game: the form's "Your setup" box */
  const environment = () => facts().filter(([k]) => k !== "Agora" && k !== "Game").map(([k, v]) => `${k}: ${v}`).join("\n");

  const openPage = async (kind: "bug" | "feature" | "list") => {
    setStatus(null);
    try {
      const fields = kind === "list" ? {} : { version: version(), game: game(), environment: environment() };
      await invoke("open_issue_page", { kind, fields });
      if (kind !== "list") setStatus({ text: "Opened in your browser. Describe the problem there and press Submit new issue." });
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
            title="Report a Problem"
            tip={[
              { text: "Opens GitHub in your browser with a report form. Agora fills in its version and your setup (listed below); you describe what happened and press Submit. Nothing is sent from Agora itself." },
              { title: "Good to know", items: [
                "You need a free GitHub account.",
                "Reports are public. Never include your POESESSID.",
                "For a problem with an item, paste its text (Ctrl+Alt+C in game) into the report.",
              ] },
            ]}
          >
            <SettingRow label="Report a Bug" tip="Something doesn't work, shows the wrong thing or finds the wrong listings.">
              <button type="button" class="settings-btn settings-btn--primary" onClick={() => openPage("bug")}>Report a bug…</button>
            </SettingRow>
            <SettingRow label="Suggest a Feature" tip="An idea for something Agora could do, or do better.">
              <button type="button" class="settings-btn" onClick={() => openPage("feature")}>Suggest a feature…</button>
            </SettingRow>
            <SettingRow label="Existing Reports" tip="See what has already been reported, and add to a report instead of opening a new one.">
              <button type="button" class="settings-btn" onClick={() => openPage("list")}>See open reports</button>
            </SettingRow>
          </SettingsGroup>

          <SettingsGroup
            title="Included in a Report"
            tip={[{ text: "Filled into the report form for you, so you can check it before submitting. No account names, items or searches." }]}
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
              { text: "If asked, attach a log by dragging the file into the report on GitHub." },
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
