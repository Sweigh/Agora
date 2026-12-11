//! Saved trade searches (`%APPDATA%\Agora\SavedSearches.json`).
//!
//! A saved search is stored in GGG's own query format — the `query` object the
//! trade API takes — so it can be run exactly as saved, loaded back into the
//! filter UI, and imported from a trade-site URL (whose query id is the
//! gzipped, base64url-encoded query; see `decode_trade_url`).
//!
//! User data: written atomically; an unparseable file is copied aside
//! (`fs_util::backup_corrupt_file`) before Agora starts with an empty list, and
//! saving is refused if that backup failed, so a save can never destroy it.

use once_cell::sync::Lazy;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::PathBuf;
use std::sync::Mutex;

/// Largest query accepted (the trade site's own limits are far below this).
const MAX_QUERY_BYTES: usize = 256 * 1024;
const MAX_NAME_CHARS: usize = 100;
const MAX_GROUP_CHARS: usize = 60;
const MAX_SEARCHES: usize = 500;
/// Groups kept in the user's order (more than there can be in practice)
const MAX_ORDERED_GROUPS: usize = 200;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SavedSearch {
    #[serde(default)]
    pub id: String,
    pub name: String,
    pub is_poe2: bool,
    /// League the search was saved in (informational; runs use the current league)
    #[serde(default)]
    pub league: String,
    /// Group (e.g. a build name); "" = ungrouped. Missing in files from before groups.
    #[serde(default)]
    pub group: String,
    /// GGG trade query object
    pub query: Value,
    #[serde(default)]
    pub created_at: u64,
    #[serde(default)]
    pub updated_at: u64,
}

#[derive(Default, Serialize, Deserialize)]
struct SavedSearchFile {
    #[serde(default)]
    searches: Vec<SavedSearch>,
    /// The user's order of the groups (dragged in the Saved view). Groups not
    /// listed come after, A–Z; Ungrouped is always last.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    group_order: Vec<String>,
}

struct Store {
    searches: Vec<SavedSearch>,
    group_order: Vec<String>,
    /// false after an unreadable file could not be backed up: refuse saves
    writable: bool,
    loaded: bool,
}

static STORE: Lazy<Mutex<Store>> = Lazy::new(|| Mutex::new(Store { searches: Vec::new(), group_order: Vec::new(), writable: true, loaded: false }));

fn file_path() -> Option<PathBuf> {
    dirs::config_dir().map(|p| p.join("Agora").join("SavedSearches.json"))
}

fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn new_id() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
    format!("{:x}{:04x}", nanos, COUNTER.fetch_add(1, Ordering::Relaxed) & 0xffff)
}

fn ensure_loaded(store: &mut Store) {
    if store.loaded {
        return;
    }
    store.loaded = true;
    let Some(path) = file_path() else { return };
    let Ok(body) = std::fs::read_to_string(&path) else { return }; // no file yet
    match serde_json::from_str::<SavedSearchFile>(body.trim_start_matches('\u{feff}')) {
        Ok(f) => {
            store.searches = f.searches;
            store.group_order = normalize_order(f.group_order);
        }
        Err(e) => {
            eprintln!("[SavedSearches] {:?} is unreadable ({}); starting empty", path, e);
            store.writable = super::fs_util::backup_corrupt_file(&path).is_ok();
        }
    }
}

fn persist(store: &Store) -> Result<(), String> {
    if !store.writable {
        return Err("SavedSearches.json was unreadable and could not be backed up; not overwriting it".into());
    }
    let path = file_path().ok_or("no AppData folder")?;
    let file = SavedSearchFile { searches: store.searches.clone(), group_order: store.group_order.clone() };
    let json = serde_json::to_string_pretty(&file).map_err(|e| e.to_string())?;
    super::fs_util::write_atomic(&path, json.as_bytes()).map_err(|e| format!("Failed to save searches: {}", e))
}

/// Check a search before storing it; returns it normalised.
fn validate(mut s: SavedSearch) -> Result<SavedSearch, String> {
    s.name = s.name.trim().chars().take(MAX_NAME_CHARS).collect();
    if s.name.is_empty() {
        return Err("A saved search needs a name".into());
    }
    if !s.query.is_object() {
        return Err("Not a trade query".into());
    }
    if serde_json::to_vec(&s.query).map(|b| b.len()).unwrap_or(usize::MAX) > MAX_QUERY_BYTES {
        return Err("Search is too large to save".into());
    }
    s.league = s.league.chars().take(100).collect();
    s.group = normalize_group(&s.group);
    Ok(s)
}

