//! Help → report a problem (Dec 4 2026).
//!
//! Reports go to GitHub issues on the PUBLIC releases repo (the source repo is
//! private). Two ways:
//! - **In Agora** (`send_report`): the Help page's short form is posted to
//!   Agora's report relay, a Cloudflare Worker (`tools/report-worker/`) that
//!   creates the issue through a GitHub App limited to that repo's issues. No
//!   GitHub account needed. The App's key lives only on the Worker: a token
//!   shipped in the app could be extracted and abused (spam, editing issues).
//! - **On GitHub** (`issue_url`): GitHub's new-issue page in the browser, the
//!   issue form pre-filled; the fallback when the relay isn't set up or fails.
//!
//! The issue forms live in the releases repo (`.github/ISSUE_TEMPLATE/`
//! `bug.yml`, `feature.yml`; copies in `tools/release-repo/`). Their field ids
//! must match `FIELDS`: GitHub pre-fills a form field from the query
//! parameter with the same id.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::LazyLock;

/// Agora's report relay (`tools/report-worker/`), e.g.
/// "https://agora-reports.<account>.workers.dev/report". Empty until it is
/// deployed: the Help page then offers only the GitHub form.
pub const REPORT_ENDPOINT: &str = "https://agora-reports.poeagora.workers.dev/report";

/// The source repo's issues (releases and the updater's latest.json live there
/// too; copies up to 0.11.x linked to Sweigh/Agora-releases)
pub const ISSUES_URL: &str = "https://github.com/Sweigh/Agora/issues";

/// Issue-form field ids Agora may pre-fill: the setup (both forms) and the
/// user's own text when they switch from the in-app form to GitHub
/// (bug.yml: what-happened, steps, item; feature.yml: idea, why)
const FIELDS: &[&str] = &["version", "game", "environment", "what-happened", "steps", "item", "idea", "why"];
/// Dropped first, in this order, when the link would be too long
const DROPPABLE: &[&str] = &["item", "steps", "why", "environment"];

/// Longest value per field and longest URL: browsers and GitHub cut long URLs
const MAX_FIELD_CHARS: usize = 1500;
const MAX_URL_CHARS: usize = 6000;

/// Setup facts only the backend knows, for the Help page and the reports
#[derive(Debug, Clone, Serialize)]
pub struct SupportInfo {
    pub app_version: String,
    /// "Windows 11 Pro (build 26300)"
    pub os: String,
    /// WebView2 runtime version ("" if unknown)
    pub webview: String,
    /// A `tauri dev` build, not an installed release
    pub debug_build: bool,
    /// Reports can be sent from inside Agora (the relay is configured)
    pub reports_in_app: bool,
}

pub fn support_info(app_version: String) -> SupportInfo {
    let name = sysinfo::System::long_os_version().unwrap_or_else(|| "Windows".to_string());
    let os = match sysinfo::System::kernel_version() {
        Some(build) if !build.is_empty() => format!("{} (build {})", name, build),
        _ => name,
    };
    SupportInfo {
        app_version,
        os,
        webview: tauri::webview_version().unwrap_or_default(),
        debug_build: cfg!(debug_assertions),
        reports_in_app: !REPORT_ENDPOINT.is_empty(),
    }
}

/// The page to open: "bug" / "feature" = a new issue with that form, fields
/// pre-filled; "list" = the open issues (to check for an existing report);
/// "issue" = one issue (field "number", digits only: a report just sent).
/// Only known kinds and field ids are accepted, so the page can't make Agora
/// open anything but these GitHub pages.
pub fn issue_url(kind: &str, fields: &BTreeMap<String, String>) -> Result<String, String> {
    let template = match kind {
        "bug" => "bug.yml",
        "feature" => "feature.yml",
        "list" => return Ok(ISSUES_URL.to_string()),
        "issue" => {
            let n = fields.get("number").map(String::as_str).unwrap_or("");
            if n.is_empty() || n.len() > 9 || !n.bytes().all(|b| b.is_ascii_digit()) {
                return Err("Not a report number".to_string());
            }
            return Ok(format!("{}/{}", ISSUES_URL, n));
        }
        other => return Err(format!("Unknown report kind: {}", other)),
    };
    if let Some(bad) = fields.keys().find(|k| !FIELDS.contains(&k.as_str())) {
        return Err(format!("Unknown report field: {}", bad));
    }
    // Too long for a link: leave out the least important fields first
    let mut dropped: Vec<&str> = Vec::new();
    loop {
        let mut url = format!("{}/new?template={}", ISSUES_URL, template);
        for (key, value) in fields {
            if dropped.contains(&key.as_str()) {
                continue;
            }
            let value: String = value.chars().take(MAX_FIELD_CHARS).collect();
            if value.trim().is_empty() {
                continue;
            }
            url.push('&');
            url.push_str(key);
            url.push('=');
            url.push_str(&urlencoding::encode(&value));
        }
        if url.len() <= MAX_URL_CHARS {
            return Ok(url);
        }
        match DROPPABLE.iter().find(|f| !dropped.contains(f) && fields.contains_key(**f)) {
            Some(f) => dropped.push(f),
            None => return Err("The report's details are too long for a link".to_string()),
        }
    }
}

// ---------------------------------------------------------------- in-app reports

/// A report from the Help page's form (the relay's request body)
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ReportInput {
    /// "bug" | "feature"
    pub kind: String,
    /// What happened / the idea (required)
    pub what: String,
    #[serde(default)]
    pub steps: String,
    /// The checked item's copied text, only when the user ticked it
    #[serde(default)]
    pub item: String,
    #[serde(default)]
    pub environment: String,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub game: String,
}

