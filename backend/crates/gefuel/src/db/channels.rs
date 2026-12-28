//! `notify_channels` and `channel_outbox`: who gets reminders by mail, Telegram or Discord, and what still
//! has to be sent there. What of the entries still counts is asked as for push messages
//! ([`super::push::waiting`]).

use sqlx::{PgConnection, PgExecutor, PgPool};
use time::OffsetDateTime;
use uuid::Uuid;

use super::push::Queued;

/// Which kinds an admin has switched on.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Switches {
    pub mail: bool,
    pub telegram: bool,
    pub discord: bool,
}

pub async fn switches(executor: impl PgExecutor<'_>) -> Result<Switches, sqlx::Error> {
    sqlx::query_as!(
        Switches,
        "SELECT mail_reminders AS mail, telegram_reminders AS telegram, discord_reminders AS discord
         FROM instance_settings"
    )
    .fetch_one(executor)
    .await
}

/// A channel as its owner sees it, the target still encrypted.
#[derive(Debug, Clone)]
pub struct Channel {
    pub id: Uuid,
    pub kind: String,
    pub sealed: Option<Vec<u8>>,
    pub sealed_name: Option<Vec<u8>>,
    pub confirmed_at: Option<OffsetDateTime>,
    pub code_expires_at: Option<OffsetDateTime>,
    pub last_sent_at: Option<OffsetDateTime>,
    pub paused_at: Option<OffsetDateTime>,
}

/// The user's channels; without those whose code ran out.
pub async fn list(
    executor: impl PgExecutor<'_>,
    user_id: Uuid,
    now: OffsetDateTime,
) -> Result<Vec<Channel>, sqlx::Error> {
    sqlx::query_as!(
        Channel,
        "SELECT id, kind, sealed, sealed_name, confirmed_at, code_expires_at, last_sent_at, paused_at
         FROM notify_channels
         WHERE user_id = $1 AND (confirmed_at IS NOT NULL OR code_expires_at > $2)",
        user_id,
        now,
    )
    .fetch_all(executor)
    .await
}

/// The code a new channel waits for.
pub struct Code<'a> {
    pub hash: &'a [u8],
    pub expires_at: OffsetDateTime,
}

/// A channel to store.
pub struct NewChannel<'a> {
    pub id: Uuid,
    pub user_id: Uuid,
    pub kind: &'a str,
    pub sealed: Option<&'a [u8]>,
    pub sealed_name: Option<&'a [u8]>,
    pub language: &'a str,
    /// `None`: confirmed already.
    pub code: Option<Code<'a>>,
}

/// Stores a channel in the place of one of the same kind that is not confirmed yet. False: there is a
/// confirmed one, and nothing changed.
pub async fn store(
    conn: &mut PgConnection,
    channel: &NewChannel<'_>,
    now: OffsetDateTime,
) -> Result<bool, sqlx::Error> {
    // One after the other for a person: of two at once the later one stays.
    sqlx::query!(
        "SELECT id FROM users WHERE id = $1 FOR NO KEY UPDATE",
        channel.user_id
    )
    .fetch_optional(&mut *conn)
    .await?;
    sqlx::query!(
        "DELETE FROM notify_channels WHERE user_id = $1 AND kind = $2 AND confirmed_at IS NULL",
        channel.user_id,
        channel.kind,
    )
    .execute(&mut *conn)
    .await?;
    let done = sqlx::query!(
        "INSERT INTO notify_channels (id, user_id, kind, sealed, language, code_hash, code_expires_at,
                                      created_at, confirmed_at, sealed_name)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, CASE WHEN $6::bytea IS NULL THEN $8::timestamptz END, $9)
         ON CONFLICT (user_id, kind) DO NOTHING",
        channel.id,
        channel.user_id,
        channel.kind,
        channel.sealed,
        channel.language,
        channel.code.as_ref().map(|code| code.hash),
        channel.code.as_ref().map(|code| code.expires_at),
        now,
        channel.sealed_name,
    )
    .execute(conn)
    .await?;
    Ok(done.rows_affected() == 1)
}

