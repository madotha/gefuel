//! Reminders by mail, Telegram and Discord: what the hourly job wrote into the inbox, sent to the channels a
//! person has set up. The rules are those of push messages ([`crate::push`]): the outbox holds IDs, the
//! message is made when it is sent, one run of the reminders is one message, only during the person's day and
//! for two days at most; a channel that is gone is removed, one that refuses again and again is paused, and
//! the inbox says so.
//!
//! - One channel of each kind per person. An address and a chat count only once a code came back from there.
//! - An admin switches each kind on; mail and Telegram also need settings of the instance.
//! - Nothing of a message, an address or a person is logged.

pub mod mail;
pub mod message;
pub mod service;
pub mod telegram;

use std::{collections::VecDeque, sync::Arc, sync::Mutex};

use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use futures_util::future::join_all;
use governor::clock::{Clock, MonotonicClock};
use hkdf::Hkdf;
use hmac::{Hmac, KeyInit, Mac};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::Sha256;
use sqlx::{PgConnection, PgPool};
use time::{Duration, OffsetDateTime};
use tokio::sync::OnceCell;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::{
    auth::throttle::LimiterClock,
    config::Config,
    db::{
        self,
        audit::Action,
        channels::{Switches, Target},
        push::{Due, waiting},
    },
    error::ApiError,
    push::{CLAIMED, HOURS, KEEP, Push, Pushed, REFUSALS_MAX, SETTLE, message::Language, wait},
    sealed,
    secret::Secret,
};
use mail::Address;
use message::Reader;
use service::{Outcome, Services, Transport, Webhook};

/// How long the code for a mail address counts, and how often it can be typed.
pub const MAIL_CODE_LASTS: Duration = Duration::minutes(30);
pub const MAIL_CODE_ATTEMPTS: i32 = 5;
/// Codes to one address in a day, whoever asks for them; and wrong codes of one person in a day, over all
/// their codes.
pub const ADDRESS_CODES_PER_DAY: i32 = 3;
pub const WRONG_CODES_PER_DAY: i32 = 10;
/// The next look at a channel that cannot be read: somebody has to put the old `SECRET_KEY` back.
const UNREADABLE_WAIT: Duration = Duration::hours(2);
/// Characters of a name shown for a chat or webhook.
const NAME_MAX: usize = 40;
/// How long the link to the bot counts.
pub const TELEGRAM_CODE_LASTS: Duration = Duration::minutes(10);
/// Mails of the whole instance in any minute ...
pub const MAILS_PER_MINUTE: usize = 10;
/// ... of which reminders leave some to people who wait for their code.
const REMINDERS_PER_MINUTE: usize = 8;
/// Messages on their way at once, per kind.
const AT_ONCE: usize = 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ChannelKind {
    Mail,
    Telegram,
    Discord,
}

impl ChannelKind {
    pub const ALL: [Self; 3] = [Self::Mail, Self::Telegram, Self::Discord];

    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Mail => "mail",
            Self::Telegram => "telegram",
            Self::Discord => "discord",
        }
    }

    #[must_use]
    pub fn stored(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.as_str() == text)
    }
}

/// Where a channel leads.
pub enum Place {
    Mail(Address),
    Telegram(i64),
    Discord(Webhook),
}

impl Place {
    fn text(&self) -> String {
        match self {
            Self::Mail(address) => address.as_str().to_owned(),
            Self::Telegram(chat) => chat.to_string(),
            Self::Discord(webhook) => webhook.parts(),
        }
    }

    /// Checked as when it was typed.
    fn read(kind: ChannelKind, text: &str) -> Option<Self> {
        Some(match kind {
            ChannelKind::Mail => Self::Mail(Address::parse(text)?),
            ChannelKind::Telegram => Self::Telegram(text.parse().ok()?),
            ChannelKind::Discord => Self::Discord(Webhook::from_parts(text)?),
        })
    }

    fn kind(&self) -> ChannelKind {
        match self {
            Self::Mail(_) => ChannelKind::Mail,
            Self::Telegram(_) => ChannelKind::Telegram,
            Self::Discord(_) => ChannelKind::Discord,
        }
    }
}

