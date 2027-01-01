//! The tests of the server, in one program: they share the processor from the first to the last test, and are compiled and linked once.
//! One part: `./dev cargo test -p gefuel --test server push::`. A new file needs its line here.
//!
//! Only what changes the whole process has a program of its own beside this one (`invitation_logs`: the global log subscriber).

#[path = "../common/mod.rs"]
mod common;

mod access;
mod access_keys;
mod admin_cli;
mod admin_users;
mod archive;
mod auth;
mod channels;
mod config_exit;
mod costs;
mod database;
mod exchange_rates;
mod export;
mod first_run;
mod first_run_log;
mod fuel_stops;
mod health;
mod history;
mod imports;
mod invitations;
mod limits;
mod map;
mod map_stations;
mod oidc;
mod photos;
mod plans;
mod price_links;
mod purge;
mod push;
mod reminders;
mod sharing;
mod static_app;
mod station_finder;
mod stations;
mod stats;
mod summary;
mod tiles;
mod totp;
mod vehicle_board;
mod vehicles;
