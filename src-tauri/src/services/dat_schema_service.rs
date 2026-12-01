// Dat schema service - keeps Agora.Json's table definitions current.
//
// Agora.Json reads the game's .datc64 tables (BaseItemTypes, Mods, ...) with
// LibDat2, which needs each table's exact column layout. Game patches change
// those layouts; the hand-written DatDefinitions*.json bundled with the
// extractor went stale (Nov 2026: BaseItemTypes 310 -> 373 bytes, Mods
// 653 -> 692), and every extraction silently failed.
//
// The community-maintained schema (poe-tool-dev/dat-schema, used by most PoE
// tools and usually updated within days of a patch) covers PoE1 and PoE2.
// This service downloads it, converts it to LibDat2's format per game, and
// writes `Data/DatSchema/DatDefinitions_poe{1,2}.json`, passed to Agora.Json
// with `--definitions`.
//
// Conversion rules (verified Nov 2026 against PoE1: record lengths 373/692/794
// match the game files exactly; PoE2 Mods sums to 693):
// - `validFor`: 1 = PoE1, 2 = PoE2, 3 = both. Tables exist once per game.
// - table keys lowercase (LibDat2 looks tables up by the lowercase file name)
// - unnamed columns -> `Unknown{index}`; duplicate names get `_2`, `_3`
// - `array: true` -> `array|<type>`; element type `array` (unknown) -> `array|i32`
//   (an array is always a 16-byte reference, so the record length is unaffected)
// - `enumrow` -> `i32`, `u16` -> `i16` (same sizes, types LibDat2 knows)
// - `interval: true` (PoE2 `StatNValue`) -> two columns `StatNMin`/`StatNMax`
// - PoE2 renames mapped back to the names Agora.Json reads:
//   `StatN` (foreignrow) -> `StatsKeyN`, `SpawnWeight_Tags` -> `SpawnWeight_TagsKeys`
// Column ORDER matters (LibDat2 reads fields in definition order), so the JSON
// is written by hand rather than through serde_json::Map (sorted by key).

use serde_json::Value;
use std::fs;
use std::path::PathBuf;
use std::time::{Duration, SystemTime};

const SCHEMA_URL: &str = "https://github.com/poe-tool-dev/dat-schema/releases/download/latest/schema.min.json";

/// Re-download the schema when the cached copy is older than this (only
/// checked when an extraction is about to run).
pub const SCHEMA_MAX_AGE: Duration = Duration::from_secs(3600);

fn schema_dir() -> Option<PathBuf> {
    dirs::config_dir().map(|p| p.join("Agora").join("Data").join("DatSchema"))
}

fn schema_path() -> Option<PathBuf> {
    schema_dir().map(|d| d.join("schema.min.json"))
}

/// Generated LibDat2 definitions for one game.
pub fn definitions_path(is_poe2: bool) -> Option<PathBuf> {
    schema_dir().map(|d| d.join(if is_poe2 { "DatDefinitions_poe2.json" } else { "DatDefinitions_poe1.json" }))
}

fn file_age(path: &PathBuf) -> Option<Duration> {
    let modified = fs::metadata(path).ok()?.modified().ok()?;
    SystemTime::now().duration_since(modified).ok()
}

/// Validate a downloaded schema body: JSON with a non-empty `tables` array.
fn parse_schema(bytes: &[u8]) -> Result<Value, String> {
    let v: Value = serde_json::from_slice(bytes).map_err(|e| format!("schema is not valid JSON: {}", e))?;
    match v.get("tables").and_then(|t| t.as_array()) {
        Some(t) if !t.is_empty() => Ok(v),
        _ => Err("schema has no tables".to_string()),
    }
}

async fn download_schema() -> Result<Vec<u8>, String> {
    let resp = super::http::client()
        .get(SCHEMA_URL)
        .timeout(Duration::from_secs(60))
        .send()
        .await
        .map_err(|e| format!("schema download failed: {}", e))?;
    if !resp.status().is_success() {
        return Err(format!("schema download failed: HTTP {}", resp.status().as_u16()));
    }
    let bytes = resp.bytes().await.map_err(|e| format!("schema download failed: {}", e))?;
    parse_schema(&bytes)?; // validate before replacing the cache
    Ok(bytes.to_vec())
}

