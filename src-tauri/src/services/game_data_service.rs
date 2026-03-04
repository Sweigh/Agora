// Game data service - handles game data regeneration via Agora.Json.exe
// Matches C#/Blazor behavior from DataVersionService.cs and AgoraService.cs

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use serde::Deserialize;
use sysinfo::System;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

/// Windows flag to hide console window when spawning processes
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x08000000;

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

    let install_path_normalized = install_path.to_lowercase().replace('/', "\\");

    for process in sys.processes().values() {
        let process_name = process.name().to_string_lossy();

        // Check if this is a PoE process
        if process_names.iter().any(|name| process_name.contains(name)) {
            if let Some(exe_path) = process.exe() {
                if let Some(exe_dir) = exe_path.parent() {
                    let exe_dir_str = exe_dir.to_string_lossy().to_lowercase().replace('/', "\\");
                    if exe_dir_str == install_path_normalized {
                        println!(
                            "[GameData] Found running game process: {} at {}",
                            process_name,
                            exe_dir_str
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

/// Check if local data matches installed game version
/// Returns false (needs update) if:
/// - Either version is missing
/// - Versions don't match
/// - It's a Steam build (no version info = always update)
pub fn is_data_up_to_date(is_poe2: bool, install_path: &str) -> bool {
    let local_version = get_local_data_version(is_poe2);
    let installed_version = get_installed_game_version(is_poe2, install_path);

    match (local_version, installed_version) {
        (Some(local), Some(installed)) => {
            let up_to_date = local == installed;
            println!(
                "[GameData] {} version check: local={}, installed={}, up_to_date={}",
                if is_poe2 { "PoE2" } else { "PoE1" },
                local,
                installed,
                up_to_date
            );
            up_to_date
        }
        (Some(local), None) => {
            // No installed version = Steam build, always update
            println!(
                "[GameData] {} Steam build detected (local version: {}), will update",
                if is_poe2 { "PoE2" } else { "PoE1" },
                local
            );
            false
        }
        (None, _) => {
            // No local version = definitely needs update
            println!(
                "[GameData] {} has no local data, will update",
                if is_poe2 { "PoE2" } else { "PoE1" }
            );
            false
        }
    }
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

    // Run and capture output
    let output = cmd.output()
        .map_err(|e| format!("Failed to run Agora.Json.exe: {}", e))?;

    if output.status.success() {
        let stdout = String::from_utf8_lossy(&output.stdout);
        println!("[GameData] Agora.Json.exe succeeded: {}", stdout.trim());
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
    fn test_get_local_data_version_nonexistent() {
        // This will return None if no data files exist in AppData
        let result = get_local_data_version(true);
        // Can't assert specific value since it depends on system state
        println!("Local PoE2 version: {:?}", result);
    }
}
