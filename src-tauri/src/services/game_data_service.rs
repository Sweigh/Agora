// Game data service - handles game data regeneration via Agora.Json.exe
// Matches C#/Blazor behavior from DataVersionService.cs and AgoraService.cs

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant, UNIX_EPOCH};
use serde::{Deserialize, Serialize};
use sysinfo::System;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

/// Windows flag to hide console window when spawning processes
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x08000000;

/// Maximum time Agora.Json.exe may run before it is killed.
/// A hung extractor previously kept the always-on-top splash screen open forever.
const AGORA_JSON_TIMEOUT: Duration = Duration::from_secs(180);

/// Partial deserialization of Bases.json to read game_version
#[derive(Debug, Deserialize)]
struct BaseDataPartial {
    #[serde(default)]
    game_version: Option<String>,
}

/// Get AppData path for Agora data files
fn get_appdata_data_path() -> Option<PathBuf> {
    dirs::config_dir().map(|p| p.join("Agora").join("Data"))
}

/// Get the path to Agora.Json.exe
/// Checks: 1) resources/tools/ (bundled), 2) same directory as exe
fn get_agora_json_path() -> Result<PathBuf, String> {
    // Try bundled path first (in resources/tools/)
    if let Ok(exe_path) = std::env::current_exe() {
        if let Some(exe_dir) = exe_path.parent() {
            // Check resources/tools/ subdirectory
            let bundled_path = exe_dir.join("resources").join("tools").join("Agora.Json.exe");
            if bundled_path.exists() {
                return Ok(bundled_path);
            }

            // Check same directory as exe
            let same_dir_path = exe_dir.join("Agora.Json.exe");
            if same_dir_path.exists() {
                return Ok(same_dir_path);
            }

            // Check tools/ subdirectory
            let tools_path = exe_dir.join("tools").join("Agora.Json.exe");
            if tools_path.exists() {
                return Ok(tools_path);
            }
        }
    }

    Err("Agora.Json.exe not found. Place it in the same directory as AgoraTauri.exe or in a tools/ subfolder.".to_string())
}

/// Returns true if the directory looks like a valid PoE installation
fn is_valid_poe_install(path: &Path) -> bool {
    path.join("Content.ggpk").exists()
        || path.join("Bundles2").join("_.index.bin").exists()
}

/// Find the Steam installation directory from common locations
fn find_steam_dir() -> Option<PathBuf> {
    for candidate in [
        r"C:\Program Files (x86)\Steam",
        r"C:\Program Files\Steam",
    ] {
        let p = PathBuf::from(candidate);
        if p.exists() {
            return Some(p);
        }
    }
    None
}

/// Parse Steam's libraryfolders.vdf to find all Steam library paths.
/// Always includes steam_dir itself; also includes any custom library locations.
fn get_steam_library_paths(steam_dir: &Path) -> Vec<PathBuf> {
    let mut paths = vec![steam_dir.to_path_buf()];
    let vdf = steam_dir.join("steamapps").join("libraryfolders.vdf");
    if let Ok(content) = std::fs::read_to_string(&vdf) {
        for line in content.lines() {
            let line = line.trim();
            // VDF lines look like:  "path"    "D:\\SteamLibrary"
            if line.starts_with("\"path\"") {
                // Split on '"' and take the last non-empty token
                if let Some(val) = line.split('"').filter(|s| !s.trim().is_empty()).last() {
                    let p = PathBuf::from(val.replace("\\\\", "\\"));
                    if p.exists() {
                        paths.push(p);
                    }
                }
            }
        }
    }
    paths
}

/// Try to auto-detect a PoE installation directory by checking common locations.
/// Checks Steam libraries (including non-default) and standalone/Epic paths.
/// Returns the first valid path found, or None if PoE doesn't appear to be installed.
pub fn auto_detect_poe_install_path(is_poe2: bool) -> Option<String> {
    let game_dir = if is_poe2 { "Path of Exile 2" } else { "Path of Exile" };

    // Check all Steam libraries (default location + any custom library paths)
    if let Some(steam_dir) = find_steam_dir() {
        for lib in get_steam_library_paths(&steam_dir) {
            let candidate = lib.join("steamapps").join("common").join(game_dir);
            if is_valid_poe_install(&candidate) {
                return Some(candidate.to_string_lossy().into_owned());
            }
        }
    }

    // Check Grinding Gear Games standalone / Epic installs
    for prefix in [
        PathBuf::from(r"C:\Program Files (x86)\Grinding Gear Games"),
        PathBuf::from(r"C:\Program Files\Grinding Gear Games"),
    ] {
        let candidate = prefix.join(game_dir);
        if is_valid_poe_install(&candidate) {
            return Some(candidate.to_string_lossy().into_owned());
        }
    }

    None
}

