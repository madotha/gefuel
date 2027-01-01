//! `gefuel admin ...`: break-glass commands for whoever controls the host
//! (architecture, section 6 "Break-glass"). They run inside the container
//! (`docker compose exec app gefuel admin ...`), connect with `DATABASE_URL`
//! and print nothing about other users.

use std::{
    io::{BufRead, Write},
    process::ExitCode,
    str::FromStr,
};

use serde_json::json;
use sqlx::{
    PgPool,
    postgres::{PgConnectOptions, PgPoolOptions},
};
use time::OffsetDateTime;

use crate::{
    auth::{
        PasswordLogin,
        password::{self, Hasher, Rejected},
        throttle::{totp_hash, user_hash, username_hash},
        username,
    },
    channels,
    db::{self, audit::Action},
    error::ApiError,
    secret::Secret,
};

pub const USAGE: &str = "\
Usage: gefuel admin <command>

Commands
  reset-password <user> [--password-stdin]
      Gives <user> a new password that must be changed at the next login,
      ends all of their sessions and lifts their login pauses. Without
      --password-stdin a random password is generated and shown here (never
      in the server log); with it, the first line of standard input is used.
  reset-totp <user>
      Removes the second factor (TOTP and recovery codes) of <user>, ends all
      of their sessions and lifts the pauses from wrong codes. They then sign
      in with the password alone until setting it up again. Also the way back
      after SECRET_KEY was changed.
  enable-password-login
      Lets everyone use the password form again (instance setting
      password_login = all), for when it was limited to admins (break-glass)
      and nobody can get in through single sign-on.
  help
      Shows this text.

Needs DATABASE_URL (set in the app container).";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    ResetPassword { user: String, from_stdin: bool },
    ResetTotp { user: String },
    EnablePasswordLogin,
    Help,
}

