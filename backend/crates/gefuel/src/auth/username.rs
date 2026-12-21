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

/// Names that sound official, refused for new accounts made through an
/// invitation or a sign-up at the identity provider. *Why: nobody should
/// pose as the instance or its operator.* Existing accounts (the first admin
/// is `admin`) are not affected.
const RESERVED: &[&str] = &[
    "admin",
    "administrator",
    "admins",
    "root",
    "system",
    "sysadmin",
    "superuser",
    "gefuel",
    "support",
    "help",
    "helpdesk",
    "security",
    "owner",
    "operator",
    "moderator",
    "staff",
    "official",
    "postmaster",
    "webmaster",
    "hostmaster",
    "abuse",
    "noreply",
    "no-reply",
    "api",
    "null",
    "undefined",
    "anonymous",
    "nobody",
];

/// Whether a (canonical) username is kept back for new accounts.
#[must_use]
pub fn is_reserved(username: &str) -> bool {
    RESERVED.contains(&username)
}

/// A username made from a hint (the identity provider's `preferred_username`
/// or email): the part before an `@`, lower-cased, other characters replaced
/// by `-`, at most 50 characters (room for a number appended to make it
/// unique); `user` when nothing is left.
#[must_use]
pub fn suggest(hint: Option<&str>) -> String {
    let hint = hint.unwrap_or_default();
    let local = hint.split('@').next().unwrap_or_default();
    let cleaned: String = local
        .trim()
        .chars()
        .map(|c| {
            let c = c.to_ascii_lowercase();
            if c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '.' | '_' | '-') {
                c
            } else {
                '-'
            }
        })
        .take(50)
        .collect();
    let cleaned = cleaned.trim_matches(['-', '.', '_']);
    if cleaned.is_empty() {
        "user".to_owned()
    } else {
        cleaned.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn official_sounding_names_are_reserved() {
        for name in ["admin", "root", "gefuel", "support", "system"] {
            assert!(is_reserved(name), "{name}");
        }
        for name in ["dana", "admin-2", "user", "anna.muster"] {
            assert!(!is_reserved(name), "{name}");
        }
        for name in RESERVED {
            assert_eq!(canonical(name).as_deref(), Some(*name), "canonical form");
        }
    }

    #[test]
    fn suggestions_are_valid_usernames() {
        assert_eq!(suggest(Some("Dana.K")), "dana.k");
        assert_eq!(suggest(Some("dana@example.org")), "dana");
        assert_eq!(suggest(Some("Jürgen Müller")), "j-rgen-m-ller");
        assert_eq!(suggest(Some("@@")), "user");
        assert_eq!(suggest(None), "user");
        assert_eq!(suggest(Some(&"x".repeat(200))).len(), 50);
        for hint in ["Dana.K", "a b c", "---", "\u{212a}", "x@y"] {
            assert!(canonical(&suggest(Some(hint))).is_some(), "{hint}");
        }
    }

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