/// A name somebody chose at Telegram or Discord, fit to be shown: one line, nothing hidden, not too long.
#[must_use]
pub fn shown_name(name: &str) -> Option<String> {
    let clean: String = name
        .chars()
        .map(|c| if c.is_whitespace() { ' ' } else { c })
        .filter(|c| !crate::text::is_hidden(*c))
        .collect();
    let clean = clean.trim();
    if clean.chars().count() <= NAME_MAX {
        return (!clean.is_empty()).then(|| clean.to_owned());
    }
    let start: String = clean.chars().take(NAME_MAX - 1).collect();
    Some(format!("{}…", start.trim_end()))
}

type Instant = <MonotonicClock as Clock>::Instant;

/// The mails of the last minute. *Why not a limiter as for requests: it would let a full budget and what
/// grows back meanwhile through in the same minute.*
struct MailBudget {
    clock: LimiterClock,
    sent: Mutex<VecDeque<Instant>>,
}

impl MailBudget {
    /// Takes up to `wanted` mails while there are fewer than `limit` in the last minute.
    fn take(&self, wanted: usize, limit: usize) -> usize {
        let now = self.clock.now();
        let minute = std::time::Duration::from_mins(1);
        let mut sent = self.sent.lock().expect("nobody panics with it");
        while sent.front().is_some_and(|first| *first + minute <= now) {
            sent.pop_front();
        }
        let taken = limit.saturating_sub(sent.len()).min(wanted);
        sent.extend(std::iter::repeat_n(now, taken));
        taken
    }

    /// Gives back what was not used after all.
    fn give_back(&self, count: usize) {
        let mut sent = self.sent.lock().expect("nobody panics with it");
        let left = sent.len().saturating_sub(count);
        sent.truncate(left);
    }
}

/// How this instance sends.
pub struct Channels {
    mail: bool,
    telegram: bool,
    secret_key: Secret<[u8; 32]>,
    public_url: String,
    transport: Arc<dyn Transport>,
    bot_name: OnceCell<String>,
    mails: MailBudget,
}

/// A message to one channel.
enum Message<'a> {
    Reminder {
        detail: bool,
        dues: &'a [Due],
    },
    Test,
    /// The first one, to a chat or webhook. For a chat with the user name of the account: a stranger can have
    /// pressed "Start".
    Linked(Option<&'a str>),
    /// To the other channels, when one of this kind was added.
    Added(ChannelKind),
}

impl Channels {
    #[must_use]
    pub fn new(config: &Config) -> Self {
        let services = Services::new(
            config.mail.as_ref(),
            config.telegram_bot_token.as_ref(),
            &config.public_url,
        );
        Self::with(config, Arc::new(services), &LimiterClock::default())
    }

    #[must_use]
    pub fn with(config: &Config, transport: Arc<dyn Transport>, clock: &LimiterClock) -> Self {
        Self {
            mail: config.mail.is_some(),
            telegram: config.telegram_bot_token.is_some(),
            secret_key: config.secret_key.clone(),
            public_url: config.public_url.clone(),
            transport,
            bot_name: OnceCell::new(),
            mails: MailBudget {
                clock: clock.clone(),
                sent: Mutex::default(),
            },
        }
    }

    /// Whether the settings for this kind are there.
    #[must_use]
    pub fn is_configured(&self, kind: ChannelKind) -> bool {
        match kind {
            ChannelKind::Mail => self.mail,
            ChannelKind::Telegram => self.telegram,
            ChannelKind::Discord => true,
        }
    }

    /// Whether people can use this kind: an admin has switched it on, and it is configured.
    #[must_use]
    pub fn is_offered(&self, switches: Switches, kind: ChannelKind) -> bool {
        let on = match kind {
            ChannelKind::Mail => switches.mail,
            ChannelKind::Telegram => switches.telegram,
            ChannelKind::Discord => switches.discord,
        };
        on && self.is_configured(kind)
    }

    /// Bound to the person and the kind: in another row it cannot be read.
    fn row(kind: ChannelKind, user_id: Uuid) -> Vec<u8> {
        [
            b"channel ".as_slice(),
            kind.as_str().as_bytes(),
            b" ",
            user_id.as_bytes(),
        ]
        .concat()
    }

