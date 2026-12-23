//! The POESESSID Agora reads pathofexile.com with (live search, stash).
//!
//! Candidates, in order: the Trade Site tab's login (the WebView2 profile's
//! cookie, set when the user signs in there, and kept between starts), then the
//! one saved in Windows Credential Manager (pasted in the Stash view). Either is
//! sent only to pathofexile.com; the webview's is never stored.
//!
//! Every Agora webview except the logged-out search view (`search_view`) shares
//! one WebView2 profile, so the cookie can be read through the main window's webview
//! before the Trade Site tab has been opened this session.

use tauri::{AppHandle, Manager};

use super::config_service;

/// The POESESSID of the Trade Site login, if the user is signed in there
pub fn trade_site_session(app: &AppHandle) -> Option<String> {
    let url: tauri::Url = "https://www.pathofexile.com/".parse().ok()?;
    for label in ["trade-browser", "trade-bridge", "main"] {
        let Some(webview) = app.get_webview(label) else { continue };
        match webview.cookies_for_url(url.clone()) {
            Ok(cookies) => {
                return cookies
                    .into_iter()
                    .find(|c| c.name() == "POESESSID" && !c.value().trim().is_empty())
                    .map(|c| c.value().trim().to_string());
            }
            Err(e) => eprintln!("[PoeSession] cookies of '{}' unreadable: {}", label, e),
        }
    }
    None
}

/// Session candidates: the Trade Site login, then the saved POESESSID (no duplicates)
pub fn candidates(app: &AppHandle) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    if let Some(s) = trade_site_session(app) {
        out.push(s);
    }
    if let Some(s) = config_service::get_poe_session_id() {
        let s = s.trim().to_string();
        if !s.is_empty() && !out.contains(&s) {
            out.push(s);
        }
    }
    out
}
