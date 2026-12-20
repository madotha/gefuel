//! First run: the `admin` user of a fresh instance (architecture, section 6
//! "First run").
//!
//! At every start, in one transaction under an advisory lock (so several
//! replicas starting together create exactly one admin):
//!
//! - `users` is empty: create `admin` as instance admin with
//!   `must_change_password`. The password is `INITIAL_ADMIN_PASSWORD`, or 20
//!   random characters that are printed once (see [`print_outcome`]).
//! - The generated password was never used: replace it with a new one and
//!   print that (a lost log line is no dead end). A start within
//!   [`REPLACE_AFTER`] of the last one leaves it alone: that is another replica
//!   starting at the same moment, and its line is the valid one.
//!
//! There is no setup endpoint without login: the wizard is the normal app, for
//! a signed-in admin.

use std::io::Write;

use serde_json::json;
use sqlx::PgPool;
use time::{Duration, OffsetDateTime, format_description::well_known::Rfc3339};

use crate::{
    auth::password::{self, Hasher},
    config::LogFormat,
    db::{self, audit::Action},
    error::ApiError,
    secret::Secret,
};

/// The name of the first user. The wizard lets the admin pick another one.
pub const ADMIN_USERNAME: &str = "admin";
pub const ADMIN_DISPLAY_NAME: &str = "Admin";

/// A generated password younger than this is not replaced at a start.
pub const REPLACE_AFTER: Duration = Duration::seconds(60);

/// The marker at the start of the one log line that holds a secret.
pub const MARKER: &str = "GEFUEL FIRST RUN";

/// Key of the advisory lock that serialises first-run checks (ASCII "gefuel01").
const LOCK_KEY: i64 = 0x6765_6675_656c_3031;