    #[must_use]
    pub fn seal(&self, user_id: Uuid, place: &Place) -> Vec<u8> {
        let row = Self::row(place.kind(), user_id);
        sealed::seal(self.secret_key.expose(), &row, place.text().as_bytes())
    }

    /// `None`: another `SECRET_KEY`, or nothing this release takes for an address.
    #[must_use]
    pub fn open(&self, kind: ChannelKind, user_id: Uuid, stored: &[u8]) -> Option<Place> {
        let row = Self::row(kind, user_id);
        let text = sealed::open(self.secret_key.expose(), &row, stored)?;
        Place::read(kind, std::str::from_utf8(&text).ok()?)
    }

    fn name_row(kind: ChannelKind, user_id: Uuid) -> Vec<u8> {
        [b"name of ".as_slice(), &Self::row(kind, user_id)].concat()
    }

    /// The name a channel is known by, see [`shown_name`].
    #[must_use]
    pub fn seal_name(&self, kind: ChannelKind, user_id: Uuid, name: &str) -> Vec<u8> {
        let row = Self::name_row(kind, user_id);
        sealed::seal(self.secret_key.expose(), &row, name.as_bytes())
    }

    #[must_use]
    pub fn open_name(&self, kind: ChannelKind, user_id: Uuid, stored: &[u8]) -> Option<String> {
        let row = Self::name_row(kind, user_id);
        String::from_utf8(sealed::open(self.secret_key.expose(), &row, stored)?).ok()
    }

    /// Under what the codes to an address are counted.
    #[must_use]
    pub fn address_key(&self, address: &Address) -> [u8; 32] {
        let mac = self.mac(b"gefuel-mail-address-v1", &[address.mailbox().as_bytes()]);
        mac.finalize().into_bytes().into()
    }

    /// Under what the wrong codes of a person are counted.
    #[must_use]
    pub fn person_key(&self, user_id: Uuid) -> [u8; 32] {
        let mac = self.mac(b"gefuel-mail-person-v1", &[user_id.as_bytes()]);
        mac.finalize().into_bytes().into()
    }

    /// A keyed hash; `purpose` keeps the uses apart.
    fn mac(&self, purpose: &[u8], parts: &[&[u8]]) -> Hmac<Sha256> {
        let mut key = [0_u8; 32];
        Hkdf::<Sha256>::new(None, self.secret_key.expose())
            .expand(purpose, &mut key)
            .expect("a short output");
        let mut mac = Hmac::<Sha256>::new_from_slice(&key).expect("any key length");
        for part in parts {
            mac.update(part);
        }
        mac
    }

    /// Of the six digits for a mail address. Keyed: a plain hash of so few digits could be tried out.
    #[must_use]
    pub fn mail_code_hash(&self, channel_id: Uuid, code: &str) -> [u8; 32] {
        let parts = [channel_id.as_bytes().as_slice(), code.as_bytes()];
        let mac = self.mac(b"gefuel-mail-code-v1", &parts);
        mac.finalize().into_bytes().into()
    }

    /// Of the code in a link to the bot.
    #[must_use]
    pub fn telegram_code_hash(&self, code: &str) -> [u8; 32] {
        let mac = self.mac(b"gefuel-telegram-code-v1", &[code.as_bytes()]);
        mac.finalize().into_bytes().into()
    }

    /// Ends the mails of this channel, without signing in; it never runs out. Derived from `SECRET_KEY`, so
    /// nothing is stored.
    #[must_use]
    pub fn unsubscribe_token(&self, channel_id: Uuid) -> String {
        let mac = self.mac(b"gefuel-unsubscribe-v1", &[channel_id.as_bytes()]);
        let mut token = channel_id.as_bytes().to_vec();
        token.extend_from_slice(&mac.finalize().into_bytes());
        URL_SAFE_NO_PAD.encode(token)
    }

    /// The channel this token is for.
    #[must_use]
    pub fn read_unsubscribe_token(&self, token: &str) -> Option<Uuid> {
        let bytes = URL_SAFE_NO_PAD.decode(token).ok()?;
        let (id, mac) = bytes.split_at_checked(16)?;
        let expected = self.mac(b"gefuel-unsubscribe-v1", &[id]);
        // In constant time.
        expected.verify_slice(mac).ok()?;
        Uuid::from_slice(id).ok()
    }

