// Item parsing module for AgoraTauri
// Ports the C# parsing logic from Agora.Library

pub mod item_data;
pub mod item_flag;
pub mod item_modifier;
pub mod affix_flag;
pub mod mod_filter;
pub mod pseudo_stats;

pub use item_data::ItemData;
pub use item_flag::ItemFlag;
pub use item_modifier::ItemModifier;
pub use affix_flag::AffixFlag;
pub use mod_filter::{ModFilter, FilterEntry, FilterResult, normalize_mod_text};
pub use pseudo_stats::PseudoStats;

/// Section delimiter used in PoE clipboard format
pub const ITEM_DELIMITER: &str = "--------";

/// Normalize line endings (CRLF -> LF)
pub fn normalize_line_endings(text: &str) -> String {
    text.replace("\r\n", "\n")
}

/// Split clipboard text into sections by delimiter
pub fn split_sections(text: &str) -> Vec<&str> {
    text.split(ITEM_DELIMITER)
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .collect()
}
