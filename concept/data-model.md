# Data model and calculations

## Vehicle

| Field | Required | Note |
|---|---|---|
| Name / nickname | Yes | |
| Vehicle type (car, small car, saloon, estate car, SUV, convertible or sports car, minivan or minibus, pickup, van, motorhome, lorry, tractor, motorbike, scooter or moped, other) | Yes | Starts as car. Chooses the icon, never affects a calculation; only the plausibility hint for the consumption allows less for motorbikes and mopeds |
| Fuel type (petrol, diesel, LPG, CNG, other; electric later) | Yes | Another fuel can be named ("E85", "HVO100"; optional, up to 50 characters); the name is then shown instead of "Other fuel" |
| Plate(s) | No | Several allowed (swapped or seasonal plates), up to 10, each with an optional note |
| Tank size (litres) | No | Plausibility check for typos |
| Photo | No | 0.23.0. One per vehicle, set by the owner; on the vehicle's own page only, lists and the vehicle switcher always show the icon |
| Purchase date and odometer | No | |
| Tank was full at purchase | No | Off by default (0.9.0). With the odometer at purchase the stretch up to the first full tank counts for consumption and kilometres |
| Archived: reason (sold, scrapped, other), date | No | 0.15.0. Set together by the owner and taken back at any time; meanwhile the vehicle can only be read. The date is not after today and not before the newest fuel stop |
| Archived: odometer, sale price | No | The odometer not below any fuel stop. The price in the vehicle's currency, only for a sold vehicle; shown on the vehicle's page, in no statistics |
| Units and currency | Inherited | Currency from the user's default at creation, else the instance's; editable only while the vehicle has no stops and no costs (deleted ones count until they are purged after 30 days). Units are km and litres until other units come |

## Fuel stop

| Field | Required | Note |
|---|---|---|
| Date and time | Yes | Pre-filled, editable (native date picker) |
| Litres | Yes | |
| Total price at the pump, before a discount | Yes | Calculated from the price paid and the discount (0.7.0); typed up to 0.6.1. 0: the fuel was free (0.15.0), then without a coupon. Its litres count, the money is 0, and it is no price: not in the line of prices, not the last price of a station |
| Currency | Yes | Defaults to the vehicle's currency, switchable per stop |
| Exchange rate to the vehicle's currency | Yes | Rate of that day, automatic (ECB) or typed; a typed one is never replaced by itself; 1 if same currency |
| Price per litre | Yes | Calculated, or typed instead |
| Odometer (km) | Yes | Can be marked unknown for stops added later; their litres still count, they are only not a measuring point |
| Trip A, trip B (km) | No | Hidden until a user switches them on; one decimal place. Trip A is reset at every stop, trip B runs on. Compared with the odometer |
| Coupon per litre | No | Off by default; value default 0.05 in the currency's main unit, editable |
| Price paid | Yes | What the receipt says, after the discount; calculated with a price per litre. Together with the effective price (before rounding at the till, optional) it keeps the rounding difference; clearly above it the form asks |
| Full tank | Yes | On by default |
| Missed previous stop | Yes | Default off. Means: an earlier stop is missing, so the distance since the last stop cannot be paired with litres |
| Fuel type, station / location, tags | No | Fuel type only when it differs from the vehicle's, another fuel with an optional name as above. Station as text (up to 100 characters) with optional coordinates: taken over from a station used before, from the map (then with its OpenStreetMap ID), or from the device location; up to 10 tags of up to 30 characters |
| Note | No | Up to 1000 characters |

## Cost (0.10.0)

Something that was done or paid for the vehicle besides fuel. Built like a fuel stop where it can be: who may change it, repeat with
the same ID, version, exchange rate, undo and purge.

