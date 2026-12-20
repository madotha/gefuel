//! Gefuel server library. The binary in `main.rs` only parses the command line.

pub mod access;
pub mod api;
pub mod auth;
pub mod client_ip;
pub mod config;
pub mod csrf;
pub mod db;
pub mod error;
pub mod healthcheck;
pub mod logging;
pub mod secret;
pub mod security;
pub mod static_app;
pub mod web;
