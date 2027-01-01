//! `instance_settings` (one row).

use sqlx::{PgExecutor, PgPool};
use time::OffsetDateTime;

#[derive(Debug, Clone)]
pub struct PublicSettings {
    pub instance_name: String,
    pub default_language: String,
    pub password_login: String,
}

/// The settings anyone may see.
pub async fn public_settings(pool: &PgPool) -> Result<PublicSettings, sqlx::Error> {
    sqlx::query_as!(
        PublicSettings,
        "SELECT instance_name, default_language, password_login FROM instance_settings"
    )
    .fetch_one(pool)
    .await
}

/// All settings, for admins.
#[derive(Debug, Clone)]
#[allow(clippy::struct_excessive_bools)] // independent switches
pub struct Settings {
    pub instance_name: String,
    pub default_language: String,
    pub default_currency: String,
    pub password_login: String,
    pub invite_new_users: String,
    pub share_from_list: bool,
    pub share_by_link: bool,
    /// The page with links to fuel price services is on.
    pub fuel_price_links: bool,
    /// Costs other than fuel can be logged.
    pub costs_enabled: bool,
    /// The page for finding fuel stations is on.
    pub station_finder: bool,
    /// Push messages can be switched on and are sent.
    pub push_enabled: bool,
    /// Reminders go by these ways, too.
    pub mail_reminders: bool,
    pub telegram_reminders: bool,
    pub discord_reminders: bool,
    /// Vehicles can have a photo.
    pub photos_enabled: bool,
    pub access_keys_enabled: bool,
    /// Keys of all people that are not over.
    pub access_key_count: i64,
    /// `none`, `own` or `osm`; `MAP_PICTURE` goes before it.
    pub map_picture: String,
    pub setup_completed_at: Option<OffsetDateTime>,
}

pub async fn settings(executor: impl PgExecutor<'_>) -> Result<Settings, sqlx::Error> {
    sqlx::query_as!(
        Settings,
        r#"SELECT instance_name, default_language, default_currency AS "default_currency!",
                  password_login, invite_new_users, share_from_list,
                  share_by_link, fuel_price_links, costs_enabled, station_finder, push_enabled, mail_reminders,
                  telegram_reminders, discord_reminders, photos_enabled, access_keys_enabled,
                     (SELECT count(*) FROM access_keys k WHERE k.expires_at > now()) AS "access_key_count!",
                     map_picture,
                  setup_completed_at
           FROM instance_settings"#
    )
    .fetch_one(executor)
    .await
}

/// Which ways of sharing a vehicle the instance allows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sharing {
    /// The owner picks a person from the accounts of the instance.
    pub from_list: bool,
    /// The owner makes a link.
    pub by_link: bool,
}

pub async fn sharing(executor: impl PgExecutor<'_>) -> Result<Sharing, sqlx::Error> {
    sqlx::query_as!(
        Sharing,
        "SELECT share_from_list AS from_list, share_by_link AS by_link FROM instance_settings"
    )
    .fetch_one(executor)
    .await
}

/// The same with the settings row shared until the transaction ends: switching
/// a way off waits until this use of it is done, or was before it.
pub async fn sharing_for_share(executor: impl PgExecutor<'_>) -> Result<Sharing, sqlx::Error> {
    sqlx::query_as!(
        Sharing,
        "SELECT share_from_list AS from_list, share_by_link AS by_link FROM instance_settings
         FOR SHARE"
    )
    .fetch_one(executor)
    .await
}

/// The same with the settings row locked, to change it.
pub async fn sharing_for_update(executor: impl PgExecutor<'_>) -> Result<Sharing, sqlx::Error> {
    sqlx::query_as!(
        Sharing,
        "SELECT share_from_list AS from_list, share_by_link AS by_link FROM instance_settings
         FOR UPDATE"
    )
    .fetch_one(executor)
    .await
}

/// Parts of the app an admin switches on and off for everyone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(clippy::struct_excessive_bools)] // independent switches
pub struct Switches {
    /// The page with links to fuel price services.
    pub fuel_price_links: bool,
    /// New costs other than fuel.
    pub costs_enabled: bool,
    /// The page for finding fuel stations.
    pub station_finder: bool,
    /// Push messages to people's devices.
    pub push_enabled: bool,
    /// Reminders by mail, Telegram and Discord.
    pub mail_reminders: bool,
    pub telegram_reminders: bool,
    pub discord_reminders: bool,
    /// Vehicles can have a photo.
    pub photos_enabled: bool,
    /// Other programs can read with a key.
    pub access_keys_enabled: bool,
}

/// The switches, with the settings row locked: read inside the transaction that may change them.
pub async fn switches_for_update(executor: impl PgExecutor<'_>) -> Result<Switches, sqlx::Error> {
    sqlx::query_as!(
        Switches,
        "SELECT fuel_price_links, costs_enabled, station_finder, push_enabled, mail_reminders, telegram_reminders,
                discord_reminders, photos_enabled, access_keys_enabled
         FROM instance_settings FOR UPDATE"
    )
    .fetch_one(executor)
    .await
}

/// Whether costs can be logged.
pub async fn costs_enabled(executor: impl PgExecutor<'_>) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar!("SELECT costs_enabled FROM instance_settings")
        .fetch_one(executor)
        .await
}

/// Whether vehicles can have a photo.
pub async fn photos_enabled(executor: impl PgExecutor<'_>) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar!("SELECT photos_enabled FROM instance_settings")
        .fetch_one(executor)
        .await
}

/// Whether other programs can read with a key.
pub async fn access_keys_enabled(executor: impl PgExecutor<'_>) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar!("SELECT access_keys_enabled FROM instance_settings")
        .fetch_one(executor)
        .await
}