| Field | Required | Note |
|---|---|---|
| Date | Yes | The form asks for the date only; the time stored is the time of entry |
| Category | Yes | Service, repair, tyres, part, inspection, wash, insurance, tax, finance, membership, toll, parking, fine, other. Fixed; tags cover the rest |
| Amount | Must be said | 0 or more, or "no amount recorded": the cost then counts nowhere and stands in the history as done |
| Currency, exchange rate | With an amount | As for a fuel stop; but a rate of the ECB follows the date when that is changed, because an old invoice is often entered under today's date first |
| Title, vendor | No | Up to 100 characters each; without a title the category's name is shown |
| Odometer (km) | No | Compared with the fuel stops of other days only (below) |
| Period the payment covers (from, until) | No | Kept, not used: statistics count a payment on the day it was made |
| Warranty: until a day, up to an odometer reading | No | The day not before the cost's; the reading above the cost's own. It is where the warranty ends, not a distance |
| Tags, note | No | As for a fuel stop |

- **Groups** of the statistics: upkeep (service, repair, tyres, part, inspection, wash), fixed (insurance, tax, finance, membership), on
  the road (toll, parking, fine), other.
- **Odometer.** When it is typed it must lie between the readings of the nearest fuel stops of earlier and later days. Stops of the
  same day are not asked, because nobody typed which came first. Fuel stops never look at costs: one that is saved later and contradicts a
  cost is right, and the cost says that its reading does not fit. No number about fuel uses the reading of a cost; the estimate for plans
  uses it while it fits.
- At most 20 000 costs per vehicle, deleted ones included until they are purged.

## Plan (0.12.0)

Something that comes due: a service, an inspection, a tax, seasonal work, a repeating payment, a contract. A cost completes it.

| Field | Required | Note |
|---|---|---|
| Kind | Yes | Task or contract; stays as it is |
| Category, title | Category | As for a cost |
| Due: date, odometer | A task needs one | With both, whichever comes first. A contract has a date only, that of its next payment, or none |
| Repeats: months, kilometres | No | Empty: once. From the day it was done (services), or from the last due date (payments, seasonal work, contracts) |
| Lead: days, kilometres | No | Empty: the person's setting, else 30 days and 1000 km. For a contract: before the notice deadline, else 60 days |
| Expected amount, currency | No | |
| The app enters it | No | Writes the cost on the due date and moves the plan on; needs an amount and a date not more than a year ago. Such a cost is marked "automatic" |
| Contract: provider, number, term, months of notice, renews by months | No | The notice deadline is the end of the term minus the months of notice. Without renewal the contract ends with its term |
| For the owner only | | On for contracts the owner makes, off for the rest |

- "Done" writes a cost, also one without an amount, so the history is the service log. The plan moves on, or ends when it does not repeat. Deleting the cost moves it back.
- Parts are not a thing of their own: costs of the categories part and tyres, and others with a warranty.
- While the vehicle is archived its plans rest (0.15.0): nothing is entered, renewed or told. Reactivated, what a person has to do and came due meanwhile is due and told once; payments the app enters are left out for that time, but for one that was due before.
- At most 500 plans per vehicle, deleted ones included until they are purged. Dates up to 2199.

## Reminders and inbox (0.12.0)

- Per person: time zone, lead, one switch per vehicle (on for the owner, off for others), "remind me later" per plan.
- The inbox holds what the app said: a plan has come due, the app has entered a payment, something about sharing. Kept 90 days, at most 200 entries. In no export.
- Push messages (0.13.0): devices per person, and what a message shows (`notify_detail`: `hint` or `detail`). In no export.
- Mail, Telegram, Discord (0.14.0): at most one channel of each kind per person, with where it leads and what its owner knows it by (both encrypted), language and whether it is confirmed. The texts follow `notify_detail`, too. In no export.

## Stations of a vehicle

- No table of their own: the stations of a vehicle are read from its stops that are not deleted. Stops taken over from the same
  station of the map are one station whatever its name, and the newest name counts. Otherwise a station is the name,
  ignoring case and repeated spaces; the same name in places more than about 500 m apart is two stations, a stop without
  coordinates belongs to the group of that name nearest in time.
- Each station shows its name as last written, the coordinates of the newest stop that has some, the number of visits and
  the date of the last one. Most visits first, then the newest.
- Shared vehicle: everyone with access reads the same list. Deleting or correcting a stop changes it at once.
- The stations of OpenStreetMap (0.8.0) are public data in tables of their own, apart from the stops; see [architecture.md](architecture.md) section 10.

## Calculations