    /// One mail a person asked for.
    ///
    /// # Errors
    ///
    /// `too_many_requests`: the instance has sent enough for this minute.
    pub fn take_mail(&self) -> Result<(), ApiError> {
        if self.mails.take(1, MAILS_PER_MINUTE) == 1 {
            Ok(())
        } else {
            Err(ApiError::TooManyRequests {
                retry_after_secs: 60,
            })
        }
    }

    /// Gives back one of [`Self::take_mail`]: no mail went out.
    pub fn give_back_mail(&self) {
        self.mails.give_back(1);
    }

    /// Sends the code that confirms an address.
    pub async fn send_code(&self, language: Language, to: Address, code: &str) -> Outcome {
        let mail = message::code_mail(language, to, code, &self.public_url);
        self.transport.mail(mail).await
    }

    /// Tells a chat or webhook that reminders arrive there now. `account`: whose, for a chat.
    pub async fn greet(&self, language: Language, place: Place, account: Option<&str>) -> Outcome {
        self.send(language, place, Uuid::nil(), Message::Linked(account))
            .await
    }

    /// The name of a webhook, as its owner chose it at Discord; `None` when Discord does not tell.
    pub async fn webhook_name(&self, webhook: Webhook) -> Option<String> {
        let name = self.transport.webhook_name(webhook).await.ok()?;
        shown_name(&name)
    }

    /// Tells the person's other channels and their devices with push messages that `added` was set up: if
    /// somebody else did it, they learn of it. Sent once; the inbox says the same.
    async fn announce(
        &self,
        pool: &PgPool,
        push: &Push,
        user_id: Uuid,
        added: (ChannelKind, OffsetDateTime),
    ) -> Result<(), sqlx::Error> {
        let (kind, at) = added;
        let switches = db::channels::switches(pool).await?;
        let others = db::channels::others(pool, user_id, at).await?;
        let telling = others.iter().filter_map(|(stored, target)| {
            let other = ChannelKind::stored(stored)?;
            if !self.is_offered(switches, other)
                || (other == ChannelKind::Mail && self.take_mail().is_err())
            {
                return None;
            }
            let place = self.open(other, user_id, &target.sealed)?;
            let language = Language::new(&target.language);
            Some(self.send(language, place, target.id, Message::Added(kind)))
        });
        let text = |language| message::added(language, kind);
        let (_, told) = tokio::join!(join_all(telling), push.announce(pool, user_id, text));
        told
    }

    /// The link that opens the bot with this code. The bot's name is asked for once.
    ///
    /// # Errors
    ///
    /// Telegram did not answer.
    pub async fn bot_link(&self, code: &str) -> Result<String, Outcome> {
        let name = self
            .bot_name
            .get_or_try_init(|| self.transport.bot_name())
            .await?;
        Ok(format!("https://t.me/{name}?start={code}"))
    }

    async fn send(
        &self,
        language: Language,
        place: Place,
        channel_id: Uuid,
        message: Message<'_>,
    ) -> Outcome {
        let url = &self.public_url;
        match place {
            Place::Mail(to) => {
                let token = self.unsubscribe_token(channel_id);
                let reader = Reader {
                    to,
                    channel_id,
                    one_click: format!("{url}/api/v1/channels/unsubscribe/{token}"),
                    page: format!("{url}/unsubscribe#{token}"),
                    public_url: url,
                };
                self.transport
                    .mail(match message {
                        Message::Reminder { detail, dues } => {
                            message::reminder_mail(language, detail, dues, reader)
                        }
                        Message::Added(kind) => message::added_mail(language, kind, reader),
                        Message::Test | Message::Linked(_) => message::test_mail(language, reader),
                    })
                    .await
            }
            Place::Telegram(chat) => {
                let text = match message {
                    Message::Reminder { detail, dues } => {
                        message::telegram(language, detail, dues, url)
                    }
                    Message::Test => message::test(language).to_owned(),
                    Message::Linked(account) => message::linked(language, account, url),
                    Message::Added(kind) => message::added(language, kind),
                };
                self.transport.telegram(chat, text).await
            }
            Place::Discord(webhook) => {
                let text = match message {
                    Message::Reminder { detail, dues } => {
                        message::discord(language, detail, dues, url)
                    }
                    Message::Test => message::test(language).to_owned(),
                    Message::Linked(account) => message::linked(language, account, url),
                    Message::Added(kind) => message::added(language, kind),
                };
                self.transport.discord(webhook, text).await
            }
        }
    }

