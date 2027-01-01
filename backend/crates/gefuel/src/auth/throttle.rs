//! Rate limits (in memory) and login pauses (rules here, counts in the database).
//!
//! | Limit | Value |
//! |---|---|
//! | Login and password change, per client network (IPv4 address or IPv6 /64) | 10 per minute |
//! | The same, per IPv6 /48 | 30 per minute |
//! | The same, for all networks together | 60 per minute |
//! | Once those are used up: for all networks somebody signed in from in the last 90 days, together | 30 per minute |
//! | Whoever is signed in, or has just typed the right password, instead of the two lines above | 10 per minute per user, 30 for all users together |
//! | Per account and client network | after 5 failures in a row: 1 minute pause, doubling up to 15 minutes |
//! | Per account over all networks | 20 failures per hour: 15 minutes pause, except for networks the account logged in from in the last 90 days (no exception for TOTP and recovery codes) |
//! | Every API request, per client network, before the session lookup | 600 per minute |
//! | Test messages to one's own devices, per user | 5 per hour |
//! | Codes for a mail address, per user | 3 per hour |
//! | Links to the Telegram bot, per user | 5 per hour |
//! | Test messages to one's own mail, Telegram or Discord, per user and kind | 5 per hour |
//! | Ending mails by the link in them, per client network | 30 per minute |
//! | Everything else, per session (or network without one) | 300 per minute |
//!
//! Pauses are never permanent, and neither pause stops a correct login from a
//! network the owner has used before: the well-known username `admin` must
//! not make it easy to lock the owner out. A stranger's network stays
//! deny-by-default. Lost all known networks: `gefuel admin reset-password`.
//!
//! The limits for all together bound the work with passwords (120 checks a
//! minute at most). Strangers reach only the first of the three budgets, so
//! they can use up nothing that people who belong here need.

use std::{
    hash::Hash,
    net::IpAddr,
    num::NonZeroU32,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
};

use governor::{
    Quota, RateLimiter,
    clock::{Clock, MonotonicClock},
    state::{InMemoryState, NotKeyed, keyed::DefaultKeyedStateStore},
};
use ipnet::{IpNet, Ipv6Net};
use sha2::{Digest, Sha256};
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use crate::{channels::ChannelKind, error::ApiError};

const STRICT_PER_MINUTE: u32 = 10;
const STRICT_PER_V6_48_PER_MINUTE: u32 = 30;
const STRICT_GLOBAL_PER_MINUTE: u32 = 60;
const STRICT_KNOWN_PER_MINUTE: u32 = 30;
const STRICT_PER_USER_PER_MINUTE: u32 = 10;
const STRICT_USERS_PER_MINUTE: u32 = 30;
const NETWORK_PER_MINUTE: u32 = 600;
const GENERAL_PER_MINUTE: u32 = 300;
const SEARCH_PER_MINUTE: u32 = 60;
const PUSH_TESTS_PER_HOUR: NonZeroU32 = NonZeroU32::new(5).expect("non-zero");
const CHANNEL_CODES_PER_HOUR: NonZeroU32 = NonZeroU32::new(3).expect("non-zero");
const CHANNEL_LINKS_PER_HOUR: NonZeroU32 = NonZeroU32::new(5).expect("non-zero");
const PHOTOS_PER_MINUTE: u32 = 6;
const IMPORTS_PER_MINUTE: u32 = 30;
const ACCESS_KEY_PER_MINUTE: u32 = 60;
const UNSUBSCRIBE_PER_MINUTE: u32 = 30;
/// A phone shows about ten tiles at once, a wide screen thirty, and moving the map asks for more.
const TILES_PER_MINUTE: u32 = 1200;
const TILES_NETWORK_PER_MINUTE: u32 = 2400;
/// Above this many tracked keys, old entries are dropped on the next check.
const RETAIN_ABOVE: usize = 10_000;