/// Make sure current definitions exist for `is_poe2` and return their path.
/// Downloads the schema when the cache is missing or older than `max_age`;
/// on download failure falls back to the cached schema. Err only when no
/// schema is available at all (callers then use the bundled definitions).
pub async fn ensure_definitions(is_poe2: bool, max_age: Duration) -> Result<PathBuf, String> {
    let schema_file = schema_path().ok_or("no AppData directory")?;
    let stale = file_age(&schema_file).map_or(true, |age| age > max_age);
    if stale {
        match download_schema().await {
            Ok(bytes) => {
                super::fs_util::write_atomic(&schema_file, &bytes)
                    .map_err(|e| format!("could not save schema: {}", e))?;
                println!("[DatSchema] Downloaded schema.min.json ({} bytes)", bytes.len());
            }
            Err(e) if schema_file.exists() => {
                println!("[DatSchema] {} - using cached schema", e);
            }
            Err(e) => return Err(e),
        }
    }

    let bytes = fs::read(&schema_file).map_err(|e| format!("could not read schema: {}", e))?;
    let schema = parse_schema(&bytes)?;
    let defs = convert(&schema, if is_poe2 { 2 } else { 1 });
    let out = definitions_path(is_poe2).ok_or("no AppData directory")?;
    // Rewrite only on change: the content hash is part of the game data
    // fingerprint, and an identical file must not trigger a re-extraction.
    if fs::read(&out).ok().as_deref() != Some(defs.as_bytes()) {
        super::fs_util::write_atomic(&out, defs.as_bytes())
            .map_err(|e| format!("could not save definitions: {}", e))?;
        println!("[DatSchema] Wrote {}", out.display());
    }
    Ok(out)
}

/// LibDat2 type string for a schema column.
fn column_type(col: &Value) -> String {
    let raw = col.get("type").and_then(|t| t.as_str()).unwrap_or("i32");
    if raw == "array" {
        return "array|i32".to_string(); // array of unknown element type
    }
    let t = match raw {
        "enumrow" => "i32",
        "u16" => "i16",
        other => other,
    };
    if col.get("array").and_then(|a| a.as_bool()).unwrap_or(false) {
        format!("array|{}", t)
    } else {
        t.to_string()
    }
}

fn unique_name(used: &mut std::collections::HashSet<String>, name: String) -> String {
    if used.insert(name.clone()) {
        return name;
    }
    let mut n = 2;
    loop {
        let candidate = format!("{}_{}", name, n);
        if used.insert(candidate.clone()) {
            return candidate;
        }
        n += 1;
    }
}

/// Column name as Agora.Json expects it (PoE2 renames mapped back).
fn agora_column_name(raw: &str, col_type: &str, game: u8) -> String {
    if game == 2 {
        if let Some(n) = raw.strip_prefix("Stat") {
            if !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()) && col_type == "foreignrow" {
                return format!("StatsKey{}", n);
            }
        }
    }
    match raw {
        "SpawnWeight_Tags" => "SpawnWeight_TagsKeys".to_string(),
        other => other.to_string(),
    }
}

/// Ordered table definitions: (lowercase table name, [(column, LibDat2 type)]).
pub type TableDefs = Vec<(String, Vec<(String, String)>)>;

/// Convert the schema to LibDat2's DatDefinitions JSON for `game` (1 or 2).
pub fn convert(schema: &Value, game: u8) -> String {
    render(&convert_tables(schema, game))
}

/// Tables for `game` (1 or 2) with Agora.Json's column names, in schema order.
pub fn convert_tables(schema: &Value, game: u8) -> TableDefs {
    let tables = schema.get("tables").and_then(|t| t.as_array()).cloned().unwrap_or_default();
    let mut result: TableDefs = Vec::new();
    for table in &tables {
        let valid_for = table.get("validFor").and_then(|v| v.as_u64()).unwrap_or(3);
        if valid_for != game as u64 && valid_for != 3 {
            continue;
        }
        let Some(name) = table.get("name").and_then(|n| n.as_str()) else { continue };
        let columns = table.get("columns").and_then(|c| c.as_array()).cloned().unwrap_or_default();

        let mut used = std::collections::HashSet::new();
        let mut fields: Vec<(String, String)> = Vec::new();
        for (i, col) in columns.iter().enumerate() {
            let t = column_type(col);
            let raw = col
                .get("name")
                .and_then(|n| n.as_str())
                .filter(|n| !n.is_empty())
                .map(|n| n.to_string())
                .unwrap_or_else(|| format!("Unknown{}", i));
            let base = agora_column_name(&raw, &t, game);
            if col.get("interval").and_then(|v| v.as_bool()).unwrap_or(false) {
                let stem = base.strip_suffix("Value").unwrap_or(&base).to_string();
                for suffix in ["Min", "Max"] {
                    let n = unique_name(&mut used, format!("{}{}", stem, suffix));
                    fields.push((n, t.clone()));
                }
            } else {
                let n = unique_name(&mut used, base);
                fields.push((n, t));
            }
        }

        result.push((name.to_lowercase(), fields));
    }
    result
}

