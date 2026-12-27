//! Push messages: what the hourly job of the reminders wrote into the inbox goes to the person's devices.
//!
//! - The outbox holds IDs. The message is made when it is sent, from what its person may read at that
//!   moment, and leaves out what they have read or done meanwhile. One run of the reminders is one message.
//! - Only during the person's day; what could not be sent within two days is dropped. The inbox has it.
//! - A device whose subscription is gone is removed, one that its push service refuses again and again is
//!   paused; the inbox says so. No connection is nobody's fault: it is tried again, less and less often.
//! - Sending is at least once: after a crash in between, a message can come again and then takes the place
//!   of the first.
//! - Nothing of a message, an address or a person is logged.

pub mod crypto;
pub mod message;
pub mod service;

use std::sync::Arc;

use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use futures_util::future::join_all;
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use crate::{
    config::{Config, DEFAULT_SOURCE_URL},
    db::{
        self,
        push::{Target, claim, drop_older, failed, queued, settle, waiting},
    },
    sealed,
    secret::Secret,
};
use crypto::{AUTH_BYTES, BrowserKeys, PUBLIC_KEY_BYTES, Vapid};
use message::Language;
use service::{Endpoint, Https, Outcome, Request, Transport};

/// The hours of a person's day in which a message goes out: those of the reminders, and one more for the
/// last run.
pub(crate) const HOURS: std::ops::Range<i32> = 9..21;
/// What was queued this recently may be joined by more of the same run.
pub(crate) const SETTLE: Duration = Duration::seconds(20);
/// A message on its way counts as lost after this.
pub(crate) const CLAIMED: Duration = Duration::minutes(5);
pub(crate) const KEEP: Duration = Duration::hours(48);
/// Refusals of the push service before a device is paused.
pub const REFUSALS_MAX: i32 = 5;
/// Messages on their way at once.
const AT_ONCE: i64 = 20;

/// The wait after this many failed attempts.
pub(crate) fn wait(attempts: i32) -> Duration {
    Duration::minutes(match attempts {
        ..=1 => 1,
        2 => 5,
        3 => 30,
        _ => 120,
    })
}

/// A browser's subscription: where to send, and its keys.
#[derive(Clone)]
pub struct Subscription {
    pub endpoint: Endpoint,
    pub keys: BrowserKeys,
    raw_keys: [u8; PUBLIC_KEY_BYTES + AUTH_BYTES],
}

impl Subscription {
    /// `None`: the keys are none.
    #[must_use]
    pub fn new(endpoint: Endpoint, public: &[u8], auth: &[u8]) -> Option<Self> {
        Some(Self {
            endpoint,
            keys: BrowserKeys::new(public, auth)?,
            raw_keys: [public, auth].concat().try_into().ok()?,
        })
    }

    /// Finds the row of a browser without telling its address.
    #[must_use]
    pub fn hash(&self) -> [u8; 32] {
        Sha256::digest(self.endpoint.as_str()).into()
    }
}

/// How this instance sends.
pub struct Push {
    vapid: Vapid,
    secret_key: Secret<[u8; 32]>,
    public_url: String,
    transport: Arc<dyn Transport>,
}

impl Push {
    #[must_use]
    pub fn new(config: &Config) -> Self {
        Self::with(config, Arc::new(Https::new()))
    }

    #[must_use]
    pub fn with(config: &Config, transport: Arc<dyn Transport>) -> Self {
        Self {
            vapid: Vapid::derive(config.secret_key.expose()),
            secret_key: config.secret_key.clone(),
            public_url: config.public_url.clone(),
            transport,
        }
    }

    /// `applicationServerKey` for the browser.
    #[must_use]
    pub fn public_key(&self) -> String {
        URL_SAFE_NO_PAD.encode(self.vapid.public)
    }

    /// Bound to the person and the browser: in another row it cannot be read.
    fn place(user_id: Uuid, hash: &[u8]) -> Vec<u8> {
        [b"push", user_id.as_bytes().as_slice(), hash].concat()
    }

    #[must_use]
    pub fn seal(&self, user_id: Uuid, subscription: &Subscription) -> Vec<u8> {
        let place = Self::place(user_id, &subscription.hash());
        let value = [
            subscription.raw_keys.as_slice(),
            subscription.endpoint.as_str().as_bytes(),
        ]
        .concat();
        sealed::seal(self.secret_key.expose(), &place, &value)
    }

    fn open(&self, target: &Target) -> Option<Subscription> {
        let place = Self::place(target.user_id, &target.endpoint_hash);
        let value = sealed::open(self.secret_key.expose(), &place, &target.sealed)?;
        let (public, rest) = value.split_at_checked(PUBLIC_KEY_BYTES)?;
        let (auth, address) = rest.split_at_checked(AUTH_BYTES)?;
        // Checked again: the list of services can have changed since.
        let endpoint = Endpoint::parse(std::str::from_utf8(address).ok()?).ok()?;
        Subscription::new(endpoint, public, auth)
    }