/// Normalize a filesystem path for equality comparison on Windows:
/// strips the `\\?\` verbatim prefix (added by `canonicalize`), unifies separators,
/// removes trailing separators (except on a bare drive root like `C:\`) and
/// lowercases (NTFS paths are case-insensitive).
pub fn normalize_path_for_compare(path: &str) -> String {
    let mut p = path.trim().replace('/', "\\");
    if let Some(rest) = p.strip_prefix(r"\\?\UNC\") {
        p = format!(r"\\{}", rest);
    } else if let Some(rest) = p.strip_prefix(r"\\?\") {
        p = rest.to_string();
    }
    while p.ends_with('\\') && !(p.len() == 3 && p.as_bytes()[1] == b':') && p.len() > 1 {
        p.pop();
    }
    p.to_lowercase()
}

/// Canonicalize (resolves junctions, `..`, 8.3 short names) when the path exists,
/// then normalize for comparison.
fn canonical_compare_key(path: &Path) -> String {
    let resolved = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    normalize_path_for_compare(&resolved.to_string_lossy())
}

/// Check if game client is running by comparing process path to install directory
/// Uses path-based detection because PoE1 and PoE2 Steam versions share identical exe names
pub fn is_game_running(is_poe2: bool, install_path: &str) -> bool {
    // Process names to check (shared between PoE1 and PoE2)
    let process_names = [
        "PathOfExile",
        "PathOfExile2",
        "PathOfExileSteam",
        "PathOfExile_x64Steam",
        "PathOfExile_x64",
        "PathOfExileD3D11",
    ];

    let mut sys = System::new();
    sys.refresh_processes(sysinfo::ProcessesToUpdate::All, true);

    let install_plain = normalize_path_for_compare(install_path);
    let install_canonical = canonical_compare_key(Path::new(install_path));

    for process in sys.processes().values() {
        let process_name = process.name().to_string_lossy();

        // Check if this is a PoE process
        if process_names.iter().any(|name| process_name.contains(name)) {
            if let Some(exe_path) = process.exe() {
                if let Some(exe_dir) = exe_path.parent() {
                    let dir_plain = normalize_path_for_compare(&exe_dir.to_string_lossy());
                    if dir_plain == install_plain || canonical_compare_key(exe_dir) == install_canonical {
                        println!(
                            "[GameData] Found running game process: {} at {}",
                            process_name,
                            dir_plain
                        );
                        return true;
                    }
                }
            }
        }
    }

    println!(
        "[GameData] No {} game process found running from {}",
        if is_poe2 { "PoE2" } else { "PoE1" },
        install_path
    );
    false
}

/// Find GGPK or Bundles2 index path
/// Returns: Content.ggpk path (standalone) or Bundles2/_.index.bin (Steam/Epic)
pub fn get_ggpk_path(install_path: &str) -> Option<String> {
    let install_dir = Path::new(install_path);

    // Standalone client: Content.ggpk
    let ggpk_path = install_dir.join("Content.ggpk");
    if ggpk_path.exists() {
        println!("[GameData] Found Content.ggpk at {:?}", ggpk_path);
        return Some(ggpk_path.to_string_lossy().to_string());
    }

    // Steam/Epic client: Bundles2/_.index.bin
    let bundle_path = install_dir.join("Bundles2").join("_.index.bin");
    if bundle_path.exists() {
        println!("[GameData] Found Bundles2/_.index.bin at {:?}", bundle_path);
        return Some(bundle_path.to_string_lossy().to_string());
    }

    println!("[GameData] No Content.ggpk or Bundles2/_.index.bin found in {}", install_path);
    None
}