pub fn list() -> Vec<SavedSearch> {
    let mut store = STORE.lock().unwrap_or_else(|e| e.into_inner());
    ensure_loaded(&mut store);
    store.searches.clone()
}

/// Create (empty id) or update (existing id) a saved search.
pub fn upsert(search: SavedSearch) -> Result<SavedSearch, String> {
    let mut search = validate(search)?;
    let mut store = STORE.lock().unwrap_or_else(|e| e.into_inner());
    ensure_loaded(&mut store);
    let now = now_secs();
    match store.searches.iter().position(|s| !search.id.is_empty() && s.id == search.id) {
        Some(i) => {
            search.created_at = store.searches[i].created_at;
            search.updated_at = now;
            store.searches[i] = search.clone();
        }
        None => {
            if store.searches.len() >= MAX_SEARCHES {
                return Err(format!("You can save up to {} searches", MAX_SEARCHES));
            }
            search.id = new_id();
            search.created_at = now;
            search.updated_at = now;
            store.searches.push(search.clone());
        }
    }
    persist(&store)?;
    Ok(search)
}

fn normalize_group(g: &str) -> String {
    g.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(MAX_GROUP_CHARS).collect()
}

/// Rename a group (all its searches move); `to` = "" ungroups them.
/// Groups compare case-insensitively, so renaming onto an existing group merges.
pub fn rename_group(from: &str, to: &str) -> Result<(), String> {
    let from = normalize_group(from);
    let to = normalize_group(to);
    if from.is_empty() {
        return Err("Ungrouped searches have no group to rename".into());
    }
    let mut store = STORE.lock().unwrap_or_else(|e| e.into_inner());
    ensure_loaded(&mut store);
    // Merge into an existing group's spelling ("lightning spear" → "Lightning Spear")
    let target = store
        .searches
        .iter()
        .map(|s| s.group.clone())
        .find(|g| !to.is_empty() && g.eq_ignore_ascii_case(&to) && !g.eq_ignore_ascii_case(&from))
        .unwrap_or(to);
    let now = now_secs();
    let mut changed = rename_in_order(&mut store.group_order, &from, &target);
    for s in store.searches.iter_mut().filter(|s| s.group.eq_ignore_ascii_case(&from)) {
        if s.group != target {
            s.group = target.clone();
            s.updated_at = now;
            changed = true;
        }
    }
    if changed {
        persist(&store)?;
    }
    Ok(())
}

/// Group names cleaned for storage: normalised, no empties, no repeats
/// (case-insensitive, the first one kept), capped.
fn normalize_order(order: Vec<String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for g in order.iter().map(|g| normalize_group(g)) {
        if !g.is_empty() && !out.iter().any(|o| o.eq_ignore_ascii_case(&g)) {
            out.push(g);
        }
        if out.len() == MAX_ORDERED_GROUPS {
            break;
        }
    }
    out
}

/// Follow a group rename in the order: the group keeps its place under the
/// new name; when it merges into a group already placed (or is ungrouped), its
/// own entry goes. Returns whether the order changed.
fn rename_in_order(order: &mut Vec<String>, from: &str, to: &str) -> bool {
    let Some(i) = order.iter().position(|g| g.eq_ignore_ascii_case(from)) else { return false };
    let merges = to.is_empty() || order.iter().enumerate().any(|(j, g)| j != i && g.eq_ignore_ascii_case(to));
    if merges {
        order.remove(i);
    } else if order[i] == to {
        return false;
    } else {
        order[i] = to.to_string();
    }
    true
}

/// The user's order of the groups (see `SavedSearchFile::group_order`).
pub fn group_order() -> Vec<String> {
    let mut store = STORE.lock().unwrap_or_else(|e| e.into_inner());
    ensure_loaded(&mut store);
    store.group_order.clone()
}

/// Store a new order of the groups; returns it as stored.
pub fn set_group_order(order: Vec<String>) -> Result<Vec<String>, String> {
    let order = normalize_order(order);
    let mut store = STORE.lock().unwrap_or_else(|e| e.into_inner());
    ensure_loaded(&mut store);
    if store.group_order != order {
        store.group_order = order.clone();
        persist(&store)?;
    }
    Ok(order)
}

