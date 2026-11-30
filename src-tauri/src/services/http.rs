// Shared HTTP client for every outbound request (trade API, stash, poe.ninja,
// trade data endpoints, RePoE).
//
// Before this existed, services built `reqwest::Client::new()` ad hoc with no
// timeout, so a stalled connection could hang startup forever. One client also
// means one connection pool and one identifying User-Agent (GGG asks API
// clients to identify themselves).
//
// The client has NO default auth headers and no cookie store: per-request
// credentials (e.g. the stash POESESSID cookie) must be set on the request.

use once_cell::sync::Lazy;
use std::time::Duration;

/// Identifying User-Agent for all outbound requests. Must not contain any
/// personal information (names, emails, account names, usernames in URLs).
pub const USER_AGENT: &str = concat!(
    "Agora/",
    env!("CARGO_PKG_VERSION"),
    " (Path of Exile price checker)"
);

/// Total request timeout (connect + headers + body). Individual requests that
/// legitimately take longer (large downloads) can override it with
/// `RequestBuilder::timeout`.
pub const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);

/// TCP/TLS connect timeout.
pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

static CLIENT: Lazy<reqwest::Client> = Lazy::new(|| {
    reqwest::Client::builder()
        .user_agent(USER_AGENT)
        .timeout(REQUEST_TIMEOUT)
        .connect_timeout(CONNECT_TIMEOUT)
        .pool_max_idle_per_host(4)
        .build()
        .unwrap_or_else(|e| {
            // Builder failure means TLS backend init failed; Client::new() would
            // fail the same way, but never panic at startup over it.
            eprintln!("[Http] Failed to build shared HTTP client: {} — using defaults", e);
            reqwest::Client::new()
        })
});

/// The process-wide HTTP client.
pub fn client() -> &'static reqwest::Client {
    &CLIENT
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn user_agent_is_generic() {
        assert!(USER_AGENT.starts_with("Agora/"));
        assert!(USER_AGENT.contains("Path of Exile price checker"));
        // No contact info / personal identifiers
        assert!(!USER_AGENT.contains('@'));
        assert!(!USER_AGENT.contains("github"));
    }

    #[test]
    fn client_builds() {
        let _ = client();
    }
}
