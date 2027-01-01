# Security and privacy

Requirements from the first line of code.

## Application

- Every endpoint checks who may see which vehicle; deny by default.
- All input is validated; database queries are parameterised.
- No secrets in code or logs.

## Containers

- Read-only filesystem, all capabilities dropped, no-new-privileges, non-root user.

## Without HTTPS

- Allowed only for `localhost` and, when an admin sets it on purpose, at a private IP address (0.13.2). There whoever listens on the network can read passwords and take over a session, and other apps on the same IP
  address get the session cookie and can replace it, because browsers do not tell ports apart. Single sign-on is refused there, and `X-Forwarded-For` is never believed: browsers talk to the app directly, and Docker may show them all with an address that counts
  as a proxy. The guide says so before the setting, the log at every start, and the administration on its pages.

## Cookies and third parties

- Only strictly necessary cookies (the login session).
- Everybody sees in the settings where they are signed in (0.20.0) and can sign out one device or all others. A device signed out from elsewhere deletes the copies of the
  account's data as soon as it hears of it, at its next request; until then, without a connection, they stay on it (see "Privacy"). The name of a device comes from what
  its browser says about itself, so it is a help to recognise it, no proof.
- No analytics or third-party scripts.

## Access keys

- Read only, for the routes on a fixed list, always expiring, stored only as hashes (see [access-keys.md](access-keys.md)).

## Supply chain

- Dependabot alerts on from the start; GitHub Actions pinned; image rebuilt regularly.

## Exports

- The CSV of a vehicle and the JSON backup are plain `GET` endpoints behind the same access checks as the vehicle itself
  (no role: the same `404` as for a vehicle that does not exist). The backup holds only what the user can see, never
  hashes, second factors, sessions, tokens, provider identities or invitation links, and of other users only what the
  app shows anyway (the owner's display name of a shared vehicle).
- Responses are `no-store` attachments with a plain ASCII file name; every export is an audit entry without contents.
- Text in the CSV that starts like a formula is neutralised, because other members of a shared vehicle write it.

## Privacy

- Only the locations of fuel stops are stored (needed for station prices and fuel-stop habits); no other location data.
- The photo of a vehicle (0.23.0) is seen by the people the vehicle is shared with, and by nobody else, admins included. Place, time and camera are removed from the file; what the picture itself shows (a plate, a house, people) nobody
  checks. It is in no log. The browser keeps a copy and asks the server each time before it shows it.
- The page for finding stations (0.11.0, off until an admin switches it on) keeps the exact location in its own memory: not on the device, not on the server, gone when
  it is left. The own server gets the point rounded to two decimals, about 1 km, as the middle of the area it is asked for, and every distance is worked out on the
  device. What was searched or looked at is stored nowhere. The app logs no address of a request; a reverse proxy in front may log the rounded area.
- From that page plain links lead to a map app and to openstreetmap.org. They carry the station's place and nothing about the user, and are followed only on a tap.
- The phone's location is asked for only on a tap, or when the map or the page for finding stations is opened; refused there, the map does not ask again by itself. In the form for a new stop it is compared with the vehicle's stations on
  the phone; it leaves the phone only as the place of a stop that is saved, and is not logged or kept otherwise. On the map the own server is asked for the
  stations around it, without a log and without keeping it.
- On the phone, for use without a connection, the app keeps the account's name, its vehicles, their newest stops, numbers and
  stations, and the last exchange rates (not encrypted, like everything a browser stores). Signing out, a session the
  server has ended, or another account signing in deletes all of it. Only stops that are not synced yet stay, for their
  owner alone; the app says so before signing out. The service worker's cache never holds data of an account.
- The server asks other servers for five things only: reminders by the configured mail server, Telegram and Discord (0.14.0, see below), push messages at the services of Apple, Google, Mozilla and Microsoft (0.13.0, see below), single sign-on at the configured provider, exchange rates at the
  ECB (fixed addresses, no user data in the request, `FX_PROVIDER=none` switches it off), and the map of a country when an
  admin fetches one (the source learns the server's address and the country).
- Searching stations and places asks nobody else. The map's picture is off by default; with maps on the own server nobody else learns
  anything, with OpenStreetMap's live picture its server learns each user's address and the area they look at. The app says so where an
  admin chooses it, and to the users.
- Which area someone looks at on the map is not logged, and the tiles of the own map are not kept in the browser.
- Plans (0.12.0): title, provider, contract number and dates are in no log and no audit entry, only IDs and names of fields. A plan for the owner only answers everybody else
  like one that does not exist.
- Push messages (0.13.0) are off until a person switches them on, per device; an admin can switch them off for all. The push service of the browser's maker sees when a message goes to which device, the address of
  the server and `PUBLIC_URL`, but not the text: it is encrypted for the device. The text says only that something is due unless the person chooses details.
- The address of a device is as good as a key: it is stored encrypted, given out nowhere and in no log. Signing out ends the messages.
- Mail, Telegram and Discord (0.14.0) are off until an admin switches them on, and then until a person sets one up for themselves. Unlike push messages their providers can read the text: it says only that something is due unless the
  person chooses details, and never amounts, providers, contract numbers, plates or names of people. A request holds nothing about anybody else.
- Where a channel leads is stored encrypted, bound to its person, and is in no log and no audit entry. To its owner the app shows the first letter and the domain of a mail address, the first name in the chat (as Telegram tells it) or the name of the webhook. An address nobody confirmed is deleted when its code runs out, after 30 minutes.
- The server writes to an address only when its owner has typed the code from there; the mail with the code can reach a stranger, so it holds nothing personal, and one address gets at most 3 a day, whoever asks. For that a keyed hash of the address is kept for a day. Every reminder by mail can be ended with one click, without signing in.
- Setting up a channel is told in the inbox, by the person's other channels and their push messages; a password reset by an admin or on the server ends all of them. So nobody who got into an account reads along unseen, or after the reset.
- A Telegram chat is told which Gefuel account it is linked to: the user name goes to whoever opened the link with the one-time code.
- The passwords of the mail server and the bot's token live in the environment, never in the database or a log.
- The inbox stores who was told what and when: IDs, dates and a stage, no texts; the vehicle's name only for someone who lost access to it. Provider and contract number are in no
  entry. It goes after 90 days and with the account. The person's time zone is stored for it.
- Entries of the audit log are deleted after a year, invitations 90 days after they were used or revoked, or ran out.
- Deleted vehicles, fuel stops, costs and plans are deleted for good after 30 days.
- Legal pages (privacy policy, imprint) are required as soon as open sign-up exists.
