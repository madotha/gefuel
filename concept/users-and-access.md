# Users and access

## Users and vehicles

- A household to start (a few users); later anyone can install it.
- A user can have several vehicles, or none (an invited user may wait for a shared vehicle); the default vehicle is any
  vehicle the user can see, owned or shared. A user who sees exactly one vehicle has it as default; when the default
  vehicle is deleted, archived, left or no longer shared, the only remaining vehicle takes its place, else none is chosen.
- Vehicles can be shared between users. Each vehicle has one owner.
- Per-vehicle roles: **owner** (everything, incl. sharing and deleting), **member** (log and edit stops and costs), **read-only** (view).
- The owner changes roles, removes members and can hand the vehicle to a member; the old owner then stays as
  a member until the new one changes that. Members can leave; the owner only after handing the vehicle over. Everyone
  with access sees who else has it (names and roles).
- The owner can archive a vehicle that was sold or scrapped, and take it back into use at any time (0.15.0). In the archive everyone who saw it still sees all
  of it, also the sale price, and nobody changes anything: corrections need it back in use. Nobody gets access or more rights; members can leave, the owner can remove them, give them a lower role, or delete the vehicle.
  Only a fuel stop typed before that still arrives from a phone that was offline. The members are told in their inbox, and nobody gets reminders of it meanwhile. Taken back
  at once, nobody notices anything.
- Costs (0.10.0) follow the roles of the fuel stops and are hidden from nobody who sees the vehicle: the totals are the same for everyone.
- An instance admin can switch costs off for the instance: no new ones then, and the app does not offer them; those that are there stay, count
  and can be changed. Each user can hide them for themselves, which changes only what the app offers.
- Plans (0.12.0) follow the same roles. The owner can keep a plan to themselves: nobody else learns that it exists, also not from a cost that completed it.
  Contracts of the owner are like that unless the owner shares them. The payments themselves are ordinary costs that everyone sees.
- Reminders are personal: on for the owner, off for everybody else until they switch them on, per vehicle. Everyone may put a plan off for themselves.
- Push messages are switched on per person and device (0.13.0). An admin can switch them off for the instance; nobody sees another person's devices.
- Mail, Telegram and Discord (0.14.0): each person sets up their own, where an admin has switched the kind on. Nobody sees another person's, no admin either.
- Each person has an inbox that nobody else reads, no admin either. It tells what the person may see at that moment. Someone who loses access keeps one entry with the vehicle's name.
- With costs switched off there are no new plans, no payments by the app and no reminders; what is there stays.
- **Instance admin** is a separate role: manages users and invitations, not automatically a member of every vehicle.

## Invitations and sign-up

- Access to someone else's vehicle only when its owner shares it; deny by default.
- Sign-up: by invitation or via OIDC at first. Open sign-up comes later, together with the legal pages (privacy policy, imprint).
- An invitation is a single-use link with a one-time token (valid 7 days), shared by the inviter; no email. Admins
  invite, or every user if the instance allows it. Open invitations end for good when their creator is disabled,
  gets a password or TOTP reset by an admin, or loses the admin role while only admins may invite
  (then only invitations to the instance).
- An account always comes first: a new person is invited to the instance, then gets the vehicle. Nothing that shares a
  vehicle creates an account.
- The owner shares a vehicle in one of two ways, for a member or a read-only member. An admin switches each on or off for
  the instance, so it suits a private household as well as a public host:
  - **From the list** (off by default): search the people with an account by name and add one; they have access at once.
    The list shows names only (the username just where two have the same name).
  - **By link** (on by default): send a link; whoever opens it sees the vehicle's name, the inviter and the role, nothing
    else, and accepts signed in. A link never changes the role of someone who has access already. Open links end for
    good when the vehicle is deleted or gets another owner, or an admin switches links off.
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