/// LibDat2 DatDefinitions JSON, written by hand so column order is preserved
/// (serde_json::Map would sort the keys).
pub fn render(tables: &TableDefs) -> String {
    let q = |s: &str| serde_json::to_string(s).unwrap_or_default();
    let mut out = String::with_capacity(1 << 20);
    out.push('{');
    for (ti, (table, fields)) in tables.iter().enumerate() {
        out.push_str(if ti == 0 { "\n" } else { ",\n" });
        out.push_str(&q(table));
        out.push_str(": {");
        for (i, (n, t)) in fields.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            out.push_str(&q(n));
            out.push(':');
            out.push_str(&q(t));
        }
        out.push('}');
    }
    out.push_str("\n}\n");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_schema() -> Value {
        serde_json::json!({
            "version": 7,
            "tables": [
                {"validFor": 1, "name": "Mods", "columns": [
                    {"name": "Id", "type": "string", "array": false},
                    {"name": "StatsKey1", "type": "foreignrow", "array": false},
                    {"name": "Stat1Min", "type": "i32", "array": false},
                    {"name": "Stat1Max", "type": "i32", "array": false},
                    {"name": "SpawnWeight_TagsKeys", "type": "foreignrow", "array": true},
                    {"name": null, "type": "enumrow", "array": false},
                    {"name": "Flag", "type": "u16", "array": false}
                ]},
                {"validFor": 2, "name": "Mods", "columns": [
                    {"name": "Id", "type": "string", "array": false},
                    {"name": "Stat1", "type": "foreignrow", "array": false},
                    {"name": "Stat1Value", "type": "i32", "array": false, "interval": true},
                    {"name": "SpawnWeight_Tags", "type": "foreignrow", "array": true},
                    {"name": "Things", "type": "array", "array": true},
                    {"name": "Id", "type": "string", "array": false}
                ]},
                {"validFor": 3, "name": "Words", "columns": [
                    {"name": "Wordlist", "type": "i32", "array": false},
                    {"name": "Text", "type": "string", "array": false}
                ]}
            ]
        })
    }

    fn columns(tables: &TableDefs, table: &str) -> Vec<(String, String)> {
        tables.iter().find(|(n, _)| n == table).map(|(_, c)| c.clone()).expect("table present")
    }

    #[test]
    fn poe1_tables_keep_names_order_and_map_types() {
        let tables = convert_tables(&sample_schema(), 1);
        let mods = columns(&tables, "mods");
        assert_eq!(
            mods,
            vec![
                ("Id".into(), "string".into()),
                ("StatsKey1".into(), "foreignrow".into()),
                ("Stat1Min".into(), "i32".into()),
                ("Stat1Max".into(), "i32".into()),
                ("SpawnWeight_TagsKeys".into(), "array|foreignrow".into()),
                ("Unknown5".into(), "i32".into()),
                ("Flag".into(), "i16".into()),
            ]
        );
        assert!(tables.iter().any(|(n, _)| n == "words"), "validFor 3 tables are in both games");
        assert_eq!(tables.iter().filter(|(n, _)| n == "mods").count(), 1, "only this game's Mods");
    }

    #[test]
    fn poe2_renames_and_intervals_match_what_agora_json_reads() {
        let tables = convert_tables(&sample_schema(), 2);
        let mods = columns(&tables, "mods");
        let names: Vec<&str> = mods.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(names, vec!["Id", "StatsKey1", "Stat1Min", "Stat1Max", "SpawnWeight_TagsKeys", "Things", "Id_2"]);
        assert_eq!(mods[5].1, "array|i32", "unknown array element type");
        assert!(tables.iter().any(|(n, _)| n == "words"));
    }

    #[test]
    fn rendered_definitions_are_valid_json_in_column_order() {
        let text = convert(&sample_schema(), 2);
        let v: Value = serde_json::from_str(&text).expect("valid JSON");
        assert_eq!(v["mods"]["Stat1Min"], "i32");
        assert_eq!(v["words"]["Text"], "string");
        let pos = |s: &str| text.find(s).unwrap();
        assert!(pos("\"StatsKey1\"") < pos("\"Stat1Min\"") && pos("\"Stat1Min\"") < pos("\"Stat1Max\""), "schema order kept");
    }

    /// Debug helper: convert a real schema.min.json.
    /// AGORA_SCHEMA=<schema.min.json> AGORA_DEFS_OUT=<dir> cargo test convert_real_schema -- --ignored
    #[test]
    #[ignore]
    fn convert_real_schema() {
        let (Ok(schema), Ok(out)) = (std::env::var("AGORA_SCHEMA"), std::env::var("AGORA_DEFS_OUT")) else {
            panic!("set AGORA_SCHEMA and AGORA_DEFS_OUT");
        };
        let v = parse_schema(&fs::read(schema).unwrap()).unwrap();
        for game in [1u8, 2] {
            let path = PathBuf::from(&out).join(format!("DatDefinitions_poe{}.json", game));
            fs::write(&path, convert(&v, game)).unwrap();
        }
    }

    #[test]
    fn schema_validation_rejects_bad_bodies() {
        assert!(parse_schema(b"<html>rate limited</html>").is_err());
        assert!(parse_schema(br#"{"tables":[]}"#).is_err());
        assert!(parse_schema(br#"{"version":7,"tables":[{"name":"X","validFor":1,"columns":[]}]}"#).is_ok());
    }
}