    async fn send(&self, target: &Target, message: &[u8], now: OffsetDateTime) -> Outcome {
        // Another SECRET_KEY: the browser would refuse the new signature, too.
        let Some(Subscription { endpoint, keys, .. }) = self.open(target) else {
            return Outcome::Gone;
        };
        // Whom a push service can turn to: https only.
        let subject = if self.public_url.starts_with("https://") {
            &self.public_url
        } else {
            DEFAULT_SOURCE_URL
        };
        let host = endpoint.host().to_owned();
        let request = Request {
            authorization: self.vapid.authorization(&endpoint.origin(), subject, now),
            body: keys.encrypt(message),
            endpoint,
        };
        let outcome = self.transport.send(request).await;
        if let Outcome::Refused(status) = outcome {
            tracing::warn!(service = host, status, "a push service refused a message");
        }
        outcome
    }

    /// Tells every device of the user this, now, once: whatever becomes of it, the inbox says the same.
    /// `text` makes it in the device's language.
    pub async fn announce(
        &self,
        pool: &PgPool,
        user_id: Uuid,
        text: impl Fn(Language) -> String,
    ) -> Result<(), sqlx::Error> {
        if !db::instance::push_enabled(pool).await? {
            return Ok(());
        }
        let now = OffsetDateTime::now_utc();
        let targets = db::push::targets(pool, user_id).await?;
        join_all(targets.iter().map(|target| {
            let language = Language::new(&target.language);
            let message = message::notice(language, text(language), &self.public_url);
            async move { self.send(target, &message, now).await }
        }))
        .await;
        Ok(())
    }

    /// Sends a test message, now. A subscription that is gone is removed.
    pub async fn test(&self, pool: &PgPool, target: &Target) -> Result<Outcome, sqlx::Error> {
        let text = message::test(Language::new(&target.language), &self.public_url);
        let outcome = self.send(target, &text, OffsetDateTime::now_utc()).await;
        if outcome == Outcome::Gone {
            db::push::remove(pool, target.id, target.user_id).await?;
        }
        Ok(outcome)
    }
}

/// What a run did, in devices (or in other channels, see [`crate::channels`]).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Pushed {
    pub sent: u64,
    /// Tried again later.
    pub failed: u64,
    /// Removed or paused.
    pub stopped: u64,
}

/// Sends what waits at `now`.
pub async fn run(pool: &PgPool, push: &Push, now: OffsetDateTime) -> Result<Pushed, sqlx::Error> {
    let mut done = Pushed::default();
    drop_older(pool, now - KEEP).await?;
    // Without costs there are no reminders either.
    if !db::instance::push_enabled(pool).await? || !db::instance::costs_enabled(pool).await? {
        return Ok(done);
    }
    loop {
        let targets = claim(pool, now, now - SETTLE, now + CLAIMED, &HOURS, AT_ONCE).await?;
        if targets.is_empty() {
            return Ok(done);
        }
        let results = join_all(targets.iter().map(|one| device(pool, push, one, now))).await;
        for result in results {
            match result? {
                None => {}
                Some(Outcome::Sent) => done.sent += 1,
                Some(Outcome::Gone) => done.stopped += 1,
                Some(Outcome::Refused(_) | Outcome::Unreachable) => done.failed += 1,
            }
        }
    }
}

/// Sends one device its message. `None`: there was nothing left to tell.
async fn device(
    pool: &PgPool,
    push: &Push,
    target: &Target,
    now: OffsetDateTime,
) -> Result<Option<Outcome>, sqlx::Error> {
    let queued = queued(pool, target.id).await?;
    let entries: Vec<Uuid> = queued.iter().map(|one| one.entry_id).collect();
    let dues = waiting(pool, &entries).await?;
    if dues.is_empty() {
        let mut tx = pool.begin().await?;
        settle(&mut tx, target.id, &queued, None).await?;
        tx.commit().await?;
        return Ok(None);
    }
    let language = Language::new(&target.language);
    let detail = target.notify_detail == "detail";
    let text = message::reminder(language, detail, &dues, &push.public_url);
    let outcome = push.send(target, &text, now).await;
    let mut tx = pool.begin().await?;
    let mut outcome = outcome;
    match outcome {
        Outcome::Sent => settle(&mut tx, target.id, &queued, Some(now)).await?,
        Outcome::Gone => {
            if db::push::remove(&mut *tx, target.id, target.user_id).await? {
                stopped(&mut tx, target, now).await?;
            }
        }
        Outcome::Refused(_) | Outcome::Unreachable => {
            let refused = outcome != Outcome::Unreachable;
            let next = now + wait(target.attempts + 1);
            if failed(&mut tx, target.id, refused, REFUSALS_MAX, next, now).await? {
                stopped(&mut tx, target, now).await?;
                outcome = Outcome::Gone;
            }
        }
    }
    tx.commit().await?;
    Ok(Some(outcome))
}

async fn stopped(
    conn: &mut sqlx::PgConnection,
    target: &Target,
    now: OffsetDateTime,
) -> Result<(), sqlx::Error> {
    db::inbox::tell_stopped(
        conn,
        target.user_id,
        target.user_agent.as_deref(),
        None,
        now,
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wait_gets_longer() {
        let minutes: Vec<i64> = (1..=6).map(|count| wait(count).whole_minutes()).collect();
        assert_eq!(minutes, [1, 5, 30, 120, 120, 120]);
    }
}
