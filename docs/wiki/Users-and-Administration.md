# Users and administration

## First start

On the first start Gefuel creates the admin account `admin`. Its password is `INITIAL_ADMIN_PASSWORD` from `.env`, or, if that is empty, a
generated one in the log:

```
docker compose logs app | grep "GEFUEL FIRST RUN"
```

Until it is used, every start replaces a generated password with a new one: the last such line counts.

Sign in with it, choose a new password (and another username, if you like) and finish the setup: name, language and currency of the
instance, two-factor sign-in (recommended), single sign-on if configured, and your first vehicle. The last three can be skipped.

## Invite people

There is no open registration. Under "More", "Administration", "Access" an admin creates an invitation: a link that works once within 7 days. Gefuel
sends no email; pass the link on yourself. "May invite new people" can be set to "Everyone"; the others then find "Invitations" in their
settings. With single sign-on there is also a way [without invitations](Single-Sign-On.md#who-gets-an-account).

An invitation gives an account, not access to a vehicle. Vehicles are shared by their owners, see the
[user guide](User-Guide.md#share-a-vehicle).

## What admins can do

Under "More", "Administration":

- see all accounts with their role, ways to sign in and last activity, but not their vehicles or fuel stops
- disable and enable accounts, give and take admin rights
- reset another user's password (a one-time password is shown once) or two-factor sign-in
- change the name, the default language and the default currency of the instance; existing vehicles keep their currency
- switch the two ways to share a vehicle on or off: by link (on at first) and from the list of all users (off at first, because every user
  then sees the names of all others)
- switch costs other than fuel on or off: off, nobody can log new ones; those that are there stay visible and count
- switch the page for finding fuel stations on (off at first). People's devices then ask for the location; your server gets it rounded to about 1 km and
  neither logs nor stores it
- switch push messages off or on (on at first; everybody switches them on for their own devices). The server sends them encrypted through the services of Apple, Google, Mozilla and Microsoft
- allow reminders by mail, Telegram and Discord, each with a switch of its own (all off at first). Mail and Telegram also need [settings on the server](Settings.md); a password reset ends these channels of that person
- switch the page with links to fuel prices on or off
- choose the [picture of the map](Map.md) of fuel stations and download maps of countries
- with single sign-on: limit the [password form](Single-Sign-On.md#password-form-for-admins-only) to admins

An admin cannot reset the password or two-factor sign-in of another admin; take away the admin rights first, or use the host. One active
admin always remains.

## Locked out

Whoever controls the host can always get back in:

```
docker compose exec app /app/gefuel admin reset-password <user>
docker compose exec app /app/gefuel admin reset-totp <user>
docker compose exec app /app/gefuel admin enable-password-login
```

- `reset-password` shows a new password that must be changed at the next sign-in, signs the user out everywhere, revokes
  their open invitations, removes their link to single sign-on (they can connect it again in the settings) and ends pauses after failed
  attempts. While password sign-in is limited to admins, the link of anyone else stays.
- `reset-totp` removes two-factor sign-in with its recovery codes, signs the user out everywhere and revokes their open invitations.
- `enable-password-login` opens the password form to everyone again, if it was limited to admins.

After several wrong passwords Gefuel pauses sign-ins for a while, at first for a minute. Waiting is enough then.
