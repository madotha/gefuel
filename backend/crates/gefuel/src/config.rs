//! Settings from environment variables, read once at startup.
//!
//! Every problem is collected and reported together, so an operator fixes the
//! whole file in one go instead of one error per restart.

use std::{
    fmt,
    net::SocketAddr,
    net::{Ipv4Addr, Ipv6Addr},
    path::{Path, PathBuf},
};

use base64::{
    Engine,
    engine::general_purpose::{STANDARD, URL_SAFE},
};
use ipnet::IpNet;
use tracing::level_filters::LevelFilter;

use crate::{
    auth::password::{self, Rejected},
    channels::{mail::MailSettings, service::is_bot_token},
    first_run,
    maps::MapPicture,
    secret::Secret,
    secrets_dir::{self, DB_PASSWORD_FILE, SECRET_KEY_FILE, Source},
};

const DEFAULT_BIND_ADDR: &str = "0.0.0.0:8080";

/// `PUBLIC_URL` when it is not set: the quick start on this machine.
pub const DEFAULT_PUBLIC_URL: &str = "http://localhost:8080";

/// Where the source code is unless `SOURCE_URL` says otherwise.
pub const DEFAULT_SOURCE_URL: &str = "https://github.com/madotha/gefuel";

/// `MAP_SOURCE` when it is not set: the daily builds of Protomaps, kept for about a week.
pub const DEFAULT_MAP_SOURCE: &str = "https://build.protomaps.com/{date}.pmtiles";

/// Longest `SOURCE_URL`, in bytes.
const SOURCE_URL_MAX: usize = 500;

/// The development key in the repository's `.env.example` (base64 of
/// `gefuel-dev-only-NOT-A-SECRET-key`). Public, so refused (recognised by its
/// bytes, however it is encoded) unless `PUBLIC_URL` is on `localhost`,
/// `127.0.0.1` or `[::1]`.
pub const DEV_SECRET_KEY: &str = "Z2VmdWVsLWRldi1vbmx5LU5PVC1BLVNFQ1JFVC1rZXk="; // repo-check: allow (public dev key)

/// Length of `SECRET_KEY` in bytes (an XChaCha20-Poly1305 key).
pub const SECRET_KEY_BYTES: usize = 32;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogFormat {
    Json,
    Text,
}

#[derive(Debug, Clone)]
pub struct Config {
    /// The one public origin, without a trailing slash, e.g. `https://example.org`.
    pub public_url: String,
    pub database_url: Secret<String>,
    /// 32 random bytes; encrypts the TOTP secrets at rest and keys the recovery
    /// code hashes. Changing it makes every enrolled second factor unusable,
    /// recovery codes included (users then need a TOTP reset).
    pub secret_key: Secret<[u8; SECRET_KEY_BYTES]>,
    pub bind_addr: SocketAddr,
    /// Peers allowed to set `X-Forwarded-For`. Empty means the header is ignored.
    pub trusted_proxies: Vec<IpNet>,
    pub log_level: LevelFilter,
    pub log_format: LogFormat,
    /// Directory with the built web app (must contain `index.html`). `None`: the
    /// server answers the API only.
    pub static_dir: Option<PathBuf>,
    /// Password of the `admin` user created at the first start (when the
    /// `users` table is empty). Unset: a random one is generated and printed.
    pub initial_admin_password: Option<Secret<String>>,
    /// Single sign-on; `None` (the default) switches it off.
    pub oidc: Option<OidcSettings>,
    /// Where automatic exchange rates come from (`FX_PROVIDER`).
    pub fx_provider: FxProvider,
    /// The file with OpenStreetMap's fuel stations (`STATIONS_FILE`), when there is one.
    pub stations_file: Option<PathBuf>,
    /// The picture on the map (`MAP_PICTURE`); `None`: an admin chooses.
    pub map_picture: Option<MapPicture>,
    /// The folder for the maps of countries (`MAP_DIR`), whether it is there or not.
    pub map_dir: Option<PathBuf>,
    /// Where they are cut out from (`MAP_SOURCE`), with `{date}` for the day of a build.
    pub map_source: String,
    /// The mail server for reminders (`SMTP_HOST` and more); `None`: no mail.
    pub mail: Option<MailSettings>,
    /// The bot for reminders by Telegram (`TELEGRAM_BOT_TOKEN`); `None`: no Telegram.
    pub telegram_bot_token: Option<Secret<String>>,
    /// Where the source code of a modified version is (`SOURCE_URL`); `None`: this
    /// is Gefuel as published, at [`DEFAULT_SOURCE_URL`].
    pub source_url: Option<String>,
    /// Where the secrets and defaults came from, for the startup log.
    pub sources: Sources,
}

/// Where `SECRET_KEY` and the database password came from, and whether
/// `PUBLIC_URL` is the default. Logged once at startup, never the values.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sources {
    pub secret_key: Source,
    /// `None`: `DATABASE_URL` has no password and none was found (the server
    /// may still accept the connection, e.g. on a local socket).
    pub database_password: Option<Source>,
    /// `PUBLIC_URL` was not set and [`DEFAULT_PUBLIC_URL`] is used.
    pub public_url_is_default: bool,
}

/// The identity provider (`OpenID` Connect), from `OIDC_ISSUER`, `OIDC_CLIENT_ID`,
/// `OIDC_CLIENT_SECRET`, `OIDC_NAME` and `OIDC_SIGNUP`.
#[derive(Debug, Clone)]
pub struct OidcSettings {
    /// Exactly as the provider names itself in its discovery document.
    pub issuer: String,
    pub client_id: String,
    pub client_secret: Secret<String>,
    /// Shown on the sign-in button; `None`: the app's generic label.
    pub name: Option<String>,
    /// Who may get an account through the provider (`OIDC_SIGNUP`).
    pub signup: OidcSignup,
}

/// `OIDC_SIGNUP`: whether a sign-in with an identity that is linked to nobody
/// creates an account.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum OidcSignup {
    /// Only with an invitation (the default): such a sign-in is refused.
    #[default]
    Invited,
    /// Everyone the provider vouches for gets an account at the first sign-in.
    Open,
}

/// `FX_PROVIDER`: where automatic exchange rates come from.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum FxProvider {
    /// The euro reference rates of the European Central Bank (the default).
    #[default]
    Ecb,
    /// Nowhere: no request, every rate is typed.
    None,
}

/// Longest `OIDC_NAME`, in characters.
pub const OIDC_NAME_MAX: usize = 40;

/// One invalid or missing setting.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    pub variable: &'static str,
    pub message: String,
}

/// All problems found in the configuration (never empty).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigError(pub Vec<Problem>);

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "invalid configuration ({} problems):", self.0.len())?;
        for (index, problem) in self.0.iter().enumerate() {
            if index > 0 {
                writeln!(f)?;
            }
            write!(f, "  {}: {}", problem.variable, problem.message)?;
        }
        Ok(())
    }
}

impl std::error::Error for ConfigError {}

impl Config {
    pub fn from_env() -> Result<Self, ConfigError> {
        Self::from_lookup(|name| std::env::var(name).ok())
    }