    /// Sends a test message, now. A channel that is gone is removed, one that was paused goes on when it
    /// arrives. One that cannot be read with this `SECRET_KEY` stays, and nothing is reached.
    pub async fn test(
        &self,
        pool: &PgPool,
        kind: ChannelKind,
        target: &Target,
    ) -> Result<Outcome, sqlx::Error> {
        let Some(place) = self.open(kind, target.user_id, &target.sealed) else {
            return Ok(Outcome::Unreachable);
        };
        let language = Language::new(&target.language);
        let outcome = self.send(language, place, target.id, Message::Test).await;
        match outcome {
            Outcome::Sent => db::channels::resume(pool, target.id).await?,
            Outcome::Gone => {
                let mut tx = pool.begin().await?;
                remove_gone(&mut tx, target, kind).await?;
                tx.commit().await?;
            }
            Outcome::Refused(_) | Outcome::Unreachable => {}
        }
        Ok(outcome)
    }
}

/// Removes a channel that does not exist any more, with its entry in the audit log. False: somebody else has
/// removed it.
async fn remove_gone(
    conn: &mut PgConnection,
    target: &Target,
    kind: ChannelKind,
) -> Result<bool, sqlx::Error> {
    let removed = db::channels::remove_by_id(&mut *conn, target.id, kind.as_str()).await?;
    if removed.is_some() {
        record(conn, None, Action::ChannelRemoved, target.id).await?;
    }
    Ok(removed.is_some())
}

/// An entry in the audit log: IDs only.
pub async fn record(
    conn: &mut PgConnection,
    actor: Option<Uuid>,
    action: Action,
    channel_id: Uuid,
) -> Result<(), sqlx::Error> {
    let target = Some(("notify_channel", channel_id));
    db::audit::record(conn, actor, action, target, json!({})).await
}

/// Reminders go to this channel from now on: in the audit log and in the person's inbox.
pub async fn confirmed(
    conn: &mut PgConnection,
    user_id: Uuid,
    id: Uuid,
    kind: ChannelKind,
    now: OffsetDateTime,
) -> Result<(), sqlx::Error> {
    record(&mut *conn, Some(user_id), Action::ChannelConfirmed, id).await?;
    db::inbox::tell_added(conn, user_id, kind.as_str(), now).await
}

/// [`Channels::announce`] beside what is going on: nobody waits for it. `added`: the kind, and when it was
/// confirmed; only channels from before that are told.
pub fn announce(
    pool: &PgPool,
    channels: &Arc<Channels>,
    push: &Arc<Push>,
    user_id: Uuid,
    added: (ChannelKind, OffsetDateTime),
) {
    let (pool, channels, push) = (pool.clone(), channels.clone(), push.clone());
    tokio::spawn(async move {
        if let Err(error) = channels.announce(&pool, &push, user_id, added).await {
            let error = db::error_for_log(&error);
            tracing::warn!(error, "a new channel was not told to the others");
        }
    });
}

/// The password was reset for the person, by an admin (`actor`) or on the server: whoever used the account
/// before gets nothing more. The inbox names what has ended.
pub async fn end_all(
    conn: &mut PgConnection,
    user_id: Uuid,
    actor: Option<Uuid>,
    now: OffsetDateTime,
) -> Result<(), sqlx::Error> {
    for (id, kind, confirmed) in db::channels::remove_all(&mut *conn, user_id).await? {
        record(&mut *conn, actor, Action::ChannelRemoved, id).await?;
        // One that waited for its code never got anything.
        if confirmed {
            db::inbox::tell_stopped(&mut *conn, user_id, None, Some(&kind), now).await?;
        }
    }
    Ok(())
}