/// Whether the user has a confirmed channel of this kind.
pub async fn is_confirmed(
    executor: impl PgExecutor<'_>,
    user_id: Uuid,
    kind: &str,
) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar!(
        r#"SELECT EXISTS (SELECT 1 FROM notify_channels
                          WHERE user_id = $1 AND kind = $2 AND confirmed_at IS NOT NULL) AS "found!""#,
        user_id,
        kind,
    )
    .fetch_one(executor)
    .await
}

/// Counts an attempt to type the code, before it is compared. The channel and the hash of its code; `None`:
/// no code is open, or `most` attempts were made.
pub async fn attempt(
    executor: impl PgExecutor<'_>,
    user_id: Uuid,
    kind: &str,
    most: i32,
    now: OffsetDateTime,
) -> Result<Option<(Uuid, Vec<u8>)>, sqlx::Error> {
    let row = sqlx::query!(
        r#"UPDATE notify_channels SET code_attempts = code_attempts + 1
           WHERE user_id = $1 AND kind = $2 AND confirmed_at IS NULL AND code_expires_at > $4
             AND code_attempts < $3
           RETURNING id, code_hash AS "code_hash!""#,
        user_id,
        kind,
        most,
        now,
    )
    .fetch_optional(executor)
    .await?;
    Ok(row.map(|row| (row.id, row.code_hash)))
}

/// Counts one more for this key, unless there were `most` in the time since `since`. False: there were, and
/// nothing is counted. `what`: `sent` or `wrong`.
pub async fn count_code(
    executor: impl PgExecutor<'_>,
    what: &str,
    key: &[u8],
    most: i32,
    since: OffsetDateTime,
    now: OffsetDateTime,
) -> Result<bool, sqlx::Error> {
    // One statement: two at the same time count one after the other.
    let done = sqlx::query!(
        "INSERT INTO mail_code_limits AS l (what, key, times) VALUES ($1, $2, ARRAY[$5::timestamptz])
         ON CONFLICT (what, key) DO UPDATE
             SET times = ARRAY(SELECT t FROM unnest(l.times) t WHERE t > $4 ORDER BY t) || $5::timestamptz
             WHERE (SELECT count(*) FROM unnest(l.times) t WHERE t > $4) < $3",
        what,
        key,
        i64::from(most),
        since,
        now,
    )
    .execute(executor)
    .await?;
    Ok(done.rows_affected() == 1)
}

/// Takes back what [`count_code`] counted at `at`.
pub async fn uncount_code(
    executor: impl PgExecutor<'_>,
    what: &str,
    key: &[u8],
    at: OffsetDateTime,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "UPDATE mail_code_limits SET times = array_remove(times, $3) WHERE what = $1 AND key = $2",
        what,
        key,
        at,
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// Takes or renews the lease of a job until `lasts` from now, by the clock of the database. False: another
/// one has it.
pub async fn lease(
    executor: impl PgExecutor<'_>,
    job: &str,
    holder: Uuid,
    lasts: time::Duration,
) -> Result<bool, sqlx::Error> {
    let done = sqlx::query!(
        "INSERT INTO job_leases AS l (job, holder, expires_at)
         VALUES ($1, $2, now() + make_interval(secs => $3::integer))
         ON CONFLICT (job) DO UPDATE SET holder = EXCLUDED.holder, expires_at = EXCLUDED.expires_at
             WHERE l.holder = EXCLUDED.holder OR l.expires_at <= now()",
        job,
        holder,
        i32::try_from(lasts.whole_seconds()).unwrap_or(i32::MAX),
    )
    .execute(executor)
    .await?;
    Ok(done.rows_affected() == 1)
}

pub async fn end_lease(
    executor: impl PgExecutor<'_>,
    job: &str,
    holder: Uuid,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "DELETE FROM job_leases WHERE job = $1 AND holder = $2",
        job,
        holder
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// Confirms the channel that waits for this code, once. `sealed` and `sealed_name`: its target, when only the
/// confirmation tells it.
pub async fn confirm(
    executor: impl PgExecutor<'_>,
    id: Uuid,
    code_hash: &[u8],
    sealed: Option<&[u8]>,
    sealed_name: Option<&[u8]>,
    now: OffsetDateTime,
) -> Result<bool, sqlx::Error> {
    let done = sqlx::query!(
        "UPDATE notify_channels
         SET confirmed_at = $4, code_hash = NULL, code_expires_at = NULL, sealed = COALESCE($3, sealed),
             sealed_name = $5
         WHERE id = $1 AND code_hash = $2 AND code_expires_at > $4",
        id,
        code_hash,
        sealed,
        now,
        sealed_name,
    )
    .execute(executor)
    .await?;
    Ok(done.rows_affected() == 1)
}

/// Whether someone waits for a Telegram chat to be linked.
pub async fn telegram_is_open(
    executor: impl PgExecutor<'_>,
    now: OffsetDateTime,
) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar!(
        r#"SELECT EXISTS (SELECT 1 FROM notify_channels
                          WHERE kind = 'telegram' AND code_expires_at > $1) AS "open!""#,
        now,
    )
    .fetch_one(executor)
    .await
}