/// What the first-run check did.
#[derive(Debug)]
pub enum Outcome {
    /// The instance already has users and no unused generated password.
    Nothing,
    /// Created `admin` with `INITIAL_ADMIN_PASSWORD`.
    CreatedFromEnv,
    /// Replaced an unused generated password with `INITIAL_ADMIN_PASSWORD`.
    ReplacedFromEnv,
    /// Created `admin` (`replaced: false`) or replaced its unused generated
    /// password (`replaced: true`) with this new one, to be printed once.
    Generated {
        password: Secret<String>,
        replaced: bool,
    },
    /// The unused generated password was made moments ago by another start.
    RecentlyGenerated,
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("database: {0}")]
    Database(#[from] sqlx::Error),
    #[error("password hashing: {0}")]
    Hashing(#[from] ApiError),
}

/// The first-run check; see the module documentation. `initial` is
/// `INITIAL_ADMIN_PASSWORD`.
pub async fn ensure_admin(
    pool: &PgPool,
    hasher: &Hasher,
    initial: Option<&Secret<String>>,
) -> Result<Outcome, Error> {
    let mut tx = pool.begin().await?;
    sqlx::query!("SELECT pg_advisory_xact_lock($1)", LOCK_KEY)
        .execute(&mut *tx)
        .await?;

    let outcome = if db::users::count(&mut *tx).await? == 0 {
        let (password, outcome) = choose(initial, false);
        let hash = hasher.hash(password.expose()).await?;
        let generated = matches!(outcome, Outcome::Generated { .. });
        let id = db::users::create_first_admin(
            &mut *tx,
            ADMIN_USERNAME,
            ADMIN_DISPLAY_NAME,
            &hash,
            generated,
        )
        .await?;
        db::audit::record(
            &mut *tx,
            None,
            Action::FirstRunAdminCreated,
            Some(("user", id)),
            json!({ "password": if generated { "generated" } else { "environment" } }),
        )
        .await?;
        outcome
    } else if let Some(unused) = db::users::unused_generated_password(&mut *tx).await? {
        if unused.age < REPLACE_AFTER {
            Outcome::RecentlyGenerated
        } else {
            let (password, outcome) = choose(initial, true);
            let hash = hasher.hash(password.expose()).await?;
            let generated = matches!(outcome, Outcome::Generated { .. });
            db::users::replace_initial_password(&mut *tx, unused.id, &hash, generated).await?;
            db::audit::record(
                &mut *tx,
                None,
                Action::FirstRunPasswordReplaced,
                Some(("user", unused.id)),
                json!({ "password": if generated { "generated" } else { "environment" } }),
            )
            .await?;
            outcome
        }
    } else {
        Outcome::Nothing
    };
    tx.commit().await?;
    Ok(outcome)
}

/// `INITIAL_ADMIN_PASSWORD` if set, else a new random password.
fn choose(initial: Option<&Secret<String>>, replaced: bool) -> (Secret<String>, Outcome) {
    if let Some(password) = initial {
        let outcome = if replaced {
            Outcome::ReplacedFromEnv
        } else {
            Outcome::CreatedFromEnv
        };
        (password.clone(), outcome)
    } else {
        let password = password::generate();
        (password.clone(), Outcome::Generated { password, replaced })
    }
}

/// Reports the outcome. A generated password is written straight to stdout as
/// one line marked [`MARKER`], in the configured log format, *not* through
/// `tracing`: no log level can hide it, and no log layer or exporter gets a
/// copy. This is the only place the app ever prints a secret.
pub fn print_outcome(outcome: &Outcome, format: LogFormat, env_password_set: bool) {
    match outcome {
        Outcome::Generated { password, .. } => {
            let line = password_line(password, format, OffsetDateTime::now_utc());
            let mut stdout = std::io::stdout().lock();
            let _ = writeln!(stdout, "{line}");
            let _ = stdout.flush();
        }
        Outcome::CreatedFromEnv => tracing::warn!(
            "first run: created user \"{ADMIN_USERNAME}\" with the password from INITIAL_ADMIN_PASSWORD; \
             it must be changed at the first login"
        ),
        Outcome::ReplacedFromEnv => tracing::warn!(
            "first run: the password of \"{ADMIN_USERNAME}\" is now the one from INITIAL_ADMIN_PASSWORD; \
             it must be changed at the first login"
        ),
        Outcome::RecentlyGenerated => tracing::warn!(
            "first run: another start generated the initial password moments ago; it is in the line \
             marked \"{MARKER}\" of that start's log. Restart after a minute to get a new one"
        ),
        Outcome::Nothing if env_password_set => tracing::info!(
            "INITIAL_ADMIN_PASSWORD is ignored: this instance already has users. Remove it from the environment"
        ),
        Outcome::Nothing => {}
    }
}

/// The marked line: plain text, or one JSON object like the other log lines.
#[must_use]
pub fn password_line(password: &Secret<String>, format: LogFormat, now: OffsetDateTime) -> String {
    let message = format!(
        "{MARKER}: log in as \"{ADMIN_USERNAME}\" with the password {} . It is shown only in this line \
         and must be changed at the first login. Until it is used, every start replaces it with a new one.",
        password.expose()
    );
    let timestamp = now.format(&Rfc3339).unwrap_or_default();
    match format {
        LogFormat::Text => format!("{timestamp}  WARN {message}"),
        // The field order of the other JSON log lines (timestamp, level, fields).
        LogFormat::Json => format!(
            r#"{{"timestamp":{},"level":"WARN","fields":{{"message":{}}}}}"#,
            json!(timestamp),
            json!(message)
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_line_is_marked_and_holds_the_password_once() {
        let password = Secret::new("AbcdEfghJkmnPqrsTuvw".to_owned());
        let now = OffsetDateTime::UNIX_EPOCH;
        let text = password_line(&password, LogFormat::Text, now);
        assert!(
            text.starts_with("1970-01-01T00:00:00Z  WARN GEFUEL FIRST RUN: log in as \"admin\" with the password AbcdEfghJkmnPqrsTuvw ."),
            "{text}"
        );
        assert_eq!(text.matches("AbcdEfghJkmnPqrsTuvw").count(), 1);

        let json: serde_json::Value =
            serde_json::from_str(&password_line(&password, LogFormat::Json, now)).unwrap();
        assert_eq!(json["level"], "WARN");
        let message = json["fields"]["message"].as_str().unwrap();
        assert!(message.starts_with("GEFUEL FIRST RUN: "));
        assert_eq!(message.matches("AbcdEfghJkmnPqrsTuvw").count(), 1);
    }

    #[test]
    fn the_outcome_debug_output_hides_the_password() {
        let outcome = Outcome::Generated {
            password: Secret::new("AbcdEfghJkmnPqrsTuvw".to_owned()),
            replaced: false,
        };
        assert!(!format!("{outcome:?}").contains("AbcdEfgh"));
    }
}