/// Sends what waits at `now`. The numbers are channels.
pub async fn run(
    pool: &PgPool,
    channels: &Channels,
    now: OffsetDateTime,
) -> Result<Pushed, sqlx::Error> {
    db::channels::clean(pool, now - KEEP, now - Duration::DAY, now).await?;
    // Without costs there are no reminders either.
    if !db::instance::costs_enabled(pool).await? {
        return Ok(Pushed::default());
    }
    let switches = db::channels::switches(pool).await?;
    let offered = ChannelKind::ALL
        .into_iter()
        .filter(|kind| channels.is_offered(switches, *kind));
    // Side by side: a mail server that does not answer holds up nothing else.
    let runs = join_all(offered.map(|kind| run_kind(pool, channels, kind, now))).await;
    let mut done = Pushed::default();
    let mut unreadable = 0;
    for one in runs {
        let (one, locked) = one?;
        unreadable += locked;
        done.sent += one.sent;
        done.failed += one.failed;
        done.stopped += one.stopped;
    }
    if unreadable > 0 {
        tracing::warn!(
            channels = unreadable,
            "channels cannot be read: was SECRET_KEY changed? Nothing is removed; with the old key they work \
             again, else their owners remove them and set them up again"
        );
    }
    Ok(done)
}

/// What was done, and how many channels could not be read.
async fn run_kind(
    pool: &PgPool,
    channels: &Channels,
    kind: ChannelKind,
    now: OffsetDateTime,
) -> Result<(Pushed, u64), sqlx::Error> {
    let mut done = Pushed::default();
    let mut unreadable = 0;
    loop {
        let most = if kind == ChannelKind::Mail {
            channels.mails.take(AT_ONCE, REMINDERS_PER_MINUTE)
        } else {
            AT_ONCE
        };
        if most == 0 {
            // The rest follows with the next runs.
            return Ok((done, unreadable));
        }
        let (settled, again) = (now - SETTLE, now + CLAIMED);
        let limit = i64::try_from(most).unwrap_or(1);
        let targets =
            db::channels::claim(pool, kind.as_str(), now, settled, again, &HOURS, limit).await?;
        if kind == ChannelKind::Mail {
            channels.mails.give_back(most - targets.len());
        }
        if targets.is_empty() {
            return Ok((done, unreadable));
        }
        let results = join_all(
            targets
                .iter()
                .map(|target| channel(pool, channels, kind, target, now)),
        )
        .await;
        for result in results {
            match result? {
                Told::Nothing => {}
                Told::Unreadable => unreadable += 1,
                Told::Tried(Outcome::Sent) => done.sent += 1,
                Told::Tried(Outcome::Gone) => done.stopped += 1,
                Told::Tried(Outcome::Refused(_) | Outcome::Unreachable) => done.failed += 1,
            }
        }
    }
}

/// What became of a channel something waited for.
enum Told {
    /// There was nothing left to tell.
    Nothing,
    /// Its address cannot be decrypted. What waits stays, for as long as anything waits.
    Unreadable,
    Tried(Outcome),
}

/// Sends one channel its message.
async fn channel(
    pool: &PgPool,
    channels: &Channels,
    kind: ChannelKind,
    target: &Target,
    now: OffsetDateTime,
) -> Result<Told, sqlx::Error> {
    let queued = db::channels::queued(pool, target.id).await?;
    let entries: Vec<Uuid> = queued.iter().map(|one| one.entry_id).collect();
    let dues = waiting(pool, &entries).await?;
    if dues.is_empty() {
        let mut tx = pool.begin().await?;
        db::channels::settle(&mut tx, target.id, &queued, None).await?;
        tx.commit().await?;
        return Ok(Told::Nothing);
    }
    let Some(place) = channels.open(kind, target.user_id, &target.sealed) else {
        db::channels::postpone(pool, target.id, now + UNREADABLE_WAIT).await?;
        return Ok(Told::Unreadable);
    };
    let language = Language::new(&target.language);
    let detail = target.notify_detail == "detail";
    let message = Message::Reminder {
        detail,
        dues: &dues,
    };
    let mut outcome = channels.send(language, place, target.id, message).await;
    let mut tx = pool.begin().await?;
    match outcome {
        Outcome::Sent => db::channels::settle(&mut tx, target.id, &queued, Some(now)).await?,
        Outcome::Gone => {
            if remove_gone(&mut tx, target, kind).await? {
                stopped(&mut tx, target.user_id, kind, now).await?;
            }
        }
        Outcome::Refused(_) | Outcome::Unreachable => {
            let refused = outcome != Outcome::Unreachable;
            let next = now + wait(target.attempts + 1);
            let id = target.id;
            if db::channels::failed(&mut tx, id, refused, REFUSALS_MAX, next, now).await? {
                stopped(&mut tx, target.user_id, kind, now).await?;
                outcome = Outcome::Gone;
            }
        }
    }
    tx.commit().await?;
    Ok(Told::Tried(outcome))
}

