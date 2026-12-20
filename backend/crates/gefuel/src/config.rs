//! Settings from environment variables, read once at startup.
//!
//! Every problem is collected and reported together, so an operator fixes the
//! whole file in one go instead of one error per restart.

use std::{fmt, net::SocketAddr, path::PathBuf};

use ipnet::IpNet;
use tracing::level_filters::LevelFilter;

use crate::{
    auth::password::{self, Rejected},
    first_run,
    secret::Secret,
};

const DEFAULT_BIND_ADDR: &str = "0.0.0.0:8080";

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
}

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

        let public_url = match get("PUBLIC_URL") {
            None => {
                fail("PUBLIC_URL", "required, e.g. https://gefuel.example.org");
                None
            }
            Some(value) => parse_public_url(value.trim())
                .map_err(|message| fail("PUBLIC_URL", message))
                .ok(),
        };

        let database_url = match get("DATABASE_URL") {
            None => {
                fail(
                    "DATABASE_URL",
                    "required, e.g. postgres://user:password@host:5432/dbname",
                );
                None
            }
            Some(value)
                if value.starts_with("postgres://") || value.starts_with("postgresql://") =>
            {
                Some(Secret::new(value))
            }
            // The value is not echoed: it usually contains a password.
            Some(_) => {
                fail(
                    "DATABASE_URL",
                    "must start with postgres:// or postgresql://",
                );
                None
            }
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

        match (
            public_url,
            database_url,
            bind_addr,
            trusted_proxies,
            log_level,
            log_format,
            static_dir,
            initial_admin_password,
        ) {
            (
                Some(public_url),
                Some(database_url),
                Some(bind_addr),
                Some(trusted_proxies),
                Some(log_level),
                Some(log_format),
                Some(static_dir),
                Some(initial_admin_password),
            ) => Ok(Self {
                public_url,
                database_url,
                bind_addr,
                trusted_proxies,
                log_level,
                log_format,
                static_dir,
                initial_admin_password,
            }),
            _ => Err(ConfigError(problems)),
        }
    }
}

/// `https://host[:port]` only; plain `http://` is accepted for localhost.
/// Returns the origin as browsers serialise it in `Origin`: scheme and host
/// lower-case, no default port (443, 80), no trailing slash.
fn parse_public_url(value: &str) -> Result<String, &'static str> {
    const ORIGIN_ONLY: &str = "must be an origin only: scheme, host and optional port, no path";
    let (scheme, rest) = value
        .split_once("://")
        .ok_or("must start with https:// (http://localhost is allowed for development)")?;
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
        _ => return Err("must be https:// (http:// is allowed only for localhost)"),
    }
    let default_port = if scheme == "https" { ":443" } else { ":80" };
    let authority = authority.strip_suffix(default_port).unwrap_or(authority);
    Ok(format!("{scheme}://{authority}"))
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

    const VALID: [(&str, &str); 2] = [
        ("PUBLIC_URL", "https://gefuel.example.org"),
        ("DATABASE_URL", "postgres://u:p@db:5432/gefuel"),
    ];

    #[test]
    fn defaults_apply() {
        let config = Config::from_lookup(lookup(&VALID)).unwrap();
        assert_eq!(config.public_url, "https://gefuel.example.org");
        assert_eq!(config.bind_addr.port(), 8080);
        assert_eq!(config.trusted_proxies.len(), 0);
        assert_eq!(config.log_level, LevelFilter::INFO);
        assert_eq!(config.log_format, LogFormat::Json);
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
        assert_eq!(variables, ["PUBLIC_URL", "DATABASE_URL"]);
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
    fn trusted_proxies_accept_ranges_and_single_addresses() {
        let networks = parse_networks("10.0.0.0/8, 192.168.1.5 ,::1").unwrap(); // repo-check: allow (test fixture)
        assert_eq!(networks.len(), 3);
    }
}
