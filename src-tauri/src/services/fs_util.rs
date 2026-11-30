// Small file helpers shared by the data/network services:
// - atomic writes (tmp file + rename) so a crash mid-write never leaves a
//   truncated data file behind
// - corrupt-file backup before a service falls back to defaults
// - size-capped append-only logs (char-boundary safe trimming)

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// Logs are trimmed once they exceed this size...
pub const LOG_MAX_BYTES: u64 = 1024 * 1024; // 1 MB
/// ...down to (roughly) the newest this-many bytes.
pub const LOG_KEEP_BYTES: usize = 512 * 1024; // 512 KB

static TMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Write `bytes` to `path` atomically: write a unique sibling `.tmp` file,
/// flush it to disk, then rename it over the target. Readers only ever see
/// the old or the new complete file. Creates the parent directory if needed.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }

    let file_name = path
        .file_name()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "path has no file name"))?;
    let mut tmp_name = file_name.to_os_string();
    tmp_name.push(format!(
        ".{}.{}.tmp",
        std::process::id(),
        TMP_COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    let tmp_path = path.with_file_name(tmp_name);

    let result = (|| {
        let mut file = File::create(&tmp_path)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        rename_with_retry(&tmp_path, path)
    })();

    if result.is_err() {
        let _ = fs::remove_file(&tmp_path);
    }
    result
}

/// `fs::rename` replaces the target on Windows too, but can transiently fail
/// with "access denied" while another process (AV scanner, a reader) has the
/// target open. Retry briefly.
fn rename_with_retry(from: &Path, to: &Path) -> io::Result<()> {
    let mut last_err = None;
    for attempt in 0..5 {
        match fs::rename(from, to) {
            Ok(()) => return Ok(()),
            Err(e) => {
                last_err = Some(e);
                if attempt < 4 {
                    std::thread::sleep(std::time::Duration::from_millis(25 * (attempt + 1)));
                }
            }
        }
    }
    Err(last_err.unwrap_or_else(|| io::Error::new(io::ErrorKind::Other, "rename failed")))
}

/// Copy an unreadable/unparseable data file aside before the caller falls back
/// to defaults, so the next save can't silently destroy the user's data.
/// Uses `<name>.bak`, or `<name>.<timestamp>.bak` if a `.bak` already exists.
/// Returns the backup path on success.
pub fn backup_corrupt_file(path: &Path) -> io::Result<PathBuf> {
    let file_name = path
        .file_name()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "path has no file name"))?
        .to_os_string();

    let mut bak_name = file_name.clone();
    bak_name.push(".bak");
    let mut bak_path = path.with_file_name(bak_name);
    if bak_path.exists() {
        let mut ts_name = file_name;
        ts_name.push(format!(".{}.bak", chrono::Local::now().format("%Y%m%d-%H%M%S")));
        bak_path = path.with_file_name(ts_name);
    }
    fs::copy(path, &bak_path)?;
    Ok(bak_path)
}

/// Byte offset from which to keep the newest ~`keep` bytes of a log, starting
/// at a line boundary. Never splits a UTF-8 character: the cut is placed just
/// after a `\n` (ASCII, always a boundary); if no newline follows the cut, it
/// is moved forward to the next char boundary.
pub fn log_tail_start(bytes: &[u8], keep: usize) -> usize {
    if bytes.len() <= keep {
        return 0;
    }
    let cut = bytes.len() - keep;
    if let Some(i) = bytes[cut..].iter().position(|&b| b == b'\n') {
        return cut + i + 1;
    }
    // No newline in the kept region: advance past UTF-8 continuation bytes
    let mut start = cut;
    while start < bytes.len() && (bytes[start] & 0xC0) == 0x80 {
        start += 1;
    }
    start
}

