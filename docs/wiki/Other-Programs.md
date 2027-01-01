# Access for other programs

Another program can read from Gefuel with a key instead of your password: a dashboard, a home automation, a script. A key only reads. It sees what you see, never more, and it never reaches your account or the administration.

## Making a key

Settings, "Access for other programs", "New key". You need to have signed in recently, or type your password again.

| May read | What | For |
|---|---|---|
| Dashboard | A few numbers of one vehicle: last fuel stop, consumption, fuel of the last 30 days. No places, plates or notes | Dashboards such as Homepage |
| Everything | One vehicle or all you can see: fuel stops, costs, dates and contracts, stations, statistics | Scripts, home automation |

- The key is shown once. Copy it then; Gefuel keeps only a fingerprint of it.
- It is valid for 90 days or 1 year. 14 days before its end, and when it has ended, your notifications say so. "Renew" makes the same key valid again, so nothing has to be changed in the other program.
- "Revoke" ends it at once. A new password ends all keys unless you switch that off in the form; a password reset by an admin always does.
- An admin can switch this off for the whole instance. The keys then rest until it is on again.

## Homepage

For a dashboard key, Gefuel shows an entry for the `services.yaml` of [Homepage](https://gethomepage.dev). Paste it there, and give Homepage the key as the environment variable `HOMEPAGE_VAR_GEFUEL_KEY`. Homepage's server must be able to reach the address in `url`; in the same Docker network that can be `http://app:8080/api/v1/widget`.

## The address for dashboards

```sh
curl -H "Authorization: Bearer $GEFUEL_KEY" https://gefuel.example.org/api/v1/widget
```

```json
{
  "vehicle": "Family car",
  "last_stop_date": "2026-12-28",
  "days_since_last_stop": 4,
  "last_litres": 41.2,
  "last_paid": 70.45,
  "last_price_per_l": 1.71,
  "last_currency": "CHF",
  "consumption_l_per_100km": 6.4,
  "fuel_30_days": 142.3,
  "currency": "CHF",
  "next_due_title": null,
  "next_due_date": null,
  "next_due_in_days": null
}
```

What Gefuel cannot know is `null`. The last three are filled only when "Show what is due next" was on when the key was made; what only the owner sees is never in them.

## Everything

With a key that reads everything, start with the vehicles; their `id` is part of the other addresses:

```sh
curl -H "Authorization: Bearer $GEFUEL_KEY" https://gefuel.example.org/api/v1/vehicles
curl -H "Authorization: Bearer $GEFUEL_KEY" https://gefuel.example.org/api/v1/vehicles/$ID/fuel-stops
curl -H "Authorization: Bearer $GEFUEL_KEY" "https://gefuel.example.org/api/v1/vehicles/$ID/summary?today=2027-01-01"
curl -H "Authorization: Bearer $GEFUEL_KEY" -o stops.csv https://gefuel.example.org/api/v1/vehicles/$ID/export.csv
```

All addresses and their fields are described in `/api/v1/openapi.json` of your instance. A key may ask for `/vehicles`, and for one vehicle its fuel stops, costs, history, plans, plates, stations, summary, years, statistics and both CSV files. Everything else answers `403`.

- 60 requests a minute for each key; more answer `429`.
- `401` means the key is wrong, has ended, was revoked or rests.
- The addresses can still change between releases before 1.0; the [changelog](https://github.com/madotha/gefuel/blob/main/CHANGELOG.md) says so.