    /// Reads settings through `lookup`; tests pass a map instead of the environment.
    /// An empty value counts as not set (compose files often pass empty strings).
    #[allow(clippy::too_many_lines)] // one flat list of settings reads best
    pub fn from_lookup(lookup: impl Fn(&str) -> Option<String>) -> Result<Self, ConfigError> {
        let get = |name: &str| lookup(name).filter(|value| !value.trim().is_empty());
        let mut problems = Vec::new();
        let mut fail = |variable: &'static str, message: &str| {
            problems.push(Problem {
                variable,
                message: message.to_owned(),
            });
        };

        let public_url_is_default = get("PUBLIC_URL").is_none();
        let public_url = match get("PUBLIC_URL") {
            None => Some(DEFAULT_PUBLIC_URL.to_owned()),
            Some(value) => parse_public_url(value.trim())
                .map_err(|message| fail("PUBLIC_URL", message))
                .ok(),
        };

        let secrets_dir = get("SECRETS_DIR").map(|dir| PathBuf::from(dir.trim()));

        let database_url = read_database_url(&get, secrets_dir.as_deref())
            .map_err(|message| fail("DATABASE_URL", &message))
            .ok();

        // Never echoed. The environment wins; else the file in SECRETS_DIR,
        // generated at the first start.
        let secret_key_value = match (get("SECRET_KEY"), &secrets_dir) {
            (Some(value), _) => Some((value, Source::Env("SECRET_KEY"))),
            (None, Some(dir)) => {
                match secrets_dir::read_or_create(dir, SECRET_KEY_FILE, generate_secret_key) {
                    Ok(found) => Some(found),
                    Err(message) => {
                        fail("SECRET_KEY", &message);
                        None
                    }
                }
            }
            (None, None) => {
                fail(
                    "SECRET_KEY",
                    "required: 32 random bytes in base64 (openssl rand -base64 32), or set \
                     SECRETS_DIR to a directory where the app keeps a generated one",
                );
                None
            }
        };
        let secret_key = match secret_key_value {
            None => None,
            Some((value, source)) => match parse_secret_key(value.trim()) {
                None => {
                    fail(
                        "SECRET_KEY",
                        &match &source {
                            Source::Env(_) => "must be 32 random bytes in base64, e.g. the output of: openssl rand -base64 32".to_owned(),
                            _ => format!("the {source} must hold 32 random bytes in base64; restore it from a backup"),
                        },
                    );
                    None
                }
                Some(key)
                    if parse_secret_key(DEV_SECRET_KEY) == Some(key)
                        && !public_url.as_deref().is_some_and(is_loopback_origin) =>
                {
                    fail(
                        "SECRET_KEY",
                        "is the public development key, allowed only for a PUBLIC_URL on \
                         localhost; generate your own: openssl rand -base64 32",
                    );
                    None
                }
                Some(key) => Some((Secret::new(key), source)),
            },
        };

        let bind_addr = match get("BIND_ADDR") {
            None => Some(DEFAULT_BIND_ADDR.parse().expect("valid default")),
            Some(value) => value
                .trim()
                .parse()
                .map_err(|_| {
                    fail(
                        "BIND_ADDR",
                        "must be an address with port, e.g. 0.0.0.0:8080",
                    );
                })
                .ok(),
        };

        let trusted_proxies = match get("TRUSTED_PROXIES") {
            None => Some(Vec::new()),
            Some(value) => parse_networks(&value)
                .map_err(|entry| {
                    fail(
                        "TRUSTED_PROXIES",
                        &format!(
                            "not a CIDR range or address: {entry:?} (comma-separated list expected)"
                        ),
                    );
                })
                .ok(),
        };

        let log_level = match get("LOG_LEVEL") {
            None => Some(LevelFilter::INFO),
            Some(value) => match value.trim().to_ascii_lowercase().as_str() {
                "error" => Some(LevelFilter::ERROR),
                "warn" => Some(LevelFilter::WARN),
                "info" => Some(LevelFilter::INFO),
                "debug" => Some(LevelFilter::DEBUG),
                "trace" => Some(LevelFilter::TRACE),
                _ => {
                    fail(
                        "LOG_LEVEL",
                        "must be one of error, warn, info, debug, trace",
                    );
                    None
                }
            },
        };

        let log_format = match get("LOG_FORMAT") {
            None => Some(LogFormat::Json),
            Some(value) => match value.trim().to_ascii_lowercase().as_str() {
                "json" => Some(LogFormat::Json),
                "text" => Some(LogFormat::Text),
                _ => {
                    fail("LOG_FORMAT", "must be json or text");
                    None
                }
            },
        };

        let fx_provider = match get("FX_PROVIDER") {
            None => Some(FxProvider::default()),
            Some(value) => match value.trim().to_ascii_lowercase().as_str() {
                "ecb" => Some(FxProvider::Ecb),
                "none" => Some(FxProvider::None),
                _ => {
                    fail("FX_PROVIDER", "must be ecb or none");
                    None
                }
            },
        };

        let map_picture = match get("MAP_PICTURE") {
            None => Some(None),
            Some(value) => {
                let picture = MapPicture::parse(&value.trim().to_ascii_lowercase());
                if picture.is_none() {
                    fail(
                        "MAP_PICTURE",
                        "must be none, own or osm (or unset: an admin chooses)",
                    );
                }
                picture.map(Some)
            }
        };
        let map_dir = get("MAP_DIR").map(|dir| PathBuf::from(dir.trim()));
        let map_source = match get("MAP_SOURCE") {
            None => Some(DEFAULT_MAP_SOURCE.to_owned()),
            Some(value) => parse_map_source(value.trim())
                .map_err(|message| fail("MAP_SOURCE", message))
                .ok(),
        };

        let source_url = match get("SOURCE_URL") {
            None => Some(None),
            Some(value) => parse_source_url(value.trim())
                .map_err(|message| fail("SOURCE_URL", message))
                .ok()
                .map(Some),
        };

        // The image names one, but may have been built without it.
        let stations_file = get("STATIONS_FILE")
            .map(|file| PathBuf::from(file.trim()))
            .filter(|file| file.is_file());

        let static_dir = match get("STATIC_DIR") {
            None => Some(None),
            Some(value) => {
                let dir = PathBuf::from(value.trim());
                if dir.join("index.html").is_file() {
                    Some(Some(dir))
                } else {
                    fail(
                        "STATIC_DIR",
                        "must be a directory that contains index.html (the built web app)",
                    );
                    None
                }
            }
        };

        // Never echoed. The same rules as any new password, so the first login
        // is not refused for a password the app itself accepted.
        let initial_admin_password = match lookup("INITIAL_ADMIN_PASSWORD") {
            None => Some(None),
            Some(value) if value.trim().is_empty() => Some(None),
            Some(value) => match password::check_new(&value, first_run::ADMIN_USERNAME) {
                Ok(()) => Some(Some(Secret::new(value))),
                Err(rejected) => {
                    fail(
                        "INITIAL_ADMIN_PASSWORD",
                        match rejected {
                            Rejected::TooShort => {
                                "must have at least 12 characters (or leave it unset to get a generated one)"
                            }
                            Rejected::TooLong => "must have at most 128 characters",
                            Rejected::TooCommon => "is a common password; choose another one",
                            Rejected::SameAsUsername => "must not be the username",
                        },
                    );
                    None
                }
            },
        };