pub const FAILURES_BEFORE_PAUSE: i64 = 5;
pub const FIRST_PAUSE: Duration = Duration::minutes(1);
pub const LONGEST_PAUSE: Duration = Duration::minutes(15);
pub const ACCOUNT_FAILURES_PER_HOUR: i64 = 20;
pub const ACCOUNT_PAUSE: Duration = Duration::minutes(15);
/// Failure records are kept this long, then deleted.
pub const KEEP_FAILURES: Duration = Duration::days(1);
/// A network with a successful login is "known" this long.
pub const KEEP_KNOWN_NETWORKS: Duration = Duration::days(90);

/// What the general limit counts by.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Requester {
    Session(Uuid),
    Network(IpNet),
}

/// The time source of the rate limiters: the monotonic clock, or a manual
/// one that stands still until [`LimiterClock::advance`] moves it. Tests use
/// the manual one, so what a limit allows does not depend on how fast the
/// machine runs (the budgets refill over time: one request per 200 ms at 300
/// per minute).
#[derive(Debug, Clone, Default)]
pub struct LimiterClock {
    manual: Option<Arc<ManualTime>>,
}

#[derive(Debug)]
struct ManualTime {
    start: Instant,
    elapsed_nanos: AtomicU64,
}

type Instant = <MonotonicClock as Clock>::Instant;

impl LimiterClock {
    /// A clock that stands still until [`Self::advance`] moves it.
    #[must_use]
    pub fn manual() -> Self {
        Self {
            manual: Some(Arc::new(ManualTime {
                start: MonotonicClock.now(),
                elapsed_nanos: AtomicU64::new(0),
            })),
        }
    }

    /// Moves a manual clock forward.
    ///
    /// # Panics
    ///
    /// On the real clock: it cannot be moved.
    pub fn advance(&self, by: std::time::Duration) {
        let manual = self
            .manual
            .as_ref()
            .expect("only a manual clock can be moved");
        let nanos = u64::try_from(by.as_nanos()).expect("a reasonable duration");
        manual.elapsed_nanos.fetch_add(nanos, Ordering::SeqCst);
    }
}

impl Clock for LimiterClock {
    type Instant = Instant;

    fn now(&self) -> Instant {
        match &self.manual {
            None => MonotonicClock.now(),
            Some(manual) => {
                manual.start
                    + std::time::Duration::from_nanos(manual.elapsed_nanos.load(Ordering::SeqCst))
            }
        }
    }
}

type KeyedLimiter<K> = RateLimiter<K, DefaultKeyedStateStore<K>, LimiterClock>;
type DirectLimiter = RateLimiter<NotKeyed, InMemoryState, LimiterClock>;

