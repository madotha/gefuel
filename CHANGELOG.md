# Changelog

All notable changes to Gefuel are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the project uses
[Semantic Versioning](https://semver.org/).

The version in `backend/Cargo.toml`, `frontend/package.json` and the top section of this file must agree
(`scripts/repo-check.sh` checks it). While a release is in preparation the version ends in `-dev` and the top
section is `[Unreleased]`; a release replaces `-dev` and renames that section to `[X.Y.Z] - date`.

## [Unreleased]

### Added

- Milestone M0 (project skeleton), so far: repository setup, development stack in Docker (`./dev`),
  Rust backend skeleton with PostgreSQL (configuration, logging, health endpoint, migrations, security headers,
  static serving of the web app), SvelteKit frontend skeleton with German and English messages, pricing
  calculations in Rust and TypeScript sharing one set of test vectors, and the quality gate (`./dev check`,
  `./dev test`, `./dev ci`, repo checks, dependency audit, pre-push hook).
