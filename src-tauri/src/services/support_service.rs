//! Help → report a problem (Dec 4 2026).
//!
//! Nothing is sent from Agora. A report opens GitHub's new-issue page in the
//! user's browser, on the PUBLIC releases repo (the source repo is private),
//! with the issue form's fields pre-filled from Agora's setup; the user reads
//! it, describes the problem and submits it themselves. Creating issues
//! through GitHub's API was ruled out: it needs a token, and a token shipped
//! in a public app can be pulled out and abused.
//!
//! The issue forms live in the releases repo (`.github/ISSUE_TEMPLATE/`
//! `bug.yml`, `feature.yml`; copies in `tools/release-repo/`). Their field ids
//! must match `FIELDS`: GitHub pre-fills a form field from the query
//! parameter with the same id.

use serde::Serialize;
use std::collections::BTreeMap;

/// The public releases repo's issues (the updater downloads from the same repo)
pub const ISSUES_URL: &str = "https://github.com/Sweigh/Agora-releases/issues";

/// Issue-form field ids Agora may pre-fill (both templates have them)
const FIELDS: &[&str] = &["version", "game", "environment"];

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
    }
}

/// The page to open: "bug" / "feature" = a new issue with that form, fields
/// pre-filled; "list" = the open issues (to check for an existing report).
/// Only known kinds and field ids are accepted, so the page can't make Agora
/// open anything but these GitHub pages.
pub fn issue_url(kind: &str, fields: &BTreeMap<String, String>) -> Result<String, String> {
    let template = match kind {
        "bug" => "bug.yml",
        "feature" => "feature.yml",
        "list" => return Ok(ISSUES_URL.to_string()),
        other => return Err(format!("Unknown report kind: {}", other)),
    };
    let mut url = format!("{}/new?template={}", ISSUES_URL, template);
    for (key, value) in fields {
        if !FIELDS.contains(&key.as_str()) {
            return Err(format!("Unknown report field: {}", key));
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
    if url.len() > MAX_URL_CHARS {
        return Err("The report's details are too long for a link".to_string());
    }
    Ok(url)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fields(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
    }

    #[test]
    fn issue_links_only_go_to_the_releases_repo() {
        let url = issue_url("bug", &fields(&[
            ("version", "0.7.1"),
            ("game", "Path of Exile 2"),
            ("environment", "Windows 11 Pro (build 26300)\nText size 100% & more"),
        ])).unwrap();
        assert_eq!(
            url,
            "https://github.com/Sweigh/Agora-releases/issues/new?template=bug.yml\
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
    }
}
