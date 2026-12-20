//! Log output: JSON lines (default) or readable text, to stdout.
//!
//! Secrets stay out of logs by construction: `Secret` has no `Display`, and
//! request logging records the route template, never bodies, query strings,
//! cookies or `Authorization`.

use crate::config::{Config, LogFormat};

pub fn init(config: &Config) {
    let builder = tracing_subscriber::fmt()
        .with_max_level(config.log_level)
        .with_target(false)
        .with_writer(std::io::stdout);
    match config.log_format {
        LogFormat::Json => builder.json().init(),
        LogFormat::Text => builder.with_ansi(false).init(),
    }
}
