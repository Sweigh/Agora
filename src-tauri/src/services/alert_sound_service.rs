//! The user's own alert sounds for live searches (Live → Alert settings).
//!
//! An imported file is COPIED into `%APPDATA%\Agora\Sounds\` (so the original
//! can move), and the frontend plays it by name: `read` returns the bytes,
//! which the Live tab decodes with WebAudio. Agora ships no such files: what
//! the user imports stays on their machine.

use std::path::{Path, PathBuf};

/// Formats WebView2 can decode
pub const EXTENSIONS: &[&str] = &["wav", "mp3", "ogg", "m4a"];
pub const MAX_BYTES: u64 = 5 * 1024 * 1024;
pub const MAX_SOUNDS: usize = 50;

fn sounds_dir() -> Result<PathBuf, String> {
    let dir = dirs::config_dir().ok_or("no AppData folder")?.join("Agora").join("Sounds");
    std::fs::create_dir_all(&dir).map_err(|e| format!("couldn't create the Sounds folder: {}", e))?;
    Ok(dir)
}

fn has_sound_extension(name: &str) -> bool {
    Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()))
}

/// A safe file name: letters, digits, space, `.`, `-`, `_` only; no leading
/// dot; at most 80 characters before the extension
fn sanitize(name: &str) -> Option<String> {
    let path = Path::new(name);
    let stem = path.file_stem()?.to_str()?;
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    let clean: String = stem
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || matches!(c, ' ' | '-' | '_' | '.') { c } else { '_' })
        .collect::<String>()
        .trim_matches(|c: char| c == '.' || c == ' ')
        .chars()
        .take(80)
        .collect();
    let clean = if clean.is_empty() { "sound".to_string() } else { clean };
    Some(format!("{}.{}", clean, ext))
}

/// The stored file for a name, only if it is exactly a file in the Sounds folder
/// (no paths, no `..`)
fn stored_path(name: &str) -> Result<PathBuf, String> {
    if name.is_empty() || name.contains(['/', '\\', ':']) || name.starts_with('.') || !has_sound_extension(name) {
        return Err("not a sound name".into());
    }
    let path = sounds_dir()?.join(name);
    if !path.is_file() {
        return Err(format!("sound \"{}\" not found", name));
    }
    Ok(path)
}

/// The imported sounds' file names, A–Z
pub fn list() -> Vec<String> {
    let Ok(dir) = sounds_dir() else { return Vec::new() };
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .map(|rd| {
            rd.filter_map(|e| e.ok())
                .filter(|e| e.path().is_file())
                .filter_map(|e| e.file_name().to_str().map(String::from))
                .filter(|n| has_sound_extension(n) && !n.starts_with('.'))
                .collect()
        })
        .unwrap_or_default();
    names.sort_by_key(|n| n.to_lowercase());
    names
}

/// Copy a user-picked file in; returns its stored name (made unique)
pub fn import(source: &str) -> Result<String, String> {
    let src = Path::new(source);
    let file_name = src.file_name().and_then(|n| n.to_str()).ok_or("not a file")?;
    if !has_sound_extension(file_name) {
        return Err(format!("Unsupported file type. Use {}.", EXTENSIONS.join(", ")));
    }
    let meta = std::fs::metadata(src).map_err(|e| format!("couldn't read the file: {}", e))?;
    if !meta.is_file() {
        return Err("not a file".into());
    }
    if meta.len() > MAX_BYTES {
        return Err(format!("The file is larger than {} MB; alert sounds should be short.", MAX_BYTES / 1024 / 1024));
    }
    if list().len() >= MAX_SOUNDS {
        return Err(format!("At most {} sounds; remove one first.", MAX_SOUNDS));
    }
    let name = sanitize(file_name).ok_or("not a file name")?;
    let dir = sounds_dir()?;
    let unique = unique_name(&dir, &name);
    let bytes = std::fs::read(src).map_err(|e| format!("couldn't read the file: {}", e))?;
    super::fs_util::write_atomic(&dir.join(&unique), &bytes).map_err(|e| format!("couldn't save the sound: {}", e))?;
    Ok(unique)
}

fn unique_name(dir: &Path, name: &str) -> String {
    if !dir.join(name).exists() {
        return name.to_string();
    }
    let p = Path::new(name);
    let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("sound");
    let ext = p.extension().and_then(|s| s.to_str()).unwrap_or("wav");
    (2..)
        .map(|i| format!("{} ({}).{}", stem, i, ext))
        .find(|n| !dir.join(n).exists())
        .unwrap_or_else(|| name.to_string())
}

pub fn read(name: &str) -> Result<Vec<u8>, String> {
    std::fs::read(stored_path(name)?).map_err(|e| format!("couldn't read the sound: {}", e))
}

pub fn delete(name: &str) -> Result<(), String> {
    std::fs::remove_file(stored_path(name)?).map_err(|e| format!("couldn't remove the sound: {}", e))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_sanitized() {
        assert_eq!(sanitize("My Alert!.MP3").as_deref(), Some("My Alert_.mp3"));
        assert_eq!(sanitize("..evil.wav").as_deref(), Some("evil.wav"));
        assert_eq!(sanitize("tone.ogg").as_deref(), Some("tone.ogg"));
    }

    #[test]
    fn only_sound_files_by_plain_name() {
        assert!(has_sound_extension("a.WAV"));
        assert!(!has_sound_extension("a.exe"));
        assert!(stored_path("../AgoraTauri.json").is_err());
        assert!(stored_path("..\\x.wav").is_err());
        assert!(stored_path("C:x.wav").is_err());
        assert!(stored_path(".hidden.wav").is_err());
    }
}