- Consumption only between two full tanks: distance divided by all litres bought in between, partial fills included.
- A vehicle bought with a full tank: the odometer at purchase is the first measuring point, if the vehicle says so (0.9.0). Its litres are not counted, nobody bought them for this vehicle.
- A missed-stop marker starts a new calculation, so a gap does not distort averages.
- A stop with unknown odometer adds its litres to the calculation it lies in, but is not a measuring point.
- Coupon: amount paid = pump total − litres × coupon per litre, rounded once. Stats use the amount paid; price-per-litre charts can show pump and paid price.
- Currency: stats are shown in the vehicle's currency, converted with the rate stored on each stop. Daily rates come from a free source such as the ECB, or are typed in.
- Costs (0.10.0) never change a number about fuel. See [statistics.md](statistics.md), "Costs per year".
- Odometer order: a reading must lie between those of the nearest earlier and later stops (equal is allowed); otherwise the stop is refused with both neighbours shown.
- Units: km, litres, currency; default per user, inherited by vehicles at creation, configurable per vehicle.
- Numbers are stored as numbers and dates as ISO dates; formatted for the user's language only on screen.

## Import and export

- Import from spreadsheets (0.9.0): CSV, XLSX and ODS, read in the browser; the server checks and stores the stops and can undo a whole import. Kept of it: who, when, the kind of file, and how many stops on which vehicle; never the file's name or a text of it. See [architecture.md](architecture.md) (section 4, "Imports").
- Full JSON backup and CSV export (MVP).
- Import formats (M4), in order: Fuelio CSV, Spritmonitor CSV, Gefuel's own backup, LubeLogger CSV, Fuelly CSV; see [research/import-formats.md](research/import-formats.md).
- Export (step 15 of M1, decided 2026-12-22): UTF-8 CSV with `,`, decimal point, ISO 8601 dates, units in column names and an ISO 4217 currency per row; JSON backup with format version and explicit units; an export → wipe → import round-trip test (with the import, M4). Details below; the endpoints are in [architecture.md](architecture.md) (section 5, "Export").

### CSV of one vehicle

- Every role that may read the vehicle may export it. One line per stop that is not deleted, oldest first. UTF-8 **with a
  byte order mark** (so that spreadsheets read umlauts and emoji right; a reader strips it), lines end with CRLF, fields
  are quoted as RFC 4180 says (comma, quote, line break), no comment lines.
- Numbers are the stored values as exact decimals with a decimal point: money has at least the decimals of its currency
  (`85.00`, `5000` for JPY), everything else no trailing zeros. Empty cell: no value. Booleans `true` and `false`.
  Times are ISO 8601 with the offset the stop was entered in (`2026-01-05T08:15:00+01:00`; UTC is written `Z`).
- Columns, in this order; a column is never moved or renamed, a new one is added at the end:

| Column | Content |
|---|---|
| `stop_id` | UUID of the stop |
| `occurred_at` | Time of the stop |
| `odometer_km` | Empty when unknown |
| `volume_l` | Litres |
| `full_tank` | |
| `missed_previous_stop` | |
| `currency` | ISO 4217 code of the stop; `pump_total`, `pump_price_per_l`, `coupon_per_l` and `paid_total` are in it |
| `pump_total` | Total price at the pump |
| `pump_price_per_l` | Price per litre at the pump (3 decimals) |
| `coupon_per_l` | Empty without a coupon |
| `paid_total` | Amount paid (pump total minus litres times coupon, or typed) |
| `price_entry` | `total` or `unit`: which price was typed |
| `paid_entry` | `calculated` or `typed` |
| `fx_rate_to_vehicle_currency` | Units of the vehicle's currency for 1 unit of `currency`; 1 for the same currency |
| `fx_source` | `same`, `ecb` or `manual` |
| `fx_rate_date` | Publication date of an ECB rate, else empty |
| `vehicle_currency` | ISO 4217 code of the vehicle |
| `paid_total_in_vehicle_currency` | What statistics use |
| `fuel_type` | Only when it differs from the vehicle's |
| `fuel_type_name` | The typed name of another fuel |
| `station_name`, `station_lat`, `station_lon` | Station text and its place (degrees) |
| `tags` | Separated by `;`; a `;` or `\` inside a tag is written `\;` or `\\` |
| `note` | Line breaks stay inside the quoted cell |
| `trip_a_km`, `trip_b_km` | Trip meters as read, empty without one (since 0.7.0) |

- **Formulas.** Station, fuel name, tags and note can be written by other members of a shared vehicle. In these four text
  columns a cell that starts with `=`, `+`, `-`, `@`, a tab or a carriage return gets a `'` in front (the usual
  protection: a spreadsheet shows the text without it and runs nothing). Numeric and system columns are never changed (they
  hold no text of people). The JSON backup keeps every text exactly; an import of a CSV that Gefuel wrote must not
  take the `'` for part of the text. *Chosen where the concept was silent: the careful option, over leaving the text as it is.*