/// The in-memory limiters of one app.
pub struct Limiters {
    strict: KeyedLimiter<IpNet>,
    strict_v6_48: KeyedLimiter<IpNet>,
    strict_global: DirectLimiter,
    strict_known: DirectLimiter,
    strict_user: KeyedLimiter<Uuid>,
    strict_users: DirectLimiter,
    network: KeyedLimiter<IpNet>,
    general: KeyedLimiter<Requester>,
    tiles: KeyedLimiter<Requester>,
    tiles_network: KeyedLimiter<IpNet>,
    push_tests: KeyedLimiter<Uuid>,
    photos: KeyedLimiter<Uuid>,
    imports: KeyedLimiter<Uuid>,
    access_keys: KeyedLimiter<Uuid>,
    channel_codes: KeyedLimiter<Uuid>,
    channel_links: KeyedLimiter<Uuid>,
    channel_tests: KeyedLimiter<(Uuid, ChannelKind)>,
    unsubscribe: KeyedLimiter<IpNet>,
    /// At most one audit entry per (action, key) and minute, so refused
    /// requests cannot flood the audit log.
    search: KeyedLimiter<Uuid>,
    audit: KeyedLimiter<(&'static str, Vec<u8>)>,
}

impl Default for Limiters {
    fn default() -> Self {
        Self::with_clock(&LimiterClock::default())
    }
}

fn keyed<K: Clone + Hash + Eq>(quota: Quota, clock: &LimiterClock) -> KeyedLimiter<K> {
    RateLimiter::dashmap_with_clock(quota, clock.clone())
}

fn direct(quota: Quota, clock: &LimiterClock) -> DirectLimiter {
    RateLimiter::direct_with_clock(quota, clock.clone())
}

fn per_minute(count: u32) -> Quota {
    Quota::per_minute(NonZeroU32::new(count).expect("non-zero"))
}

impl Limiters {
    /// Limiters that take the time from `clock`.
    #[must_use]
    pub fn with_clock(clock: &LimiterClock) -> Self {
        Self {
            strict: keyed(per_minute(STRICT_PER_MINUTE), clock),
            strict_v6_48: keyed(per_minute(STRICT_PER_V6_48_PER_MINUTE), clock),
            strict_global: direct(per_minute(STRICT_GLOBAL_PER_MINUTE), clock),
            strict_known: direct(per_minute(STRICT_KNOWN_PER_MINUTE), clock),
            strict_user: keyed(per_minute(STRICT_PER_USER_PER_MINUTE), clock),
            strict_users: direct(per_minute(STRICT_USERS_PER_MINUTE), clock),
            network: keyed(per_minute(NETWORK_PER_MINUTE), clock),
            general: keyed(per_minute(GENERAL_PER_MINUTE), clock),
            tiles: keyed(per_minute(TILES_PER_MINUTE), clock),
            tiles_network: keyed(per_minute(TILES_NETWORK_PER_MINUTE), clock),
            push_tests: keyed(Quota::per_hour(PUSH_TESTS_PER_HOUR), clock),
            photos: keyed(per_minute(PHOTOS_PER_MINUTE), clock),
            imports: keyed(per_minute(IMPORTS_PER_MINUTE), clock),
            access_keys: keyed(per_minute(ACCESS_KEY_PER_MINUTE), clock),
            channel_codes: keyed(Quota::per_hour(CHANNEL_CODES_PER_HOUR), clock),
            channel_links: keyed(Quota::per_hour(CHANNEL_LINKS_PER_HOUR), clock),
            channel_tests: keyed(Quota::per_hour(PUSH_TESTS_PER_HOUR), clock),
            unsubscribe: keyed(per_minute(UNSUBSCRIBE_PER_MINUTE), clock),
            search: keyed(per_minute(SEARCH_PER_MINUTE), clock),
            audit: keyed(Quota::per_minute(NonZeroU32::MIN), clock),
        }
    }

    /// Every check of a password or code, and what is limited like one: per client network and per IPv6
    /// /48. Whoever passes needs one of the budgets below as well.
    pub fn check_strict_network(&self, network: IpNet) -> Result<(), ApiError> {
        check(&self.strict, &network)?;
        if let IpNet::V6(v6) = network
            && let Ok(wide) = Ipv6Net::new(v6.addr(), 48)
        {
            check(&self.strict_v6_48, &IpNet::V6(wide.trunc()))?;
        }
        Ok(())
    }

    /// The budget of everybody who is not signed in.
    pub fn check_strict_global(&self) -> Result<(), ApiError> {
        check_direct(&self.strict_global)
    }

    /// The reserve of known networks, for when the budget of everybody is used up.
    pub fn check_strict_known(&self) -> Result<(), ApiError> {
        check_direct(&self.strict_known)
    }

    /// The budget of people who are signed in or have typed the right password: no stranger draws from it.
    pub fn check_strict_user(&self, user_id: Uuid) -> Result<(), ApiError> {
        check(&self.strict_user, &user_id)?;
        check_direct(&self.strict_users)
    }

    /// Every API request, before the session is looked up (so made-up cookies
    /// cannot make the database work without limit).
    pub fn check_network(&self, network: IpNet) -> Result<(), ApiError> {
        check(&self.network, &network)
    }

    /// Every API request: 300 per minute per session, or per client network
    /// without a session.
    pub fn check_general(&self, requester: Requester) -> Result<(), ApiError> {
        check(&self.general, &requester)
    }

