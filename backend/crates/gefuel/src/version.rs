//! Release numbers (`0.6.0`), compared as numbers and never as text.

/// The version of this build as `Cargo.toml` has it, while in preparation with `-dev`.
pub const FULL: &str = env!("CARGO_PKG_VERSION");

/// The releases with a list of changes, newest first. The lists themselves are in the web app
/// (`src/lib/news/news.ts`), in the same order and without these numbers: its files are public, and
/// only signed-in users are told the version. `scripts/repo-check.sh` compares how many there are.
pub const NEWS: [&str; 21] = [
    "0.25.0", // news
    "0.24.0", // news
    "0.23.0", // news
    "0.22.0", // news
    "0.21.0", // news
    "0.20.0", // news
    "0.19.0", // news
    "0.18.0", // news
    "0.17.0", // news
    "0.16.0", // news
    "0.15.0", // news
    "0.14.0", // news
    "0.13.0", // news
    "0.12.0", // news
    "0.11.0", // news
    "0.10.0", // news
    "0.9.0",  // news
    "0.7.0",  // news
    "0.6.0",  // news
    "0.5.0",  // news
    "0.4.0",  // news
];

/// A release: major, minor, patch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Release([u32; 3]);

impl Release {
    /// `X.Y.Z`: plain numbers of up to 5 digits, nothing before or after them.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let mut parts = text.split('.').map(|part| {
            let plain = (1..=5).contains(&part.len()) && part.bytes().all(|b| b.is_ascii_digit());
            let leading_zero = part.len() > 1 && part.starts_with('0');
            (plain && !leading_zero).then(|| part.parse().ok())?
        });
        let release = [parts.next()??, parts.next()??, parts.next()??];
        parts.next().is_none().then_some(Self(release))
    }
}

/// The release this build is, or becomes (without `-dev`).
#[must_use]
pub fn running() -> &'static str {
    FULL.split(['-', '+']).next().unwrap_or(FULL)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn releases_are_compared_as_numbers() {
        let release = |text| Release::parse(text).unwrap();
        assert!(release("0.10.0") > release("0.9.9"));
        assert!(release("1.0.0") > release("0.99.99"));
        assert_eq!(release("0.6.0"), release("0.6.0"));
        for text in [
            "",
            "0.6",
            "0.6.0.1",
            "0.6.0-dev",
            "v0.6.0",
            "0.06.0",
            " 0.6.0",
            "0.6.",
            "0.6.+1",
            "0.6.123456",
        ] {
            assert_eq!(Release::parse(text), None, "{text:?}");
        }
    }

    #[test]
    fn the_releases_with_news_are_in_order_and_out() {
        let releases = NEWS.map(|text| Release::parse(text).unwrap());
        assert!(releases.is_sorted_by(|newer, older| newer > older));
        assert!(releases[0] <= Release::parse(running()).unwrap());
    }

    #[test]
    fn the_running_version_is_a_release() {
        assert!(Release::parse(running()).is_some());
        assert!(FULL.starts_with(running()));
    }
}