/// Read game_version from local JSON file (Bases.json or BasesTwo.json)
pub fn get_local_data_version(is_poe2: bool) -> Option<String> {
    let appdata_path = get_appdata_data_path()?;

    // Try multiple files in case one is corrupted
    let files_to_try: &[&str] = if is_poe2 {
        &["BasesTwo.json", "ModsTwo.json", "WordsTwo.json"]
    } else {
        &["Bases.json", "Mods.json", "Words.json"]
    };

    for filename in files_to_try {
        let file_path = appdata_path.join(filename);
        if file_path.exists() {
            if let Ok(contents) = fs::read_to_string(&file_path) {
                // Handle BOM if present
                let contents = contents.trim_start_matches('\u{feff}');
                if let Ok(data) = serde_json::from_str::<BaseDataPartial>(contents) {
                    if let Some(version) = data.game_version {
                        println!("[GameData] Local data version from {}: {}", filename, version);
                        return Some(version);
                    }
                }
            }
        }
    }

    println!("[GameData] Could not determine local data version for {}", if is_poe2 { "PoE2" } else { "PoE1" });
    None
}

/// Read FileVersion from game executable
/// For Steam builds, returns None (no version info embedded)
#[cfg(windows)]
pub fn get_installed_game_version(is_poe2: bool, install_path: &str) -> Option<String> {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use windows::Win32::Storage::FileSystem::{
        GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW, VS_FIXEDFILEINFO,
    };
    use windows::core::PCWSTR;

    let install_dir = Path::new(install_path);

    // Possible executable names
    let exe_names: &[&str] = if is_poe2 {
        &["PathOfExile2.exe", "PathOfExileSteam.exe", "PathOfExile_x64Steam.exe"]
    } else {
        &["PathOfExile.exe", "PathOfExileSteam.exe", "PathOfExile_x64Steam.exe", "PathOfExile_x64.exe"]
    };

    for exe_name in exe_names {
        let exe_path = install_dir.join(exe_name);
        if !exe_path.exists() {
            continue;
        }

        // Convert path to wide string
        let path_wide: Vec<u16> = OsStr::new(&exe_path)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();

        unsafe {
            // Get version info size
            let size = GetFileVersionInfoSizeW(PCWSTR(path_wide.as_ptr()), None);
            if size == 0 {
                // Steam builds have no version info
                if exe_name.contains("Steam") {
                    println!("[GameData] Steam build detected (no version info): {}", exe_name);
                    return None; // Return None for Steam = always update
                }
                continue;
            }

            // Allocate buffer and get version info
            let mut buffer = vec![0u8; size as usize];
            if GetFileVersionInfoW(PCWSTR(path_wide.as_ptr()), 0, size, buffer.as_mut_ptr() as *mut _).is_err() {
                continue;
            }

            // Query the root block for VS_FIXEDFILEINFO
            let mut info_ptr: *mut std::ffi::c_void = std::ptr::null_mut();
            let mut info_len: u32 = 0;
            let query: Vec<u16> = OsStr::new("\\")
                .encode_wide()
                .chain(std::iter::once(0))
                .collect();

            let query_result = VerQueryValueW(
                buffer.as_ptr() as *const _,
                PCWSTR(query.as_ptr()),
                &mut info_ptr,
                &mut info_len,
            );
            if query_result.as_bool() && !info_ptr.is_null() {
                let info = &*(info_ptr as *const VS_FIXEDFILEINFO);
                let major = (info.dwFileVersionMS >> 16) & 0xFFFF;
                let minor = info.dwFileVersionMS & 0xFFFF;
                let build = (info.dwFileVersionLS >> 16) & 0xFFFF;
                let revision = info.dwFileVersionLS & 0xFFFF;

                let version = if revision > 0 {
                    format!("{}.{}.{}.{}", major, minor, build, revision)
                } else {
                    format!("{}.{}.{}", major, minor, build)
                };

                println!("[GameData] Installed game version from {}: {}", exe_name, version);
                return Some(version);
            }
        }
    }

    println!("[GameData] Could not determine installed game version for {}", if is_poe2 { "PoE2" } else { "PoE1" });
    None
}

