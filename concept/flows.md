# Core flows

## Log a fuel stop (at the pump)

- Open Gefuel from the home screen: dashboard with key stats and an add button in the bottom middle.
- Tap add: quick-fill form. Date and time are pre-filled.
- Type litres and total price; price per litre is calculated (or type price per litre instead).
- Type the odometer reading (required).
- "Full tank" is on by default; switch off for a partial fill.
- Coupon off by default; when on, the coupon value per litre is shown and the calculated amount paid is displayed before saving.
- Save: short confirmation with the consumption since the last full tank.
- Target: as fast as possible, taps are counted and minimised.

## Edit or delete a stop

- The dashboard shows the last stop; a history lists all stops as tiles.
- Tap a tile to open, edit or delete it; a delete can be undone.
- Members edit and delete every stop of a shared vehicle, not only their own.

## Vehicles

- The active vehicle is shown in the top bar; tap it to switch or open the vehicle overview.
- From there: add, edit, delete a vehicle and set the default vehicle.
- Required: name, fuel type; the currency is prefilled. Everything else optional (see [data-model.md](data-model.md)).

## Statistics

- Key stats on the dashboard; advanced stats in a separate tab (see [statistics.md](statistics.md)).

## Missed stop

- Add the stop and edit date and time.
- If the odometer is no longer known, it can be marked unknown: the litres still count towards consumption, the stop is just not a measuring point.
- "Missed previous stop" is for a fuel-up that was never logged: then a new consumption calculation starts.

## Offline

- Without network a stop can still be entered.
- It shows as "not synced yet" (icon in history and detail view) and is synced at the next online session in the app.