/// A Telegram channel that waits for its chat.
#[derive(Debug, Clone)]
pub struct Linking {
    pub id: Uuid,
    pub user_id: Uuid,
    pub username: String,
    pub language: String,
}

pub async fn linking(
    executor: impl PgExecutor<'_>,
    code_hash: &[u8],
    now: OffsetDateTime,
) -> Result<Option<Linking>, sqlx::Error> {
    sqlx::query_as!(
        Linking,
        "SELECT c.id, c.user_id, u.username, c.language FROM notify_channels c JOIN users u ON u.id = c.user_id
         WHERE c.kind = 'telegram' AND c.code_hash = $1 AND c.code_expires_at > $2 AND u.disabled_at IS NULL",
        code_hash,
        now,
    )
    .fetch_optional(executor)
    .await
}

/// Removes the user's channel of this kind; its ID, when there was one.
pub async fn remove(
    executor: impl PgExecutor<'_>,
    user_id: Uuid,
    kind: &str,
) -> Result<Option<Uuid>, sqlx::Error> {
    sqlx::query_scalar!(
        "DELETE FROM notify_channels WHERE user_id = $1 AND kind = $2 RETURNING id",
        user_id,
        kind,
    )
    .fetch_optional(executor)
    .await
}

/// Removes all channels of a user, also those that wait for a code: ID, kind, and whether it was confirmed.
pub async fn remove_all(
    executor: impl PgExecutor<'_>,
    user_id: Uuid,
) -> Result<Vec<(Uuid, String, bool)>, sqlx::Error> {
    let rows = sqlx::query!(
        r#"DELETE FROM notify_channels WHERE user_id = $1
           RETURNING id, kind, confirmed_at IS NOT NULL AS "confirmed!""#,
        user_id,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| (row.id, row.kind, row.confirmed))
        .collect())
}

/// The account was disabled: what waits is dropped, and so are open codes. The channels stay for when it is
/// enabled again.
pub async fn rest(conn: &mut PgConnection, user_id: Uuid) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "DELETE FROM channel_outbox o USING notify_channels c WHERE c.id = o.channel_id AND c.user_id = $1",
        user_id,
    )
    .execute(&mut *conn)
    .await?;
    sqlx::query!(
        "DELETE FROM notify_channels WHERE user_id = $1 AND confirmed_at IS NULL",
        user_id,
    )
    .execute(conn)
    .await?;
    Ok(())
}

/// Removes a channel by its ID; whose it was.
pub async fn remove_by_id(
    executor: impl PgExecutor<'_>,
    id: Uuid,
    kind: &str,
) -> Result<Option<Uuid>, sqlx::Error> {
    sqlx::query_scalar!(
        "DELETE FROM notify_channels WHERE id = $1 AND kind = $2 RETURNING user_id",
        id,
        kind,
    )
    .fetch_optional(executor)
    .await
}

/// What is needed to send to a channel.
#[derive(Debug, Clone)]
pub struct Target {
    pub id: Uuid,
    pub user_id: Uuid,
    pub sealed: Vec<u8>,
    pub language: String,
    /// `hint` or `detail`.
    pub notify_detail: String,
    pub attempts: i32,
}