pub fn delete(id: &str) -> Result<(), String> {
    let mut store = STORE.lock().unwrap_or_else(|e| e.into_inner());
    ensure_loaded(&mut store);
    let before = store.searches.len();
    store.searches.retain(|s| s.id != id);
    if store.searches.len() != before {
        persist(&store)?;
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Trade-site URLs
// ---------------------------------------------------------------------------

/// A search decoded from a trade-site URL.
#[derive(Debug, Serialize, PartialEq)]
pub struct DecodedTradeUrl {
    pub is_poe2: bool,
    pub league: String,
    pub query: Value,
}

/// Decode `https://www.pathofexile.com/trade2/search/poe2/<League>/<id>` (or
/// `/trade/search/<League>/<id>`). The trade site's query ids ("H4sI…") are the
/// gzipped query JSON in base64url, so no network call is needed. Older short
/// ids are server-side and GGG doesn't serve them back (404), so they can't be
/// imported.
pub fn decode_trade_url(raw: &str) -> Result<DecodedTradeUrl, String> {
    let url: tauri::Url = raw.trim().parse().map_err(|_| "That isn't a link".to_string())?;
    let host_ok = matches!(url.host_str(), Some("www.pathofexile.com") | Some("pathofexile.com"));
    if !host_ok {
        return Err("Not a pathofexile.com trade link".into());
    }
    let segs: Vec<String> = url
        .path_segments()
        .map(|s| s.filter(|x| !x.is_empty()).map(|x| percent_decode(x)).collect())
        .unwrap_or_default();
    let segs: Vec<&str> = segs.iter().map(String::as_str).collect();
    let (is_poe2, league, id) = match segs.as_slice() {
        ["trade2", "search", "poe2", league, id, ..] => (true, *league, *id),
        ["trade", "search", league, id, ..] => (false, *league, *id),
        _ => return Err("Not a trade search link (expected …/search/<league>/<id>)".into()),
    };
    if !id.starts_with("H4sI") {
        return Err("This link uses an older search id that can't be read back. Open it on the trade site, run the search, and copy the new link.".into());
    }
    let query = decode_query_id(id)?;
    Ok(DecodedTradeUrl { is_poe2, league: league.to_string(), query })
}

fn percent_decode(s: &str) -> String {
    urlencoding::decode(s).map(|c| c.into_owned()).unwrap_or_else(|_| s.to_string())
}

/// base64url(gzip(query JSON)) → query
/// A query as the trade site's self-contained id: base64url(gzip(query JSON)),
/// "H4sI…" (the inverse of `decode_query_id`). The site uses it for live
/// searches (connection and fetches) instead of a search id (observed Dec 11
/// 2026), so going live needs no search request.
pub fn encode_query_id(query: &Value) -> String {
    use base64::Engine;
    use std::io::Write;
    let json = serde_json::to_vec(query).unwrap_or_default();
    let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    let _ = gz.write_all(&json);
    let bytes = gz.finish().unwrap_or_default();
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)
}

pub fn decode_query_id(id: &str) -> Result<Value, String> {
    use base64::Engine;
    use std::io::Read;
    let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(id.trim_end_matches('='))
        .map_err(|_| "The search id is not valid".to_string())?;
    let mut json = String::new();
    flate2::read::GzDecoder::new(&bytes[..])
        .take(MAX_QUERY_BYTES as u64 + 1)
        .read_to_string(&mut json)
        .map_err(|_| "The search id could not be decompressed".to_string())?;
    if json.len() > MAX_QUERY_BYTES {
        return Err("Search is too large".into());
    }
    let v: Value = serde_json::from_str(&json).map_err(|_| "The search id does not contain a query".to_string())?;
    // Either the bare query or {"query": ...}
    let q = if v.get("query").is_some_and(Value::is_object) { v["query"].clone() } else { v };
    if !q.is_object() {
        return Err("The search id does not contain a query".into());
    }
    Ok(q)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn encode(v: &Value) -> String {
        use base64::Engine;
        use std::io::Write;
        let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        gz.write_all(v.to_string().as_bytes()).unwrap();
        base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(gz.finish().unwrap())
    }

    #[test]
    fn decodes_poe2_and_poe1_trade_urls() {
        let q = serde_json::json!({"status":{"option":"securable"},"name":"Tabula Rasa","type":"Runeforged Garment","filters":[]});
        let id = encode(&q);
        assert!(id.starts_with("H4sI"));
        let d = decode_trade_url(&format!("https://www.pathofexile.com/trade2/search/poe2/Forbidden%20Rites/{}", id)).unwrap();
        assert!(d.is_poe2);
        assert_eq!(d.league, "Forbidden Rites");
        assert_eq!(d.query, q);
        let d = decode_trade_url(&format!("https://www.pathofexile.com/trade/search/Standard/{}/live", id)).unwrap();
        assert!(!d.is_poe2);
        assert_eq!(d.league, "Standard");
    }

    #[test]
    fn rejects_other_links_and_short_ids() {
        assert!(decode_trade_url("https://example.com/trade2/search/poe2/Standard/H4sIabc").is_err());
        assert!(decode_trade_url("https://www.pathofexile.com/trade2/search/poe2/Standard").is_err());
        let e = decode_trade_url("https://www.pathofexile.com/trade2/search/poe2/Standard/Xy12Zq7").unwrap_err();
        assert!(e.contains("older search id"));
        assert!(decode_trade_url("https://www.pathofexile.com/trade2/search/poe2/Standard/H4sI!!!").is_err());
    }

    #[test]
    fn files_from_before_groups_still_load() {
        let f: SavedSearchFile = serde_json::from_str(
            r#"{"searches":[{"id":"a","name":"x","is_poe2":true,"query":{}}]}"#,
        ).unwrap();
        assert_eq!(f.searches[0].group, "");
    }

    #[test]
    fn group_order_is_cleaned() {
        let o = normalize_order(vec!["  Lightning   Spear ".into(), "".into(), "lightning spear".into(), "Bow".into()]);
        assert_eq!(o, vec!["Lightning Spear".to_string(), "Bow".to_string()]);
        let many: Vec<String> = (0..300).map(|i| format!("G{i}")).collect();
        assert_eq!(normalize_order(many).len(), MAX_ORDERED_GROUPS);
        // Files from before the order still load, and an empty order isn't written
        let f: SavedSearchFile = serde_json::from_str(r#"{"searches":[]}"#).unwrap();
        assert!(f.group_order.is_empty());
        assert!(!serde_json::to_string(&f).unwrap().contains("group_order"));
    }

    #[test]
    fn group_renames_keep_the_place_in_the_order() {
        let mut o: Vec<String> = vec!["Bow".into(), "Spear".into(), "Minions".into()];
        assert!(rename_in_order(&mut o, "spear", "Lightning Spear"));
        assert_eq!(o, vec!["Bow", "Lightning Spear", "Minions"]);
        // Merging into a group already placed: that group keeps its place
        assert!(rename_in_order(&mut o, "Minions", "bow"));
        assert_eq!(o, vec!["Bow", "Lightning Spear"]);
        // Ungrouped: the entry goes
        assert!(rename_in_order(&mut o, "Bow", ""));
        assert_eq!(o, vec!["Lightning Spear"]);
        // Not in the order, or the same name: nothing changes
        assert!(!rename_in_order(&mut o, "Other", "X"));
        assert!(!rename_in_order(&mut o, "Lightning Spear", "Lightning Spear"));
    }

    #[test]
    fn query_ids_round_trip() {
        let q = serde_json::json!({"status": {"option": "securable"}, "stats": [{"type": "and", "filters": []}],
            "filters": {"type_filters": {"filters": {"category": {"option": "accessory.ring"}}}}});
        let id = encode_query_id(&q);
        assert!(id.starts_with("H4sI"), "{id}");
        assert!(id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'), "URL-safe: {id}");
        assert_eq!(decode_query_id(&id).unwrap(), q);
        // The trade site's own id for the same query decodes to the same query
        let site = "H4sIAAAAAAAAA1WNQQqAMBAD_5Jz8QF-RUTWukqhtNLdHqT071a91JySTCAFoqRZMBbEU10MGCFsc6LVM6p5ecNTgV4nN0phg8HuvHJ6wFznLn6zpcudtaR8xHT93shaFmntkFw4UB_dvwVUbpcAAAA";
        assert_eq!(decode_query_id(site).unwrap(), q);
    }

    #[test]
    fn validation() {
        let ok = SavedSearch {
            id: String::new(), name: "  6L chest  ".into(), is_poe2: false, league: "Standard".into(),
            group: "  Lightning   Spear ".into(), query: serde_json::json!({}), created_at: 0, updated_at: 0,
        };
        assert_eq!(validate(ok.clone()).unwrap().name, "6L chest");
        assert_eq!(validate(ok.clone()).unwrap().group, "Lightning Spear");
        assert!(validate(SavedSearch { name: "   ".into(), ..ok.clone() }).is_err());
        assert!(validate(SavedSearch { query: serde_json::json!([1]), ..ok }).is_err());
    }
}
