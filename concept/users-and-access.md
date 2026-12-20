# Users and access

## Users and cars

- A household to start (a few users); later anyone can install it.
- A user can have several cars; one is the default car.
- Cars can be shared between users. Each car has one owner.
- Per-car roles: **owner** (everything, incl. sharing and deleting), **member** (log and edit stops), **read-only** (view).
- **Instance admin** is a separate role: manages users and invitations, not automatically a member of every car.

## Invitations and sign-up

- Access to someone else's car only by explicit invitation; deny by default.
- Sign-up: by invitation or via OIDC at first. Open sign-up comes later, together with the legal pages (privacy policy, imprint).

## Sign-in

- Password login always works, with no identity provider needed.
- Optional TOTP as second factor.
- Optional OIDC (e.g. Pocket ID), so it stays optional for others installing it.
- With OIDC on, one local admin keeps a password login as break-glass, in case the identity provider is down.
- The identity provider only proves who someone is; authorization (who sees which car) stays in the app.
- The instance is reachable from the internet, hence strong authentication.

## First-run setup wizard

- Default user `admin`; initial password from the environment, or if unset generated and printed once to the container log.
- The wizard forces a new password, then guides through the basic instance setup.
- Documented in the wiki.