    /// Requests for map tiles count apart, in the place of [`Self::check_network`] and
    /// [`Self::check_general`]: looking at a map must not use up what the rest of the app needs.
    pub fn check_tiles_network(&self, network: IpNet) -> Result<(), ApiError> {
        check(&self.tiles_network, &network)
    }

    pub fn check_tiles(&self, requester: Requester) -> Result<(), ApiError> {
        check(&self.tiles, &requester)
    }

    /// Searching the accounts of the instance (to share a vehicle): 60 per
    /// minute per user, enough to search while typing.
    pub fn check_search(&self, user_id: Uuid) -> Result<(), ApiError> {
        check(&self.search, &user_id)
    }

    /// Test messages to one's own devices: 5 per hour per user.
    pub fn check_push_test(&self, user_id: Uuid) -> Result<(), ApiError> {
        check(&self.push_tests, &user_id)
    }

    /// Photos of vehicles: 6 per minute per user. Each is decoded and written anew.
    pub fn check_photo(&self, user_id: Uuid) -> Result<(), ApiError> {
        check(&self.photos, &user_id)
    }

    /// Imports, checks included: 30 per minute per user. A body has up to 4 MiB.
    pub fn check_import(&self, user_id: Uuid) -> Result<(), ApiError> {
        check(&self.imports, &user_id)
    }

    /// Requests with a key of another program: 60 per minute per key.
    pub fn check_access_key(&self, key_id: Uuid) -> Result<(), ApiError> {
        check(&self.access_keys, &key_id)
    }

    /// Mails with a code: 3 per hour per user. They go to an address nobody has confirmed.
    pub fn check_channel_code(&self, user_id: Uuid) -> Result<(), ApiError> {
        check(&self.channel_codes, &user_id)
    }

    /// Links to the Telegram bot: 5 per hour per user. Each makes the server ask Telegram for ten minutes.
    pub fn check_channel_link(&self, user_id: Uuid) -> Result<(), ApiError> {
        check(&self.channel_links, &user_id)
    }

    /// Test messages to one's own channel: 5 per hour per user and kind.
    pub fn check_channel_test(&self, user_id: Uuid, kind: ChannelKind) -> Result<(), ApiError> {
        check(&self.channel_tests, &(user_id, kind))
    }

    /// Ending mails without signing in. Apart from [`Self::check_strict_global`]: it must not use up the sign-ins
    /// of the instance.
    pub fn check_unsubscribe(&self, network: IpNet) -> Result<(), ApiError> {
        check(&self.unsubscribe, &network)
    }

    /// Whether an audit entry for `action` and `key` may be written now.
    pub fn audit_allowed(&self, action: &'static str, key: &[u8]) -> bool {
        check(&self.audit, &(action, key.to_vec())).is_ok()
    }
}

/// The key login failures are stored under: the SHA-256 of the canonical
/// username as typed (see [`super::username::failure_key`]), so `Admin` and
/// `admin` count together, and names that do not exist count exactly like
/// real ones (a pause must not reveal whether an account exists). A hash, not
/// the text: people sometimes type their password into the username field.
#[must_use]
pub fn username_hash(typed: &str) -> Vec<u8> {
    Sha256::digest(super::username::failure_key(typed).as_bytes()).to_vec()
}

/// The key for wrong current passwords at a password change.
#[must_use]
pub fn user_hash(user_id: Uuid) -> Vec<u8> {
    Sha256::digest(format!("user:{user_id}").as_bytes()).to_vec()
}

/// The key for wrong second-factor codes (TOTP or recovery code) of a user:
/// counted and paused like passwords, but apart from them, so a correct
/// password with wrong codes still pauses the code step. Known networks are
/// not exempt here (see `attempt::Kind`).
#[must_use]
pub fn totp_hash(user_id: Uuid) -> Vec<u8> {
    Sha256::digest(format!("totp:{user_id}").as_bytes()).to_vec()
}

/// How a known network is stored: never the address itself.
#[must_use]
pub fn network_hash(network: IpNet) -> Vec<u8> {
    Sha256::digest(network.to_string().as_bytes()).to_vec()
}

/// For the advisory lock that serialises attempts on one key.
#[must_use]
pub fn lock_key(key: &[u8]) -> i64 {
    let mut bytes = [0u8; 8];
    bytes.copy_from_slice(&key[..8]);
    i64::from_be_bytes(bytes)
}

/// Whole seconds, rounded up, at least 1 (like [`retry_after`]).
fn too_many(wait: std::time::Duration) -> ApiError {
    ApiError::TooManyRequests {
        retry_after_secs: (wait.as_secs() + u64::from(wait.subsec_nanos() > 0)).max(1),
    }
}

/// Whether `ip` is a private, loopback or link-local address (where a reverse
/// proxy usually is).
#[must_use]
pub fn is_internal(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => v4.is_private() || v4.is_loopback() || v4.is_link_local(),
        IpAddr::V6(v6) => {
            v6.is_loopback()
                || (v6.segments()[0] & 0xfe00) == 0xfc00
                || (v6.segments()[0] & 0xffc0) == 0xfe80
        }
    }
}

