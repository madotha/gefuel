# Core flows

## Log a fuel stop (at the pump)

- Open Gefuel from the home screen: dashboard with key stats and an add button in the bottom middle.
- Tap add: quick-fill form. The first field is ready for typing where the browser allows it; date and time are
  prefilled. The vehicle stands at the top and can be changed; what is typed moves along.
- Type litres and total price; price per litre is calculated (or type price per litre instead).
- Type the odometer reading (required). The last reading and the distance since then are shown.
- "Full tank" is on by default; switch off for a partial fill.
- Coupon off by default; when on, the coupon value per litre is shown and the calculated amount paid is displayed before saving.
- The station ("Fuel station") is not folded away: the stations used before stand below it as soon as the field is
  reached, the most visited first, so a frequent one is two taps (the field, the station). Typing narrows the list; one
  tap takes over the name and the place saved with it. On a shared vehicle everyone sees the same stations, because
  they come from all the stops of the vehicle.
- Everything else is optional and folded away as "More details".
- Something unusual (more than the tank holds, a price far from the last one, a large jump of the odometer, an unlikely
  consumption) is said in the form; saving asks once and never refuses because of it.
- Save: the dashboard with the new stop, and a short message with the consumption since the last full tank, or why there
  is none yet.
- Target: as fast as possible, taps are counted and minimised: at most 4 besides typing (add, two times "next", save);
  a station from the list takes two more.
- No connection, or no answer: what was typed stays in the form and on the device, also when the app is closed. Trying
  again never saves the stop twice. A form left with the back gesture is there again next time, with a note and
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
- Deleting asks nothing: the history opens with a message that offers "Undo" for 10 seconds. If the stop no longer fits
  between its neighbours, the message says so and names them; the stop stays deleted.
- Members edit and delete every stop of a shared vehicle, not only their own.

## Vehicles

- The active vehicle is shown in the top bar; tap it to switch or open the vehicle overview.
- From there: add, edit, delete a vehicle and set the default vehicle.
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

## Statistics

- Key stats on the dashboard; advanced stats in a separate tab (see [statistics.md](statistics.md)).

## Missed stop

- Add the stop and edit date and time.
- If the odometer is no longer known, it can be marked unknown: the litres still count towards consumption, the stop is just not a measuring point.
- "Missed previous stop" is for a fuel-up that was never logged: then a new consumption calculation starts.

## Offline

- Without network a stop can still be entered.
- It shows as "not synced yet" (icon in history and detail view) and is synced at the next online session in the app.