        let oidc = read_oidc(&get, public_url.as_deref(), &mut fail).ok();
        let mail = MailSettings::read(&get, &mut fail).ok();
        // Never echoed.
        let telegram_bot_token = match get("TELEGRAM_BOT_TOKEN") {
            None => Some(None),
            Some(value) if is_bot_token(value.trim()) => {
                Some(Some(Secret::new(value.trim().to_owned())))
            }
            Some(_) => {
                fail(
                    "TELEGRAM_BOT_TOKEN",
                    "must be the token BotFather gave: digits, a colon, letters and digits",
                );
                None
            }
        };
        // Without HTTPS browsers talk to the app directly. Docker can show them all with its own address, which `TRUSTED_PROXIES`
        // covers by default: then anybody could name any address in `X-Forwarded-For` and get around the limits on signing in.
        let trusted_proxies = trusted_proxies.map(|nets| {
            if public_url.as_deref().is_some_and(is_unencrypted) {
                Vec::new()
            } else {
                nets
            }
        });

        match (
            public_url,
            database_url,
            secret_key,
            bind_addr,
            trusted_proxies,
            log_level,
            log_format,
            static_dir,
            initial_admin_password,
            oidc,
            fx_provider,
            map_picture,
            map_source,
            source_url,
            mail,
            telegram_bot_token,
        ) {
            (
                Some(public_url),
                Some((database_url, database_password)),
                Some((secret_key, secret_key_source)),
                Some(bind_addr),
                Some(trusted_proxies),
                Some(log_level),
                Some(log_format),
                Some(static_dir),
                Some(initial_admin_password),
                Some(oidc),
                Some(fx_provider),
                Some(map_picture),
                Some(map_source),
                Some(source_url),
                Some(mail),
                Some(telegram_bot_token),
            ) => Ok(Self {
                public_url,
                database_url,
                secret_key,
                bind_addr,
                trusted_proxies,
                log_level,
                log_format,
                static_dir,
                initial_admin_password,
                oidc,
                fx_provider,
                stations_file,
                map_picture,
                map_dir,
                map_source,
                mail,
                telegram_bot_token,
                source_url,
                sources: Sources {
                    secret_key: secret_key_source,
                    database_password,
                    public_url_is_default,
                },
            }),
            _ => Err(ConfigError(problems)),
        }
    }
}

impl Config {
    /// Plain `http://` that leaves this machine.
    fn is_unencrypted(&self) -> bool {
        is_unencrypted(&self.public_url)
    }

    /// Logs where the secrets came from (never their values) and the hints
    /// for settings left at their defaults. Call once logging is set up.
    pub fn log_sources(&self) {
        let sources = &self.sources;
        if sources.public_url_is_default {
            tracing::warn!(
                public_url = DEFAULT_PUBLIC_URL,
                "PUBLIC_URL is not set, so the app works only when opened as {DEFAULT_PUBLIC_URL}; \
                 set PUBLIC_URL to the https:// address users open"
            );
        }
        if self.is_unencrypted() {
            tracing::warn!(
                public_url = self.public_url,
                "PUBLIC_URL is http:// at a private address: passwords and everything else cross the network \
                 unencrypted, and browsers allow no offline use, no location and no push messages. For \
                 everyday use put a reverse proxy with HTTPS in front"
            );
        }
        if self
            .mail
            .as_ref()
            .is_some_and(MailSettings::sends_password_open)
        {
            tracing::warn!(
                "SMTP_SECURITY is none and SMTP_PASSWORD is set: the password and all mails cross the network \
                 to SMTP_HOST unencrypted"
            );
        }
        match &sources.secret_key {
            Source::Generated(path) => tracing::warn!(
                file = %path.display(),
                "SECRET_KEY was not set: generated a new one and saved it to the file. Back up this \
                 file together with the database dumps; without it no TOTP code and no recovery \
                 code works any more"
            ),
            source => tracing::info!(source = %source, "SECRET_KEY loaded"),
        }
        if let Some(source) = &sources.database_password {
            tracing::info!(source = %source, "database password loaded");
        } else {
            tracing::info!("no database password set; connecting without one");
        }
    }
}

/// `DATABASE_URL`, with the password filled in when the URL has none: from
/// `DATABASE_PASSWORD`, else from the file `db_password` in `SECRETS_DIR`.
/// Also used by `gefuel admin`. Messages never contain the URL.
pub fn read_database_url(
    get: &impl Fn(&str) -> Option<String>,
    secrets_dir: Option<&Path>,
) -> Result<(Secret<String>, Option<Source>), String> {
    let Some(value) = get("DATABASE_URL").map(|url| url.trim().to_owned()) else {
        return Err("required, e.g. postgres://user:password@host:5432/dbname".to_owned());
    };
    if !(value.starts_with("postgres://") || value.starts_with("postgresql://")) {
        return Err("must start with postgres:// or postgresql://".to_owned());
    }
    let parsed = openidconnect::url::Url::parse(&value).ok();
    if parsed.as_ref().is_some_and(|url| url.password().is_some()) {
        return Ok((Secret::new(value), Some(Source::Env("DATABASE_URL"))));
    }
    let password = match get("DATABASE_PASSWORD") {
        Some(password) => Some((password, Source::Env("DATABASE_PASSWORD"))),
        None => match secrets_dir {
            Some(dir) => secrets_dir::read(dir, DB_PASSWORD_FILE)?,
            None => None,
        },
    };
    let Some((password, source)) = password else {
        return Ok((Secret::new(value), None));
    };
    let mut url = parsed.ok_or("is not a valid URL")?;
    if url.username().is_empty() || url.set_password(Some(&password)).is_err() {
        return Err(format!(
            "needs a user name and host to add the password from the {source} \
             (e.g. postgres://gefuel@db:5432/gefuel)"
        ));
    }
    Ok((Secret::new(url.into()), Some(source)))
}

/// A new `SECRET_KEY`: 32 random bytes in base64.
fn generate_secret_key() -> String {
    let mut bytes = [0_u8; SECRET_KEY_BYTES];
    rand::fill(&mut bytes);
    STANDARD.encode(bytes)
}