impl Command {
    /// The arguments after `admin`.
    pub fn parse(args: &[String]) -> Result<Self, String> {
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        match args.as_slice() {
            ["reset-password", user] => Ok(Self::ResetPassword {
                user: (*user).to_owned(),
                from_stdin: false,
            }),
            ["reset-password", user, "--password-stdin"]
            | ["reset-password", "--password-stdin", user] => Ok(Self::ResetPassword {
                user: (*user).to_owned(),
                from_stdin: true,
            }),
            ["reset-totp", user] => Ok(Self::ResetTotp {
                user: (*user).to_owned(),
            }),
            ["enable-password-login"] => Ok(Self::EnablePasswordLogin),
            [] | ["help" | "-h" | "--help"] => Ok(Self::Help),
            _ => Err(USAGE.to_owned()),
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("there is no user {0:?}")]
    UnknownUser(String),
    #[error("the new password is refused: {}", describe(*.0))]
    Refused(Rejected),
    #[error("no password on standard input")]
    NoInput,
    #[error("database: {0}")]
    Database(#[from] sqlx::Error),
    #[error("password hashing: {0}")]
    Hashing(#[from] ApiError),
}

fn describe(rejected: Rejected) -> &'static str {
    match rejected {
        Rejected::TooShort => "fewer than 12 characters",
        Rejected::TooLong => "more than 128 characters",
        Rejected::TooCommon => "a common password",
        Rejected::SameAsUsername => "the same as the username",
    }
}

/// What `reset-password` did.
#[derive(Debug)]
pub struct Reset {
    /// The canonical username.
    pub username: String,
    /// The generated password (`None` when it came from standard input).
    pub generated: Option<Secret<String>>,
    pub sessions_ended: u64,
    /// Links to single sign-on.
    pub identities_removed: u64,
    pub disabled: bool,
}

/// `reset-password`: sets `new` (or a generated password), requires a change
/// at the next login, ends every session and every channel for reminders, revokes the open invitations,
/// removes the links to single sign-on (`db::oidc::unlink_all_of`) and the user's login failures (pauses) and writes the audit log, all in one transaction.
pub async fn reset_password(
    pool: &PgPool,
    hasher: &Hasher,
    typed_user: &str,
    new: Option<Secret<String>>,
) -> Result<Reset, Error> {
    let name =
        username::canonical(typed_user).ok_or_else(|| Error::UnknownUser(typed_user.to_owned()))?;
    let user = db::users::find_for_login(pool, &name)
        .await?
        .ok_or_else(|| Error::UnknownUser(typed_user.to_owned()))?;
    let (password, generated) = if let Some(password) = new {
        password::check_new(password.expose(), &name).map_err(Error::Refused)?;
        (password, None)
    } else {
        let password = password::generate();
        (password.clone(), Some(password))
    };
    let hash = hasher.hash(password.expose()).await?;

    let mut tx = pool.begin().await?;
    db::users::reset_password(&mut *tx, user.id, &hash).await?;
    let sessions_ended = db::sessions::delete_all_of_user(&mut *tx, user.id).await?;
    let invitations_revoked = db::invitations::revoke_all_of(&mut *tx, user.id).await?;
    let identities_removed = db::oidc::unlink_all_of(&mut *tx, user.id).await?;
    let access_keys_revoked = db::access_keys::delete_all_of_user(&mut *tx, user.id).await?;
    channels::end_all(&mut tx, user.id, None, OffsetDateTime::now_utc()).await?;
    db::login_failures::forget(&mut *tx, &[username_hash(&name), user_hash(user.id)]).await?;
    db::audit::record(
        &mut *tx,
        None,
        Action::PasswordReset,
        Some(("user", user.id)),
        json!({
            "via": "cli",
            "sessions_ended": sessions_ended,
            "invitations_revoked": invitations_revoked,
            "identities_removed": identities_removed,
            "access_keys_revoked": access_keys_revoked,
        }),
    )
    .await?;
    tx.commit().await?;
    Ok(Reset {
        username: name,
        generated,
        sessions_ended,
        identities_removed,
        disabled: user.disabled,
    })
}

/// `reset-totp`: removes the user's TOTP and recovery codes, ends their
/// sessions, lifts the pauses from wrong codes and writes the audit log, in
/// one transaction. Returns the
/// canonical username and whether there was a second factor to remove.
pub async fn reset_totp(pool: &PgPool, typed_user: &str) -> Result<(String, bool), Error> {
    let name =
        username::canonical(typed_user).ok_or_else(|| Error::UnknownUser(typed_user.to_owned()))?;
    let id = db::users::id_by_username(pool, &name)
        .await?
        .ok_or_else(|| Error::UnknownUser(typed_user.to_owned()))?;
    let mut tx = pool.begin().await?;
    let removed = db::totp::remove(&mut tx, id).await?;
    db::login_failures::forget(&mut *tx, &[totp_hash(id)]).await?;
    if removed {
        // Whoever has the lost phone may have a session too.
        let sessions_ended = db::sessions::delete_all_of_user(&mut *tx, id).await?;
        let invitations_revoked = db::invitations::revoke_all_of(&mut *tx, id).await?;
        db::audit::record(
            &mut *tx,
            None,
            Action::TotpReset,
            Some(("user", id)),
            json!({
                "via": "cli",
                "sessions_ended": sessions_ended,
                "invitations_revoked": invitations_revoked,
            }),
        )
        .await?;
    }
    tx.commit().await?;
    Ok((name, removed))
}

/// `enable-password-login`: sets `password_login` to `all` and writes the
/// audit log. Returns whether it was limited before.
pub async fn enable_password_login(pool: &PgPool) -> Result<bool, Error> {
    let mut tx = pool.begin().await?;
    let before = db::instance::password_login_for_update(&mut *tx).await?;
    let changed = before != PasswordLogin::All.as_str();
    if changed {
        db::instance::set_password_login(&mut *tx, PasswordLogin::All.as_str()).await?;
        db::audit::record(
            &mut *tx,
            None,
            Action::PasswordLoginChanged,
            None,
            json!({ "to": PasswordLogin::All.as_str(), "via": "cli" }),
        )
        .await?;
    }
    tx.commit().await?;
    Ok(changed)
}

/// Runs a command and writes what it did to `out`. `input` is standard input
/// (for `--password-stdin`).
pub async fn run(
    pool: &PgPool,
    command: &Command,
    input: &mut impl BufRead,
    out: &mut impl Write,
) -> Result<(), Error> {
    match command {
        Command::Help => {
            let _ = writeln!(out, "{USAGE}");
        }
        Command::ResetPassword { user, from_stdin } => {
            let new = if *from_stdin {
                Some(read_password(input)?)
            } else {
                None
            };
            let reset = reset_password(pool, &Hasher::default(), user, new).await?;
            let _ = writeln!(
                out,
                "The password of {:?} was reset; {} session(s) ended, login pauses lifted.\n\
                 It must be changed at the next login.",
                reset.username, reset.sessions_ended
            );
            if reset.identities_removed > 0 {
                let _ = writeln!(
                    out,
                    "Single sign-on was disconnected; they can connect it again in the settings."
                );
            }
            if let Some(password) = &reset.generated {
                let _ = writeln!(
                    out,
                    "New password (shown only here, not in the server log): {}",
                    password.expose()
                );
            }
            if reset.disabled {
                let _ = writeln!(
                    out,
                    "Note: this account is disabled and cannot log in until an admin enables it."
                );
            }
        }
        Command::EnablePasswordLogin => {
            if enable_password_login(pool).await? {
                let _ = writeln!(
                    out,
                    "Password login is open to everyone again (it was limited to admins)."
                );
            } else {
                let _ = writeln!(
                    out,
                    "Password login was already open to everyone. Nothing changed."
                );
            }
        }
        Command::ResetTotp { user } => {
            let (name, removed) = reset_totp(pool, user).await?;
            if removed {
                let _ = writeln!(
                    out,
                    "The second factor (TOTP and recovery codes) of {name:?} was removed and \
                     their sessions ended. They sign in with the password alone until they set \
                     it up again."
                );
            } else {
                let _ = writeln!(out, "{name:?} had no second factor. Nothing changed.");
            }
        }
    }
    Ok(())
}

fn read_password(input: &mut impl BufRead) -> Result<Secret<String>, Error> {
    let mut line = String::new();
    input.read_line(&mut line).map_err(|_| Error::NoInput)?;
    let password = line.trim_end_matches(['\r', '\n']);
    if password.is_empty() {
        return Err(Error::NoInput);
    }
    Ok(Secret::new(password.to_owned()))
}

/// `gefuel admin ...` from the command line: parses, connects, runs.
pub async fn main(args: &[String]) -> ExitCode {
    let command = match Command::parse(args) {
        Ok(command) => command,
        Err(usage) => {
            eprintln!("{usage}");
            return ExitCode::from(2);
        }
    };
    if command == Command::Help {
        println!("{USAGE}");
        return ExitCode::SUCCESS;
    }
    let pool = match connect().await {
        Ok(pool) => pool,
        Err(message) => {
            eprintln!("gefuel admin: {message}");
            return ExitCode::FAILURE;
        }
    };
    let result = run(
        &pool,
        &command,
        &mut std::io::stdin().lock(),
        &mut std::io::stdout(),
    )
    .await;
    pool.close().await;
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("gefuel admin: {error}");
            ExitCode::FAILURE
        }
    }
}