/// The user's own confirmed channel, for a test message.
pub async fn target(
    executor: impl PgExecutor<'_>,
    user_id: Uuid,
    kind: &str,
) -> Result<Option<Target>, sqlx::Error> {
    sqlx::query_as!(
        Target,
        r#"SELECT c.id, c.user_id, c.sealed AS "sealed!", c.language, u.notify_detail, c.attempts
           FROM notify_channels c JOIN users u ON u.id = c.user_id
           WHERE c.user_id = $1 AND c.kind = $2 AND c.confirmed_at IS NOT NULL"#,
        user_id,
        kind,
    )
    .fetch_optional(executor)
    .await
}

/// The user's channels that were confirmed before this time and are not paused, with their kinds.
pub async fn others(
    executor: impl PgExecutor<'_>,
    user_id: Uuid,
    before: OffsetDateTime,
) -> Result<Vec<(String, Target)>, sqlx::Error> {
    let rows = sqlx::query!(
        r#"SELECT c.id, c.kind, c.user_id, c.sealed AS "sealed!", c.language, u.notify_detail, c.attempts
           FROM notify_channels c JOIN users u ON u.id = c.user_id
           WHERE c.user_id = $1 AND c.confirmed_at < $2 AND c.paused_at IS NULL
             AND u.disabled_at IS NULL"#,
        user_id,
        before,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| {
            let target = Target {
                id: row.id,
                user_id: row.user_id,
                sealed: row.sealed,
                language: row.language,
                notify_detail: row.notify_detail,
                attempts: row.attempts,
            };
            (row.kind, target)
        })
        .collect())
}

/// Drops what nobody wants to hear of any more, channels whose code ran out, and counts of codes from before
/// `day`.
pub async fn clean(
    pool: &PgPool,
    older_than: OffsetDateTime,
    day: OffsetDateTime,
    now: OffsetDateTime,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "DELETE FROM channel_outbox WHERE created_at < $1",
        older_than
    )
    .execute(pool)
    .await?;
    sqlx::query!(
        "DELETE FROM notify_channels WHERE confirmed_at IS NULL AND code_expires_at <= $1",
        now
    )
    .execute(pool)
    .await?;
    sqlx::query!(
        "DELETE FROM mail_code_limits WHERE NOT EXISTS (SELECT 1 FROM unnest(times) t WHERE t > $1)",
        day
    )
    .execute(pool)
    .await?;
    Ok(())
}

/// Takes up to `most` channels of a kind something waits for, as [`super::push::claim`] does for devices.
pub async fn claim(
    executor: impl PgExecutor<'_>,
    kind: &str,
    now: OffsetDateTime,
    settled: OffsetDateTime,
    again: OffsetDateTime,
    hours: &std::ops::Range<i32>,
    most: i64,
) -> Result<Vec<Target>, sqlx::Error> {
    sqlx::query_as!(
        Target,
        r#"WITH chosen AS (
             SELECT c.id FROM notify_channels c JOIN users u ON u.id = c.user_id
             WHERE c.kind = $7 AND c.confirmed_at IS NOT NULL AND c.paused_at IS NULL
               AND (c.next_attempt_at IS NULL OR c.next_attempt_at <= $1)
               AND u.disabled_at IS NULL AND NOT u.costs_hidden
               AND extract(hour FROM local_time_in($1, u.time_zone)) >= $4::integer
               AND extract(hour FROM local_time_in($1, u.time_zone)) < $5::integer
               AND EXISTS (SELECT 1 FROM channel_outbox o JOIN inbox_entries e ON e.id = o.entry_id
                            LEFT JOIN vehicles v ON v.id = e.vehicle_id
                           WHERE o.channel_id = c.id AND v.archived_on IS NULL)
               AND NOT EXISTS (SELECT 1 FROM channel_outbox o WHERE o.channel_id = c.id AND o.created_at > $2)
             ORDER BY c.next_attempt_at NULLS FIRST, c.id
             LIMIT $6 FOR UPDATE OF c SKIP LOCKED)
         UPDATE notify_channels c SET next_attempt_at = $3
         FROM chosen, users u WHERE c.id = chosen.id AND u.id = c.user_id
         RETURNING c.id, c.user_id, c.sealed AS "sealed!", c.language, u.notify_detail, c.attempts"#,
        now,
        settled,
        again,
        hours.start,
        hours.end,
        most,
        kind,
    )
    .fetch_all(executor)
    .await
}