fn check<K: Clone + Hash + Eq>(limiter: &KeyedLimiter<K>, key: &K) -> Result<(), ApiError> {
    if limiter.len() > RETAIN_ABOVE {
        limiter.retain_recent();
    }
    limiter
        .check_key(key)
        .map_err(|not_until| too_many(not_until.wait_time_from(limiter.clock().now())))
}

fn check_direct(limiter: &DirectLimiter) -> Result<(), ApiError> {
    limiter
        .check()
        .map_err(|not_until| too_many(not_until.wait_time_from(limiter.clock().now())))
}

/// Failure counts for one login attempt, as the database reports them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Failures {
    /// Failures for this account from this network since its last success there.
    pub from_network: i64,
    pub last_from_network: Option<OffsetDateTime>,
    /// Failures for this account in the last hour, from anywhere.
    pub last_hour: i64,
    pub last_in_hour: Option<OffsetDateTime>,
    /// The account logged in from this network in the last 90 days: the
    /// account-wide pause does not apply here.
    pub known_network: bool,
}

/// Which pause applies.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PauseScope {
    /// This account from this network.
    AccountNetwork,
    /// This account from everywhere.
    Account,
}

impl PauseScope {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::AccountNetwork => "account_network",
            Self::Account => "account",
        }
    }
}

/// The pause in force at `now`, if any: until when, and why. The longer one wins.
#[must_use]
pub fn pause(failures: Failures, now: OffsetDateTime) -> Option<(OffsetDateTime, PauseScope)> {
    let network = failures
        .last_from_network
        .filter(|_| failures.from_network >= FAILURES_BEFORE_PAUSE)
        .map(|last| {
            let doublings = failures.from_network - FAILURES_BEFORE_PAUSE;
            (last + network_pause(doublings), PauseScope::AccountNetwork)
        });
    let account = failures
        .last_in_hour
        .filter(|_| failures.last_hour >= ACCOUNT_FAILURES_PER_HOUR && !failures.known_network)
        .map(|last| (last + ACCOUNT_PAUSE, PauseScope::Account));
    [network, account]
        .into_iter()
        .flatten()
        .filter(|(until, _)| *until > now)
        .max_by_key(|(until, _)| *until)
}

/// 1, 2, 4, 8, then 15 minutes.
fn network_pause(doublings: i64) -> Duration {
    let factor = 1_i32 << doublings.clamp(0, 4);
    (FIRST_PAUSE * factor).min(LONGEST_PAUSE)
}