/// Tells the person in the inbox that this channel has ended or is paused.
pub async fn stopped(
    conn: &mut PgConnection,
    user_id: Uuid,
    kind: ChannelKind,
    now: OffsetDateTime,
) -> Result<(), sqlx::Error> {
    db::inbox::tell_stopped(conn, user_id, None, Some(kind.as_str()), now).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn never_more_than_ten_mails_in_any_minute() {
        let clock = LimiterClock::manual();
        let budget = MailBudget {
            clock: clock.clone(),
            sent: Mutex::default(),
        };
        assert_eq!(budget.take(5, REMINDERS_PER_MINUTE), 5);
        clock.advance(std::time::Duration::from_secs(30));
        assert_eq!(budget.take(5, REMINDERS_PER_MINUTE), 3);
        assert_eq!(budget.take(5, REMINDERS_PER_MINUTE), 0);
        // Somebody waits for a code.
        assert_eq!(budget.take(1, MAILS_PER_MINUTE), 1);
        assert_eq!(budget.take(5, MAILS_PER_MINUTE), 1);
        assert_eq!(budget.take(1, MAILS_PER_MINUTE), 0);
        clock.advance(std::time::Duration::from_secs(30));
        // The first five are a minute old, the others are not.
        assert_eq!(budget.take(9, MAILS_PER_MINUTE), 5);
        budget.give_back(2);
        assert_eq!(budget.take(9, MAILS_PER_MINUTE), 2);
    }

    #[test]
    fn names_are_one_short_line() {
        assert_eq!(shown_name(" Anna\n B. ").as_deref(), Some("Anna  B."));
        assert_eq!(shown_name("A\u{202e}n\u{0}na").as_deref(), Some("Anna"));
        assert_eq!(shown_name(" \u{200b}\t"), None);
        let long = shown_name(&"ü".repeat(41)).unwrap();
        assert_eq!(long.chars().count(), NAME_MAX);
        assert!(long.ends_with("ü…"));
        assert_eq!(shown_name(&"ü".repeat(40)).unwrap(), "ü".repeat(40));
    }

    #[test]
    fn a_token_ends_only_its_own_channel() {
        let pairs = [
            ("DATABASE_URL", "postgres://u:p@db:5432/gefuel"),
            ("SECRET_KEY", crate::config::DEV_SECRET_KEY),
        ];
        let find = |name: &str| pairs.iter().find(|(key, _)| *key == name);
        let config = Config::from_lookup(|name| find(name).map(|(_, value)| (*value).to_owned()));
        let channels = Channels::new(&config.unwrap());
        let (one, other) = (Uuid::now_v7(), Uuid::now_v7());
        let token = channels.unsubscribe_token(one);
        assert_eq!(token.len(), 64);
        assert_eq!(channels.read_unsubscribe_token(&token), Some(one));
        // The MAC of one with the ID of another; and nonsense.
        let mixed = format!(
            "{}{}",
            &channels.unsubscribe_token(other)[..21],
            &token[21..]
        );
        for bad in [mixed.as_str(), "", "x", &token[..63], &format!("{token}A")] {
            assert_eq!(channels.read_unsubscribe_token(bad), None, "{bad}");
        }
        // The hash of a code counts for its channel alone.
        assert_ne!(
            channels.mail_code_hash(one, "123456"),
            channels.mail_code_hash(other, "123456")
        );
    }
}
