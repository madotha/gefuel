//! Session tokens and the session cookie.
//!
//! The cookie holds 32 random bytes (base64url, 43 characters); the database
//! holds only their SHA-256, so a database dump cannot be used to log in.

use axum::http::{HeaderMap, HeaderValue, header};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use sha2::{Digest, Sha256};
use time::Duration;

use crate::secret::Secret;

/// Without use, a session ends after this time (each use extends it).
pub const IDLE_LIFETIME: Duration = Duration::days(30);
/// A session ends after this time, used or not.
pub const ABSOLUTE_LIFETIME: Duration = Duration::days(180);
/// Step-up: the second factor (and later single sign-on links and tokens) can
/// be changed only this long after the password was typed.
pub const STEP_UP_WINDOW: Duration = Duration::minutes(10);
/// A password step waiting for its TOTP code lives this long from its start,
/// never extended (kept in step with the SQL in `db::sessions`).
pub const PENDING_LIFETIME: Duration = Duration::minutes(5);
/// Wrong codes a password step may take; then it ends and the password is
/// needed again.
pub const PENDING_CODE_ATTEMPTS: i32 = 3;
/// `last_seen_at` is written at most this often, not on every request.
pub const TOUCH_INTERVAL: Duration = Duration::minutes(1);

const TOKEN_BYTES: usize = 32;
const TOKEN_CHARS: usize = 43;

/// A session token as it travels in the cookie.
#[derive(Debug, Clone)]
pub struct Token(Secret<String>);

impl Token {
    /// 32 bytes from the operating system's CSPRNG (via `rand`'s thread RNG,
    /// which is seeded from it and cryptographically secure).
    #[must_use]
    pub fn generate() -> Self {
        let mut bytes = [0u8; TOKEN_BYTES];
        rand::fill(&mut bytes);
        Self(Secret::new(URL_SAFE_NO_PAD.encode(bytes)))
    }

    /// Accepts only the exact shape we issue; anything else is not a token.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        let valid = value.len() == TOKEN_CHARS
            && value
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
        valid.then(|| Self(Secret::new(value.to_owned())))
    }

    /// What the database stores and looks up.
    #[must_use]
    pub fn hash(&self) -> Vec<u8> {
        Sha256::digest(self.0.expose().as_bytes()).to_vec()
    }

    /// The token itself: for the cookie, or for the one answer that hands an
    /// invitation link to its creator. Never logged or stored.
    #[must_use]
    pub fn expose(&self) -> &str {
        self.0.expose()
    }
}

/// Name and flags of the session cookie, derived from `PUBLIC_URL` (never from
/// the `Host` header).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SessionCookie {
    pub name: &'static str,
    pub secure: bool,
}

impl SessionCookie {
    /// `https://`: `__Host-gefuel_session` with `Secure` (the prefix makes the
    /// browser insist on `Secure`, `Path=/` and no `Domain`, so a sibling
    /// subdomain cannot set or overwrite it). `http://localhost` (development
    /// only, see `PUBLIC_URL`): `gefuel_session` without `Secure`, because
    /// browsers refuse `__Host-` cookies without it.
    #[must_use]
    pub fn for_public_url(public_url: &str) -> Self {
        if public_url.starts_with("https://") {
            Self {
                name: "__Host-gefuel_session",
                secure: true,
            }
        } else {
            Self {
                name: "gefuel_session",
                secure: false,
            }
        }
    }

    /// The cookie of a login on its way through the identity provider
    /// (`__Host-gefuel_flow`, 10 minutes). It binds the callback to the browser
    /// that started the login. Same flags as the session cookie: `SameSite=Lax`
    /// is sent along on the provider's top-level redirect back to the app.
    #[must_use]
    pub fn flow_for_public_url(public_url: &str) -> Self {
        if public_url.starts_with("https://") {
            Self {
                name: "__Host-gefuel_flow",
                secure: true,
            }
        } else {
            Self {
                name: "gefuel_flow",
                secure: false,
            }
        }
    }

    /// `Set-Cookie` for a new session that the browser may keep for `max_age`.
    #[must_use]
    pub fn set(&self, token: &Token, max_age: Duration) -> HeaderValue {
        self.header(token.expose(), max_age.whole_seconds().max(0))
    }

    /// `Set-Cookie` that removes the cookie.
    #[must_use]
    pub fn clear(&self) -> HeaderValue {
        self.header("", 0)
    }

    fn header(&self, value: &str, max_age: i64) -> HeaderValue {
        let secure = if self.secure { "; Secure" } else { "" };
        HeaderValue::from_str(&format!(
            "{}={value}; Path=/; Max-Age={max_age}; HttpOnly; SameSite=Lax{secure}",
            self.name
        ))
        .expect("cookie header is ASCII")
    }

    /// Whether the request carries our cookie at all (valid or not).
    #[must_use]
    pub fn present(&self, headers: &HeaderMap) -> bool {
        self.values(headers).next().is_some()
    }