/// Whether push messages are sent.
pub async fn push_enabled(executor: impl PgExecutor<'_>) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar!("SELECT push_enabled FROM instance_settings")
        .fetch_one(executor)
        .await
}

/// The stored picture of the map.
pub async fn map_picture(executor: impl PgExecutor<'_>) -> Result<String, sqlx::Error> {
    sqlx::query_scalar!("SELECT map_picture FROM instance_settings")
        .fetch_one(executor)
        .await
}

/// The settings an admin edits together (already validated).
pub async fn update_basics(
    executor: impl PgExecutor<'_>,
    instance_name: &str,
    default_language: &str,
    default_currency: &str,
    sharing: Sharing,
    switches: Switches,
    map_picture: Option<&str>,
) -> Result<Settings, sqlx::Error> {
    sqlx::query_as!(
        Settings,
        r#"UPDATE instance_settings
           SET instance_name = $1, default_language = $2, default_currency = $3,
               share_from_list = $4, share_by_link = $5, fuel_price_links = $6,
               costs_enabled = $7, station_finder = $8, map_picture = COALESCE($9, map_picture),
               push_enabled = $10, mail_reminders = $11, telegram_reminders = $12, discord_reminders = $13,
               photos_enabled = $14, access_keys_enabled = $15
           RETURNING instance_name, default_language, default_currency AS "default_currency!",
                     password_login, invite_new_users, share_from_list, share_by_link,
                     fuel_price_links, costs_enabled, station_finder, push_enabled, mail_reminders,
                  telegram_reminders, discord_reminders, photos_enabled, access_keys_enabled,
                     (SELECT count(*) FROM access_keys k WHERE k.expires_at > now()) AS "access_key_count!",
                     map_picture,
                     setup_completed_at"#,
        instance_name,
        default_language,
        default_currency,
        sharing.from_list,
        sharing.by_link,
        switches.fuel_price_links,
        switches.costs_enabled,
        switches.station_finder,
        map_picture,
        switches.push_enabled,
        switches.mail_reminders,
        switches.telegram_reminders,
        switches.discord_reminders,
        switches.photos_enabled,
        switches.access_keys_enabled,
    )
    .fetch_one(executor)
    .await
}

/// Marks the setup as finished; true if it was not before.
pub async fn complete_setup(executor: impl PgExecutor<'_>) -> Result<bool, sqlx::Error> {
    let done = sqlx::query!(
        "UPDATE instance_settings SET setup_completed_at = now() WHERE setup_completed_at IS NULL"
    )
    .execute(executor)
    .await?;
    Ok(done.rows_affected() == 1)
}

/// The stored `password_login` mode (`all` or `break_glass`), locking the
/// settings row until the transaction ends.
pub async fn password_login_for_update(
    executor: impl PgExecutor<'_>,
) -> Result<String, sqlx::Error> {
    sqlx::query_scalar!("SELECT password_login FROM instance_settings FOR UPDATE")
        .fetch_one(executor)
        .await
}

/// The stored `invite_new_users` setting.
pub async fn invite_new_users(executor: impl PgExecutor<'_>) -> Result<String, sqlx::Error> {
    sqlx::query_scalar!("SELECT invite_new_users FROM instance_settings")
        .fetch_one(executor)
        .await
}

/// The stored `password_login` mode.
pub async fn password_login(executor: impl PgExecutor<'_>) -> Result<String, sqlx::Error> {
    sqlx::query_scalar!("SELECT password_login FROM instance_settings")
        .fetch_one(executor)
        .await
}

/// Sets `password_login` (`all` or `break_glass`; the database checks it).
pub async fn set_password_login(
    executor: impl PgExecutor<'_>,
    mode: &str,
) -> Result<Settings, sqlx::Error> {
    sqlx::query_as!(
        Settings,
        r#"UPDATE instance_settings SET password_login = $1
           RETURNING instance_name, default_language, default_currency AS "default_currency!",
                     password_login, invite_new_users, share_from_list,
                     share_by_link, fuel_price_links, costs_enabled, station_finder, push_enabled, mail_reminders,
                  telegram_reminders, discord_reminders, photos_enabled, access_keys_enabled,
                     (SELECT count(*) FROM access_keys k WHERE k.expires_at > now()) AS "access_key_count!",
                     map_picture,
                  setup_completed_at"#,
        mode,
    )
    .fetch_one(executor)
    .await
}

/// Enabled instance admins with a local password: who can still sign in with
/// the password form while it is limited to admins (break-glass).
pub async fn break_glass_admins(executor: impl PgExecutor<'_>) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar!(
        r#"SELECT count(*) AS "count!" FROM users
           WHERE is_admin AND disabled_at IS NULL AND password_hash IS NOT NULL"#
    )
    .fetch_one(executor)
    .await
}

/// Sets `invite_new_users` (`admins` or `everyone`; the database checks it).
pub async fn set_invite_new_users(
    executor: impl PgExecutor<'_>,
    value: &str,
) -> Result<Settings, sqlx::Error> {
    sqlx::query_as!(
        Settings,
        r#"UPDATE instance_settings SET invite_new_users = $1
           RETURNING instance_name, default_language, default_currency AS "default_currency!",
                     password_login, invite_new_users, share_from_list,
                     share_by_link, fuel_price_links, costs_enabled, station_finder, push_enabled, mail_reminders,
                  telegram_reminders, discord_reminders, photos_enabled, access_keys_enabled,
                     (SELECT count(*) FROM access_keys k WHERE k.expires_at > now()) AS "access_key_count!",
                     map_picture,
                  setup_completed_at"#,
        value,
    )
    .fetch_one(executor)
    .await
}