/// If the file at `path` is larger than `max_bytes`, rewrite it keeping only
/// the newest ~`keep_bytes` (line-aligned, char-boundary safe). Works on raw
/// bytes so a log with invalid UTF-8 can still be trimmed.
/// Returns the new size when trimmed.
pub fn cap_file(path: &Path, max_bytes: u64, keep_bytes: usize) -> Option<usize> {
    let len = fs::metadata(path).ok()?.len();
    if len <= max_bytes {
        return None;
    }
    let bytes = fs::read(path).ok()?;
    let start = log_tail_start(&bytes, keep_bytes);
    let kept = &bytes[start..];
    write_atomic(path, kept).ok()?;
    Some(kept.len())
}

/// Append one line to a size-capped log file (trimmed to the newest
/// `LOG_KEEP_BYTES` once it exceeds `LOG_MAX_BYTES`). Errors are ignored —
/// logging must never break the caller.
pub fn append_capped_log(path: &Path, line: &str) {
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    cap_file(path, LOG_MAX_BYTES, LOG_KEEP_BYTES);
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(file, "{}", line);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "agora_fs_util_{}_{}_{}",
            name,
            std::process::id(),
            TMP_COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn write_atomic_creates_and_replaces() {
        let dir = temp_dir("atomic");
        let path = dir.join("sub").join("data.json");
        write_atomic(&path, b"first").unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"first");
        write_atomic(&path, b"second, longer").unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"second, longer");
        // No tmp files left behind
        let leftovers: Vec<_> = fs::read_dir(path.parent().unwrap())
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().ends_with(".tmp"))
            .collect();
        assert!(leftovers.is_empty());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn backup_corrupt_file_never_overwrites_existing_backup() {
        let dir = temp_dir("backup");
        let path = dir.join("History.json");
        fs::write(&path, b"{broken").unwrap();
        let bak1 = backup_corrupt_file(&path).unwrap();
        assert_eq!(bak1.file_name().unwrap(), "History.json.bak");
        fs::write(&path, b"{broken again").unwrap();
        let bak2 = backup_corrupt_file(&path).unwrap();
        assert_ne!(bak1, bak2);
        assert_eq!(fs::read(&bak1).unwrap(), b"{broken");
        assert_eq!(fs::read(&bak2).unwrap(), b"{broken again");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn log_tail_start_is_line_aligned() {
        let text = b"line one\nline two\nline three\n";
        let start = log_tail_start(text, 15);
        assert_eq!(&text[start..], b"line three\n");
        assert_eq!(log_tail_start(text, 1000), 0);
    }

    #[test]
    fn log_tail_start_multibyte_at_cut_point() {
        // Every char is 3 bytes ("—"), no newlines: any cut that isn't a
        // multiple of 3 lands inside a character.
        let text = "—".repeat(100);
        let bytes = text.as_bytes();
        for keep in [1usize, 2, 4, 5, 151, 299] {
            let start = log_tail_start(bytes, keep);
            assert!(text.is_char_boundary(start), "keep={} start={}", keep, start);
            assert!(std::str::from_utf8(&bytes[start..]).is_ok());
        }
    }

    #[test]
    fn cap_file_trims_multibyte_log_at_midpoint() {
        let dir = temp_dir("cap");
        let path = dir.join("log.txt");
        // ~2 KB of lines containing multibyte text, midpoint inside a char
        let mut content = String::new();
        for i in 0..60 {
            content.push_str(&format!("[{}] Mod: 'Adds 1 to 2 Fire Damage — ünïcødé ✓'\n", i));
        }
        fs::write(&path, &content).unwrap();
        let new_len = cap_file(&path, 1000, 500).unwrap();
        let trimmed = fs::read(&path).unwrap();
        assert_eq!(trimmed.len(), new_len);
        assert!(new_len <= 500);
        let s = String::from_utf8(trimmed).unwrap();
        assert!(s.starts_with('['), "should start at a line boundary: {:?}", &s[..20]);
        assert!(s.ends_with("✓'\n"));
        // Below the cap: untouched
        assert!(cap_file(&path, 1000, 500).is_none());
        let _ = fs::remove_dir_all(&dir);
    }
}
