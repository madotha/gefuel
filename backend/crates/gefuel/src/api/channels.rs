//! `/me/channels`: the signed-in user's reminders by mail, Telegram and Discord, one of each kind.
//!
//! - Only the user's own, by their user ID. Where a channel leads is taken in and never given out; only what
//!   its owner recognises it by: part of a mail address, the name in a chat, the name of a webhook.
//! - Whoever adds one gets it told: in the inbox, by the other channels and by push messages.
//! - [`unsubscribe`] is the one route here without a sign-in: a mail provider calls it.

use axum::{Json, extract::State, http::StatusCode};
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use time::{Duration, OffsetDateTime};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::{
    access::CurrentUser,
    api::{
        extract::{ApiJson, ApiPath},
        instance::LANGUAGES,
    },
    channels::{
        self, ADDRESS_CODES_PER_DAY, ChannelKind, MAIL_CODE_ATTEMPTS, MAIL_CODE_LASTS, Place,
        TELEGRAM_CODE_LASTS, WRONG_CODES_PER_DAY,
        mail::Address,
        record,
        service::{Outcome, Webhook},
        telegram,
    },
    client_ip::ClientIp,
    db::{
        self,
        audit::Action,
        channels::{Channel, Code, NewChannel},
    },
    error::{ApiError, FieldError, ProblemDoc},
    push::message::Language,
    web::AppState,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ChannelState {
    /// Not set up.
    None,
    /// Waits for its code until `code_expires_at`: the one in the mail, or the link opened in Telegram.
    Pending,
    /// Reminders go there.
    Confirmed,
}

/// One way for the user's reminders. Which it is and whether the instance has it is always told.
#[derive(Debug, Serialize, ToSchema)]
pub struct ReminderChannel {
    pub kind: ChannelKind,
    /// An admin has switched this kind on and the server has the settings for it. Otherwise nothing is sent
    /// and nothing can be added; a channel that is there stays and can be removed.
    pub offered: bool,
    pub state: ChannelState,
    /// What its owner knows it by. Mail: `a…@example.org`. Telegram: the first name in the chat. Discord: the
    /// name of the webhook. `null` when none is known; not when it is `none`.
    pub target: Option<String>,
    /// Refused several times in a row: nothing is sent until a test message arrives.
    pub paused: bool,
    #[serde(with = "time::serde::rfc3339::option")]
    pub code_expires_at: Option<OffsetDateTime>,
    /// The last reminder that was taken there.
    #[serde(with = "time::serde::rfc3339::option")]
    pub last_sent_at: Option<OffsetDateTime>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ReminderChannels {
    /// Mail, Telegram, Discord, in this order.
    pub channels: Vec<ReminderChannel>,
}

fn shown(
    state: &AppState,
    user_id: Uuid,
    kind: ChannelKind,
    offered: bool,
    channel: Option<&Channel>,
) -> ReminderChannel {
    let target = channel.and_then(|channel| {
        if let Some(name) = &channel.sealed_name {
            return state.channels.open_name(kind, user_id, name);
        }
        match state
            .channels
            .open(kind, user_id, channel.sealed.as_deref()?)?
        {
            Place::Mail(address) => Some(address.masked()),
            // The number of a chat says nothing, and a webhook is a secret.
            Place::Telegram(_) | Place::Discord(_) => None,
        }
    });
    ReminderChannel {
        kind,
        offered,
        state: match channel {
            None => ChannelState::None,
            Some(channel) if channel.confirmed_at.is_none() => ChannelState::Pending,
            Some(_) => ChannelState::Confirmed,
        },
        target,
        paused: channel.is_some_and(|channel| channel.paused_at.is_some()),
        code_expires_at: channel.and_then(|channel| channel.code_expires_at),
        last_sent_at: channel.and_then(|channel| channel.last_sent_at),
    }
}

async fn all(state: &AppState, user_id: Uuid) -> Result<Vec<ReminderChannel>, ApiError> {
    let switches = db::channels::switches(&state.pool).await?;
    let found = db::channels::list(&state.pool, user_id, OffsetDateTime::now_utc()).await?;
    Ok(ChannelKind::ALL
        .into_iter()
        .map(|kind| {
            let offered = state.channels.is_offered(switches, kind);
            let channel = found.iter().find(|one| one.kind == kind.as_str());
            shown(state, user_id, kind, offered, channel)
        })
        .collect())
}

async fn one(
    state: &AppState,
    user_id: Uuid,
    kind: ChannelKind,
) -> Result<ReminderChannel, ApiError> {
    let found = all(state, user_id).await?;
    let one = found.into_iter().find(|one| one.kind == kind);
    one.ok_or(ApiError::NotFound)
}

async fn check_offered(state: &AppState, kind: ChannelKind) -> Result<(), ApiError> {
    let switches = db::channels::switches(&state.pool).await?;
    if state.channels.is_offered(switches, kind) {
        Ok(())
    } else {
        Err(ApiError::ChannelOff)
    }
}

/// The ways for the user's reminders besides the app and push messages.
#[utoipa::path(
    get,
    path = "/me/channels",
    operation_id = "show_channels",
    tag = "me",
    responses(
        (status = 200, description = "One entry per kind", body = ReminderChannels),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn list(
    State(state): State<AppState>,
    user: CurrentUser,
) -> Result<Json<ReminderChannels>, ApiError> {
    let channels = all(&state, user.id()).await?;
    Ok(Json(ReminderChannels { channels }))
}

/// What a new channel needs: `mail` an `address`, `discord` a `webhook`, `telegram` neither.
#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct NewReminderChannel {
    /// `de` or `en`: the language of the messages.
    pub language: String,
    #[serde(default)]
    #[schema(max_length = 254)]
    pub address: Option<String>,
    /// `https://discord.com/api/webhooks/…`, as Discord shows it.
    #[serde(default)]
    #[schema(max_length = 300)]
    pub webhook: Option<String>,
}

/// Where a new channel leads, as far as the request tells it.
enum Wanted {
    Mail(Address),
    Telegram,
    Discord(Webhook),
}

impl NewReminderChannel {
    fn check(&self, kind: ChannelKind) -> Result<Wanted, ApiError> {
        let mut errors = Vec::new();
        if !LANGUAGES.contains(&self.language.as_str()) {
            errors.push(FieldError::new("language", "unsupported"));
        }
        for (field, given, wanted) in [
            ("address", self.address.is_some(), kind == ChannelKind::Mail),
            (
                "webhook",
                self.webhook.is_some(),
                kind == ChannelKind::Discord,
            ),
        ] {
            if given != wanted {
                let code = if wanted { "required" } else { "not_allowed" };
                errors.push(FieldError::new(field, code));
            }
        }
        if !errors.is_empty() {
            return Err(ApiError::Validation(errors));
        }
        match kind {
            ChannelKind::Mail => Address::parse(self.address.as_deref().unwrap_or_default())
                .map(Wanted::Mail)
                .ok_or_else(|| ApiError::field("address", "invalid")),
            ChannelKind::Telegram => Ok(Wanted::Telegram),
            ChannelKind::Discord => Webhook::parse(self.webhook.as_deref().unwrap_or_default())
                .map(Wanted::Discord)
                .map_err(|code| ApiError::field("webhook", code)),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AddedReminderChannel {
    pub channel: ReminderChannel,
    /// Telegram only: opens the bot with a one-time code, once and for 10 minutes. The channel is confirmed
    /// when the person presses "Start" there: ask `GET /me/channels` until it is.
    pub link: Option<String>,
}

/// The answer to a message somebody waits for.
fn delivered(outcome: Outcome, field: &str) -> Result<(), ApiError> {
    match outcome {
        Outcome::Sent => Ok(()),
        Outcome::Gone => Err(ApiError::field(field, "gone")),
        Outcome::Refused(_) => Err(ApiError::field(field, "refused")),
        Outcome::Unreachable => Err(ApiError::ChannelUnreachable),
    }
}

/// Stores the channel, with its entries in the audit log. One that needs no code is told to the person.
async fn store(
    state: &AppState,
    channel: &NewChannel<'_>,
    kind: ChannelKind,
) -> Result<(), ApiError> {
    let now = OffsetDateTime::now_utc();
    let mut tx = state.pool.begin().await?;
    if !db::channels::store(&mut tx, channel, now).await? {
        return Err(ApiError::Conflict("channel_exists"));
    }
    let (id, user_id) = (channel.id, channel.user_id);
    record(&mut tx, Some(user_id), Action::ChannelAdded, id).await?;
    if channel.code.is_none() {
        channels::confirmed(&mut tx, user_id, id, kind, now).await?;
    }
    tx.commit().await?;
    if channel.code.is_none() {
        channels::announce(
            &state.pool,
            &state.channels,
            &state.push,
            user_id,
            (kind, now),
        );
    }
    Ok(())
}

/// Counted for a day, so nobody has to know when it ends to the minute.
const TOO_MANY_CODES: ApiError = ApiError::TooManyRequests {
    retry_after_secs: 60 * 60,
};

/// Stores the address with its code, then sends the code: what cannot be stored is not sent, and what was not
/// sent does not stay.
async fn add_mail(
    state: &AppState,
    user_id: Uuid,
    address: Address,
    language: &str,
) -> Result<(), ApiError> {
    let (channels, kind) = (&state.channels, ChannelKind::Mail);
    let now = OffsetDateTime::now_utc();
    let key = channels.address_key(&address);
    let (id, code) = (Uuid::now_v7(), six_digits());
    // The instance's mails first: when they are used up, nothing of the person's own is.
    channels.take_mail()?;
    let stored = async {
        state.auth.limiters.check_channel_code(user_id)?;
        let day = now - Duration::DAY;
        let most = ADDRESS_CODES_PER_DAY;
        if !db::channels::count_code(&state.pool, "sent", &key, most, day, now).await? {
            return Err(TOO_MANY_CODES);
        }
        let channel = NewChannel {
            id,
            user_id,
            kind: kind.as_str(),
            sealed: Some(&channels.seal(user_id, &Place::Mail(address.clone()))),
            sealed_name: None,
            language,
            code: Some(Code {
                hash: &channels.mail_code_hash(id, &code),
                expires_at: now + MAIL_CODE_LASTS,
            }),
        };
        let done = store(state, &channel, kind).await;
        if done.is_err() {
            db::channels::uncount_code(&state.pool, "sent", &key, now).await?;
        }
        done
    };
    if let Err(error) = stored.await {
        channels.give_back_mail();
        return Err(error);
    }
    let sent = channels
        .send_code(Language::new(language), address, &code)
        .await;
    if sent != Outcome::Sent {
        take_back(&state.pool, user_id, id).await?;
        // A mail server that is down must not use up the day of an address.
        if sent == Outcome::Unreachable {
            db::channels::uncount_code(&state.pool, "sent", &key, now).await?;
        }
    }
    delivered(sent, "address")
}

/// Removes an address whose code never went out.
async fn take_back(pool: &PgPool, user_id: Uuid, id: Uuid) -> Result<(), sqlx::Error> {
    let mut tx = pool.begin().await?;
    let removed = db::channels::remove_by_id(&mut *tx, id, ChannelKind::Mail.as_str()).await?;
    if removed.is_some() {
        record(&mut tx, Some(user_id), Action::ChannelRemoved, id).await?;
    }
    tx.commit().await
}

/// Six digits, each as likely as the others.
fn six_digits() -> String {
    format!("{:06}", rand::random_range(0..1_000_000_u32))
}

/// Sets up a channel. `mail`: sends a code to the address, to be typed within 30 minutes
/// (`POST /me/channels/mail/confirm`). `telegram`: answers a link to the bot. `discord`: sends a first message
/// to the webhook; when it arrives the channel is confirmed. One that still waits for its code is replaced. A new
/// channel is told to the user: in the inbox (`channel_added`), by their other channels and by push messages.
#[utoipa::path(
    post,
    path = "/me/channels/{kind}",
    operation_id = "add_channel",
    tag = "me",
    params(("kind" = ChannelKind, Path, description = "`mail`, `telegram` or `discord`")),
    request_body = NewReminderChannel,
    responses(
        (status = 201, description = "Added; `mail` and `telegram` wait for their code", body = AddedReminderChannel),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 403, description = "`channel_off`: switched off by an admin, or not configured", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 404, description = "`not_found`: no such kind", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 409, description = "`channel_exists`: remove the confirmed one first", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 422, description = "`address`: `required`, `not_allowed`, `invalid`, `refused` (by the mail server); `webhook`: `required`, `not_allowed`, `invalid`, `unsupported` (none of Discord), `gone`, `refused`; `language`: `unsupported`", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 429, description = "`too_many_requests`: 3 codes an hour and 3 a day to one address, 5 links to Telegram an hour, 5 messages an hour to Discord, 10 mails a minute for the instance", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 503, description = "`channel_unreachable`: the server did not reach the mail server, Telegram or Discord; nothing is stored", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn add(
    State(state): State<AppState>,
    user: CurrentUser,
    ApiPath(kind): ApiPath<ChannelKind>,
    ApiJson(body): ApiJson<NewReminderChannel>,
) -> Result<(StatusCode, Json<AddedReminderChannel>), ApiError> {
    let wanted = body.check(kind)?;
    let user_id = user.id();
    check_offered(&state, kind).await?;
    // Before anything is sent; the unique key decides in the end.
    if db::channels::is_confirmed(&state.pool, user_id, kind.as_str()).await? {
        return Err(ApiError::Conflict("channel_exists"));
    }
    let language = Language::new(&body.language);
    let id = Uuid::now_v7();
    let mut link = None;
    match wanted {
        Wanted::Mail(address) => add_mail(&state, user_id, address, &body.language).await?,
        Wanted::Telegram => {
            state.auth.limiters.check_channel_link(user_id)?;
            let code = telegram::new_code();
            let found = state.channels.bot_link(&code).await;
            link = Some(found.map_err(|_| ApiError::ChannelUnreachable)?);
            let channel = NewChannel {
                id,
                user_id,
                kind: kind.as_str(),
                sealed: None,
                sealed_name: None,
                language: &body.language,
                code: Some(Code {
                    hash: &state.channels.telegram_code_hash(&code),
                    expires_at: OffsetDateTime::now_utc() + TELEGRAM_CODE_LASTS,
                }),
            };
            store(&state, &channel, kind).await?;
        }
        Wanted::Discord(webhook) => {
            state.auth.limiters.check_channel_test(user_id, kind)?;
            let channels = &state.channels;
            let place = || Place::Discord(webhook.clone());
            delivered(channels.greet(language, place(), None).await, "webhook")?;
            let name = channels.webhook_name(webhook.clone()).await;
            let name = name.map(|name| channels.seal_name(kind, user_id, &name));
            let channel = NewChannel {
                id,
                user_id,
                kind: kind.as_str(),
                sealed: Some(&channels.seal(user_id, &place())),
                sealed_name: name.as_deref(),
                language: &body.language,
                code: None,
            };
            store(&state, &channel, kind).await?;
        }
    }
    let channel = one(&state, user_id, kind).await?;
    Ok((
        StatusCode::CREATED,
        Json(AddedReminderChannel { channel, link }),
    ))
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ChannelCode {
    /// The six digits from the mail; spaces do not count.
    pub code: String,
}

/// Confirms the mail address with the code from the mail. Five attempts, then another code is needed.
/// Telegram confirms itself.
#[utoipa::path(
    post,
    path = "/me/channels/{kind}/confirm",
    operation_id = "confirm_channel",
    tag = "me",
    params(("kind" = ChannelKind, Path, description = "`mail`")),
    request_body = ChannelCode,
    responses(
        (status = 200, description = "Confirmed: reminders go there", body = ReminderChannel),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 403, description = "`channel_off`: switched off by an admin, or not configured", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 404, description = "`not_found`: this kind has no code to type", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 409, description = "`code_expired`: no code is open, or it was typed wrong five times: ask for another one", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 429, description = "`too_many_requests`: 10 wrong codes a day, also for the right one", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 422, description = "`code`: `invalid` (not six digits; does not count as an attempt), `wrong`", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn confirm(
    State(state): State<AppState>,
    user: CurrentUser,
    ApiPath(kind): ApiPath<ChannelKind>,
    ApiJson(body): ApiJson<ChannelCode>,
) -> Result<Json<ReminderChannel>, ApiError> {
    if kind != ChannelKind::Mail {
        return Err(ApiError::NotFound);
    }
    let code: String = body.code.chars().filter(|c| !c.is_whitespace()).collect();
    if code.len() != 6 || !code.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(ApiError::field("code", "invalid"));
    }
    check_offered(&state, kind).await?;
    let (user_id, now) = (user.id(), OffsetDateTime::now_utc());
    // Counted and stored before it is compared: attempts at the same time count, too.
    let open =
        db::channels::attempt(&state.pool, user_id, kind.as_str(), MAIL_CODE_ATTEMPTS, now).await?;
    let (id, stored) = open.ok_or(ApiError::Conflict("code_expired"))?;
    // Counted as wrong until it proves right, for the same reason.
    let (key, day) = (state.channels.person_key(user_id), now - Duration::DAY);
    let most = WRONG_CODES_PER_DAY;
    if !db::channels::count_code(&state.pool, "wrong", &key, most, day, now).await? {
        return Err(TOO_MANY_CODES);
    }
    let hash = state.channels.mail_code_hash(id, &code);
    if !bool::from(subtle::ConstantTimeEq::ct_eq(
        hash.as_slice(),
        stored.as_slice(),
    )) {
        return Err(ApiError::field("code", "wrong"));
    }
    let mut tx = state.pool.begin().await?;
    if !db::channels::confirm(&mut *tx, id, &hash, None, None, now).await? {
        return Err(ApiError::Conflict("code_expired"));
    }
    db::channels::uncount_code(&mut *tx, "wrong", &key, now).await?;
    channels::confirmed(&mut tx, user_id, id, kind, now).await?;
    tx.commit().await?;
    channels::announce(
        &state.pool,
        &state.channels,
        &state.push,
        user_id,
        (kind, now),
    );
    Ok(Json(one(&state, user_id, kind).await?))
}

/// Removes a channel, confirmed or not. Also while its kind is switched off.
#[utoipa::path(
    delete,
    path = "/me/channels/{kind}",
    operation_id = "remove_channel",
    tag = "me",
    params(("kind" = ChannelKind, Path, description = "`mail`, `telegram` or `discord`")),
    responses(
        (status = 204, description = "Removed"),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 404, description = "`not_found`", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn remove(
    State(state): State<AppState>,
    user: CurrentUser,
    ApiPath(kind): ApiPath<ChannelKind>,
) -> Result<StatusCode, ApiError> {
    let mut tx = state.pool.begin().await?;
    let removed = db::channels::remove(&mut *tx, user.id(), kind.as_str()).await?;
    let id = removed.ok_or(ApiError::NotFound)?;
    record(&mut tx, Some(user.id()), Action::ChannelRemoved, id).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ChannelTestResult {
    /// It was taken there. A mail can still end in the spam folder.
    Sent,
    /// The chat has blocked the bot, or the webhook was deleted; the channel was removed.
    Gone,
    /// It was not accepted.
    Refused,
    /// The server did not reach the mail server, Telegram or Discord.
    Unreachable,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ChannelTest {
    pub result: ChannelTestResult,
}

/// Sends a test message to the user's own channel, at any hour. When it arrives, a pause ends.
#[utoipa::path(
    post,
    path = "/me/channels/{kind}/test",
    operation_id = "test_channel",
    tag = "me",
    params(("kind" = ChannelKind, Path, description = "`mail`, `telegram` or `discord`")),
    responses(
        (status = 200, description = "What became of it", body = ChannelTest),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 403, description = "`channel_off`: switched off by an admin, or not configured", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 404, description = "`not_found`: no confirmed channel of this kind", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 429, description = "`too_many_requests`: 5 an hour for each kind, 10 mails a minute for the instance", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn test(
    State(state): State<AppState>,
    user: CurrentUser,
    ApiPath(kind): ApiPath<ChannelKind>,
) -> Result<Json<ChannelTest>, ApiError> {
    check_offered(&state, kind).await?;
    let target = db::channels::target(&state.pool, user.id(), kind.as_str()).await?;
    let target = target.ok_or(ApiError::NotFound)?;
    state.auth.limiters.check_channel_test(user.id(), kind)?;
    if kind == ChannelKind::Mail {
        state.channels.take_mail()?;
    }
    let result = match state.channels.test(&state.pool, kind, &target).await? {
        Outcome::Sent => ChannelTestResult::Sent,
        Outcome::Gone => ChannelTestResult::Gone,
        Outcome::Refused(_) => ChannelTestResult::Refused,
        Outcome::Unreachable => ChannelTestResult::Unreachable,
    };
    Ok(Json(ChannelTest { result }))
}

/// Ends the mails of one channel, without signing in: the one click of a mail program (RFC 8058) and the
/// app's page `/unsubscribe`. The token is in every mail. The answer is the same for every token; any body is
/// ignored. Only `POST`: programs that look at the links of a mail must not end anything.
#[utoipa::path(
    post,
    path = "/channels/unsubscribe/{token}",
    operation_id = "unsubscribe_channel",
    tag = "me",
    params(("token" = String, Path, description = "From the mail")),
    responses(
        (status = 204, description = "No more mails come there, if the token was one"),
        (status = 429, description = "`too_many_requests`: 30 a minute per network", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn unsubscribe(
    State(state): State<AppState>,
    client: ClientIp,
    ApiPath(token): ApiPath<String>,
) -> Result<StatusCode, ApiError> {
    state.auth.limiters.check_unsubscribe(client.network())?;
    if let Some(id) = state.channels.read_unsubscribe_token(&token) {
        let mut tx = state.pool.begin().await?;
        let kind = ChannelKind::Mail;
        if let Some(owner) = db::channels::remove_by_id(&mut *tx, id, kind.as_str()).await? {
            // Nobody is signed in: the mail can have been passed on.
            record(&mut tx, None, Action::ChannelRemoved, id).await?;
            channels::stopped(&mut tx, owner, kind, OffsetDateTime::now_utc()).await?;
            tx.commit().await?;
        }
    }
    Ok(StatusCode::NO_CONTENT)
}
