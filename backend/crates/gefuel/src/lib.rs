//! Gefuel server library. The binary in `main.rs` only parses the command line.

pub mod access;
pub mod admin_cli;
pub mod api;
pub mod auth;
pub mod client_ip;
pub mod config;
pub mod csrf;
pub mod currency;
pub mod db;
pub mod ecb;
pub mod error;
pub mod export;
pub mod first_run;
pub mod form_fields;
pub mod healthcheck;
pub mod jobs;
pub mod logging;
pub mod rates;
pub mod secret;
pub mod secrets_dir;
pub mod security;
pub mod static_app;
pub mod stations;
pub mod text;
pub mod version;
pub mod web;