#[cfg(not(windows))]
pub fn get_installed_game_version(_is_poe2: bool, _install_path: &str) -> Option<String> {
    // Non-Windows: always return None to trigger update
    None
}

// ============================================================================
// Data fingerprint (Steam executables carry no version info)
// ============================================================================

/// Identifies the exact game files (and extractor build) the generated data came from.
/// Stored as `GameDataFingerprint[Two].json` next to the generated data.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DataFingerprint {
    /// Normalized path of Content.ggpk or Bundles2/_.index.bin
    pub source: String,
    pub size: u64,
    pub modified_secs: u64,
    /// Size + mtime of Agora.Json.exe, so a new extractor build regenerates once
    #[serde(default)]
    pub tool_size: u64,
    #[serde(default)]
    pub tool_modified_secs: u64,
}

fn file_size_and_mtime(path: &Path) -> Option<(u64, u64)> {
    let meta = fs::metadata(path).ok()?;
    let modified = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0);
    Some((meta.len(), modified))
}

/// Compute the fingerprint of the game data source for an install directory.
pub fn compute_data_fingerprint(install_path: &str) -> Option<DataFingerprint> {
    let source = get_ggpk_path(install_path)?;
    let (size, modified_secs) = file_size_and_mtime(Path::new(&source))?;
    let (tool_size, tool_modified_secs) = get_agora_json_path()
        .ok()
        .and_then(|p| file_size_and_mtime(&p))
        .unwrap_or((0, 0));
    Some(DataFingerprint {
        source: normalize_path_for_compare(&source),
        size,
        modified_secs,
        tool_size,
        tool_modified_secs,
    })
}

fn fingerprint_file_path(is_poe2: bool) -> Option<PathBuf> {
    let name = if is_poe2 { "GameDataFingerprintTwo.json" } else { "GameDataFingerprint.json" };
    get_appdata_data_path().map(|p| p.join(name))
}

fn load_stored_fingerprint(is_poe2: bool) -> Option<DataFingerprint> {
    let contents = fs::read_to_string(fingerprint_file_path(is_poe2)?).ok()?;
    serde_json::from_str(contents.trim_start_matches('\u{feff}')).ok()
}

fn save_fingerprint(is_poe2: bool, fp: &DataFingerprint) {
    if let Some(path) = fingerprint_file_path(is_poe2) {
        match serde_json::to_string_pretty(fp) {
            Ok(json) => {
                if let Err(e) = fs::write(&path, json) {
                    println!("[GameData] Failed to save data fingerprint: {}", e);
                }
            }
            Err(e) => println!("[GameData] Failed to serialize data fingerprint: {}", e),
        }
    }
}

/// Data is current only when both fingerprints exist and are identical.
pub fn fingerprint_matches(stored: Option<&DataFingerprint>, current: Option<&DataFingerprint>) -> bool {
    matches!((stored, current), (Some(a), Some(b)) if a == b)
}

/// Pure decision used by `is_data_up_to_date`:
/// - no local data -> needs update
/// - source-file fingerprint unchanged since last generation -> up to date
///   (works for Steam builds, whose executables carry no version info)
/// - otherwise fall back to exe-version comparison (standalone builds)
pub fn decide_up_to_date(
    local_version: Option<&str>,
    installed_version: Option<&str>,
    fingerprint_unchanged: bool,
) -> bool {
    match (local_version, installed_version) {
        (None, _) => false,
        (Some(_), _) if fingerprint_unchanged => true,
        (Some(local), Some(installed)) => local == installed,
        (Some(_), None) => false,
    }
}

/// Check if local data matches the installed game.
/// Returns false (needs update) if there is no local data, or if neither the
/// source-file fingerprint nor the exe version matches.
pub fn is_data_up_to_date(is_poe2: bool, install_path: &str) -> bool {
    let label = if is_poe2 { "PoE2" } else { "PoE1" };
    let local_version = get_local_data_version(is_poe2);
    let installed_version = get_installed_game_version(is_poe2, install_path);
    let stored = load_stored_fingerprint(is_poe2);
    let current = compute_data_fingerprint(install_path);
    let fp_unchanged = fingerprint_matches(stored.as_ref(), current.as_ref());

    let up_to_date = decide_up_to_date(
        local_version.as_deref(),
        installed_version.as_deref(),
        fp_unchanged,
    );
    println!(
        "[GameData] {} data check: local={:?}, installed={:?}, fingerprint_unchanged={}, up_to_date={}",
        label, local_version, installed_version, fp_unchanged, up_to_date
    );
    up_to_date
}

