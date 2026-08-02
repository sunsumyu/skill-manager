use std::cmp;
use std::path::PathBuf;

/// Truncate a string to a maximum number of characters (not bytes).
///
/// This safely handles multibyte UTF-8 characters like CJK, emoji, etc.
/// Unlike `&str[..n]` byte slicing, this will never panic on partial characters.
///
/// # Examples
///
/// ```
/// use skill_manager::core::utils::truncate_str;
///
/// let s = "Hello 你好 🌍";
/// assert_eq!(truncate_str(s, 7), "Hello 你你好");
/// assert_eq!(truncate_str(s, 10), "Hello 你好 🌍"); // unchanged
/// assert_eq!(truncate_str(s, 0), "");
/// ```
pub fn truncate_str(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        s.to_string()
    } else {
        s.chars().take(max_chars).collect()
    }
}

/// Truncate a string with ellipsis for clarity.
///
/// Returns the string if it's already short enough; otherwise, adds "..." and truncates
/// to max_chars - 3 to account for the ellipsis.
///
/// # Examples
///
/// ```
/// use skill_manager::core::utils::truncate_with_ellipsis;
///
/// assert_eq!(truncate_with_ellipsis("Hello", 10), "Hello");
/// assert_eq!(truncate_with_ellipsis("你好 世界", 5), "你好...");
/// ```
pub fn truncate_with_ellipsis(s: &str, max_chars: usize) -> String {
    let chars = s.chars().collect::<Vec<_>>();
    if chars.len() <= max_chars {
        s.to_string()
    } else {
        let truncated: String = chars.iter().take(max_chars.saturating_sub(3)).collect();
        format!("{}...", truncated)
    }
}

/// Calculate the visual width of a string for wide character support.
///
/// Uses Unicode East Asian Width utility for proper counting of wide chars.
pub fn str_width(s: &str) -> usize {
    s.chars()
        .map(|c| if is_wide_char(c) { 2 } else { 1 })
        .sum()
}

fn is_wide_char(c: char) -> bool {
    match c {
        // Full-width characters (East Asian Width: F)
        '\u{1100}'..='\u{115f}' // Hangul Jamo
        | '\u{2329}'..='\u{232a}' // brackets
        | '\u{2e80}'..='\u{2eff}' // CJK radicals
        | '\u{3000}'..='\u{303f}' // CJK punctuation
        | '\u{3040}'..='\u{309f}' // Hiragana
        | '\u{30a0}'..='\u{30ff}' // Katakana
        | '\u{3100}'..='\u{312f}' // Bopomofo
        | '\u{31a0}'..='\u{31bf}' // Bopomofo extended
        | '\u{3200}'..='\u{32ff}' // CJK symbols and punctuation
        | '\u{3300}'..='\u{33ff}' // CJK compatibility
        | '\u{3400}'..='\u{4dbf}' // CJK extension A
        | '\u{4e00}'..='\u{9fff}' // CJK unified ideographs
        | '\u{ac00}'..='\u{d7af}' // Hangul syllables
        | '\u{d7b0}'..='\u{d7ff}' // Hangul jamo extended-B
        | '\u{f900}'..='\u{faff}' // CJK compatibility ideographs
        | '\u{2f800}'..='\u{2fa1f}' // CJK compatibility ideographs supplement
        | '\u{30000}'..='\u{3134f}' // CJK unified ideographs extension B
        | '\u{2b740}'..='\u{2b81f}' // CJK unified ideographs extension C
        | '❤' => true,
        _ => false,
    }
}

/// Get the user's home directory (HOME or USERPROFILE).
pub fn home_dir() -> PathBuf {
    std::env::var("HOME")
        .or_else(|_| std::env::var("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("."))
}

/// Expand a leading `~` (or `~\`) to the home directory.
pub fn expand_tilde(path: &str) -> PathBuf {
    if path == "~" {
        return home_dir();
    }
    if let Some(rest) = path.strip_prefix("~/").or_else(|| path.strip_prefix("~\\")) {
        return home_dir().join(rest);
    }
    PathBuf::from(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_truncate_str_ascii() {
        assert_eq!(truncate_str("Hello", 3), "Hel");
        assert_eq!(truncate_str("Hello", 10), "Hello");
        assert_eq!(truncate_str("", 5), "");
    }

    #[test]
    fn test_truncate_str_cjk() {
        assert_eq!(truncate_str("你好世界", 2), "你好");
        assert_eq!(truncate_str("你好世界", 4), "你好世界");
        assert_eq!(truncate_str("你好世界", 10), "你好世界");
    }

    #[test]
    fn test_truncate_str_mixed() {
        assert_eq!(truncate_str("Hello你好👋", 5), "Hello");
        assert_eq!(truncate_str("Hello你好👋", 6), "Hello你");
        assert_eq!(truncate_str("Hello你好👋", 7), "Hello你好");
    }

    #[test]
    fn test_truncate_with_ellipsis() {
        assert_eq!(truncate_with_ellipsis("Short", 10), "Short");
        assert_eq!(truncate_with_ellipsis("Hello", 5), "Hello");
        assert_eq!(truncate_with_ellipsis("你好世界", 5), "你好世界");
        assert_eq!(truncate_with_ellipsis("Hello你好👋", 4), "H...");
    }

    #[test]
    fn test_truncate_edge_cases() {
        assert_eq!(truncate_str("a", 0), "");
        assert_eq!(truncate_str("", 0), "");
        assert_eq!(truncate_str("", 10), "");
    }

    #[test]
    fn test_str_width() {
        assert_eq!(str_width("a"), 1);
        assert_eq!(str_width("あ"), 2);
        assert_eq!(str_width("こんにちは"), 10);
        assert_eq!(str_width("Hello 👋"), 7);
    }
}