/// As [`super::push::queued`].
pub async fn queued(
    executor: impl PgExecutor<'_>,
    channel_id: Uuid,
) -> Result<Vec<Queued>, sqlx::Error> {
    sqlx::query_as!(
        Queued,
        "SELECT o.entry_id, o.created_at
         FROM channel_outbox o JOIN inbox_entries e ON e.id = o.entry_id
         LEFT JOIN vehicles v ON v.id = e.vehicle_id
         WHERE o.channel_id = $1 AND v.archived_on IS NULL",
        channel_id,
    )
    .fetch_all(executor)
    .await
}

/// The channel was told (`sent`), or there was nothing left to tell; see [`super::push::settle`].
pub async fn settle(
    conn: &mut PgConnection,
    channel_id: Uuid,
    done: &[Queued],
    sent: Option<OffsetDateTime>,
) -> Result<(), sqlx::Error> {
    let entries: Vec<Uuid> = done.iter().map(|one| one.entry_id).collect();
    let times: Vec<OffsetDateTime> = done.iter().map(|one| one.created_at).collect();
    sqlx::query!(
        "DELETE FROM channel_outbox o USING unnest($2::uuid[], $3::timestamptz[]) AS d(entry_id, created_at)
         WHERE o.channel_id = $1 AND o.entry_id = d.entry_id AND o.created_at = d.created_at",
        channel_id,
        &entries,
        &times,
    )
    .execute(&mut *conn)
    .await?;
    sqlx::query!(
        "UPDATE notify_channels
         SET next_attempt_at = NULL, last_sent_at = COALESCE($2, last_sent_at),
             attempts = CASE WHEN $2::timestamptz IS NULL THEN attempts ELSE 0 END,
             refusals = CASE WHEN $2::timestamptz IS NULL THEN refusals ELSE 0 END
         WHERE id = $1",
        channel_id,
        sent,
    )
    .execute(conn)
    .await?;
    Ok(())
}

/// Tries this channel again at `next`; nothing counts as failed.
pub async fn postpone(
    executor: impl PgExecutor<'_>,
    channel_id: Uuid,
    next: OffsetDateTime,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "UPDATE notify_channels SET next_attempt_at = $2 WHERE id = $1",
        channel_id,
        next
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// A test message arrived: ends a pause.
pub async fn resume(executor: impl PgExecutor<'_>, id: Uuid) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "UPDATE notify_channels SET attempts = 0, refusals = 0, next_attempt_at = NULL, paused_at = NULL
         WHERE id = $1 AND paused_at IS NOT NULL",
        id
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// An attempt failed; see [`super::push::failed`].
pub async fn failed(
    conn: &mut PgConnection,
    channel_id: Uuid,
    refused: bool,
    most: i32,
    next: OffsetDateTime,
    now: OffsetDateTime,
) -> Result<bool, sqlx::Error> {
    let paused = sqlx::query_scalar!(
        r#"UPDATE notify_channels
           SET attempts = attempts + 1, refusals = refusals + $2::integer, next_attempt_at = $4,
               paused_at = CASE WHEN refusals + $2::integer >= $3 THEN $5::timestamptz END
           WHERE id = $1 AND paused_at IS NULL
           RETURNING paused_at IS NOT NULL AS "paused!""#,
        channel_id,
        i32::from(refused),
        most,
        next,
        now,
    )
    .fetch_optional(&mut *conn)
    .await?
    .unwrap_or(false);
    if paused {
        sqlx::query!(
            "DELETE FROM channel_outbox WHERE channel_id = $1",
            channel_id
        )
        .execute(conn)
        .await?;
    }
    Ok(paused)
}
