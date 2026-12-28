# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## What this is

Gefuel is a self-hosted web app for logging fuel stops (litres, price paid) and showing simple statistics about them
(price per litre over time, how often the vehicle was fuelled, consumption). Mobile-first: adding a fuel stop on a phone
must be quick. The concept and the technical design live in `concept/` (source of truth; keep app and concept in sync both ways):
Rust/Axum API-first backend, SvelteKit static PWA, PostgreSQL, see `concept/architecture.md`.

- `TODO.md` tracks planned work. It is gitignored and stays local, so it may be missing in a fresh clone.

## Keep the repo generic

The repo is public on GitHub (`git@github.com:madotha/gefuel.git`) and meant to be installable on any machine. Commits
use the pseudonym set in the repo's local git config (`user.name`, `user.email`); the global git config may hold a real
name, so check the local one is set in a fresh clone before committing. Never commit real names, personal email
addresses or other personal data.

- Don't commit host-specific facts, setup notes or TODOs about a particular machine or deployment: usernames, home
  paths, hostnames, domains, IPs, ports of a particular install, mounted shares, installed versions, the state of a
  local install. Mention them in chat or put them in the local `TODO.md`.
- Secrets (tokens, passwords, keys, `.env`) and local config or overrides go in files that `.gitignore` covers. When
  adding a new file or directory of that kind, or one not needed to install the app elsewhere (runtime data, caches,
  editor files), add it to `.gitignore` in the same change.
- When code needs a machine-specific value, prefer a gitignored local file plus a committed example
  (e.g. `.env` + `.env.example`) over hard-coding it.

## Branches

- `main` is the only branch on GitHub. Development happens on local branches that are never pushed.
- Finished work goes into `main` with a squash merge (`git merge --squash <branch>`), so only the result becomes
  public, not the local history and its commit messages.
- The `pre-push` hook (`scripts/hooks/pre-push`, installed into `.git/hooks/` by `./dev hooks`) refuses to push any
  branch other than `main`, and a `main` whose tree has not passed `./dev ci` (short or `--full`). A tag must be named vX.Y.Z and
  name a commit that is on GitHub's `main` already.
- `./dev ci` is a short gate. The full check runs on GitHub after the push, and a release needs it green for exactly
  the tagged commit: look at its result. A new browser test file needs its lines in `frontend/tests/areas.txt`.
- Never push without the user's OK: show what would be pushed first (`git log origin/main..main`, `git diff --stat`).
