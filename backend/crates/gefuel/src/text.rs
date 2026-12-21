//! Checks for short texts people see (display names, notes, the instance
//! name): no control characters, and no invisible Unicode format characters
//! (category Cf: bidirectional overrides and isolates, zero-width characters,
//! the byte order mark, tag characters …) that could make a name look like
//! another one or reorder the text around it.

/// Whether `c` must not appear in a text shown to others.
#[must_use]
pub fn is_hidden(c: char) -> bool {
    c.is_control() || is_format(c)
}

/// Whether the text has a character that [`is_hidden`].
#[must_use]
pub fn has_hidden(text: &str) -> bool {
    text.chars().any(is_hidden)
}

/// Unicode general category Cf (format characters), Unicode 16.
fn is_format(c: char) -> bool {
    matches!(
        u32::from(c),
        0x00AD
            | 0x0600..=0x0605
            | 0x061C
            | 0x06DD
            | 0x070F
            | 0x0890..=0x0891
            | 0x08E2
            | 0x180E
            | 0x200B..=0x200F
            | 0x202A..=0x202E
            | 0x2060..=0x2064
            | 0x2066..=0x206F
            | 0xFEFF
            | 0xFFF9..=0xFFFB
            | 0x110BD
            | 0x110CD
            | 0x13430..=0x1343F
            | 0x1BCA0..=0x1BCA3
            | 0x1D173..=0x1D17A
            | 0xE0001
            | 0xE0020..=0xE007F
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn control_and_format_characters_are_hidden() {
        for c in [
            '\u{0}',
            '\n',
            '\u{7f}',
            '\u{ad}',
            '\u{200b}',
            '\u{200d}',
            '\u{200e}',
            '\u{200f}',
            '\u{202a}',
            '\u{202e}',
            '\u{2066}',
            '\u{2069}',
            '\u{feff}',
            '\u{e0041}',
        ] {
            assert!(is_hidden(c), "{:04x}", u32::from(c));
        }
        for c in ['a', 'Z', ' ', 'ä', 'ß', 'é', '名', '-', '\u{1f600}'] {
            assert!(!is_hidden(c), "{c}");
        }
        assert!(has_hidden("admin\u{202e}nimda"));
        assert!(!has_hidden("Anna Muster"));
    }
}
