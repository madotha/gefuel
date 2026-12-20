//! Usernames: lower-case ASCII letters, digits, `.`, `_` and `-`, 1 to 64
//! characters. Input is accepted in any case and stored lower-case; the
//! database checks the same rule.
//!
//! *Why ASCII only: Unicode case folding differs between Rust and PostgreSQL
//! (and between versions), and look-alike letters would allow confusing names.*

pub const MAX_CHARS: usize = 64;

/// The canonical form of a typed username, or `None` if it breaks the rules.
#[must_use]
pub fn canonical(typed: &str) -> Option<String> {
    let lower = typed.trim().to_ascii_lowercase();
    let valid = (1..=MAX_CHARS).contains(&lower.len())
        && lower.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'.' | b'_' | b'-')
        });
    valid.then_some(lower)
}

/// The key for counting failures: the canonical form, or for input that can
/// never be a username, the trimmed input with ASCII letters lower-cased (it
/// still needs a stable key, so such attempts are paused like any other).
#[must_use]
pub fn failure_key(typed: &str) -> String {
    canonical(typed).unwrap_or_else(|| typed.trim().to_ascii_lowercase())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rules() {
        assert_eq!(canonical(" Alice.B_c-1 ").as_deref(), Some("alice.b_c-1"));
        assert_eq!(
            canonical(&"a".repeat(64)).as_deref(),
            Some("a".repeat(64).as_str())
        );
        assert_eq!(canonical(&"a".repeat(65)), None);
        assert_eq!(canonical(""), None);
        assert_eq!(canonical("   "), None);
        // Non-ASCII, including letters that lower-case to ASCII (Kelvin sign).
        assert_eq!(canonical("\u{212a}elvin"), None);
        assert_eq!(canonical("jürgen"), None);
        assert_eq!(canonical("a b"), None);
        assert_eq!(canonical("a@b"), None);
        assert_eq!(failure_key(" ADMIN "), "admin");
        assert_eq!(failure_key("Jürgen"), "jürgen");
    }
}
