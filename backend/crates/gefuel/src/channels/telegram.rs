//! Linking a Telegram chat. The app shows a link with a one-time code; opening it sends `/start <code>` to
//! the bot, and only that tells the chat. The bot is asked for messages only while a code is open, by one
//! instance at a time; everything else people write to it is passed over.
//!
//! That one instance holds a lease and not a lock: a lock would keep a transaction open for minutes.

use std::{sync::Arc, time::Duration};

use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use sqlx::PgPool;
use time::OffsetDateTime;
use tokio::time::sleep;
use uuid::Uuid;

use super::{
    ChannelKind, Channels, Place, announce, confirmed,
    service::{Outcome, Update},
};
use crate::{
    channels::shown_name,
    db,
    push::{Push, message::Language},
};

/// The name of the lease.
pub const JOB: &str = "telegram";
/// Longer than one question with everything that can follow it.
const LEASE: time::Duration = time::Duration::seconds(90);

/// How long one question waits for a message.
const LISTEN: Duration = Duration::from_secs(10);
/// Before the next question when nothing came.
const PAUSE: Duration = Duration::from_secs(1);
/// Before the next question when Telegram did not answer.
const TRY_AGAIN: Duration = Duration::from_secs(15);

/// A code for the link: 128 random bits, in letters that Telegram takes there.
#[must_use]
pub fn new_code() -> String {
    let mut bytes = [0_u8; 16];
    rand::fill(&mut bytes);
    URL_SAFE_NO_PAD.encode(bytes)
}

/// Asks for messages until no code is open any more. Returns how many chats were linked.
pub async fn listen(
    pool: &PgPool,
    channels: &Arc<Channels>,
    push: &Arc<Push>,
) -> Result<u64, sqlx::Error> {
    let mut linked = 0;
    let holder = Uuid::now_v7();
    let mut offset = None;
    // The lease is renewed before every question and after every chat: whoever stops loses it soon.
    while is_wanted(pool, channels).await? {
        if !db::channels::lease(pool, JOB, holder, LEASE).await? {
            return Ok(linked);
        }
        let Ok(updates) = channels.transport.updates(offset, LISTEN).await else {
            sleep(TRY_AGAIN).await;
            continue;
        };
        if updates.messages.is_empty() {
            sleep(PAUSE).await;
        }
        for update in &updates.messages {
            if link(pool, channels, push, update, OffsetDateTime::now_utc()).await? {
                linked += 1;
                db::channels::lease(pool, JOB, holder, LEASE).await?;
            }
        }
        offset = updates.next.or(offset);
    }
    if offset.is_some() {
        // Done with these: nothing of them stays at Telegram.
        let _ = channels.transport.updates(offset, Duration::ZERO).await;
    }
    db::channels::end_lease(pool, JOB, holder).await?;
    Ok(linked)
}

async fn is_wanted(pool: &PgPool, channels: &Channels) -> Result<bool, sqlx::Error> {
    let switches = db::channels::switches(pool).await?;
    Ok(channels.is_offered(switches, ChannelKind::Telegram)
        && db::channels::telegram_is_open(pool, OffsetDateTime::now_utc()).await?)
}

/// Links the chat when the message holds an open code.
async fn link(
    pool: &PgPool,
    channels: &Arc<Channels>,
    push: &Arc<Push>,
    update: &Update,
    now: OffsetDateTime,
) -> Result<bool, sqlx::Error> {
    // In a group everybody would read along.
    if !update.private {
        return Ok(false);
    }
    let Some(code) = update.text.strip_prefix("/start ") else {
        return Ok(false);
    };
    let hash = channels.telegram_code_hash(code.trim());
    let mut tx = pool.begin().await?;
    let Some(waiting) = db::channels::linking(&mut *tx, &hash, now).await? else {
        return Ok(false);
    };
    let sealed = channels.seal(waiting.user_id, &Place::Telegram(update.chat));
    let kind = ChannelKind::Telegram;
    let name = update.name.as_deref().and_then(shown_name);
    let name = name.map(|name| channels.seal_name(kind, waiting.user_id, &name));
    let (id, user_id) = (waiting.id, waiting.user_id);
    if !db::channels::confirm(&mut *tx, id, &hash, Some(&sealed), name.as_deref(), now).await? {
        return Ok(false);
    }
    confirmed(&mut tx, user_id, id, kind, now).await?;
    tx.commit().await?;
    announce(pool, channels, push, user_id, (kind, now));
    let language = Language::new(&waiting.language);
    let greeted = channels
        .greet(
            language,
            Place::Telegram(update.chat),
            Some(&waiting.username),
        )
        .await;
    if greeted != Outcome::Sent {
        tracing::warn!("the first message to a linked chat was not sent");
    }
    Ok(true)
}