/// Spawn a command, wait up to `timeout`, kill it if exceeded.
/// stdout/stderr are drained on helper threads so a chatty child can't block on a full pipe.
fn run_with_timeout(mut cmd: Command, timeout: Duration) -> Result<std::process::Output, String> {
    cmd.stdout(Stdio::piped()).stderr(Stdio::piped()).stdin(Stdio::null());
    let mut child = cmd.spawn().map_err(|e| format!("Failed to run Agora.Json.exe: {}", e))?;

    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let out_thread = std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(mut s) = stdout {
            let _ = s.read_to_end(&mut buf);
        }
        buf
    });
    let err_thread = std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(mut s) = stderr {
            let _ = s.read_to_end(&mut buf);
        }
        buf
    });

    let deadline = Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if Instant::now() >= deadline => {
                let _ = child.kill();
                let _ = child.wait();
                let _ = out_thread.join();
                let _ = err_thread.join();
                return Err(format!(
                    "Agora.Json.exe timed out after {}s and was stopped",
                    timeout.as_secs()
                ));
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(100)),
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("Failed waiting for Agora.Json.exe: {}", e));
            }
        }
    };

    let stdout = out_thread.join().unwrap_or_default();
    let stderr = err_thread.join().unwrap_or_default();
    Ok(std::process::Output { status, stdout, stderr })
}

/// Run Agora.Json.exe to regenerate game data
/// Arguments: --silent --output "{appdata}" --ggpk "{path}" [--poe2]
pub fn update_game_data(is_poe2: bool, install_path: &str) -> Result<String, String> {
    let ggpk_path = get_ggpk_path(install_path)
        .ok_or_else(|| format!(
            "Could not find Content.ggpk or Bundles2/_.index.bin in {}",
            install_path
        ))?;

    let exe_path = get_agora_json_path()?;
    let output_dir = get_appdata_data_path()
        .ok_or_else(|| "Could not determine AppData path".to_string())?;

    // Ensure output directory exists
    fs::create_dir_all(&output_dir)
        .map_err(|e| format!("Failed to create output directory: {}", e))?;

    let output_dir_str = output_dir.to_string_lossy().to_string();

    // Build command
    let mut cmd = Command::new(&exe_path);
    cmd.args(["--silent", "--output", &output_dir_str, "--ggpk", &ggpk_path]);

    if is_poe2 {
        cmd.arg("--poe2");
    }

    // Hide console window on Windows
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);

    // Set working directory to exe location (for DatDefinitions.json)
    if let Some(exe_dir) = exe_path.parent() {
        cmd.current_dir(exe_dir);
    }

    println!(
        "[GameData] Running Agora.Json.exe: {:?} --silent --output {:?} --ggpk {:?} {}",
        exe_path,
        output_dir_str,
        ggpk_path,
        if is_poe2 { "--poe2" } else { "" }
    );

    // Fingerprint the source BEFORE running, so a patch landing mid-extraction
    // still triggers a regeneration next launch.
    let fingerprint = compute_data_fingerprint(install_path);

    // Run with a hard timeout (a hung extractor used to block startup forever)
    let output = run_with_timeout(cmd, AGORA_JSON_TIMEOUT)?;

    if output.status.success() {
        let stdout = String::from_utf8_lossy(&output.stdout);
        println!("[GameData] Agora.Json.exe succeeded: {}", stdout.trim());
        if let Some(ref fp) = fingerprint {
            save_fingerprint(is_poe2, fp);
        }
        Ok(format!(
            "{} game data updated successfully",
            if is_poe2 { "PoE2" } else { "PoE1" }
        ))
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stdout = String::from_utf8_lossy(&output.stdout);
        let error_msg = if stderr.is_empty() { stdout.to_string() } else { stderr.to_string() };
        println!("[GameData] Agora.Json.exe failed: {}", error_msg.trim());
        Err(format!(
            "{} data update failed: {}",
            if is_poe2 { "PoE2" } else { "PoE1" },
            error_msg.trim()
        ))
    }
}