/// A report the relay created
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ReportResult {
    pub number: u64,
    pub url: String,
}

static SESSION_ID: LazyLock<regex::Regex> =
    LazyLock::new(|| regex::Regex::new(r"\b[0-9a-fA-F]{32}\b").unwrap());

/// Checked and tidied before sending (the relay checks again): kind, a few
/// words of description, the same length caps as the relay, and nothing that
/// looks like a POESESSID (32 hex characters): reports are public.
pub fn prepare_report(mut r: ReportInput) -> Result<ReportInput, String> {
    if r.kind != "bug" && r.kind != "feature" {
        return Err("Unknown report type".to_string());
    }
    let tidy = |s: &str, max: usize| -> String {
        let s: String = s.trim().chars().take(max).collect();
        SESSION_ID.replace_all(&s, "[removed: looks like a session id]").into_owned()
    };
    r.what = tidy(&r.what, 4000);
    r.steps = tidy(&r.steps, 4000);
    r.item = tidy(&r.item, 6000);
    r.environment = tidy(&r.environment, 1500);
    r.version = tidy(&r.version, 60);
    r.game = tidy(&r.game, 60);
    if r.what.chars().count() < 5 {
        return Err("Please describe the problem in a few words.".to_string());
    }
    Ok(r)
}

/// Send a report to the relay; returns the new issue's number and link.
pub async fn send_report(input: ReportInput) -> Result<ReportResult, String> {
    if REPORT_ENDPOINT.is_empty() {
        return Err("Sending from Agora isn't set up yet. Use \"Report on GitHub instead\".".to_string());
    }
    let report = prepare_report(input)?;
    let res = super::http::client()
        .post(REPORT_ENDPOINT)
        .json(&report)
        .timeout(std::time::Duration::from_secs(20))
        .send()
        .await
        .map_err(|_| "Couldn't reach Agora's report service. Check your connection, or report on GitHub instead.".to_string())?;
    let status = res.status();
    let body = res.text().await.unwrap_or_default();
    if status.is_success() {
        return serde_json::from_str::<ReportResult>(&body)
            .map_err(|_| "The report service gave an unexpected answer.".to_string());
    }
    // The relay explains refusals ({"error": "..."}): too long, too many reports …
    let message = serde_json::from_str::<serde_json::Value>(&body)
        .ok()
        .and_then(|v| v["error"].as_str().map(|s| s.chars().take(300).collect::<String>()));
    Err(message.unwrap_or_else(|| format!("The report couldn't be sent (HTTP {}). Try again later, or report on GitHub instead.", status.as_u16())))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fields(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
    }

    #[test]
    fn issue_links_only_go_to_agoras_issues() {
        let url = issue_url("bug", &fields(&[
            ("version", "0.7.1"),
            ("game", "Path of Exile 2"),
            ("environment", "Windows 11 Pro (build 26300)\nText size 100% & more"),
        ])).unwrap();
        assert_eq!(
            url,
            "https://github.com/Sweigh/Agora/issues/new?template=bug.yml\
             &environment=Windows%2011%20Pro%20%28build%2026300%29%0AText%20size%20100%25%20%26%20more\
             &game=Path%20of%20Exile%202&version=0.7.1"
        );
        assert!(issue_url("feature", &fields(&[])).unwrap().ends_with("template=feature.yml"));
        assert_eq!(issue_url("list", &fields(&[])).unwrap(), ISSUES_URL);
        // Nothing else can be opened through it
        assert!(issue_url("https://example.com", &fields(&[])).is_err());
        assert!(issue_url("bug", &fields(&[("title", "x")])).is_err());
        // Empty fields are left out; long values are cut, not refused
        assert!(!issue_url("bug", &fields(&[("game", "  ")])).unwrap().contains("game="));
        let long = "a".repeat(5000);
        assert!(issue_url("bug", &fields(&[("environment", &long)])).is_ok());
        // A sent report: digits only
        assert_eq!(issue_url("issue", &fields(&[("number", "42")])).unwrap(), format!("{}/42", ISSUES_URL));
        assert!(issue_url("issue", &fields(&[("number", "42/../../x")])).is_err());
        assert!(issue_url("issue", &fields(&[])).is_err());
    }

    #[test]
    fn a_long_report_drops_the_item_before_failing() {
        // Every field at its 1,500 cap encodes past 6,000 characters: the item
        // (then steps) is left out of the GitHub link, the description stays
        let big = "é".repeat(1500);
        let url = issue_url("bug", &fields(&[
            ("what-happened", "Quick check shows nothing"), ("item", &big), ("steps", &big), ("version", "0.7.1"),
        ])).unwrap();
        assert!(url.contains("what-happened=Quick%20check"));
        assert!(!url.contains("&item="));
        assert!(url.len() <= MAX_URL_CHARS);
    }

    #[test]
    fn reports_are_checked_and_session_ids_removed_before_sending() {
        let r = prepare_report(ReportInput {
            kind: "bug".into(),
            what: "  Purchase fails, my id is 0123456789abcdef0123456789abcdef  ".into(),
            item: "x".repeat(7000),
            ..Default::default()
        }).unwrap();
        assert!(r.what.starts_with("Purchase fails") && r.what.contains("[removed: looks like a session id]"));
        assert_eq!(r.item.len(), 6000);
        assert!(prepare_report(ReportInput { kind: "bug".into(), what: "hi".into(), ..Default::default() }).is_err());
        assert!(prepare_report(ReportInput { kind: "spam".into(), what: "hello there".into(), ..Default::default() }).is_err());
    }
}
