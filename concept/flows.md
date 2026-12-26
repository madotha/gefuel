# Core flows

## Log a fuel stop (at the pump)

- Open Gefuel from the home screen: dashboard with key stats and an add button in the bottom middle.
- Tap add: quick-fill form. The first field is ready for typing where the browser allows it; date and time are
  prefilled. The vehicle stands at the top and can be changed; what is typed moves along.
- Type litres and the price paid; price per litre is calculated (or type price per litre instead).
- Type the odometer reading (required). The last reading and the distance since then are shown.
- "Full tank" is on by default; switch off for a partial fill.
- Coupon off by default; when on, the coupon value per litre is shown and the amount paid is typed after the discount, as on the receipt (0.7.0; with a price per litre it is calculated and displayed before saving).
- The station ("Fuel station") is not folded away: the stations used before stand below it as soon as the field is
  reached, the most visited first, so a frequent one is two taps (the field, the station). Typing narrows the list; one
  tap takes over the name and the place saved with it. On a shared vehicle everyone sees the same stations, because
  they come from all the stops of the vehicle.
- "Nearby" (from 0.4.0) stands first in that list: one tap asks for the location, once, and the vehicle's own stations come
  sorted by distance. For a new station the name is typed and the place is saved with the stop, so the station is known
  the next time.
- Everything else is optional and folded away as "More details".
- Another currency than the vehicle's: the exchange rate may stay empty. The form says which ECB rate of which day will be
  used and what was paid in the vehicle's currency; a typed rate always counts instead. Without a rate (none published,
  the ECB cannot be reached, switched off) the form says why and asks for one.
- Something unusual (more than the tank holds, a price far from the last one, a large jump of the odometer, an unlikely
  consumption, at least 1 unit of the currency more paid than the effective price) is said in the form; saving asks once and never refuses because of it.
- Save: the dashboard with the new stop, and a short message with the consumption since the last full tank, or why there
  is none yet.
- Target: as fast as possible, taps are counted and minimised: at most 4 besides typing (add, two times "next", save);
  a station from the list takes two more.
- No connection, or no answer within 10 seconds: the stop is saved on the device and synced later (see "Offline"); it is
  never saved twice. A form left with the back gesture is there again next time, with a note and
  "Discard"; "Cancel" asks before it discards. Signing out removes it.

## Edit or delete a stop

- The dashboard shows the last stop; a history lists all stops by month, the newest first. The month's header has the
  number of stops and the amount paid in the vehicle's currency; a row has the amount paid in the stop's currency, the
  date, litres, the paid price per litre and the consumption, or why there is none (partial fill, first full tank,
  unknown odometer, a missing stop).
- Tap a stop to read its details: everything that is set, what was calculated is marked. "Edit" and "Delete" are there
  for those who may.
- Editing shows every field, also the date, "odometer unknown" and "missed previous stop". The station can be picked
  from the list as when logging; "Use my location" adds the station's coordinates; the app asks for the location only
  on that tap. Leaving with unsaved changes asks first.
- The exchange rate stays as saved, also when the date changes; then a button offers the rate of the new date. Emptying a
  typed rate takes the ECB rate instead.
- Deleting asks nothing: the history opens with a message that offers "Undo" for 10 seconds. If the stop no longer fits
  between its neighbours, the message says so and names them; the stop stays deleted.
- One exception: if the consumption would look too low without the stop, the app asks whether it was a real one. Yes: it
  is deleted, and the next stop is marked "a stop before this one is missing", so the stretch is left out. No
  (entered twice): it is just deleted. "Undo" brings back the stop and takes the mark away again.
- Members edit and delete every stop of a shared vehicle, not only their own.

## Vehicles

- The active vehicle is shown in the top bar; tap it to switch or open the vehicle overview.
- From there: add, edit, delete a vehicle and set the default vehicle.
- "The tank was full at purchase" (0.9.0, with the odometer at purchase): then the first full tank already has a consumption.
- Required: name, fuel type; the currency is prefilled. Everything else optional (see [data-model.md](data-model.md)).

## Share a vehicle

- The other person needs an account; if they have none, they are invited to the instance first.
- Everything is on the vehicle's page under "Shared with": everyone with access, with name and role, the owner first.
- From the list (if the instance allows it): the owner searches the person by name, picks one, the role ("member" unless
  changed), and the vehicle is in that person's list at once. One person at a time.
- By link (if the instance allows it): the owner makes a link for a member or a read-only member and sends it (valid 7
  days, works once), or shows its QR code. It is shown only once; open links can be revoked. Whoever opens it sees the
  vehicle's name, the inviter and the role, signs in if needed, and accepts with one tap. Without an account the page says
  whom to ask for an invitation first.
- The owner taps a person to change the role, remove them (asks once) or hand the vehicle over (asks once more) and then
  stays as a member; members can leave (asks once).
- Sharing and handing over ask for the password (or the provider) again if the last sign-in was a while ago. What was
  chosen is still there afterwards.
- Someone who loses access while the app is open gets a message that names the vehicle.

## Import from a spreadsheet

- "Import", choose the file, say which sheet belongs to which vehicle, look at the columns, settle doubtful rows, compare the sums, import. A file without doubts
  needs no more than that; see [ux.md](ux.md) ("Import").
- The whole import can be undone later, from the result or from "Earlier imports".

## Costs and statistics

- Key stats about fuel on the dashboard, everything paid on the page "Costs" (see [statistics.md](statistics.md)).

## Log another cost (0.10.0)

- Tap add, then "Costs" above the form. Amount, a tap on the kind, save. Title, date (today) and odometer are in view, the rest is folded away:
  provider, currency with its rate, the period paid for, warranty (for a part or tyres), tags, note.
- Without an amount the form says that the entry then counts in no total, and asks once.
- Saved: a short message, and the page it was opened from. The kind used last stands first the next time.
- No connection: a cost cannot be saved. The form says so and keeps what was typed on the device, with the ID, so saving again never makes
  a second one.

## Find a fuel station (0.11.0)

- "Find fuel stations" on the dashboard or in "More". The list is there at once: the vehicle's own ones nearby with the last price, then all by distance.
- For another place, search it: the same list around that place.
- Tap a station, then "Open route" for the map app, or, standing there, "Log a fuel stop here".

## Missed stop

- Add the stop and edit date and time.
- If the odometer is no longer known, it can be marked unknown: the litres still count towards consumption, the stop is just not a measuring point.
- "Missed previous stop" is for a fuel-up that was never logged: then a new consumption calculation starts.

## Offline

- The app opens without a network as the person who used it last, with the numbers and stops of the last time. A stop can be
  entered as always, for every vehicle one may log stops for; the last odometer reading, the stations and "Nearby" work.
- After saving, the message says that the stop is on this device and is synced later.
- It shows as "not synced yet" (icon in history and detail view, a count on the dashboard) and is synced by itself at the
  next online session in the app, or with "Sync now".
- A stop the server refuses stays, marked "please check": the dashboard lists it with the reason (the odometer does not fit, no
  exchange rate, the vehicle is gone or may only be viewed). The user corrects it, also to another vehicle, or discards it,
  which asks first.
- Changing or deleting stops needs a connection; a waiting stop can be changed once it is synced.
- Signed out by the server meanwhile: the stops wait until the same person has signed in again on this device. Signing out
  oneself with waiting stops warns first; they stay on the device, and no other account sees them.
- A device that cannot store anything (private window, no space) says so instead of calling the stop saved.
