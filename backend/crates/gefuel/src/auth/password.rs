//! Password hashing (Argon2id) and the password rules.
//!
//! Hashing is slow on purpose. It runs on the blocking thread pool, at most
//! [`MAX_CONCURRENT_HASHES`] at a time, so a flood of logins cannot use up the
//! memory (64 MiB per hash) or the async threads.

use argon2::{Algorithm, Argon2, Params, PasswordHash, PasswordHasher, PasswordVerifier, Version};
use std::{
    sync::{
        Arc,
        atomic::{AtomicU64, AtomicUsize, Ordering},
    },
    time::Duration,
};

use tokio::sync::{OnceCell, Semaphore};

use crate::{error::ApiError, secret::Secret};

/// Argon2id parameters: 64 MiB memory, 3 passes, 1 lane. The salt is 16 random
/// bytes (the crate's default), the output 32 bytes.
const M_COST_KIB: u32 = 64 * 1024;
const T_COST: u32 = 3;
const P_COST: u32 = 1;

pub const MAX_CONCURRENT_HASHES: usize = 2;
/// At most this many password checks wait for a slot; more get `busy`.
pub const MAX_WAITING: usize = 32;
/// A check that waited this long for a slot gives up with `busy`.
pub const MAX_WAIT: Duration = Duration::from_secs(5);
/// `Retry-After` for `busy`.
const BUSY_RETRY_SECS: u64 = 5;

/// Length of a generated password (first run, `gefuel admin reset-password`).
pub const GENERATED_CHARS: usize = 20;
/// Letters and digits without look-alikes (no `I`, `l`, `O`, `0`, `1`): 57
/// characters, so 20 of them are about 116 bits.
const GENERATED_ALPHABET: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz23456789";

pub const MIN_CHARS: usize = 12;
pub const MAX_CHARS: usize = 128;

static COMMON: &str = include_str!("common-passwords.txt");

fn params() -> Params {
    Params::new(M_COST_KIB, T_COST, P_COST, None).expect("valid Argon2 parameters")
}

fn argon2(params: Params) -> Argon2<'static> {
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
}

/// Hashes and verifies passwords; one per app.
pub struct Hasher {
    params: Params,
    permits: Semaphore,
    waiting: AtomicUsize,
    max_waiting: usize,
    max_wait: Duration,
    /// How many Argon2id hashes and verifications ran (see [`Self::argon2_runs`]).
    runs: Arc<AtomicU64>,
    /// A hash of a random password, verified against when the user is unknown
    /// (or has no password), so that case takes as long as a wrong password.
    dummy: OnceCell<String>,
}

/// The result of checking a password against a stored hash.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verified {
    No,
    Yes,
    /// Correct, but the hash uses other parameters: store a new hash.
    YesRehash,
}

impl Default for Hasher {
    fn default() -> Self {
        Self::with_limits(MAX_CONCURRENT_HASHES, MAX_WAITING, MAX_WAIT)
    }
}

impl Hasher {
    /// Custom limits (tests use small ones).
    #[must_use]
    pub fn with_limits(concurrent: usize, max_waiting: usize, max_wait: Duration) -> Self {
        Self {
            params: params(),
            permits: Semaphore::new(concurrent),
            waiting: AtomicUsize::new(0),
            max_waiting,
            max_wait,
            runs: Arc::new(AtomicU64::new(0)),
            dummy: OnceCell::new(),
        }
    }

    /// Hashes that cost next to nothing, for tests that are not about passwords: nearly every one signs somebody in. Not in a
    /// release build, so no install can ever have it.
    #[cfg(debug_assertions)]
    #[must_use]
    pub fn cheap(mut self) -> Self {
        self.params = Params::new(Params::MIN_M_COST, 1, 1, None).expect("valid Argon2 parameters");
        self
    }

    /// A new PHC string (`$argon2id$v=19$m=65536,t=3,p=1$...`).
    pub async fn hash(&self, password: &str) -> Result<String, ApiError> {
        let owned = password.to_owned();
        let runs = Arc::clone(&self.runs);
        let params = self.params.clone();
        self.blocking(move || {
            runs.fetch_add(1, Ordering::SeqCst);
            argon2(params)
                .hash_password(owned.as_bytes())
                .map(|hash| hash.to_string())
                .map_err(|error| ApiError::Internal(error.to_string().into()))
        })
        .await
    }

    /// Computes the dummy hash now, so the first login for an unknown user is not
    /// slower than later ones.
    pub async fn warm_up(&self) -> Result<(), ApiError> {
        self.verify("", None).await.map(|_| ())
    }