/// Only `DATABASE_URL` is needed (and never printed); its password may come
/// from `DATABASE_PASSWORD` or `SECRETS_DIR`, as for the server.
async fn connect() -> Result<PgPool, String> {
    let get = |name: &str| std::env::var(name).ok().filter(|v| !v.trim().is_empty());
    let secrets_dir = get("SECRETS_DIR").map(std::path::PathBuf::from);
    let (url, _) = crate::config::read_database_url(&get, secrets_dir.as_deref())
        .map_err(|message| format!("DATABASE_URL: {message}"))?;
    let options =
        PgConnectOptions::from_str(url.expose()).map_err(|_| "DATABASE_URL is not a valid URL")?;
    PgPoolOptions::new()
        .max_connections(1)
        .connect_with(options)
        .await
        .map_err(|error| format!("cannot connect to the database: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|a| (*a).to_owned()).collect()
    }

    #[test]
    fn parsing() {
        assert_eq!(
            Command::parse(&args(&["reset-password", "admin"])),
            Ok(Command::ResetPassword {
                user: "admin".into(),
                from_stdin: false
            })
        );
        assert_eq!(
            Command::parse(&args(&["reset-password", "--password-stdin", "bob"])),
            Ok(Command::ResetPassword {
                user: "bob".into(),
                from_stdin: true
            })
        );
        assert_eq!(
            Command::parse(&args(&["reset-totp", "bob"])),
            Ok(Command::ResetTotp { user: "bob".into() })
        );
        assert_eq!(
            Command::parse(&args(&["enable-password-login"])),
            Ok(Command::EnablePasswordLogin)
        );
        assert_eq!(Command::parse(&args(&[])), Ok(Command::Help));
        assert!(Command::parse(&args(&["reset-password"])).is_err());
        assert!(Command::parse(&args(&["drop-everything"])).is_err());
    }

    #[test]
    fn stdin_password_is_one_line() {
        let mut input = "a long new passphrase\nsecond line\n".as_bytes();
        assert_eq!(
            read_password(&mut input).unwrap().expose(),
            "a long new passphrase"
        );
        assert!(matches!(
            read_password(&mut "\n".as_bytes()),
            Err(Error::NoInput)
        ));
    }
}
