# User guide

A short guide to using Gefuel. The names are those of the English app; the language can be changed under "More". Pictures and a
German version will follow.

- [Log a fuel stop](#log-a-fuel-stop)
- [How the consumption is calculated](#how-the-consumption-is-calculated)
- [Coupons and other currencies](#coupons-and-other-currencies)
- [Fuel stations and "Nearby"](#fuel-stations-and-nearby)
- [Without a connection](#without-a-connection)
- [Correct or delete a stop](#correct-or-delete-a-stop)
- [On the computer](#on-the-computer)
- [Vehicles](#vehicles)
- [Share a vehicle](#share-a-vehicle)
- [Export](#export)
- [Your account](#your-account)
- [Install as an app](#install-as-an-app)

## Log a fuel stop

Tap the round button in the middle of the bar at the bottom, then:

1. **Litres**, and the **total price** or the **price per litre**. The switch above the field decides which; Gefuel calculates the other.
2. **Odometer**: the total reading in kilometres. The last reading stands next to it.
3. **Full tank** is on. Switch it off if you filled up only partly.
4. **Save**.

Date and time are filled in. Everything under "More details" is optional: currency, amount paid if the receipt differs, fuel, tags, a note.

If something looks unusual, such as more litres than the tank holds, the form says so and asks once. It never refuses because of
that. What you typed and did not save is still there the next time.

## How the consumption is calculated

Gefuel measures from one **full tank** to the next: all litres filled in between, divided by the kilometres driven. So the first number
appears with the second full tank.

| You log | What it does to the consumption |
|---|---|
| A full tank with odometer | Ends a stretch, shows its consumption, and starts the next one |
| A **partial fill** | Shows none. Its litres count towards the next full tank |
| **Odometer unknown** | Shows none, but its litres count towards the next full tank with a reading |
| **A fuel stop before this one is missing** | The stretch is left out, because litres are missing. The next one starts with the next full tank, or with this stop if it is one |

Use "Odometer unknown" for a stop you add later and whose reading you no longer know. Use "A fuel stop before this one is missing" for a fill-up
you never logged. Both are under "More details".

The average covers the last 12 months. It adds up litres and kilometres of all stretches, so a short stretch does not count as much as a
long one. Costs count every stop, also those without a consumption.

## Coupons and other currencies

**Discount (coupon)**: switch it on and enter the discount per litre. Type the price at the pump; Gefuel shows what you pay.
Statistics use the amount paid.

**Another currency**: choose it under "More details". If you leave the rate empty, the rate of the European Central Bank for that day is used,
and the form shows it. A rate you type, for example from your card, always counts instead. If there is no rate, the form asks for one.

## Fuel stations and "Nearby"

Tap the station field and the stations you visit most appear; tap one to take it over. Everyone who shares the vehicle sees the same list.

**Nearby** lists the vehicle's own stations within 5 km. Your phone asks for permission the first time. For a new station type the name: the
place is saved with the stop, so it is known the next time. The location is compared on the phone and leaves it only with a stop you save.

"Fuel prices nearby" on the overview and under "More" leads to websites that show current prices in your country. Gefuel sends them
nothing. An admin can switch this off.

## Without a connection

Log the stop as always. It is saved on this device, marked "Not synced yet", and sent by itself when the app is open and the server can be
reached, or with "Sync now". It is never stored twice.

- If the server refuses a stop, for example because the odometer does not fit, the overview shows it under "Please check" with the reason. Correct or
  discard it there.
- Changing and deleting stops needs a connection.
- If you sign out, stops that are not synced stay on the device until you sign in there again.

## Correct or delete a stop

Tap a stop in the history, then "Edit" or "Delete". An odometer reading must fit between the stops before and after it.

After deleting, "Undo" brings the stop back for a few seconds.

Sometimes Gefuel asks first: **"Was this a real fuel stop?"** It does so when the consumption would look too low without the stop.

- **Yes, delete and leave the stretch out**: you did fill up there. The next stop is marked "A fuel stop before this one is missing", so
  no wrong number appears.
- **No, just delete**: the stop was entered twice or by mistake. Without it the numbers are right.

## On the computer

In a wide window Gefuel has a sidebar with all vehicles; one click switches to another. The history is a table: search for a
station, a tag or a word of the note, or choose a year. A stop opens beside the table, and so does the form for a new one.

**Several stops at once:** tick them, with Shift for a range, or tick the box at the top and choose all that match. The bar at the bottom then
sets the station, exports them as CSV or deletes them.

- If someone changed one of the stops meanwhile, it is left out and stays selected. "Delete anyway" deletes it as well.
- "Undo" brings back what was deleted. Setting the station cannot be undone.

**With the keyboard:** arrow up and down move between the stops, Enter opens one, Space ticks it, Esc closes or ends the selection. In
the form Tab leads through the fields and Enter saves.

## Vehicles

The name at the top switches between your vehicles; on a wide screen they are all in the bar at the left. Under "More", "Vehicles" you add one and change its details and plates. The default
vehicle is the one the app opens with.

The currency of a vehicle can be changed only while it has no fuel stops. Deleting a vehicle removes it at once for everyone it is
shared with, and the app cannot bring it back.

## Share a vehicle

On the vehicle's page under "Shared with". The other person needs an account on the same Gefuel.

- **Create a link**: send it or show its QR code. It works once and for 7 days.
- **Add a person**: choose someone from the list, if an admin has switched that on.

| Role | May |
|---|---|
| Owner | Everything, including sharing and deleting the vehicle |
| Member | Log, change and delete all fuel stops of the vehicle |
| View only | See everything, change nothing |

Tap a person to change the role, remove them or hand the vehicle over to them. Members can leave a vehicle themselves.

## Export

- **One vehicle**: a CSV file for a spreadsheet, on the vehicle's page or at the end of the settings.
- **Everything**: "All my data" in the settings, a JSON file with your vehicles, those shared with you, and all their stops.

In the app on the home screen, tap "Save or share" when the file is ready. In the CSV, a text that starts with `=`, `+`, `-` or `@` gets a `'` in
front, so that a spreadsheet does not run it as a formula. Stops that are not synced yet and deleted ones are not in the files. Gefuel
cannot import these files yet.

## Your account

Under "More", "Settings" (on a wide screen "Account and sign-in") you change your display name and password, and set up two-factor sign-in with an authenticator app. Keep the
recovery codes: each one signs you in once if you lose the phone. If that fails too, ask whoever runs your Gefuel.

## Install as an app

Gefuel can sit on the home screen like an app and then opens without the browser's bars. "More", "Install as an app" has the steps for
iPhone and iPad, Android and the computer. In the app you sign in once more.