    /// Checks `password` against `stored`. `None` (unknown user, or a user who can
    /// only use single sign-on) is checked against a dummy hash and never matches,
    /// in the same time.
    pub async fn verify(&self, password: &str, stored: Option<&str>) -> Result<Verified, ApiError> {
        let dummy = self
            .dummy
            .get_or_try_init(|| async {
                let mut random = [0u8; 32];
                rand::fill(&mut random);
                self.hash(&String::from_utf8_lossy(&random)).await
            })
            .await?
            .clone();
        let real = stored.is_some();
        let stored = stored.map_or(dummy, str::to_owned);
        let typed = password.to_owned();
        let runs = Arc::clone(&self.runs);
        let params = self.params.clone();
        self.blocking(move || {
            // A stored value that does not parse cannot match; it is not an error
            // for the client.
            let Ok(hash) = PasswordHash::new(&stored) else {
                return Ok(Verified::No);
            };
            runs.fetch_add(1, Ordering::SeqCst);
            let redo = needs_rehash(&hash, &params);
            let matches = argon2(params)
                .verify_password(typed.as_bytes(), &hash)
                .is_ok();
            Ok(match (real && matches, redo) {
                (false, _) => Verified::No,
                (true, false) => Verified::Yes,
                (true, true) => Verified::YesRehash,
            })
        })
        .await
    }

    /// How many Argon2id hashes and verifications this hasher has run. Lets tests
    /// check that every password check costs the same work, whatever the user.
    #[must_use]
    pub fn argon2_runs(&self) -> u64 {
        self.runs.load(Ordering::SeqCst)
    }

    async fn blocking<T: Send + 'static>(
        &self,
        work: impl FnOnce() -> Result<T, ApiError> + Send + 'static,
    ) -> Result<T, ApiError> {
        let busy = ApiError::Busy {
            retry_after_secs: BUSY_RETRY_SECS,
        };
        // A bounded queue: past the cap, or after waiting too long, answer
        // `busy` at once instead of piling up requests (and memory).
        if self.waiting.fetch_add(1, Ordering::SeqCst) >= self.max_waiting {
            self.waiting.fetch_sub(1, Ordering::SeqCst);
            return Err(busy);
        }
        let acquired = tokio::time::timeout(self.max_wait, self.permits.acquire()).await;
        self.waiting.fetch_sub(1, Ordering::SeqCst);
        let _permit = acquired.map_err(|_| busy)?.map_err(ApiError::internal)?;
        tokio::task::spawn_blocking(work)
            .await
            .map_err(ApiError::internal)?
    }
}

/// A random password of [`GENERATED_CHARS`] characters from the operating
/// system's CSPRNG (rejection sampling, so every character is equally likely).
#[must_use]
pub fn generate() -> Secret<String> {
    let alphabet = GENERATED_ALPHABET.len();
    let limit = 256 - 256 % alphabet;
    let mut password = String::with_capacity(GENERATED_CHARS);
    while password.len() < GENERATED_CHARS {
        let mut bytes = [0u8; 32];
        rand::fill(&mut bytes);
        for byte in bytes.map(usize::from) {
            if byte < limit && password.len() < GENERATED_CHARS {
                password.push(char::from(GENERATED_ALPHABET[byte % alphabet]));
            }
        }
    }
    Secret::new(password)
}

fn needs_rehash(hash: &PasswordHash, current: &Params) -> bool {
    hash.algorithm.as_str() != "argon2id"
        || hash.version != Some(Version::V0x13.into())
        || Params::try_from(hash).map_or(true, |params| {
            params.m_cost() != current.m_cost()
                || params.t_cost() != current.t_cost()
                || params.p_cost() != current.p_cost()
        })
}

/// Why a new password is refused; the codes are part of the API.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rejected {
    TooShort,
    TooLong,
    TooCommon,
    SameAsUsername,
}

impl Rejected {
    #[must_use]
    pub fn code(self) -> &'static str {
        match self {
            Self::TooShort => "too_short",
            Self::TooLong => "too_long",
            Self::TooCommon => "too_common",
            Self::SameAsUsername => "same_as_username",
        }
    }
}

/// The rules for a new password: 12 to 128 characters, no composition rules,
/// not a common password, not the username.
pub fn check_new(password: &str, username: &str) -> Result<(), Rejected> {
    let chars = password.chars().count();
    if chars < MIN_CHARS {
        return Err(Rejected::TooShort);
    }
    if chars > MAX_CHARS {
        return Err(Rejected::TooLong);
    }
    let lower = password.to_lowercase();
    if lower == username.to_lowercase() {
        return Err(Rejected::SameAsUsername);
    }
    let mut first = lower.chars();
    let one_character = first
        .next()
        .is_some_and(|c| lower.chars().all(|other| other == c));
    if one_character || is_common(&lower) {
        return Err(Rejected::TooCommon);
    }
    Ok(())
}