    /// The token from the request. More than one cookie with our name (cookie
    /// tossing) or a value of the wrong shape counts as no token.
    #[must_use]
    pub fn read(&self, headers: &HeaderMap) -> Option<Token> {
        let mut values = self.values(headers);
        let first = values.next()?;
        if values.next().is_some() {
            return None;
        }
        Token::parse(first)
    }

    fn values<'a>(&'a self, headers: &'a HeaderMap) -> impl Iterator<Item = &'a str> + 'a {
        headers
            .get_all(header::COOKIE)
            .iter()
            .filter_map(|value| value.to_str().ok())
            .flat_map(|value| value.split(';'))
            .filter_map(|pair| pair.trim().split_once('='))
            .filter(|(name, _)| *name == self.name)
            .map(|(_, value)| value.trim())
    }
}

/// The `User-Agent` as shown in the session list: printable ASCII only, at most
/// 200 characters. *Why: it is shown to people and must not carry markup or
/// control characters.*
#[must_use]
pub fn short_user_agent(headers: &HeaderMap) -> Option<String> {
    let value = headers.get(header::USER_AGENT)?.as_bytes();
    let text: String = value
        .iter()
        .filter(|b| (0x20..0x7f).contains(*b) && !matches!(b, b'<' | b'>' | b'"' | b'\\'))
        .take(200)
        .map(|b| char::from(*b))
        .collect();
    let text = text.trim().to_owned();
    (!text.is_empty()).then_some(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cookie_headers(values: &[&str]) -> HeaderMap {
        let mut headers = HeaderMap::new();
        for value in values {
            headers.append(header::COOKIE, HeaderValue::from_str(value).unwrap());
        }
        headers
    }

    #[test]
    fn tokens_are_random_and_well_formed() {
        let a = Token::generate();
        let b = Token::generate();
        assert_ne!(a.expose(), b.expose());
        assert_eq!(a.expose().len(), TOKEN_CHARS);
        assert_eq!(a.hash().len(), 32);
        assert!(Token::parse(a.expose()).is_some());
        assert_eq!(format!("{a:?}"), "Token([redacted])");
    }

    #[test]
    fn cookie_flags_follow_the_public_url() {
        let https = SessionCookie::for_public_url("https://gefuel.example.org");
        let token = Token::generate();
        let set = https.set(&token, Duration::days(180));
        assert_eq!(
            set.to_str().unwrap(),
            format!(
                "__Host-gefuel_session={}; Path=/; Max-Age=15552000; HttpOnly; SameSite=Lax; Secure",
                token.expose()
            )
        );
        assert_eq!(
            https.clear().to_str().unwrap(),
            "__Host-gefuel_session=; Path=/; Max-Age=0; HttpOnly; SameSite=Lax; Secure"
        );
        let flow = SessionCookie::flow_for_public_url("https://gefuel.example.org");
        assert_eq!(
            flow.set(&token, Duration::minutes(10)).to_str().unwrap(),
            format!(
                "__Host-gefuel_flow={}; Path=/; Max-Age=600; HttpOnly; SameSite=Lax; Secure",
                token.expose()
            )
        );
        let dev = SessionCookie::for_public_url("http://localhost:8080");
        assert_eq!(
            dev.clear().to_str().unwrap(),
            "gefuel_session=; Path=/; Max-Age=0; HttpOnly; SameSite=Lax"
        );
    }

    #[test]
    fn reading_the_cookie() {
        let cookie = SessionCookie::for_public_url("https://gefuel.example.org");
        let token = Token::generate();
        let good = format!("a=b; __Host-gefuel_session={}; c=d", token.expose());
        assert_eq!(
            cookie.read(&cookie_headers(&[&good])).unwrap().hash(),
            token.hash()
        );
        // Two cookies with our name (one tossed in by someone else): neither counts.
        let other = Token::generate();
        let tossed = format!("__Host-gefuel_session={}", other.expose());
        assert!(cookie.read(&cookie_headers(&[&good, &tossed])).is_none());
        // Wrong shape, wrong name, the dev name on https.
        assert!(
            cookie
                .read(&cookie_headers(&["__Host-gefuel_session=short"]))
                .is_none()
        );
        let dev_name = format!("gefuel_session={}", token.expose());
        assert!(cookie.read(&cookie_headers(&[&dev_name])).is_none());
        assert!(cookie.present(&cookie_headers(&["__Host-gefuel_session=x"])));
        assert!(!cookie.present(&cookie_headers(&[&dev_name])));
    }

    #[test]
    fn user_agent_is_cleaned_and_shortened() {
        let mut headers = HeaderMap::new();
        headers.insert(
            header::USER_AGENT,
            HeaderValue::from_bytes(b"Mozilla/5.0 <script>\xff\"x\"").unwrap(),
        );
        assert_eq!(
            short_user_agent(&headers).as_deref(),
            Some("Mozilla/5.0 scriptx")
        );
        headers.insert(
            header::USER_AGENT,
            HeaderValue::from_str(&"a".repeat(500)).unwrap(),
        );
        assert_eq!(short_user_agent(&headers).unwrap().len(), 200);
        assert!(short_user_agent(&HeaderMap::new()).is_none());
    }
}