/// The single sign-on settings: all of `OIDC_ISSUER`, `OIDC_CLIENT_ID` and
/// `OIDC_CLIENT_SECRET`, or none of them (off: `Ok(None)`). `Err`: a problem
/// was reported.
#[allow(clippy::too_many_lines)] // one flat list of settings reads best
fn read_oidc(
    get: &impl Fn(&str) -> Option<String>,
    public_url: Option<&str>,
    fail: &mut impl FnMut(&'static str, &str),
) -> Result<Option<OidcSettings>, ()> {
    let issuer = get("OIDC_ISSUER");
    let client_id = get("OIDC_CLIENT_ID");
    // Never echoed.
    let client_secret = get("OIDC_CLIENT_SECRET");
    let name = get("OIDC_NAME");
    let signup = get("OIDC_SIGNUP");
    if issuer.is_none() && client_id.is_none() && client_secret.is_none() {
        let mut ok = true;
        for (variable, value) in [("OIDC_NAME", &name), ("OIDC_SIGNUP", &signup)] {
            if value.is_some() {
                fail(
                    variable,
                    "is set, but single sign-on is off: set OIDC_ISSUER, OIDC_CLIENT_ID and OIDC_CLIENT_SECRET too",
                );
                ok = false;
            }
        }
        return if ok { Ok(None) } else { Err(()) };
    }
    let mut ok = true;
    if public_url.is_some_and(is_unencrypted) {
        fail(
            "OIDC_ISSUER",
            "single sign-on needs a PUBLIC_URL with https://: its codes would cross the network unencrypted",
        );
        ok = false;
    }
    let signup = match signup
        .map(|value| value.trim().to_ascii_lowercase())
        .as_deref()
    {
        None | Some("invited") => OidcSignup::Invited,
        Some("open") => OidcSignup::Open,
        Some(_) => {
            fail("OIDC_SIGNUP", "must be invited or open");
            ok = false;
            OidcSignup::Invited
        }
    };
    let issuer = match issuer {
        None => {
            fail(
                "OIDC_ISSUER",
                "required for single sign-on, e.g. https://id.example.org",
            );
            ok = false;
            None
        }
        Some(value) => match parse_issuer(value.trim(), public_url) {
            Ok(issuer) => Some(issuer),
            Err(message) => {
                fail("OIDC_ISSUER", message);
                ok = false;
                None
            }
        },
    };
    let client_id = match client_id.map(|id| id.trim().to_owned()) {
        Some(id) if id.len() <= 255 && !id.chars().any(char::is_control) => Some(id),
        Some(_) => {
            fail(
                "OIDC_CLIENT_ID",
                "must be at most 255 characters without control characters",
            );
            ok = false;
            None
        }
        None => {
            fail(
                "OIDC_CLIENT_ID",
                "required for single sign-on: the client ID the provider gave Gefuel",
            );
            ok = false;
            None
        }
    };
    let client_secret = if let Some(secret) = client_secret {
        Some(Secret::new(secret.trim().to_owned()))
    } else {
        fail(
            "OIDC_CLIENT_SECRET",
            "required for single sign-on: the client secret the provider gave Gefuel",
        );
        ok = false;
        None
    };
    let name = match name.map(|name| name.trim().to_owned()) {
        None => None,
        Some(name)
            if name.chars().count() <= OIDC_NAME_MAX && !name.chars().any(char::is_control) =>
        {
            Some(name)
        }
        Some(_) => {
            fail(
                "OIDC_NAME",
                "must be at most 40 characters without control characters",
            );
            ok = false;
            None
        }
    };
    match (ok, issuer, client_id, client_secret) {
        (true, Some(issuer), Some(client_id), Some(client_secret)) => Ok(Some(OidcSettings {
            issuer,
            client_id,
            client_secret,
            name,
            signup,
        })),
        _ => Err(()),
    }
}

/// `https://`; plain `http://` only for a server on this machine (tests).
fn parse_map_source(value: &str) -> Result<String, &'static str> {
    const FORM: &str = "must be the https:// address of a PMTiles file, {date} in it stands for \
                        the day of a build (YYYYMMDD)";
    let url =
        openidconnect::url::Url::parse(&value.replace("{date}", "20260101")).map_err(|_| FORM)?;
    let loopback = matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"));
    let fits = url.scheme() == "https" || (url.scheme() == "http" && loopback);
    (fits && url.fragment().is_none())
        .then(|| value.to_owned())
        .ok_or(FORM)
}

/// An issuer URL: `https://`, without query or fragment. Plain `http://` only
/// for a provider on this machine (`localhost`, `127.0.0.1`, `[::1]`) or while
/// `PUBLIC_URL` is `http://localhost` (development and tests), not at a private address. Kept as typed
/// (a trailing slash matters: the provider's own `issuer` must be the same).
fn parse_issuer(value: &str, public_url: Option<&str>) -> Result<String, &'static str> {
    const FORM: &str = "must be the provider's https:// address, e.g. https://id.example.org";
    let url = openidconnect::url::Url::parse(value).map_err(|_| FORM)?;
    if url.query().is_some()
        || url.fragment().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.host_str().is_none_or(str::is_empty)
    {
        return Err(FORM);
    }
    match url.scheme() {
        "https" => Ok(value.to_owned()),
        "http" => {
            let loopback = matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"));
            let development =
                public_url.is_some_and(|url| url.starts_with("http://") && is_loopback_origin(url));
            if loopback || development {
                Ok(value.to_owned())
            } else {
                Err(
                    "must be https:// (http:// only for a provider on localhost, or while PUBLIC_URL is http://localhost)",
                )
            }
        }
        _ => Err(FORM),
    }
}

/// The address of the source code, a link in the app: `https://` with a host, no
/// user name or password. Returned in normal form.
fn parse_source_url(value: &str) -> Result<String, &'static str> {
    const FORM: &str = "must be an https:// address without user name or password, e.g. https://git.example.org/gefuel";
    if value.len() > SOURCE_URL_MAX {
        return Err("must have at most 500 characters");
    }
    let url = openidconnect::url::Url::parse(value).map_err(|_| FORM)?;
    if url.scheme() != "https"
        || value.chars().any(char::is_control)
        || !url.username().is_empty()
        || url.password().is_some()
        || url.host_str().is_none_or(str::is_empty)
    {
        return Err(FORM);
    }
    Ok(url.into())
}

/// `https://host[:port]` only; plain `http://` is accepted for localhost.
/// Returns the origin as browsers serialise it in `Origin`: scheme and host
/// lower-case, no default port (443, 80), no trailing slash.
fn parse_public_url(value: &str) -> Result<String, &'static str> {
    let (scheme, rest) = value
        .split_once("://")
        .ok_or("must start with https:// (or http:// for localhost and private IP addresses)")?;
    let scheme = scheme.to_ascii_lowercase();
    let authority = rest.strip_suffix('/').unwrap_or(rest).to_ascii_lowercase();
    let authority = authority.as_str();
    if authority.is_empty()
        || authority.contains(['/', '?', '#', '@'])
        || authority.contains(char::is_whitespace)
    {
        return Err(ORIGIN_ONLY);
    }
    let host = if authority.starts_with('[') {
        authority
            .split_once(']')
            .map_or(authority, |(host, _)| host)
    } else {
        authority.split(':').next().unwrap_or(authority)
    };
    match scheme.as_str() {
        "https" => {}
        "http" if host == "localhost" => {}
        "http" => return private_origin(authority),
        _ => return Err(NEEDS_HTTPS),
    }
    let default_port = if scheme == "https" { ":443" } else { ":80" };
    let authority = authority.strip_suffix(default_port).unwrap_or(authority);
    Ok(format!("{scheme}://{authority}"))
}

const ORIGIN_ONLY: &str = "must be an origin only: scheme, host and optional port, no path";
const NEEDS_HTTPS: &str = "must be https:// (http:// is allowed only for localhost and for private IP addresses \
     such as 192.168.1.20, not for names)";