fn is_common(lower: &str) -> bool {
    COMMON
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .any(|line| line == lower)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rules() {
        assert_eq!(check_new("short", "u"), Err(Rejected::TooShort));
        assert_eq!(check_new("elevenchars", "u"), Err(Rejected::TooShort));
        assert_eq!(check_new("twelve chars", "u"), Ok(()));
        assert_eq!(check_new(&"x".repeat(129), "u"), Err(Rejected::TooLong));
        assert_eq!(
            check_new(&"xy".repeat(64), "u"),
            Ok(()),
            "128 characters are allowed"
        );
        // Characters, not bytes: 12 umlauts are 24 bytes but 12 characters.
        assert_eq!(check_new(&"ä".repeat(12), "u"), Err(Rejected::TooCommon));
        assert_eq!(check_new("äöüäöüäöüäöü", "u"), Ok(()));
        assert_eq!(check_new("äöü", "u"), Err(Rejected::TooShort));
        assert_eq!(
            check_new("Password1234", "u"),
            Err(Rejected::TooCommon),
            "case is ignored"
        );
        assert_eq!(
            check_new("Long-Username-Here", "long-username-here"),
            Err(Rejected::SameAsUsername)
        );
        assert_eq!(check_new("aaaaaaaaaaaaaaaa", "u"), Err(Rejected::TooCommon));
    }

    #[test]
    fn the_list_is_clean() {
        for line in COMMON.lines().filter(|l| !l.starts_with('#')) {
            assert_eq!(line, line.trim(), "{line:?}");
            assert_eq!(line, line.to_lowercase(), "{line:?}");
            assert!(
                line.chars().count() >= MIN_CHARS,
                "{line:?} is too short to matter"
            );
        }
    }

    #[test]
    fn generated_passwords_are_random_and_follow_the_rules() {
        let first = generate();
        let second = generate();
        assert_ne!(first.expose(), second.expose());
        for password in [first, second] {
            let password = password.expose();
            assert_eq!(password.chars().count(), GENERATED_CHARS);
            assert!(password.bytes().all(|b| GENERATED_ALPHABET.contains(&b)));
            assert_eq!(check_new(password, "admin"), Ok(()));
        }
    }

    #[tokio::test]
    async fn hash_and_verify() {
        let hasher = Hasher::default();
        let hash = hasher.hash("correct horse").await.unwrap();
        assert!(
            hash.starts_with("$argon2id$v=19$m=65536,t=3,p=1$"),
            "{hash}"
        );
        assert_eq!(
            hasher.verify("correct horse", Some(&hash)).await.unwrap(),
            Verified::Yes
        );
        assert_eq!(
            hasher.verify("wrong horse", Some(&hash)).await.unwrap(),
            Verified::No
        );
        assert_eq!(
            hasher.verify("correct horse", None).await.unwrap(),
            Verified::No
        );
        assert_eq!(
            hasher.verify("x", Some("not a phc string")).await.unwrap(),
            Verified::No
        );
    }

    #[tokio::test]
    async fn a_full_queue_answers_busy() {
        use std::sync::Arc;
        // One slot, one waiter, short wait: of six checks at once, one runs, one
        // waits (and times out), the rest are refused at once.
        let hasher = Arc::new(Hasher::with_limits(1, 1, Duration::from_millis(50)));
        let hash = hasher.hash("x").await.unwrap();
        hasher.warm_up().await.unwrap();
        let mut tasks = tokio::task::JoinSet::new();
        for _ in 0..6 {
            let hasher = Arc::clone(&hasher);
            let hash = hash.clone();
            tasks.spawn(async move { hasher.verify("x", Some(&hash)).await });
        }
        let results = tasks.join_all().await;
        let busy = results
            .iter()
            .filter(|r| {
                matches!(
                    r,
                    Err(ApiError::Busy {
                        retry_after_secs: 5
                    })
                )
            })
            .count();
        let done = results
            .iter()
            .filter(|r| matches!(r, Ok(Verified::Yes)))
            .count();
        assert!(done >= 1, "{results:?}");
        assert!(busy >= 4, "{results:?}");
        assert_eq!(busy + done, 6);
        assert_eq!(hasher.waiting.load(Ordering::SeqCst), 0);
    }

    #[tokio::test]
    async fn old_parameters_ask_for_a_new_hash() {
        let weak = Argon2::new(
            Algorithm::Argon2id,
            Version::V0x13,
            Params::new(8 * 1024, 1, 1, None).unwrap(),
        )
        .hash_password(b"correct horse")
        .unwrap()
        .to_string();
        let hasher = Hasher::default();
        assert_eq!(
            hasher.verify("correct horse", Some(&weak)).await.unwrap(),
            Verified::YesRehash
        );
        assert_eq!(
            hasher.verify("wrong", Some(&weak)).await.unwrap(),
            Verified::No
        );
    }
}
