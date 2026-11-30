// Tier validation service - structured logging and per-session tracking
// for mod tier data augmentation results.
//
// Replaces ad-hoc println! logging with:
// 1. Structured log file: %APPDATA%\Agora\tier_validation_log.txt
// 2. In-memory session summary (counters + recent events)
// 3. Tauri command to expose summary to frontend

use chrono::Local;
use once_cell::sync::Lazy;
use serde::Serialize;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;
use std::sync::RwLock;

/// Severity levels for validation events
#[derive(Debug, Clone, Copy, PartialEq)]
#[allow(dead_code)]
pub enum ValidationSeverity {
    Info,
    Warning,
    Error,
}

impl ValidationSeverity {
    fn as_str(&self) -> &'static str {
        match self {
            ValidationSeverity::Info => "INFO",
            ValidationSeverity::Warning => "WARN",
            ValidationSeverity::Error => "ERROR",
        }
    }

    fn as_lower(&self) -> &'static str {
        match self {
            ValidationSeverity::Info => "info",
            ValidationSeverity::Warning => "warning",
            ValidationSeverity::Error => "error",
        }
    }
}

/// A single validation event for frontend display
#[derive(Debug, Clone, Serialize)]
pub struct TierValidationEvent {
    pub severity: String,
    pub mod_name: String,
    pub message: String,
}

/// Aggregate session summary — reset per item parse, accumulates across mods
#[derive(Debug, Clone, Default, Serialize)]
pub struct TierValidationSummary {
    pub total_mods_processed: u32,
    pub mods_with_tier_data: u32,
    pub mods_missing_tier_data: u32,
    pub divisor_rejected: u32,
    pub value_out_of_range: u32,
    pub tier_range_not_encompassed: u32,
    pub stat_position_mismatch: u32,
    pub successful_augmentations: u32,
    pub recent_events: Vec<TierValidationEvent>,
}

const MAX_RECENT_EVENTS: usize = 50;
const MAX_LOG_SIZE: u64 = 1_048_576; // 1 MB

static VALIDATION_SUMMARY: Lazy<RwLock<TierValidationSummary>> =
    Lazy::new(|| RwLock::new(TierValidationSummary::default()));

fn get_log_path() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("Agora")
        .join("tier_validation_log.txt")
}

/// Write a validation event to the log file and update in-memory summary
pub fn log_event(severity: ValidationSeverity, mod_name: &str, message: &str) {
    // Append to log file
    let path = get_log_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(&path) {
        let timestamp = Local::now().format("%Y-%m-%d %H:%M:%S%.3f");
        let _ = writeln!(
            file,
            "[{}] [{}] [{}] {}",
            timestamp,
            severity.as_str(),
            mod_name,
            message
        );
    }

    // Also print to stdout for dev console visibility
    println!(
        "[TierValidation] [{}] [{}] {}",
        severity.as_str(),
        mod_name,
        message
    );

    // Update in-memory recent events
    if let Ok(mut summary) = VALIDATION_SUMMARY.write() {
        let event = TierValidationEvent {
            severity: severity.as_lower().to_string(),
            mod_name: mod_name.to_string(),
            message: message.to_string(),
        };
        summary.recent_events.push(event);
        if summary.recent_events.len() > MAX_RECENT_EVENTS {
            summary.recent_events.remove(0);
        }
    }
}

// --- Counter increment functions ---

pub fn inc_total_processed() {
    if let Ok(mut s) = VALIDATION_SUMMARY.write() {
        s.total_mods_processed += 1;
    }
}

pub fn inc_with_tier_data() {
    if let Ok(mut s) = VALIDATION_SUMMARY.write() {
        s.mods_with_tier_data += 1;
    }
}

pub fn inc_missing_tier_data() {
    if let Ok(mut s) = VALIDATION_SUMMARY.write() {
        s.mods_missing_tier_data += 1;
    }
}

pub fn inc_divisor_rejected() {
    if let Ok(mut s) = VALIDATION_SUMMARY.write() {
        s.divisor_rejected += 1;
    }
}

pub fn inc_value_out_of_range() {
    if let Ok(mut s) = VALIDATION_SUMMARY.write() {
        s.value_out_of_range += 1;
    }
}

pub fn inc_tier_range_not_encompassed() {
    if let Ok(mut s) = VALIDATION_SUMMARY.write() {
        s.tier_range_not_encompassed += 1;
    }
}

pub fn inc_stat_position_mismatch() {
    if let Ok(mut s) = VALIDATION_SUMMARY.write() {
        s.stat_position_mismatch += 1;
    }
}

pub fn inc_successful() {
    if let Ok(mut s) = VALIDATION_SUMMARY.write() {
        s.successful_augmentations += 1;
    }
}

/// Reset the per-session summary (call when a new item is parsed)
pub fn reset_summary() {
    if let Ok(mut s) = VALIDATION_SUMMARY.write() {
        *s = TierValidationSummary::default();
    }
}

/// Get the current session summary
pub fn get_summary() -> TierValidationSummary {
    VALIDATION_SUMMARY
        .read()
        .map(|s| s.clone())
        .unwrap_or_default()
}

/// Truncate the log file if it exceeds MAX_LOG_SIZE, keeping the newest
/// MAX_LOG_SIZE / 2 bytes from a line boundary.
///
/// Previously this sliced `contents[len/2..]` on a String, which panics when the
/// midpoint is not a UTF-8 char boundary (mod text contains "—" etc.) — and since
/// the log stayed > 1 MB, it would panic again on every launch. The shared helper
/// works on raw bytes and always cuts just after a newline.
pub fn truncate_if_large() {
    let path = get_log_path();
    if let Some(new_len) = super::fs_util::cap_file(&path, MAX_LOG_SIZE, (MAX_LOG_SIZE / 2) as usize) {
        println!("[TierValidation] Log file truncated to {} bytes", new_len);
    }
}

#[cfg(test)]
mod tests {
    use super::super::fs_util;

    /// Regression: the old truncation sliced a String at byte len/2 and panicked
    /// when that byte was inside a multibyte character.
    #[test]
    fn truncation_is_safe_with_multibyte_text_at_midpoint() {
        // 20 + 3 ("—") + 20 = 43 bytes; len/2 = 21 is the 2nd byte of "—"
        let content = format!("{}—\n[INFO] newest line\n", "a".repeat(20));
        assert_eq!(content.len(), 43);
        let mid = content.len() / 2;
        assert!(!content.is_char_boundary(mid), "test setup: midpoint must split a char");

        let bytes = content.as_bytes();
        let keep = bytes.len() - mid;
        let start = fs_util::log_tail_start(bytes, keep);
        assert!(content.is_char_boundary(start));
        assert_eq!(&content[start..], "[INFO] newest line\n");

        // End-to-end through the same helper truncate_if_large() uses
        let dir = std::env::temp_dir().join(format!("agora_tier_trunc_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("tier_validation_log.txt");
        std::fs::write(&path, &content).unwrap();
        assert!(fs_util::cap_file(&path, 10, keep).is_some());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "[INFO] newest line\n");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