/// The origin of plain `http://` at an IP address of a private network (RFC 1918, or `fc00::/7` in brackets). Names are refused: where
/// they lead is decided elsewhere. Written anew from what was read, as browsers write it: over http they send nothing but `Origin`, so
/// another spelling of the same address would refuse every sign-in.
fn private_origin(authority: &str) -> Result<String, &'static str> {
    let (host, rest) = if let Some(v6) = authority.strip_prefix('[') {
        let (address, rest) = v6.split_once(']').ok_or(ORIGIN_ONLY)?;
        let address: Ipv6Addr = address.parse().map_err(|_| ORIGIN_ONLY)?;
        if !address.is_unique_local() {
            return Err(NEEDS_HTTPS);
        }
        (format!("[{address}]"), rest)
    } else {
        let end = authority.find(':').unwrap_or(authority.len());
        let (address, rest) = authority.split_at(end);
        match address.parse::<Ipv4Addr>() {
            Ok(address) if address.is_private() => (address.to_string(), rest),
            _ => return Err(NEEDS_HTTPS),
        }
    };
    if rest.is_empty() {
        return Ok(format!("http://{host}"));
    }
    let port = rest.strip_prefix(':').ok_or(ORIGIN_ONLY)?;
    if !port.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(ORIGIN_ONLY);
    }
    match port.parse::<u16>() {
        Err(_) | Ok(0) => Err(ORIGIN_ONLY),
        Ok(80) => Ok(format!("http://{host}")),
        Ok(port) => Ok(format!("http://{host}:{port}")),
    }
}

/// Plain `http://` that leaves this machine: at a private address, see [`private_origin`].
fn is_unencrypted(public_url: &str) -> bool {
    public_url.starts_with("http://") && !is_loopback_origin(public_url)
}

/// Standard or URL-safe base64, with or without padding; exactly 32 bytes.
/// Whether a (valid) public URL is on this machine only: `localhost`,
/// `127.0.0.1` or `[::1]`.
fn is_loopback_origin(url: &str) -> bool {
    let authority = url.split_once("://").map_or(url, |(_, rest)| rest);
    let host = if authority.starts_with('[') {
        authority
            .split_once(']')
            .map_or(authority, |(host, _)| host)
            .trim_start_matches('[')
    } else {
        authority.split(':').next().unwrap_or(authority)
    };
    matches!(host, "localhost" | "127.0.0.1" | "::1")
}

fn parse_secret_key(value: &str) -> Option<[u8; SECRET_KEY_BYTES]> {
    let unpadded = value.trim_end_matches('=');
    let padded = format!("{unpadded}{}", "=".repeat((4 - unpadded.len() % 4) % 4));
    let bytes = STANDARD
        .decode(&padded)
        .or_else(|_| URL_SAFE.decode(&padded))
        .ok()?;
    bytes.try_into().ok()
}

