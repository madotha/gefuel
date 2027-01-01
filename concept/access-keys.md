# Access keys and the dashboard widget (0.25.0)

The design of keys, their routes and the widget in one place; [architecture.md](architecture.md) section 6 points here.

## What it is for

- Another program of the same person may read from Gefuel without knowing their password: a dashboard shows the last
  fuel stop, a home automation reads the consumption, a script fetches the fuel stops.
- Not for visitors: a key belongs to an account and sees at most what that account sees. No public page or address.
- Only reading. Logging a fuel stop from outside (e.g. a phone's automation) would be a later step with its own decision.

## Two kinds of key

| Kind | May read | For |
|---|---|---|
| **Dashboard** (preselected) | Only the address of the widget: a few numbers of one vehicle. No places, plates, notes or names of people | Homepage and the like, where the key lies in a settings file |
| **Read everything** | Vehicles, fuel stops, costs, plans, stations and statistics of one vehicle or of all one can see | Scripts, home automation |

- "Read everything" leaves out: the account, devices, other keys, invitations, members, the inbox, the full backup, the
  administration (also for admins) and everything that changes something.
- Contracts and dates only the owner sees are included only in the owner's own key.
- CSV files of a vehicle are included; photos and the map are not.
- A key for one vehicle sees nothing of the others, not even that they exist (`404`).

## Making one

Settings, "Sign-in and security", below "Your devices": **"Access for other programs"**.

1. "New key": a name ("Dashboard"), the kind, the vehicle, how long it is valid (90 days, **1 year**).
2. Needs a recent sign-in (step-up), like a change of the second factor. Revoking does not.
3. The key is shown once, with "Copy". For a dashboard key, a finished snippet for Homepage stands below it, with the
   key as a placeholder to keep in an environment variable.
4. The list shows name, kind, vehicle, valid until and last used. "Revoke" counts at once, after a question.

- 14 days before a key expires, and when it has, the inbox says so. *Why: otherwise a dashboard just goes blank.*
  "Renew" makes it valid for the same time again without a new key; it needs a recent sign-in too.

## The widget's address

`GET /api/v1/widget` with `Authorization: Bearer <key>`. One flat answer, so a dashboard can name the fields directly:

| Field | Example |
|---|---|
| `vehicle` | `"Family car"` |
| `last_stop_date`, `days_since_last_stop` | `"2026-12-28"`, `4` |
| `last_litres`, `last_paid`, `last_currency`, `last_price_per_l` | `41.20`, `70.45`, `"CHF"`, `1.710` |
| `consumption_l_per_100km` (12 months) | `6.4` |
| `fuel_30_days`, `currency` | `142.30`, `"CHF"` |
| `next_due_title`, `next_due_date`, `next_due_in_days` | only if switched on for the key, `null` otherwise. Never what only the owner sees; an archived vehicle has none |

- The same calculations as the overview; the widget has none of its own. What cannot be known is `null`, never 0.
- "Today" comes from the person's time zone (already stored for reminders), else from the last stop's offset. *Why: a
  dashboard cannot send the date.*
- A dashboard key is always for one vehicle; two vehicles are two keys.
- Homepage needs nothing installed: its "Custom API" widget reads such fields. The snippet shows four (days, litres,
  amount, consumption) and asks every 15 minutes instead of Homepage's default of 10 seconds.
- Tried with Homepage 2.11: its server asks, so the key does not reach the browser. The unit stands in the label, because a
  suffix also follows an unknown number ("null l"); `format: float` gives the decimal comma of the dashboard's language.

## Security

- `gfl_<prefix>_<secret>`, 32 random bytes; stored only as SHA-256. Never in an address, a log or an export.
- **Closed by default.** A key reaches only routes on an explicit list, and only with `GET`. A test goes through all routes of
  the API, so a new one is closed to keys until someone adds it on purpose.
- Every request checks the account and its access anew: a disabled account, a vehicle no longer shared or an expired key ends
  access at once. A key waits while its account must change its password.
- Only `Bearer gfl_…` counts as a key: a proxy in front may add an `Authorization` of its own.
- A request with both a cookie and a key is refused. No CORS headers, so a web page elsewhere cannot use a key.
- 60 requests a minute per key; wrong keys count against the network's limit. At most 20 keys per person, those that are over
  included; these go 90 days after their end.
- Audit: made, renewed, revoked, with the kind, never the name or the key. "Last used" is written at most every 5 minutes.
- Changing the password asks whether the keys should end too, preselected "yes". A password reset by an admin ends them.
- Over plain `http://` the key can be read on the way; the page says so where the instance runs like that.

## The admin's switch

Administration, "Access": "Access for other programs", with the number of keys in use (not whose). Off: no new keys, and the
existing ones rest until it is on again.

## Decisions (2027-01-01)

1. Both kinds of key come in 0.25.0.
2. The admin's switch is on for new and existing instances: a key shows nobody more than they see already.
3. A key is valid for at most 1 year, with a reminder; renewing keeps the same key.
4. The next due date is in the widget only when it is switched on for that key: others may see a dashboard.
