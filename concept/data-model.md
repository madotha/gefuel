# Data model and calculations

## Vehicle

| Field | Required | Note |
|---|---|---|
| Name / nickname | Yes | |
| Vehicle type (car, small car, saloon, estate car, SUV, convertible or sports car, minivan or minibus, pickup, van, motorhome, lorry, tractor, motorbike, scooter or moped, other) | Yes | Starts as car. Chooses the icon, never affects a calculation; only the plausibility hint for the consumption allows less for motorbikes and mopeds |
| Fuel type (petrol, diesel, LPG, CNG, other; electric later) | Yes | Another fuel can be named ("E85", "HVO100"; optional, up to 50 characters); the name is then shown instead of "Other fuel" |
| Plate(s) | No | Several allowed (swapped or seasonal plates), up to 10, each with an optional note |
| Tank size (litres) | No | Plausibility check for typos |
| Photo | No | After M1. Added on the vehicle's own page only, next to the icon; lists and the vehicle switcher always show the icon |
| Purchase date and odometer | No | |
| Units and currency | Inherited | Currency from the user's default at creation, else the instance's; editable only while the vehicle has no stops (a deleted stop counts until it is purged after 30 days). Units are km and litres until other units come |

## Fuel stop

| Field | Required | Note |
|---|---|---|
| Date and time | Yes | Pre-filled, editable (native date picker) |
| Litres | Yes | |
| Total price at the pump | Yes | |
| Currency | Yes | Defaults to the vehicle's currency, switchable per stop |
| Exchange rate to the vehicle's currency | Yes | Rate of that day, automatic or typed; 1 if same currency |
| Price per litre | Yes | Calculated, or typed instead |
| Odometer (km) | Yes | Can be marked unknown for stops added later; their litres still count, they are only not a measuring point |
| Coupon per litre | No | Off by default; value default 0.05 in the currency's main unit, editable |
| Amount paid | Calculated | Pump total minus litres × coupon per litre; shown before saving; can be typed instead if the receipt differs |
| Full tank | Yes | On by default |
| Missed previous stop | Yes | Default off. Means: an earlier stop is missing, so the distance since the last stop cannot be paired with litres |
| Fuel type, station / location, tags | No | Fuel type only when it differs from the vehicle's, another fuel with an optional name as above. Station as text (up to 100 characters) with optional coordinates: taken over from a station used before, or from the device location; up to 10 tags of up to 30 characters |
| Note | No | Up to 1000 characters |

## Stations of a vehicle

- No table of their own: the stations of a vehicle are read from its stops that are not deleted. A station is the name,
  ignoring case and repeated spaces; the same name in places more than about 500 m apart is two stations, a stop without
  coordinates belongs to the group of that name nearest in time.
- Each station shows its name as last written, the coordinates of the newest stop that has some, the number of visits and
  the date of the last one. Most visits first, then the newest.
- Shared vehicle: everyone with access reads the same list. Deleting or correcting a stop changes it at once.
- OpenStreetMap stations (M3) will be a separate table; see [architecture.md](architecture.md) section 10.

## Calculations

- Consumption only between two full tanks: distance divided by all litres bought in between, partial fills included.
- A missed-stop marker starts a new calculation, so a gap does not distort averages.
- A stop with unknown odometer adds its litres to the calculation it lies in, but is not a measuring point.
- Coupon: amount paid = pump total − litres × coupon per litre, rounded once. Stats use the amount paid; price-per-litre charts can show pump and paid price.
- Currency: stats are shown in the vehicle's currency, converted with the rate stored on each stop. Daily rates come from a free source such as the ECB, or are typed in.
- Odometer order: a reading must lie between those of the nearest earlier and later stops (equal is allowed); otherwise the stop is refused with both neighbours shown.
- Units: km, litres, currency; default per user, inherited by vehicles at creation, configurable per vehicle.
- Numbers are stored as numbers and dates as ISO dates; formatted for the user's language only on screen.

## Import and export

- Full JSON backup and CSV export (MVP).
- Import formats (M4), in order: Fuelio CSV, Spritmonitor CSV, Gefuel's own backup, LubeLogger CSV, Fuelly CSV; see [research/import-formats.md](research/import-formats.md).
- Export: UTF-8 CSV with `,`, decimal point, ISO 8601 dates, units in column names and an ISO 4217 currency per row; JSON backup with format version and explicit units; an export → wipe → import round-trip test.