/// Async wrapper for update_game_data (runs in blocking thread)
pub async fn update_game_data_async(is_poe2: bool, install_path: String) -> Result<String, String> {
    tokio::task::spawn_blocking(move || update_game_data(is_poe2, &install_path))
        .await
        .map_err(|e| format!("Task panicked: {}", e))?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_get_ggpk_path_nonexistent() {
        let result = get_ggpk_path("C:\\NonExistent\\Path");
        assert!(result.is_none());
    }

    #[test]
    fn test_normalize_path_for_compare() {
        assert_eq!(
            normalize_path_for_compare(r"C:\Program Files (x86)\Steam\steamapps\common\Path of Exile 2\"),
            r"c:\program files (x86)\steam\steamapps\common\path of exile 2"
        );
        assert_eq!(normalize_path_for_compare("D:/Games/PoE//"), r"d:\games\poe");
        assert_eq!(normalize_path_for_compare(r"\\?\D:\Games\PoE"), r"d:\games\poe");
        assert_eq!(normalize_path_for_compare(r"\\?\UNC\server\share\PoE\"), r"\\server\share\poe");
        // Bare drive roots keep their separator
        assert_eq!(normalize_path_for_compare(r"C:\"), r"c:\");
        assert!(paths_equal_for_test(r"D:\Games\PoE\", "d:/games/poe"));
        assert!(!paths_equal_for_test(r"D:\Games\PoE", r"D:\Games\PoE2"));
    }

    fn paths_equal_for_test(a: &str, b: &str) -> bool {
        normalize_path_for_compare(a) == normalize_path_for_compare(b)
    }

    fn fp(size: u64, mtime: u64) -> DataFingerprint {
        DataFingerprint {
            source: r"c:\poe\bundles2\_.index.bin".to_string(),
            size,
            modified_secs: mtime,
            tool_size: 10,
            tool_modified_secs: 20,
        }
    }

    #[test]
    fn test_fingerprint_matches() {
        assert!(fingerprint_matches(Some(&fp(1, 2)), Some(&fp(1, 2))));
        assert!(!fingerprint_matches(Some(&fp(1, 2)), Some(&fp(1, 3))));
        assert!(!fingerprint_matches(Some(&fp(1, 2)), Some(&fp(5, 2))));
        assert!(!fingerprint_matches(None, Some(&fp(1, 2))));
        assert!(!fingerprint_matches(Some(&fp(1, 2)), None));
        assert!(!fingerprint_matches(None, None));
        let mut newer_tool = fp(1, 2);
        newer_tool.tool_modified_secs = 99;
        assert!(!fingerprint_matches(Some(&fp(1, 2)), Some(&newer_tool)));
    }

    #[test]
    fn test_fingerprint_deserializes_without_tool_fields() {
        let json = r#"{"source":"c:\\poe\\content.ggpk","size":5,"modified_secs":6}"#;
        let parsed: DataFingerprint = serde_json::from_str(json).unwrap();
        assert_eq!(parsed.tool_size, 0);
        assert_eq!(parsed.size, 5);
    }

    #[test]
    fn test_decide_up_to_date() {
        // No local data -> always regenerate
        assert!(!decide_up_to_date(None, Some("4.1.0"), true));
        assert!(!decide_up_to_date(None, None, false));
        // Steam build (no exe version): fingerprint decides
        assert!(decide_up_to_date(Some("4.1.0"), None, true));
        assert!(!decide_up_to_date(Some("4.1.0"), None, false));
        // Standalone: version match is enough, fingerprint also accepted
        assert!(decide_up_to_date(Some("4.1.0"), Some("4.1.0"), false));
        assert!(!decide_up_to_date(Some("4.0.0"), Some("4.1.0"), false));
        assert!(decide_up_to_date(Some("4.0.0"), Some("4.1.0"), true));
    }

    #[test]
    fn test_get_local_data_version_nonexistent() {
        // This will return None if no data files exist in AppData
        let result = get_local_data_version(true);
        // Can't assert specific value since it depends on system state
        println!("Local PoE2 version: {:?}", result);
    }
}