fn parse_networks(value: &str) -> Result<Vec<IpNet>, String> {
    value
        .split(',')
        .map(str::trim)
        .filter(|entry| !entry.is_empty())
        .map(|entry| {
            entry
                .parse::<IpNet>()
                .or_else(|_| entry.parse::<std::net::IpAddr>().map(IpNet::from))
                .map_err(|_| entry.to_owned())
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;

    fn lookup(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
        let map: HashMap<String, String> = pairs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect();
        move |name| map.get(name).cloned()
    }

    /// Base64 of `gefuel-TEST-only-not-a-real-key!`.
    const TEST_KEY: &str = "Z2VmdWVsLVRFU1Qtb25seS1ub3QtYS1yZWFsLWtleSE="; // repo-check: allow (test key)

    const VALID: [(&str, &str); 3] = [
        ("PUBLIC_URL", "https://gefuel.example.org"),
        ("DATABASE_URL", "postgres://u:p@db:5432/gefuel"),
        ("SECRET_KEY", TEST_KEY),
    ];

    #[test]
    fn defaults_apply() {
        let config = Config::from_lookup(lookup(&VALID)).unwrap();
        assert_eq!(config.public_url, "https://gefuel.example.org");
        assert_eq!(config.bind_addr.port(), 8080);
        assert_eq!(config.trusted_proxies.len(), 0);
        assert_eq!(config.log_level, LevelFilter::INFO);
        assert_eq!(config.log_format, LogFormat::Json);
        assert_eq!(config.fx_provider, FxProvider::Ecb);
    }

    #[test]
    fn automatic_rates_can_be_switched_off() {
        let provider = |value| {
            let mut pairs = VALID.to_vec();
            pairs.push(("FX_PROVIDER", value));
            Config::from_lookup(lookup(&pairs)).map(|config| config.fx_provider)
        };
        assert_eq!(provider("none"), Ok(FxProvider::None));
        assert_eq!(provider(" ECB "), Ok(FxProvider::Ecb));
        assert_eq!(provider(""), Ok(FxProvider::Ecb));
        let error = provider("https://example.org").unwrap_err();
        assert_eq!(error.0[0].variable, "FX_PROVIDER");
    }

    #[test]
    fn mail_and_telegram_are_off_until_they_are_set() {
        let config = Config::from_lookup(lookup(&VALID)).unwrap();
        assert!(config.mail.is_none() && config.telegram_bot_token.is_none());
        let mut pairs = VALID.to_vec();
        pairs.extend([
            ("SMTP_HOST", "mail.example.org"),
            ("SMTP_PASSWORD", "hush hush"),
            ("TELEGRAM_BOT_TOKEN", "hush/hush"),
        ]);
        let error = Config::from_lookup(lookup(&pairs)).unwrap_err();
        let variables: Vec<_> = error.0.iter().map(|p| p.variable).collect();
        assert_eq!(
            variables,
            ["SMTP_USERNAME", "MAIL_FROM", "TELEGRAM_BOT_TOKEN"]
        );
        assert!(!error.to_string().contains("hush"));
        let mut pairs = VALID.to_vec();
        pairs.push((
            "TELEGRAM_BOT_TOKEN",
            " 123456:TEST-not-a-real-token-at-all\n",
        )); // repo-check: allow (test value)
        let config = Config::from_lookup(lookup(&pairs)).unwrap();
        assert!(!format!("{config:?}").contains("not-a-real"));
        let token = config.telegram_bot_token.unwrap();
        assert_eq!(token.expose(), "123456:TEST-not-a-real-token-at-all"); // repo-check: allow (test value)
    }

    #[test]
    fn the_source_address_is_https_only() {
        let source = |value| {
            let mut pairs = VALID.to_vec();
            pairs.push(("SOURCE_URL", value));
            Config::from_lookup(lookup(&pairs)).map(|config| config.source_url)
        };
        assert_eq!(source(""), Ok(None));
        assert_eq!(
            source(" https://git.example.org/me/fork?ref=v1 "),
            Ok(Some("https://git.example.org/me/fork?ref=v1".to_owned()))
        );
        for bad in [
            "http://git.example.org/fork",
            "javascript:alert(1)",
            "git.example.org/fork",
            "https://",
            "https://me:pw@git.example.org/fork",
            "https://git.example.org/a\nb",
            &format!("https://git.example.org/{}", "a".repeat(500)),
        ] {
            let error = source(bad).unwrap_err();
            assert_eq!(error.0[0].variable, "SOURCE_URL", "{bad}");
        }
    }

    #[test]
    fn all_problems_are_reported_together() {
        let error = Config::from_lookup(lookup(&[
            ("PUBLIC_URL", "http://example.org"),
            ("DATABASE_URL", "mysql://secret-password@host/db"),
            ("BIND_ADDR", "nope"),
            ("TRUSTED_PROXIES", "10.0.0.0/8, banana"), // repo-check: allow (test fixture)
            ("LOG_LEVEL", "loud"),
            ("LOG_FORMAT", "xml"),
        ]))
        .unwrap_err();
        let variables: Vec<_> = error.0.iter().map(|p| p.variable).collect();
        assert_eq!(
            variables,
            [
                "PUBLIC_URL",
                "DATABASE_URL",
                "SECRET_KEY",
                "BIND_ADDR",
                "TRUSTED_PROXIES",
                "LOG_LEVEL",
                "LOG_FORMAT"
            ]
        );
        assert!(!error.to_string().contains("secret-password"));
    }

    #[test]
    fn missing_required_settings_are_listed() {
        let error = Config::from_lookup(lookup(&[("PUBLIC_URL", "  ")])).unwrap_err();
        let variables: Vec<_> = error.0.iter().map(|p| p.variable).collect();
        assert_eq!(variables, ["DATABASE_URL", "SECRET_KEY"]);
        assert!(error.to_string().contains("SECRETS_DIR"));
    }

    #[test]
    fn public_url_defaults_to_localhost() {
        let config = Config::from_lookup(lookup(&VALID[1..])).unwrap();
        assert_eq!(config.public_url, DEFAULT_PUBLIC_URL);
        assert!(config.sources.public_url_is_default);
        let config = Config::from_lookup(lookup(&VALID)).unwrap();
        assert!(!config.sources.public_url_is_default);
    }

    /// A directory for `SECRETS_DIR`, removed after the test.
    fn secrets_dir(label: &str) -> crate::secrets_dir::tests::TempDir {
        crate::secrets_dir::tests::TempDir::new(label)
    }

    #[test]
    fn secret_key_from_the_environment_wins_over_the_secrets_dir() {
        let dir = secrets_dir("config-env-wins");
        let path = dir.0.to_str().unwrap();
        let mut pairs = VALID.to_vec();
        pairs.push(("SECRETS_DIR", path));
        let config = Config::from_lookup(lookup(&pairs)).unwrap();
        assert_eq!(
            config.secret_key.expose(),
            b"gefuel-TEST-only-not-a-real-key!"
        );
        assert_eq!(config.sources.secret_key, Source::Env("SECRET_KEY"));
        // Nothing is generated while the environment sets the key ...
        assert!(!dir.0.join(SECRET_KEY_FILE).exists());
        // ... and a file that exists is ignored.
        std::fs::write(dir.0.join(SECRET_KEY_FILE), STANDARD.encode([7_u8; 32])).unwrap();
        let config = Config::from_lookup(lookup(&pairs)).unwrap();
        assert_eq!(
            config.secret_key.expose(),
            b"gefuel-TEST-only-not-a-real-key!"
        );
    }

    #[test]
    fn secret_key_is_generated_once_and_then_reused() {
        let dir = secrets_dir("config-generate");
        let path = dir.0.to_str().unwrap();
        let pairs = [
            ("PUBLIC_URL", "https://gefuel.example.org"),
            ("DATABASE_URL", "postgres://u:p@db:5432/gefuel"),
            ("SECRETS_DIR", path),
        ];
        let first = Config::from_lookup(lookup(&pairs)).unwrap();
        let file = dir.0.join(SECRET_KEY_FILE);
        assert_eq!(first.sources.secret_key, Source::Generated(file.clone()));
        assert_eq!(
            parse_secret_key(std::fs::read_to_string(&file).unwrap().trim()).as_ref(),
            Some(first.secret_key.expose())
        );
        // Never the development key, never all zeros.
        assert_ne!(
            Some(*first.secret_key.expose()),
            parse_secret_key(DEV_SECRET_KEY)
        );
        assert_ne!(first.secret_key.expose(), &[0; 32]);
        let second = Config::from_lookup(lookup(&pairs)).unwrap();
        assert_eq!(second.secret_key.expose(), first.secret_key.expose());
        assert_eq!(second.sources.secret_key, Source::File(file));
    }

    #[test]
    fn a_broken_key_file_is_reported_and_kept() {
        let dir = secrets_dir("config-broken");
        let file = dir.0.join(SECRET_KEY_FILE);
        std::fs::write(&file, "not-a-key-but-secret-text\n").unwrap();
        let path = dir.0.to_str().unwrap();
        let error = Config::from_lookup(lookup(&[
            ("DATABASE_URL", "postgres://u:p@db:5432/gefuel"),
            ("SECRETS_DIR", path),
        ]))
        .unwrap_err();
        assert_eq!(error.0[0].variable, "SECRET_KEY");
        assert!(error.to_string().contains("restore it from a backup"));
        assert!(!error.to_string().contains("secret-text"));
        assert_eq!(
            std::fs::read_to_string(&file).unwrap(),
            "not-a-key-but-secret-text\n"
        );
    }

    #[test]
    fn a_secrets_dir_that_does_not_exist_is_reported() {
        let dir = secrets_dir("config-no-dir");
        let missing = dir.0.join("missing");
        let error = Config::from_lookup(lookup(&[
            ("DATABASE_URL", "postgres://u:p@db:5432/gefuel"),
            ("SECRETS_DIR", missing.to_str().unwrap()),
        ]))
        .unwrap_err();
        assert_eq!(error.0[0].variable, "SECRET_KEY");
        assert!(!missing.exists());
    }

    #[test]
    fn a_key_file_with_the_development_key_follows_the_same_rule() {
        // A file holding the public development key counts like the variable.
        let dir = secrets_dir("config-dev-file");
        std::fs::write(dir.0.join(SECRET_KEY_FILE), DEV_SECRET_KEY).unwrap();
        let path = dir.0.to_str().unwrap();
        let mut pairs = vec![
            ("PUBLIC_URL", "https://gefuel.example.org"),
            ("DATABASE_URL", "postgres://u:p@db:5432/gefuel"),
            ("SECRETS_DIR", path),
        ];
        let error = Config::from_lookup(lookup(&pairs)).unwrap_err();
        assert!(error.to_string().contains("development key"));
        pairs.remove(0);
        assert!(Config::from_lookup(lookup(&pairs)).is_ok());
    }

    #[test]
    fn database_password_precedence() {
        let dir = secrets_dir("config-db-password");
        std::fs::write(dir.0.join(DB_PASSWORD_FILE), "from-file\n").unwrap();
        let path = dir.0.to_str().unwrap();
        let resolve = |pairs: &[(&str, &str)]| {
            let get = lookup(pairs);
            let secrets = pairs
                .iter()
                .find(|(k, _)| *k == "SECRETS_DIR")
                .map(|(_, v)| Path::new(*v));
            read_database_url(&|name| get(name), secrets)
        };
        // 1. A password in the URL wins.
        let (url, source) = resolve(&[
            ("DATABASE_URL", "postgres://gefuel:in-url@db:5432/gefuel"),
            ("DATABASE_PASSWORD", "from-env"),
            ("SECRETS_DIR", path),
        ])
        .unwrap();
        assert_eq!(url.expose(), "postgres://gefuel:in-url@db:5432/gefuel");
        assert_eq!(source, Some(Source::Env("DATABASE_URL")));
        // 2. Then DATABASE_PASSWORD, encoded for the URL.
        let (url, source) = resolve(&[
            ("DATABASE_URL", "postgres://gefuel@db:5432/gefuel"),
            ("DATABASE_PASSWORD", "p@ss/w:rd"),
            ("SECRETS_DIR", path),
        ])
        .unwrap();
        assert_eq!(
            url.expose(),
            "postgres://gefuel:p%40ss%2Fw%3Ard@db:5432/gefuel"
        );
        assert_eq!(source, Some(Source::Env("DATABASE_PASSWORD")));
        // 3. Then the file in SECRETS_DIR.
        let (url, source) = resolve(&[
            ("DATABASE_URL", "postgres://gefuel@db:5432/gefuel"),
            ("SECRETS_DIR", path),
        ])
        .unwrap();
        assert_eq!(url.expose(), "postgres://gefuel:from-file@db:5432/gefuel");
        assert_eq!(source, Some(Source::File(dir.0.join(DB_PASSWORD_FILE))));
        // 4. Else no password at all.
        let (url, source) =
            resolve(&[("DATABASE_URL", "postgres://gefuel@db:5432/gefuel")]).unwrap();
        assert_eq!(url.expose(), "postgres://gefuel@db:5432/gefuel");
        assert_eq!(source, None);
        // A password that cannot go into the URL is reported without the password.
        let error = resolve(&[
            ("DATABASE_URL", "postgres:///gefuel"),
            ("DATABASE_PASSWORD", "hunter2-hunter2"),
        ])
        .unwrap_err();
        assert!(!error.contains("hunter2"), "{error}");
    }

    #[test]
    fn secret_key_must_be_32_bytes_of_base64_and_is_never_echoed() {
        let config = Config::from_lookup(lookup(&VALID)).unwrap();
        assert_eq!(
            config.secret_key.expose(),
            b"gefuel-TEST-only-not-a-real-key!"
        );
        assert!(!format!("{config:?}").contains("TEST-only"));
        // URL-safe and unpadded are fine too.
        assert!(parse_secret_key(TEST_KEY.trim_end_matches('=')).is_some());
        let url_safe = URL_SAFE.encode([0xfb_u8; 32]);
        assert!(url_safe.contains(['-', '_']));
        assert_eq!(parse_secret_key(&url_safe), Some([0xfb; 32]));
        for bad in ["c2hvcnQ=", "not base64 at all!", &format!("{TEST_KEY}AAAA")] {
            let mut pairs = VALID.to_vec();
            pairs[2] = ("SECRET_KEY", bad);
            let error = Config::from_lookup(lookup(&pairs)).unwrap_err();
            assert_eq!(error.0[0].variable, "SECRET_KEY");
            assert!(!error.to_string().contains(bad));
        }
    }

    #[test]
    fn the_development_key_works_only_on_this_machine() {
        let dev_bytes = parse_secret_key(DEV_SECRET_KEY).unwrap();
        // However it is written: padded, unpadded, URL-safe.
        let spellings = [
            DEV_SECRET_KEY.to_owned(),
            DEV_SECRET_KEY.trim_end_matches('=').to_owned(),
            URL_SAFE.encode(dev_bytes),
        ];
        for key in &spellings {
            for url in [
                "https://gefuel.example.org",
                "https://localhost.example.org",
                "https://127.0.0.2",
                "http://192.168.1.20:8080",
            ] {
                let mut pairs = VALID.to_vec();
                pairs[0] = ("PUBLIC_URL", url);
                pairs[2] = ("SECRET_KEY", key);
                let error = Config::from_lookup(lookup(&pairs)).unwrap_err();
                assert!(error.to_string().contains("development key"), "{url}");
            }
            for url in [
                "http://localhost:8080",
                "https://localhost",
                "https://127.0.0.1:8443",
                "https://[::1]:8443",
            ] {
                let mut pairs = VALID.to_vec();
                pairs[0] = ("PUBLIC_URL", url);
                pairs[2] = ("SECRET_KEY", key);
                assert!(Config::from_lookup(lookup(&pairs)).is_ok(), "{url}");
            }
        }
    }

    #[test]
    fn public_url_rules() {
        assert_eq!(
            parse_public_url("https://a.example/"),
            Ok("https://a.example".to_owned())
        );
        assert_eq!(
            parse_public_url("https://a.example:8443"),
            Ok("https://a.example:8443".to_owned())
        );
        assert_eq!(
            parse_public_url("http://localhost:5173"),
            Ok("http://localhost:5173".to_owned())
        );
        // As browsers send it in `Origin`.
        assert_eq!(
            parse_public_url("HTTPS://Gefuel.Example.ORG:443/"),
            Ok("https://gefuel.example.org".to_owned())
        );
        assert_eq!(
            parse_public_url("http://LocalHost:80"),
            Ok("http://localhost".to_owned())
        );
        assert_eq!(
            parse_public_url("https://[2001:DB8::1]:443"),
            Ok("https://[2001:db8::1]".to_owned())
        );
        assert!(parse_public_url("http://a.example").is_err());
        for private in [
            "http://192.168.1.20:8080",
            "http://10.0.0.5",        // repo-check: allow
            "http://172.16.0.1:8080", // repo-check: allow
            "http://172.31.255.254",  // repo-check: allow
            "http://[fd12:3456::1]:8080",
        ] {
            assert_eq!(parse_public_url(private), Ok(private.to_owned()));
        }
        // As browsers write it, whatever was typed.
        for (typed, origin) in [
            ("HTTP://192.168.1.20:80/", "http://192.168.1.20"),
            ("http://192.168.1.20:08080", "http://192.168.1.20:8080"),
            ("http://[FD00:0:0:0:0:0:0:1]:8080", "http://[fd00::1]:8080"),
            ("http://[fd00::0001]", "http://[fd00::1]"),
            ("http://[fd00::1.2.3.4]", "http://[fd00::102:304]"),
        ] {
            assert_eq!(parse_public_url(typed), Ok(origin.to_owned()), "{typed}");
        }
        // Not public, not a name that looks like one, and no other way to write an address.
        for refused in [
            "http://8.8.8.8:8080",
            "http://172.32.0.1",
            "http://100.64.0.1",
            "http://169.254.1.1",
            "http://0.0.0.0:8080",
            "http://192.168.1.20.example.org",
            "http://192.168.1",
            "http://0xc0a80114",
            "http://192.168.001.020", // repo-check: allow
            "http://gefuel.local",
            "http://[2001:db8::1]",
            "http://[fe80::1]",
            "http://[::ffff:192.168.1.20]",
            "http://[fd12::1]x:8080",
            "http://192.168.1.20:80x",
            "http://192.168.1.20:8080:1",
            "http://192.168.1.20:",
            "http://192.168.1.20:0",
            "http://192.168.1.20:+8080",
            "http://192.168.1.20:65536",
            "http://192.168.1.20.",
            "http://[fd12::1",
            "http://[fd12::1:8080",
            "http://[",
            "http://[]:8080",
            "http://[fd12::1%25eth0]:8080",
        ] {
            assert!(parse_public_url(refused).is_err(), "{refused}");
        }
        assert!(parse_public_url("https://a.example/app").is_err());
        assert!(parse_public_url("https://user@a.example").is_err());
        assert!(parse_public_url("a.example").is_err());
    }

    #[test]
    fn static_dir_must_hold_an_index() {
        let dir = std::env::temp_dir().join(format!("gefuel-config-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let value = dir.to_str().unwrap();
        let mut pairs = VALID.to_vec();
        pairs.push(("STATIC_DIR", value));
        let error = Config::from_lookup(lookup(&pairs)).unwrap_err();
        assert_eq!(error.0[0].variable, "STATIC_DIR");
        std::fs::write(dir.join("index.html"), "<!doctype html>").unwrap();
        let config = Config::from_lookup(lookup(&pairs)).unwrap();
        assert_eq!(config.static_dir.as_deref(), Some(dir.as_path()));
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(
            Config::from_lookup(lookup(&VALID))
                .unwrap()
                .static_dir
                .is_none()
        );
    }

    #[test]
    fn initial_admin_password_follows_the_password_rules_and_is_never_echoed() {
        let mut pairs = VALID.to_vec();
        pairs.push(("INITIAL_ADMIN_PASSWORD", "short-pw"));
        let error = Config::from_lookup(lookup(&pairs)).unwrap_err();
        assert_eq!(error.0[0].variable, "INITIAL_ADMIN_PASSWORD");
        assert!(error.to_string().contains("12 characters"));
        assert!(!error.to_string().contains("short-pw"));

        let mut pairs = VALID.to_vec();
        pairs.push(("INITIAL_ADMIN_PASSWORD", "a long enough initial passphrase"));
        let config = Config::from_lookup(lookup(&pairs)).unwrap();
        assert_eq!(
            config
                .initial_admin_password
                .as_ref()
                .map(|p| p.expose().as_str()),
            Some("a long enough initial passphrase")
        );
        assert!(!format!("{config:?}").contains("passphrase"));

        let mut pairs = VALID.to_vec();
        pairs.push(("INITIAL_ADMIN_PASSWORD", ""));
        assert!(
            Config::from_lookup(lookup(&pairs))
                .unwrap()
                .initial_admin_password
                .is_none()
        );
    }

    #[test]
    fn single_sign_on_is_off_unless_configured() {
        assert!(Config::from_lookup(lookup(&VALID)).unwrap().oidc.is_none());
        let mut pairs = VALID.to_vec();
        pairs.extend([
            ("OIDC_ISSUER", "https://id.example.org"),
            ("OIDC_CLIENT_ID", "gefuel"),
            ("OIDC_CLIENT_SECRET", "not-a-real-secret"),
            ("OIDC_NAME", "Example ID"),
        ]);
        let config = Config::from_lookup(lookup(&pairs)).unwrap();
        let oidc = config.oidc.as_ref().unwrap();
        assert_eq!(oidc.issuer, "https://id.example.org");
        assert_eq!(oidc.name.as_deref(), Some("Example ID"));
        assert!(!format!("{config:?}").contains("not-a-real-secret"));
    }

    #[test]
    fn single_sign_on_needs_all_three_settings() {
        let mut pairs = VALID.to_vec();
        pairs.push(("OIDC_CLIENT_SECRET", "not-a-real-secret"));
        let error = Config::from_lookup(lookup(&pairs)).unwrap_err();
        let variables: Vec<_> = error.0.iter().map(|p| p.variable).collect();
        assert_eq!(variables, ["OIDC_ISSUER", "OIDC_CLIENT_ID"]);
        assert!(!error.to_string().contains("not-a-real-secret"));

        let mut pairs = VALID.to_vec();
        pairs.push(("OIDC_NAME", "Example ID"));
        let error = Config::from_lookup(lookup(&pairs)).unwrap_err();
        assert_eq!(error.0[0].variable, "OIDC_NAME");

        let mut pairs = VALID.to_vec();
        pairs.push(("OIDC_SIGNUP", "open"));
        let error = Config::from_lookup(lookup(&pairs)).unwrap_err();
        assert_eq!(error.0[0].variable, "OIDC_SIGNUP");
    }

    #[test]
    fn sign_up_through_the_provider_needs_an_invitation_by_default() {
        let mut pairs = VALID.to_vec();
        pairs.extend([
            ("OIDC_ISSUER", "https://id.example.org"),
            ("OIDC_CLIENT_ID", "gefuel"),
            ("OIDC_CLIENT_SECRET", "not-a-real-secret"),
        ]);
        let config = Config::from_lookup(lookup(&pairs)).unwrap();
        assert_eq!(config.oidc.unwrap().signup, OidcSignup::Invited);
        let mut open = pairs.clone();
        open.push(("OIDC_SIGNUP", " Open "));
        let config = Config::from_lookup(lookup(&open)).unwrap();
        assert_eq!(config.oidc.unwrap().signup, OidcSignup::Open);
        let mut wrong = pairs.clone();
        wrong.push(("OIDC_SIGNUP", "everyone"));
        let error = Config::from_lookup(lookup(&wrong)).unwrap_err();
        assert_eq!(error.0[0].variable, "OIDC_SIGNUP");
    }

    #[test]
    fn without_https_no_proxy_is_believed_and_no_single_sign_on_offered() {
        let mut pairs = VALID.to_vec();
        pairs.push(("TRUSTED_PROXIES", "203.0.113.0/24"));
        let config = Config::from_lookup(lookup(&pairs)).unwrap();
        assert_eq!(config.trusted_proxies.len(), 1);
        pairs[0] = ("PUBLIC_URL", "http://192.168.1.20:8080");
        let config = Config::from_lookup(lookup(&pairs)).unwrap();
        assert_eq!(config.trusted_proxies.len(), 0);
        pairs.extend([
            ("OIDC_ISSUER", "https://id.example.org"),
            ("OIDC_CLIENT_ID", "gefuel"),
            ("OIDC_CLIENT_SECRET", "a-made-up-client-secret"), // repo-check: allow
        ]);
        let error = Config::from_lookup(lookup(&pairs)).unwrap_err();
        assert_eq!(error.0.len(), 1);
        assert_eq!(error.0[0].variable, "OIDC_ISSUER");
    }

    #[test]
    fn issuer_rules() {
        let https = Some("https://gefuel.example.org");
        let dev = Some("http://localhost:8080");
        assert!(parse_issuer("https://id.example.org", https).is_ok());
        assert_eq!(
            parse_issuer("https://id.example.org/realms/home/", https),
            Ok("https://id.example.org/realms/home/".to_owned())
        );
        assert!(parse_issuer("http://127.0.0.1:9000", https).is_ok());
        assert!(parse_issuer("http://localhost:9000", https).is_ok());
        assert!(parse_issuer("http://id.example.org", https).is_err());
        assert!(parse_issuer("http://oidc:9090", dev).is_ok());
        assert!(parse_issuer("http://oidc:9090", Some("http://192.168.1.20:8080")).is_err());
        for bad in [
            "id.example.org",
            "https://id.example.org?x=1",
            "https://id.example.org#x",
            "https://user@id.example.org",
            "ftp://id.example.org",
        ] {
            assert!(parse_issuer(bad, https).is_err(), "{bad}");
        }
    }

    #[test]
    fn trusted_proxies_accept_ranges_and_single_addresses() {
        let networks = parse_networks("10.0.0.0/8, 192.168.1.5 ,::1").unwrap(); // repo-check: allow (test fixture)
        assert_eq!(networks.len(), 3);
    }
}