/// Whole seconds until `until`, at least 1.
#[must_use]
pub fn retry_after(until: OffsetDateTime, now: OffsetDateTime) -> u64 {
    let wait = until - now;
    let secs = wait.whole_seconds() + i64::from(wait.subsec_nanoseconds() > 0);
    u64::try_from(secs.max(1)).unwrap_or(1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::client_ip::ClientIp;

    fn at(minutes: i64) -> OffsetDateTime {
        OffsetDateTime::UNIX_EPOCH + Duration::minutes(minutes)
    }

    fn failures(from_network: i64, last_hour: i64) -> Failures {
        Failures {
            from_network,
            last_from_network: Some(at(0)),
            last_hour,
            last_in_hour: Some(at(0)),
            known_network: false,
        }
    }

    #[test]
    fn network_pause_doubles_up_to_fifteen_minutes() {
        assert_eq!(pause(failures(4, 4), at(0)), None);
        let expected = [(5, 1), (6, 2), (7, 4), (8, 8), (9, 15), (10, 15), (40, 15)];
        for (count, minutes) in expected {
            let (until, scope) = pause(failures(count, count.min(19)), at(0)).unwrap();
            assert_eq!(until, at(minutes), "{count} failures");
            assert_eq!(scope, PauseScope::AccountNetwork);
        }
        // Over once the time has passed.
        assert_eq!(pause(failures(5, 5), at(1)), None);
    }

    #[test]
    fn account_pause_after_twenty_in_an_hour() {
        let (until, scope) = pause(failures(0, 20), at(0)).unwrap();
        assert_eq!((until, scope), (at(15), PauseScope::Account));
        assert_eq!(pause(failures(0, 19), at(0)), None);
        // Not from a network the account has used successfully.
        let known = Failures {
            known_network: true,
            ..failures(0, 40)
        };
        assert_eq!(pause(known, at(0)), None);
        let known_but_failing_here = Failures {
            known_network: true,
            ..failures(5, 40)
        };
        assert_eq!(
            pause(known_but_failing_here, at(0)).unwrap().1,
            PauseScope::AccountNetwork
        );
        // The longer pause wins.
        let (until, _) = pause(failures(5, 20), at(0)).unwrap();
        assert_eq!(until, at(15));
    }

    #[test]
    fn rate_limit_retry_after_rounds_up() {
        let secs = |wait| match too_many(wait) {
            ApiError::TooManyRequests { retry_after_secs } => retry_after_secs,
            _ => unreachable!(),
        };
        assert_eq!(secs(std::time::Duration::ZERO), 1);
        assert_eq!(secs(std::time::Duration::from_millis(1)), 1);
        assert_eq!(secs(std::time::Duration::from_secs(1)), 1);
        assert_eq!(secs(std::time::Duration::from_millis(1001)), 2);
        assert_eq!(secs(std::time::Duration::from_secs(6)), 6);
    }

    #[test]
    fn retry_after_rounds_up() {
        assert_eq!(retry_after(at(1), at(0)), 60);
        assert_eq!(retry_after(at(0) + Duration::milliseconds(1500), at(0)), 2);
        assert_eq!(retry_after(at(0), at(1)), 1);
    }

    fn refused_for(result: Result<(), ApiError>) -> u64 {
        match result {
            Err(ApiError::TooManyRequests { retry_after_secs }) => retry_after_secs,
            other => panic!("expected a refusal, got {other:?}"),
        }
    }

    #[test]
    fn strict_limit_is_ten_per_minute_per_network() {
        let clock = LimiterClock::manual();
        let limiters = Limiters::with_clock(&clock);
        let a = ClientIp("192.0.2.1".parse().unwrap()).network();
        let b = ClientIp("192.0.2.2".parse().unwrap()).network();
        for _ in 0..10 {
            limiters.check_strict_network(a).unwrap();
        }
        // One request refills every 6 seconds.
        assert_eq!(refused_for(limiters.check_strict_network(a)), 6);
        limiters.check_strict_network(b).unwrap();
        clock.advance(std::time::Duration::from_millis(5_999));
        assert_eq!(refused_for(limiters.check_strict_network(a)), 1);
        clock.advance(std::time::Duration::from_millis(1));
        limiters.check_strict_network(a).unwrap();
        assert_eq!(refused_for(limiters.check_strict_network(a)), 6);
    }

    #[test]
    fn v6_48_limit() {
        let limiters = Limiters::with_clock(&LimiterClock::manual());
        // 30 per /48, whatever the /64.
        for n in 0..30_u16 {
            let net = ClientIp(std::net::IpAddr::V6(std::net::Ipv6Addr::new(
                0x2001, 0xdb8, 1, n, 0, 0, 0, 1,
            )))
            .network();
            limiters.check_strict_network(net).unwrap();
        }
        let next = ClientIp("2001:db8:1:ffff::1".parse().unwrap()).network();
        // One request per 2 seconds.
        assert_eq!(refused_for(limiters.check_strict_network(next)), 2);
    }

    /// Each of the three budgets is bounded, and none draws from another one.
    #[test]
    fn budgets_for_all_together_are_apart() {
        let limiters = Limiters::with_clock(&LimiterClock::manual());
        for _ in 0..60 {
            limiters.check_strict_global().unwrap();
        }
        assert_eq!(refused_for(limiters.check_strict_global()), 1);
        for _ in 0..30 {
            limiters.check_strict_known().unwrap();
        }
        assert_eq!(refused_for(limiters.check_strict_known()), 2);
        let user = |n| Uuid::from_u128(n);
        for _ in 0..10 {
            limiters.check_strict_user(user(1)).unwrap();
        }
        assert_eq!(refused_for(limiters.check_strict_user(user(1))), 6);
        for n in 0..20 {
            limiters.check_strict_user(user(2 + n / 10)).unwrap();
        }
        assert_eq!(refused_for(limiters.check_strict_user(user(9))), 2);
    }

    #[test]
    fn network_and_general_limits() {
        let clock = LimiterClock::manual();
        let limiters = Limiters::with_clock(&clock);
        let net = ClientIp("192.0.2.1".parse().unwrap()).network();
        for _ in 0..600 {
            limiters.check_network(net).unwrap();
        }
        assert_eq!(refused_for(limiters.check_network(net)), 1);
        let session = Requester::Session(Uuid::nil());
        for _ in 0..300 {
            limiters.check_general(session).unwrap();
        }
        assert_eq!(refused_for(limiters.check_general(session)), 1);
        limiters.check_general(Requester::Network(net)).unwrap();
        // One more every 200 ms.
        clock.advance(std::time::Duration::from_millis(199));
        assert!(limiters.check_general(session).is_err());
        clock.advance(std::time::Duration::from_millis(1));
        limiters.check_general(session).unwrap();
        assert!(limiters.check_general(session).is_err());
    }

    #[test]
    fn the_real_clock_moves() {
        let clock = LimiterClock::default();
        let before = clock.now();
        std::thread::sleep(std::time::Duration::from_millis(2));
        assert!(clock.now() > before);
    }

    #[test]
    fn audit_entries_are_limited_per_key() {
        let clock = LimiterClock::manual();
        let limiters = Limiters::with_clock(&clock);
        assert!(limiters.audit_allowed("a", b"k"));
        assert!(!limiters.audit_allowed("a", b"k"));
        assert!(limiters.audit_allowed("a", b"other"));
        assert!(limiters.audit_allowed("b", b"k"));
        clock.advance(std::time::Duration::from_secs(60));
        assert!(limiters.audit_allowed("a", b"k"));
    }

    #[test]
    fn internal_addresses() {
        for ip in [
            "10.1.2.3",    // repo-check: allow (test fixture)
            "172.16.0.1",  // repo-check: allow (test fixture)
            "192.168.1.1", // repo-check: allow (test fixture)
            "127.0.0.1",
            "::1",
            "fd00::1",
            "fe80::1",
        ] {
            assert!(is_internal(ip.parse().unwrap()), "{ip}");
        }
        for ip in ["203.0.113.1", "2001:db8::1"] {
            assert!(!is_internal(ip.parse().unwrap()), "{ip}");
        }
    }

    #[test]
    fn username_hash_ignores_case_and_spaces() {
        assert_eq!(username_hash("Admin"), username_hash(" admin "));
        assert_ne!(username_hash("admin"), username_hash("admin2"));
        assert_eq!(username_hash("x").len(), 32);
    }
}
