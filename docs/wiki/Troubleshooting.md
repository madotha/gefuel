# Troubleshooting

Look at the log first:

```
docker compose ps
docker compose logs --tail 50 app
```

## The app does not start

| In the log | What to do |
|---|---|
| `invalid configuration` and a list | Fix the settings it names in `.env`, see [Settings](Settings.md) |
| `PUBLIC_URL: must be https://` | `http://` works only for `localhost` and private IP addresses, not for names. Put a proxy with HTTPS in front |
| `SECRET_KEY: ... restore it from a backup` | The file `secrets/secret_key` is damaged. Restore it. If there is no copy, delete it to get a new key: all two-factor codes then stop working and need a reset |
| `OIDC_...` settings missing | Set issuer, client ID and client secret together, or none of them |

PostgreSQL says `data directory has wrong ownership`: this happens on Docker Desktop with a folder shared from the host. On a new install
set `POSTGRES_PATH=postgres-data` to use a named volume.

`init: secrets/db_password is empty`: restore the file from a backup, or delete it on a new install.

Docker says `Pool overlaps with other one on this address space`: another network uses the same range. Choose another
`GEFUEL_SUBNET` or `GEFUEL_INTERNAL_SUBNET`.

## The page does not open

- **At the server's IP address or name:** without settings Gefuel answers only on the server itself, at `http://localhost:8080`. Set `PUBLIC_URL`
  and `GEFUEL_BIND`, see [Try it at an IP address](Installation.md#try-it-at-an-ip-address-without-https), and run `docker compose up -d` again.
- **Through the reverse proxy:** `docker compose ps` must show `app` as healthy, and the proxy must reach the address in `GEFUEL_BIND` with
  the port in `GEFUEL_PORT`. See [Reverse proxy](Installation.md#reverse-proxy).
- **"port is already allocated":** another program uses the port. Choose another `GEFUEL_PORT`, and change `PUBLIC_URL` with it.

## The page opens, but signing in does not work

"Gefuel is not set up for this address" (before 0.13.2: "Something went wrong"): the address in the browser must be exactly `PUBLIC_URL`, and without that setting `http://localhost:8080`. To open it by IP address at home, see
[Try it at an IP address](Installation.md#try-it-at-an-ip-address-without-https). Opened under another name, port or
IP address, or over `http://` instead of `https://`, the app refuses the sign-in or the browser drops the session.

No password found in the log? The line is there only until the first sign-in, and only without `INITIAL_ADMIN_PASSWORD`. Restart
the app after a minute to get a new one, or see [Locked out](Users-and-Administration.md#locked-out).

## The code from the authenticator app is refused

The codes depend on the time. Compare the clocks of the phone and of the server (`date -u`): more than half a minute apart is too much. Let both set
their time automatically. Until then a recovery code works.

## "Too many attempts", although nobody tried

The app cannot tell people apart because it sees only the proxy's address. The proxy must send `X-Forwarded-For`, and `TRUSTED_PROXIES` must
hold the address the proxy comes from. See [Reverse proxy](Installation.md#reverse-proxy).

## Push messages do not arrive

Send a test message in the settings.

- **"The server cannot reach the push service":** the app's container needs a way out to `web.push.apple.com`, `fcm.googleapis.com`, `updates.push.services.mozilla.com` or `*.notify.windows.com` (port 443).
- **"Sent", but nothing shows:** look at the device's own settings for notifications, and whether a focus or "do not disturb" is on.
- **"The push service did not accept the message":** the log names the service and the status. Services refuse messages of an instance whose clock is wrong.
- After `SECRET_KEY` was changed, everybody switches push messages on again.

## Reminders by mail, Telegram or Discord do not arrive

Send a test message in the settings. The container needs a way out to your mail server, to `api.telegram.org` or to `discord.com` (port 443).

- **It is not in the settings at all:** an admin has to switch it on under "Features", and mail and Telegram need their [settings](Settings.md).
- **No code by mail:** look in the spam folder. The log has a line `a mail was not sent` with the step and the status of the mail server.
- **Telegram waits for ever:** another program must not use the same bot. Set it up again; a link is valid for 10 minutes.
- **"Paused":** messages were refused several times. A test message that arrives switches it on again.

## Single sign-on fails

- The provider reports a wrong redirect URL: it must be `PUBLIC_URL` + `/api/v1/auth/oidc/callback`, character by character.
- "The sign-in service cannot be reached": the app's container must reach the issuer's address. The log has a line with
  `single sign-on: discovery failed` and the reason. Also compare `OIDC_ISSUER` with `issuer` in the provider's
  `/.well-known/openid-configuration`: they must be the same, including a slash at the end.
- "This account ... is not connected to a Gefuel account": connect it in the settings first, or use an invitation.
- The provider is down: admins sign in with their password. See [Password form for admins only](Single-Sign-On.md#password-form-for-admins-only).

## A setting has no effect

- Run `docker compose up -d` after changing `.env`; a restart alone does not read it.
- `compose.yaml` may be older than the setting: [update it too](Updates.md#update-composeyaml-too).

## On the phone

- **The app does not install or work offline**: this needs HTTPS.
- **No location for "Nearby"**: allow it for the browser in the phone's settings. This needs HTTPS too.
- **A fuel stop says "Please check"**: the server refused it. Tap it on the overview: it says why, and you can correct or discard it.
- **Still the old version**: open the app and tap "Reload" in the message "New version available".

## No exchange rate

The container must reach `https://www.ecb.europa.eu`. Until it does, type the rate. See [Exchange rates](Exchange-Rates.md).

## Report a problem

[On GitHub](https://github.com/madotha/gefuel/issues), with the version ("More", "About Gefuel") and the matching lines of the log. The line `GEFUEL
FIRST RUN` holds a password: leave it out, and remove your own addresses.
