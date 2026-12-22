# Users and access

## Users and vehicles

- A household to start (a few users); later anyone can install it.
- A user can have several vehicles, or none (an invited user may wait for a shared vehicle); the default vehicle is any
  vehicle the user can see, owned or shared. A user who sees exactly one vehicle has it as default; when the default
  vehicle is deleted, left or no longer shared, the only remaining vehicle takes its place, else none is chosen.
- Vehicles can be shared between users. Each vehicle has one owner.
- Per-vehicle roles: **owner** (everything, incl. sharing and deleting), **member** (log and edit stops), **read-only** (view).
- **Instance admin** is a separate role: manages users and invitations, not automatically a member of every vehicle.

## Invitations and sign-up

- Access to someone else's vehicle only by explicit invitation; deny by default.
- Sign-up: by invitation or via OIDC at first. Open sign-up comes later, together with the legal pages (privacy policy, imprint).
- An invitation is a single-use link with a one-time token (valid 7 days), shared by the inviter; no email. Admins
  invite, or every user if the instance allows it. Open invitations end for good when their creator is disabled,
  gets a password or TOTP reset by an admin, or loses the admin role while only admins may invite.
- New usernames: a few official-sounding names (`admin`, `root`, `support`, `gefuel`, …) are reserved. Display
  names and notes may not contain control or invisible format characters (bidi overrides, zero-width characters).

## Managing users

- Admins see every account with its role, sign-in methods and last activity (never anyone's vehicles), and can disable
  and enable it, grant and remove admin rights, and reset another user's password (one-time password) or TOTP.
- Not for other admins: an admin's password or TOTP is never reset by another admin (remove the role first; the
  host command line stays the way back). An account that signs in only through OIDC gets no password this way.
- There is always at least one enabled admin.

## Sign-in

- Password login always works, with no identity provider needed.
- Optional TOTP as second factor.
- Optional OIDC (e.g. Pocket ID), so it stays optional for others installing it.
- With OIDC on, one local admin keeps a password login as break-glass, in case the identity provider is down.
- The identity provider only proves who someone is; authorization (who sees which vehicle) stays in the app.
- The instance is reachable from the internet, hence strong authentication.

## First-run setup wizard

- Default user `admin`; initial password from the environment, or if unset generated and printed once to the container log.
- The wizard forces a new password, then guides through the basic instance setup and
  offers to add the first vehicle (can be skipped). Invited users never see the wizard.
- Documented in the wiki.