- The file name is `gefuel-<vehicle name as ASCII>-<YYYY-MM-DD>.csv`: letters and digits only, umlauts as `ae`, `oe`,
  `ue`, `ss`, anything else one hyphen, at most 40 characters, `vehicle` when nothing is left.

### CSV of the costs (0.10.0)

A file of its own, `gefuel-<vehicle name>-costs-<YYYY-MM-DD>.csv`, by the rules of the CSV above; that one does not change. One line per
cost that is not deleted, oldest first. Columns, in this order:

| Column | Content |
|---|---|
| `cost_id` | UUID of the cost |
| `occurred_at` | The day of the cost with the time of entry |
| `category` | `service`, `repair`, `tyres`, `part`, `inspection`, `wash`, `insurance`, `tax`, `finance`, `membership`, `toll`, `parking`, `fine`, `other` |
| `title`, `vendor` | |
| `currency`, `amount` | Empty when no amount was recorded, and so are the next four but `vehicle_currency` |
| `fx_rate_to_vehicle_currency`, `fx_source`, `fx_rate_date` | As above |
| `vehicle_currency`, `amount_in_vehicle_currency` | What statistics use |
| `odometer_km` | |
| `period_from`, `period_until` | What the payment covers |
| `warranty_until`, `warranty_km` | The last day, and the odometer reading up to which the warranty lasts |
| `tags`, `note` | As above |

The formula protection covers `title`, `vendor`, `tags` and `note`.

### JSON backup

- Of the signed-in user: `format` (`gefuel-backup`), `format_version` (1), `exported_at`, `app_version`, `units`
  (km, l, degrees, how numbers and times are written), `user` (username and display name only) and `vehicles`.
- Every vehicle the user sees, owned or shared: its fields, `role` (`owner`, `member`, `read_only`; the role tells an
  import which vehicles are the user's own), for a vehicle of someone else `owner.display_name` (what the app shows), the
  plates in order with their notes, and all stops that are not deleted, oldest first, with every stored field including
  the derived ones (amount paid, rate with source and date, amount in the vehicle's currency), so an import can check its
  own arithmetic. Since 0.10.0 also `costs`, in the same way (an optional field, so `format_version` stays 1). Since 0.12.0 `plans`, and on a
  cost `plan_id` and `automatic` when it completed one; a plan for the owner only is in the owner's backup alone.
  Since 0.15.0 `archived` on a vehicle: null, or `reason`, `date`, `odometer_km` and `sale_price`.
  Since 0.23.0 `has_photo` on a vehicle; the picture itself is not in the backup, or one file could get as large as all of them. It is downloaded on the vehicle's page.
- Left out: password hashes, second factors and recovery codes, sessions, tokens, linked sign-in providers, invitations,
  the email address, IDs of users, members of vehicles, who wrote a stop, a cost or a plan, deleted vehicles, stops, costs and plans, reminders and the inbox, settings of the
  account and the instance. Of other users nothing but the owner's display name of a shared vehicle.
- Described by `backend/schema/gefuel-backup.v1.schema.json` (JSON Schema 2020-12). A change that breaks a reader gets a
  new `format_version` and a new schema file; an optional field may be added without. Kinds and fuel types are plain
  text in the schema (a later version adds some): a reader maps one it does not know to `other`.
- A backup is a copy for the user's own use, not the instance's backup (see [operations.md](operations.md)).
