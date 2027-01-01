# Changelog

All notable changes to Gefuel are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the project uses
[Semantic Versioning](https://semver.org/).

The version in `backend/Cargo.toml`, `frontend/package.json` and the top section of this file must agree
(`scripts/repo-check.sh` checks it). While a release is in preparation the version ends in `-dev` and the top
section is `[Unreleased]`; a release replaces `-dev` and renames that section to `[X.Y.Z] - date`.

## [0.25.0] - 2027-01-01

### Added

- Access for other programs, in the settings: a key with which a dashboard, a home automation or a script reads what its person sees. Two kinds: a few numbers of one vehicle, or everything. Valid for 90 days or 1 year, renewed without changing the key, revoked at once. The inbox says when one ends.
- A ready entry for Homepage (gethomepage.dev) with each key for a dashboard.
- Administration: a switch for it, on at first. Off, there are no new keys and the existing ones rest.
- API: `/me/access-keys`, `GET /widget`, and `Authorization: Bearer` for the routes that read vehicles.

### Security

- Keys only read, and only what is on a fixed list; every other route is closed to them, for admins too. Only a hash of a key is stored. A new password ends all keys unless the person keeps them; a password reset always does.

## [0.24.1] - 2027-01-01

### Changed

- Development: `./dev ci` runs its browser tests in two installs side by side (`DEV_CI_LANES` in `.env.example`, 1 switches it off). `E2E_LANES=2` does the same for `./dev e2e`.

### Fixed

- The history as a table beside an open fuel stop: where there is no room for the station's column, it now gives way instead of shrinking to a single letter. The open fuel stop names the station.
- The fields of the form for a fuel stop, in the settings: closed right after a choice, the list could show the old place until the next visit. The choice was saved all the same.
- Development: a browser test that failed in the first weeks of every January.

## [0.24.0] - 2026-12-31

### Added

- A fuel station opens its fuel stops: in the statistic "Fuel stations", in a fuel stop and on the page "Fuel stations". The history then shows only those, with their litres and money, and can be searched, selected and exported as always.
- API: `station` in `GET /vehicles/{vehicle_id}/history` and its months, `last_stop_id` on stations.

### Security

- Importing fuel stops and sending photos: the server reads at most 8 such files at once and 2 of one person, and gives up on one that arrives too slowly. An import can be sent or checked 30 times a minute. Before, a signed-in person could fill the server's memory with imports that never end.

## [0.23.0] - 2026-12-31

### Added

- A photo for each vehicle, on the vehicle's page. The owner adds, replaces and removes it; everyone the vehicle is shared with sees and downloads it, nobody else. The app makes the picture small before it is sent, and the server writes it anew, so where and when it was taken is gone from the file.
- An admin can switch photos off for the instance. They are stored in the database, so a dump contains them (up to 512 KiB each); the JSON backup of a person does not.
- API: `GET`, `PUT` and `DELETE /vehicles/{vehicle_id}/photo`, `photo_version` on vehicles, `photos_enabled` in `GET /me` and the instance's settings, `has_photo` in the JSON backup.

## [0.22.0] - 2026-12-30

### Added

- The history as a table (wide windows): "Columns" chooses what stands there, among it the fuel, the price at the pump, the discount, Trip A, tags and the note. The choice is saved in the account and counts for all vehicles.
- The columns of that table can be made wider and narrower: drag the line beside a heading, or use the arrow keys. The widths stay on the device.
- The sidebar can be made wider and narrower at its edge, and folded to a rail of icons. Until somebody chooses, the window decides as before.
- API: `history_columns` in `GET /me` and `PATCH /me`.

## [0.21.0] - 2026-12-30

### Added

- A search over the settings and the administration at the top of "More": it leads to the option and marks it. It is part of the app, so nothing typed there is sent anywhere, and it works without a connection.
- Keyboard shortcuts on the computer: Ctrl or Cmd with K opens the search from every page, with Enter it saves, also from the note. A list of all keys and a switch to turn the shortcuts off are under "More".

### Changed

- Entries of the audit log are deleted after a year, and invitations 90 days after they were used, revoked or ran out.

### Fixed

- The newest price no longer stands on the line of its chart.

## [0.20.0] - 2026-12-30

### Added

- "Your devices" in the settings: where you are signed in, since when and last used. Sign out one device, or all the others.
- Limits for what one account can store, far above what a household needs: 100 vehicles, 20,000 fuel stops for each vehicle, 100,000 for all vehicles of an owner, and the same for costs; 50 people for each vehicle and 50 signed-in devices. What is stored already stays.
- Guide for a new major version of PostgreSQL in the wiki.
- `./dev restore-check` proves before each release that a backup comes back with the documented steps.
- API: `DELETE /me/sessions` signs out all other devices.

### Changed

- Strangers can no longer use up the sign-ins of the whole instance: networks where somebody has signed in before have a reserve, and people who are signed in have a limit of their own.
- `signed_in_at` in `GET /me/sessions` is the time of the sign-in; typing the password again no longer moves it.

## [0.19.0] - 2026-12-29

### Added

- "Find fuel stations" can show only the stations directly on the motorway, or only those off it. Expressways count as motorways; a station that cannot be placed is only under "All".
- A station's details say when it is on the motorway.
- API: `motorway=on` or `off` for `GET /vehicles/{id}/map-stations` and the search, `motorway` in each station, and `stations.motorway` in `GET /map`.

### Changed

- The backup in `compose.yaml` leaves out the new table with the motorway stations, like the other station data: it comes from the image. Take over the new `compose.yaml` with this update; with the old one the dumps are only a little larger.

## [0.18.0] - 2026-12-29

### Added

- Three more statistics, each with a page and a tile to choose: kilometres (per quarter and year, with an estimate for a year at today's pace), savings (discounts, vouchers and rounding) and fuel stations (most visited first, with the last price and its date).
- A vehicle can have its own choice of tiles: the switch on "Adjust the overview", with more than one vehicle. Only the person who chooses sees it.
- With a mouse the tiles can be dragged into their order.
- API: `GET /vehicles/{id}/stats/distance`, `/savings` and `/stations`, `PATCH /vehicles/{id}/board`, and `board` in the vehicle.

### Changed

- More statistics pages stay readable without a connection.
- A statistics page the server does not know yet says so.

## [0.17.0] - 2026-12-29

### Added

- Each user chooses the tiles of the overview and their order, for all vehicles: "Adjust the overview" at the end of the overview and in the settings, or the switch on each statistic. Who changes nothing keeps the tiles of before.
- Five new tiles: fuel per month with small bars, distance per tank, fuel this year next to the year before, everything a vehicle cost this year, and costs per kilometre. The two about all costs come by themselves on a vehicle with a cost besides fuel, as long as
  nothing was chosen.
- API: `PATCH /me/board`, `board` in `GET /me`, and `tiles` in `GET /vehicles/{id}/summary`.

## [0.16.0] - 2026-12-29

### Added

- The tiles of the overview open the history behind their number: consumption, fuel costs, price per litre and fuel stops. Each page has a chart to read by touch, mouse or keyboard, the numbers that matter, and everything as a table, for the last 3 or
  12 months, a year or all of it. Where it is fair, it is compared with the period before.
- "All statistics" at the end of the overview lists these pages.
- What was looked at last opens without a connection, too.
- API: `GET /vehicles/{id}/stats/consumption`, `/fuel-costs`, `/price` and `/stops`, with `period` (`3m`, `12m`, `all`) or `year`.

## [0.15.2] - 2026-12-28

### Changed

- With weak reception every page opens at once, with what the app already knows; the server is asked behind it, and the page changes only if something is new. Until now each page waited for the server, up to 20 seconds.
- Choosing a year, typing a search or touching an entry no longer asks for the account and the vehicles again.

## [0.15.1] - 2026-12-28

### Changed

- "Back" from a fuel stop, a cost, a vehicle or the inbox returns to the page it was opened from.
- `compose.yaml` limits the logs of each container to three files of 10 MB. Take the new file over to get this, see "Updates" in the wiki.

### Fixed

- Undoing an import no longer deletes the vehicle it created when dates or contracts have been added to it since.
- After two deletions between the same two full tanks, restoring only one no longer shows a consumption that is too low.
- With a server that does not answer, the overview, the history and the costs show the saved numbers after 10 seconds.
- A form for a new fuel stop or cost that was left open takes the time of saving, unless the time was changed.
- The history keeps its place when loading again fails, and says at its end when older entries could not be loaded.
- "Costs" left open into a new month calculates with that month. A new version is announced in every case. The settings say when the section for the password could not be loaded.
- `BACKUP_HOUR=08` and `09` run at that hour, no longer at midnight. The nightly backup clears away unfinished dumps.

### Security

- Signing out without a connection: the server is told before anybody gets in again on this device. Until now the next start with a connection was signed in again.
- A password reset by an admin or on the command line also removes the person's links to single sign-on (while password sign-in is limited to admins, only those of admins). On the command line it also revokes their open invitations, as does a reset
  of two-factor sign-in.
- Disconnecting single sign-on ends the other sessions that began there.
- The weekly rebuild of the image takes the newest release, never a tag whose checks failed.

## [0.15.0] - 2026-12-28

### Added

- Archive a vehicle that was sold or scrapped, on its page: with the reason, the date and, if wanted, the final odometer reading and the sale price. Everything stays readable, for members as well; nothing new can be logged, reminders and payments entered
  by the app rest. Before that Gefuel names open contracts and dates. The owner can reactivate it at any time.
- "View history and costs" shows an archived vehicle in the whole app, read-only, until it is ended or another vehicle is chosen.
- Free fuel: 0 as the price of a fuel stop. The litres count for the consumption; the stop is left out of the fuel prices. An amount paid of 0 beside a price (a voucher) is possible, too.
- The import asks about rows with a price of 0 before it takes them as free.
- API: `POST /vehicles/{id}/archive` and `/reactivate`, `archived` in the vehicle, `last_price_date` of a station; `last_price_per_l` and `last_currency` can be null.

## [0.14.0] - 2026-12-27

### Added

- Reminders also by mail, Telegram or Discord, in addition to the inbox and push messages. Each person sets them up in the settings under "Other ways": mail with a code sent to the address, Telegram through this instance's bot, Discord with the
  webhook of a channel. As with push, a message only says that something is due unless details are switched on, and never names amounts, providers or contract numbers.
- Administration, "Features": a switch for each, all off at first. Mail needs a mail server (`SMTP_HOST`, `MAIL_FROM` and more), Telegram a bot (`TELEGRAM_BOT_TOKEN`), see the settings in the wiki.
- Every mail with a reminder has a link that ends them, also with one click in mail programs that offer it.
- The inbox and the ways already set up say when another one is added.
- API: `/me/channels`; `mail_reminders`, `telegram_reminders` and `discord_reminders` in the instance settings.

### Fixed

- The list of fuel stations in the form no longer jumps when the server's answer arrives: a quick tap on a suggestion could be lost.

### Security

- A password reset by an admin or on the command line also ends mail, Telegram and Discord reminders of that person. Addresses, chats and webhooks are stored encrypted with `SECRET_KEY`.

## [0.13.2] - 2026-12-27

### Added

- Gefuel can be tried at a private IP address without HTTPS: `PUBLIC_URL=http://192.168.1.20:8080` together with `GEFUEL_BIND`. Only when set, only for private addresses, and with a warning in the log and for admins: nothing is encrypted, and
  browsers allow no offline use, location or push messages there.

### Fixed

- Signing in at an address Gefuel is not set up for says so, instead of "Something went wrong". The quick start explains what to do on a server.
- After exchange rates could not be loaded, the next attempt no longer finds the last one still at work.

## [0.13.1] - 2026-12-27

### Added

- In the installed app, pulling a page down at its top loads it again, as in a browser. It happens in place: what is typed and not saved stays. With an open form or sheet nothing is pulled.

## [0.13.0] - 2026-12-27

### Added

- Push messages: Gefuel reminds on the lock screen of dates and deadlines, on every device where it is switched on (settings, "Reminders"). On the iPhone and iPad that needs Gefuel on the home screen.
  By default a message only says that something is due; with details it names the vehicle, the title and the date, never amounts, providers or contract numbers. A button sends a test message.
- The inbox says when push messages to a device have ended.
- Administration, "Features": a switch for push messages. The server sends them encrypted through the push services of Apple, Google, Mozilla and Microsoft; it has to reach them.
- API: `/me/push` with the devices of the signed-in user; `notify_detail` in `/me`.

### Security

- Signing out, ending a session, a new password or a reset also ends push messages to the devices concerned. The addresses of the devices are stored encrypted with `SECRET_KEY`.

## [0.12.0] - 2026-12-26

### Added

- Dates that come due and contracts on the page "Costs", with a page for each and one for parts and equipment: done with or without a cost, "remind me later", undo. The form for a cost asks whether it
  completes an open date. What presses also stands on the overview.
- Notifications: a bell with the number of unread ones, a page on the phone and a sheet on the desktop. They are read by being seen.
- Settings for how early to remind, and a switch for reminders on every vehicle's page. The app tells the server the time zone of the device.
- Costs entered by Gefuel are marked "automatic", and a cost names the date it completed.
- Handing a vehicle over says that the new owner will see the contracts and dates that only the owner saw.
- API for plans of a vehicle: services, inspections, repeating payments and contracts, due by date, by odometer or by whichever comes first, once or repeating. A cost completes
  a plan (`completes`), also one without an amount; deleting that cost moves the plan back.
- API for contracts with their term, notice deadline and renewal. A contract is visible to the owner alone unless the owner shares it.
- The app enters repeating payments on their day where a plan asks for it, and marks such costs (`automatic`).
- API for an inbox: plans that come due, payments the app has entered, and changes of sharing. Reminders per person: a switch per vehicle, "remind me later", time zone, how early.
- API: `kind=parts` in the history: parts, tyres and everything with a warranty.
- The JSON backup holds plans (an optional field, `format_version` stays 1).

## [0.11.0] - 2026-12-26

### Added

- A page for finding fuel stations, around you or around a place you search: your vehicle's own stations first, with the last pump price and its date, then all by
  distance, as a list or on the map. A station leads to the route in your map app, to a new fuel stop with the station filled in, to the fuel prices of its country
  and to OpenStreetMap. Off until an admin switches it on under "Features". The exact location stays on the device; the server gets it rounded to about 1 km and
  neither logs nor stores it.
- API: `station_finder` in the settings of the instance and in `GET /me`; a vehicle's stations tell the last pump price, its currency and, when it was not the
  vehicle's, the fuel.
- API: `has_costs` on a vehicle.

### Changed

- The costs as a CSV file are offered only for a vehicle that has some, also while costs are switched off.

## [0.10.0] - 2026-12-26

### Added

- Costs besides fuel in the app: a switch above the form for a fuel stop, which still opens first and unchanged. Amount and a tap on the kind are enough; there is
  a page to read, edit and delete each cost, with undo.
- The history shows fuel stops and costs together or apart, also for searching, selecting, deleting and as CSV.
- The page "Costs" with a year and its parts, its months as bars, cost per km (from 1000 km) and all years.
- API for the costs of a vehicle besides fuel (service, repairs, parts, insurance, tax, tolls and more): with amount, currency and exchange rate, vendor,
  odometer, the period a payment covers, warranty, tags and note; delete, restore, and both for several at once.
- API for a history of fuel stops and costs in one list, with a filter by kind, and for all costs per year: fuel apart from the rest, groups, months and cost
  per km. The numbers about fuel do not change.
- The costs of a vehicle as a CSV file of their own; the JSON backup holds them too.
- An admin can switch costs off for the instance, and each user can hide them for themselves.

### Changed

- The tab "Statistics" is called "Costs"; the old address leads there. The tile "Cost / 100 km" is called "Fuel / 100 km".
- The currency of a vehicle stays fixed also while it has costs, and undoing an import keeps a vehicle that has some.
- Before you go back to 0.9.0: undoing an import there also deletes a vehicle the import created when it has costs by now, because 0.9.0 does
  not know costs.

## [0.9.0] - 2026-12-25

### Added

- Import of fuel stops from a spreadsheet (CSV, XLSX, ODS), also from Gefuel's own CSV: the app recognises the columns, several sheets become several vehicles, doubtful
  rows are shown and never changed by themselves, and sums per year can be compared with the sheet before anything is stored. The file is read on the device
  and never reaches the server.
- "Earlier imports": a whole import can be undone at any time, with the vehicles it created.
- API for it: check without storing, store everything or nothing for up to 20 vehicles and 5000 fuel stops, list the imports, undo.
- A vehicle can say that its tank was full at purchase: with the odometer at purchase, the way to the first full tank then counts for consumption and
  kilometres.

## [0.8.1] - 2026-12-25

### Changed

- The administration has a page for each part: users, access, features, map and instance. On the desktop they stand in the list of "More", on the phone
  in a list of their own.
- On the desktop display, language and signing out take less room below the list of "More".

### Fixed

- Quick taps count while a page is still loading: twice on "Older" goes two fuel stops further, a fuel stop closed a moment ago opens again, and
  a question opened right after a page change stays open.
- The setup waits for the stored settings before it can be filled in; on a slow connection they replaced what was typed.
- The browser's tab has a title from the first moment.
- Loading the stations at the first start no longer leaves a warning about a slow statement in the log.

## [0.8.0] - 2026-12-25

### Added

- Find a fuel station you are not at: "Search on the map" in the station field opens a map and a list of Europe's stations from OpenStreetMap, with
  a search by place or name. Your own stations and your names for them come first.
- Not on the map? Press and hold, or tap "Set here", and give the pin a name. Everyone who sees the vehicle sees it; nothing goes to OpenStreetMap.
- Gefuel asks "Do you mean this one?" when a station lies very close to one you entered yourself.
- Admins choose the map's picture in the administration or the setup: none (as before), own maps downloaded per country, or live from OpenStreetMap,
  which then learns the IP address and the area of whoever looks at the map. `MAP_PICTURE` fixes the choice.
- Touch the price line on the overview to read date and price of a fuel stop; the mouse and the arrow keys work too.

### Changed

- Settings and administration have clear groups.
- The app's files are sent compressed, also without a reverse proxy that does it.
- `compose.yaml` has a new folder `maps/` for the own maps, and the nightly dump leaves out the public data of the stations. Take over the new
  `compose.yaml` when you update; without it own maps cannot be kept.

### Fixed

- "Undo" right after deleting several fuel stops always brings them back. While the list was still loading, for example on a slow connection, the
  tap did nothing and the fuel stops stayed deleted.
- On the phone the message "Saved" no longer covers the save button when you edit a fuel stop again right away.

## [0.7.3] - 2026-12-25

### Fixed

- On the iPhone the form for a fuel stop could open with its first field and "Cancel" out of sight above the window, because iOS moves the window up
  for the keyboard. The form now stands in the part that is left, with the field you type in in view.
- Going back to an earlier field of the form no longer leaves it hidden under the bar with "Cancel".

## [0.7.2] - 2026-12-24

### Changed

- On the phone the form for a fuel stop slides up over the page you are on. Pull it down to cancel, wherever your finger is, as long as the form
  stands at its top. If you have typed something, Gefuel asks first, as with "Cancel".
- "Back" from "Adjust fields" leads to the form again on the computer too.
- The tab bar answers the tap: the tab gives under the finger, it is marked at once and not only when its page has loaded, and its icon
  hops. Pages take a little longer to come in.
- "Install as an app": the logo, what it is good for and "Install now" (where the browser offers it) stand together in one card, on the computer too.

### Fixed

- On a tablet with a mouse a long press on a fuel stop is no longer lost when the mouse moves.

## [0.7.1] - 2026-12-24

### Added

- Movement from page to page: a page you open comes in a short way from the right, going back a short way from the left, and between the tabs
  it fades. You never have to wait for it, and with "reduce motion" nothing of it.

## [0.7.0] - 2026-12-24

### Added

- Choose the fields of the form for a fuel stop: in the form, under "More details", or hidden. It counts for you, for all vehicles.
  "Settings", "Fields for a fuel stop", or "Adjust fields" at the end of the form. Whoever changes nothing keeps the form as it was.
- Trip meters A and B, hidden until you switch them on. Gefuel compares them with the odometer and asks when a fuel stop seems to be
  missing. They are in both exports; the CSV has two new columns at the end, `trip_a_km` and `trip_b_km`.
- Gefuel asks "Is a stop missing?" also without a trip meter: when the consumption is far below the usual one of the vehicle, or when you
  drove further than one tank brings (if the size of the tank is known). It needs five measured stretches first. The question is in the
  form and, as a quiet line, on the page of a stop; one tap notes the missing stop. It replaces the warnings about a very long way and
  a very low consumption in the form, never adds to them.
- Statistics: the kilometres, litres, consumption, cost per 100 km, amount paid and number of fuel stops of every year.
- API: `GET /vehicles/{vehicle_id}/years` with these numbers.
- API: `trip_a_km` and `trip_b_km` for fuel stops (left out of an edit they stay, `null` empties them), `form_fields` in `GET /me` and
  `PATCH /me`.
- "Effective price" as a second amount, hidden until you switch it on: the price before the till rounds, for example 27.03 when 27.05
  was paid. The form and the page of the stop show the rounding. It replaces "Amount paid" under "More details".
- Select several fuel stops on the phone: "Select" in the history (or a long press on a stop), tap the stops or take all, then set the station, export or delete them. "Done"
  or going back ends it.
- Swipe a fuel stop in the history to the left to uncover "Delete". Only a tap on the button deletes, with "Undo" as before.
- Tapping the tab of the page you are on goes back to its top. The history keeps the fuel stops it has loaded.
- Movement in lists and charts: in the phone's history the entries close the gap of a deleted one and make room when it comes back, newly
  loaded ones fade in, and the line of the pump prices draws itself once. With "reduce motion" nothing of it.
- The page of a fuel stop leads from the price at the pump over the discount to the price paid, and shows what was rounded.

### Changed

- **With a discount, enter the amount after the discount, as on the receipt.** The field is now called "Price paid"; until now it was the
  total at the pump before the discount. Stops you saved before stay as they are, and a stop you had begun to type is converted.
- The amount paid may be higher than calculated, for example when cash is rounded up or the card costs a fee. From 1 unit of the
  currency on the form asks whether it is right and then saves it, and does not ask again when you only change something else; until
  now it refused. After going back to 0.6.1 such a stop is still there and counts, but 0.6.1 does not save changes to it.

### Fixed

- On the desktop the amount of the last fuel stop no longer runs into the price chart while a form is open beside the overview.

## [0.6.1] - 2026-12-24

### Added

- Movement: buttons and switches give under the finger, the marker of the navigation glides to the new place, and sheets and messages
  also leave with a movement. Nothing waits for it, and with "reduce motion" in the system nothing moves by itself.
- On the phone a sheet can be pulled down at its top to close it. If something typed would be lost, the app asks first.

### Fixed

- A station marked with the arrow keys stays marked when the list is refreshed a moment later.

## [0.6.0] - 2026-12-23

### Added

- A layout for the desktop, in windows from 1100 px:
  - A sidebar with the four places, all vehicles and the button for a new fuel stop. One click on a vehicle shows it. Below 1280 px
    the sidebar is a rail of icons, with the names as tooltips.
  - The overview has a larger chart of the pump prices, the last three stops and who the vehicle is shared with.
  - "More" shows its sections beside the open one, with the settings among them. Appearance, language and signing out are always
    in view. The export is a section of its own (`/settings/export`), and the defaults for new vehicles stand under "Vehicles".
  - The administration lists the users in a table; one opens beside it, and the table stays usable.
  - What comes from the bottom on the phone comes from the right edge here.
  - The history is a table with a search (station, tag, note) and the years. A fuel stop opens beside it, for reading and for
    editing, and the arrow keys, Enter and Esc work. Search and year stay in the address.
  - Several fuel stops at once: tick rows (Shift takes a range, Space ticks with the keyboard) or select all that match, then set
    their station, export them as CSV or delete them, with undo. If something could not be done, a report says what, why and
    what you can do. Whether a deletion distorts the consumption is asked once for all of them.
  - The search and the years can be exported as CSV, too.
  - A new fuel stop opens beside whatever page is shown, and you stay there after saving. Tab leads through the fields, Enter saves.
- "What's new": after an update everyone sees the most important changes once, on the overview, and never over the form for a
  stop. The list stays in "About Gefuel", with those of 0.5.0 and 0.4.0.
- "Install as an app" under "More": the steps for iPhone and iPad, Android and the computer, your own device first, and "Install now"
  where the browser offers it. A small card on the overview points to it on phones and tablets, from the second day and once there is
  a fuel stop; "Not now" counts on all your devices.
- Admins can change the instance's name, default language and default currency in the administration.
- The form for a fuel stop shows the consumption while you type, as soon as it can be calculated.
- API for the history as a table: the list of fuel stops can be filtered by year (`year`) and searched (`q`: station, note and
  tags, ignoring case and accents), gives up to 200 stops per page (`limit`) and says how many stops, litres and how much
  money match (`matching`) and which years there are (`years`). The month totals take the same filters.
- API: `POST /vehicles/{vehicle_id}/fuel-stops/batch` deletes, restores or sets the station of up to 200 fuel stops at once, with
  a result for every stop. The question whether a deletion distorts the consumption is asked once for all of them, and an
  undo takes its marks back.
- API: `POST /vehicles/{vehicle_id}/fuel-stops/gaps` says which stops a deletion of up to 5000 fuel stops would have to mark, and
  changes nothing.
- API: `POST /vehicles/{vehicle_id}/export.csv` exports chosen fuel stops as CSV.
- API: `news_seen` in `GET /me` and `PATCH /me`, the release whose list of changes a person has already seen; `news_releases` in
  `GET /me`, the releases that have a list.
- API: `created_at` and `install_hint_closed_at` in `GET /me`, `install_hint_closed` in `PATCH /me`.

### Changed

- Who may sign in with a password (with single sign-on) is now under "Administration" and no longer in the admin's own settings,
  on the phone too.
- The job that deletes old deleted entries for good now writes one line to the log at its first run after every start, also
  when there was nothing to delete, so that you can see that it runs.

### Fixed

- The history always starts with the newest 50 fuel stops when it is opened anew. If more had been loaded before, all of them could come back.

## [0.5.1] - 2026-12-23

### Fixed

- In the app on the iPhone's home screen the status bar stayed black in the dark theme. Now the page's colour continues into it,
  in both themes.

## [0.5.0] - 2026-12-23

### Added

- When the consumption would look too low without a fuel stop, deleting it asks first whether it was a real one. If so, the
  next stop is marked "a stop before this one is missing" along with the deletion and the stretch is left out; a stop entered
  twice is just deleted. "Undo" brings back the stop and takes the mark away. All other deletions stay immediate.
- API: `on_gap`, `next_stop` and `next_version` for `DELETE /vehicles/{vehicle_id}/fuel-stops/{stop_id}`, with the answer
  `409 consumption_gap`. Without them it deletes as before.
- "Help" in the tab "More" opens the user guide in the wiki, in a new tab; "About Gefuel" has the version, what's new, the source
  code, the licence and where to report a problem. These are links only: the app requests nothing from GitHub.
- `SOURCE_URL` (new setting, needs the new `compose.yaml`): whoever runs a modified version sets the address of its source code
  (AGPL, section 13). It is then linked in "About Gefuel", on the sign-in page and on the invitation page. API: `source_url`
  in `GET /me` and, only when set, in `GET /instance`.
- Documentation as wiki pages, kept in `docs/wiki/` and copied to the GitHub wiki with every release: installation, all
  settings, administration, single sign-on, exchange rates, updates, backups, troubleshooting, and a short user guide. The
  repo checks find dead links in them.

### Changed

- The app's version moved from the settings to "About Gefuel".
- The README is shorter; the details are in the wiki pages.

### Fixed

- Restoring a backup, as documented: into an emptied database. The old way kept the tables of a newer version, which then
  stopped the update of the restored database.

## [0.4.0] - 2026-12-23

### Added

- "Nearby" in the station field of the form for a new stop: one tap asks for the location and lists the vehicle's own
  stations within 5 km, the nearest first. For a new station the name is typed and the phone's place is saved with the
  stop, unless the location is inexact or the stop is from another time. The phone compares the distances itself: the
  location is sent only with a stop that is saved.
- API: `limit` of `GET /vehicles/{vehicle_id}/stations` goes up to 100.
- Automatic exchange rates: a fuel stop in another currency than the vehicle's gets the euro reference rate of the European
  Central Bank of its day (at weekends and on holidays the last one before, at most 7 days back). The form says which rate
  of which day is used and what was paid in the vehicle's currency; a typed rate always counts instead and is never
  replaced. When there is no rate, the form says why and asks for one. When editing, the saved rate stays; a button takes
  the rate of a changed date.
- The app fetches the rates from `https://www.ecb.europa.eu`, without any data of the instance or its users.
  `FX_PROVIDER=none` switches that off (new setting, default `ecb`).
- API: `GET /exchange-rates?from=&to=&date=`; `refresh_fx_rate` in the edit of a fuel stop. `fx_rate_required` now comes
  only when no automatic rate is found.
- Vehicles and fuel stops that were deleted more than 30 days ago are deleted for good, by an hourly job that starts 15
  minutes after the app. The audit log holds the counts (`deleted_data_purged`).
- Fuel stops can be logged without a connection: the app opens with the data of the last time, saves the stop on the
  device and syncs it by itself later, or with "Sync now". Until then it is marked "not synced yet" in the history and on its page,
  with a provisional consumption, and counted on the overview. No stop is stored twice, however often it is sent.
- A stop the server refuses later (odometer, exchange rate, a vehicle that is gone or read-only) stays on the device with
  the reason, to correct or to discard. Signing out warns while stops are not synced.
- Database: new table `exchange_rates`. Release 0.3.0 still runs on the updated database.
- Export: "Export" in the settings downloads all your data as a JSON backup (your vehicles with plates, the vehicles
  shared with you with your role, every stop; no passwords, second factors, sessions, tokens, sign-in providers or
  invitation links), and the settings and every vehicle's page download that vehicle's stops as a CSV file for a
  spreadsheet (UTF-8, comma, decimal point, ISO 8601 times, units in the column names, the currency of each row and the
  exact stored values). Text from other people that starts like a formula (`=`, `+`, `-`, `@`) gets a `'` in front in
  the CSV. In the app installed on the home screen the file goes to the share sheet ("Save to Files"), so there is no
  page to be stuck on. API: `GET /vehicles/{vehicle_id}/export.csv` (every role) and `GET /me/export.json`, written
  while they are read from one consistent snapshot; the backup has a JSON Schema,
  `backend/schema/gefuel-backup.v1.schema.json`.

### Changed

- API document: every operation has a name of its own (`operationId`); before, several were called `list`, `show` or
  `create`, which tools that generate clients refuse. Paths and answers are the same.

## [0.3.0] - 2026-12-22

### Added

- Pages for sharing: "Shared with" on a vehicle's page lists everyone with access and their role. The owner adds a person
  from the list of accounts (search, member or read-only), makes a link with QR code to copy, share or revoke, changes a
  role, removes someone or hands the vehicle over; members can leave. A link opens a page that shows who shares which
  vehicle; it is accepted with one tap, after signing in if needed. Admins find both ways to share as switches in the
  administration.
- Whoever loses access to a vehicle, or gets another role, while the app is open is told so in a short message.
- Sharing a vehicle with people who have an account (API), as a member or read-only member, in two
  ways: the owner adds someone from a searchable list of accounts (`/vehicles/{vehicle_id}/member-candidates`,
  `POST /members`), or sends a link (`/invitations`; single use, 7 days, revocable) that the other one accepts signed in
  (`POST /invitations/join`). Everyone with access sees the members; the owner changes roles, removes members and hands
  the vehicle to one of them (`/transfer`), staying as a member. Members can leave (`/leave`). Open links end when the
  vehicle is deleted or changes owner.
- Instance settings for both ways, for admins: `share_from_list` (off by default: owners would see the display names of
  all accounts) and `share_by_link` (on by default; switching it off ends the open links). `GET /me` tells the app which
  ways are on.
- `POST /invitations/check` also returns `kind`, `vehicle_name` and `role`.
- 15 vehicle types instead of 5 (new: small car, saloon, estate car, SUV, convertible or sports car, minivan or minibus,
  pickup, motorhome, lorry and tractor), each with its own icon. They are chosen from a sheet of pictures; "Car" stays
  preselected. The vehicle list and the vehicle switcher show the icon on a small tinted square.
- Plates look like plates in the vehicle list, the vehicle switcher and on the vehicle's page: the first one as a badge,
  with "+2" for the others. The switcher did not show plates before.
- API: `vehicle_kind` in vehicles and in the requests to create and edit them.
- The tab "More" and the user list of the administration show the display name, with the username small below it.
- Theme switch: "Appearance" (System, Light, Dark) in the tab "More". It applies at once, is saved in the account
  (`PATCH /me` with `color_mode`: `system`, `light` or `dark`; anything else is refused with `422`) so it follows the
  person to other devices, and is kept on the device so the first paint is right, also without a connection. If saving
  fails, the theme stays on the device, a message says so, and the choice is saved at the next load. The status bar
  colour and the native form controls follow the chosen theme, and "System" follows the system while the app is open.
- Fuel price links (`/prices`, "Fuel prices"): a page with services that show current prices, per country (Switzerland,
  Germany, Austria, France, Italy, Spain, Portugal, United Kingdom; Liechtenstein has none yet), each with its operator,
  its kind (official, motoring club, community, private) and the month it was last checked. Gefuel only links: it
  fetches, embeds, copies and sends nothing, and no referrer leaves. A service whose provider asks to be asked before it
  is linked (France) shows its address as text with a button to copy it. The country on top is the one picked on the
  device, else follows the vehicle's currency (CHF, GBP), for the euro the browser's language and then the time zone;
  tapping another country puts it on top and the device remembers it. Entries: a cell in "More" and a row at the end of
  the dashboard, which opens the service directly when the country has exactly one.
  An admin switches the page off for the instance (setting `fuel_price_links`, on by default, in the administration under
  "Fuel prices"); `GET /me` tells the app, which then shows neither entry.
- Frequently used stations: `GET /api/v1/vehicles/{vehicle_id}/stations?q=&limit=` lists the stations the vehicle's
  stops name, the most visited first, then the most recent (name as last written, coordinates of the newest stop that
  has some, number of visits, date of the last one). Nothing is stored: the list comes from the stops that are not
  deleted, so everyone a vehicle is shared with sees the same one. The same name is one station whatever its case or
  spacing, and several stations where the places are more than about 500 m apart; a stop without coordinates joins the
  nearest in time. `q` finds part of a name (`%` and `_` are ordinary characters); `limit` is 1 to 20, default 5.
- The station field of the fuel stop form (adding and editing) shows the most visited stations as suggestions as soon
  as it is reached, typing narrows them down, and one tap takes over the name and the saved coordinates. Stations of
  the same name show the date of their last visit. Another name afterwards, or an empty field, drops the coordinates.
  The field is a combobox for keyboard and screen readers (arrow keys, Enter, Escape) and a plain text field when the
  list cannot be loaded. A draft keeps the picked station with its coordinates, also over a reload and a retry after a
  lost answer.

### Changed

- The limit of 20 open invitations per user counts links to vehicles too.
- API: `vehicle_type` is deprecated. It keeps its five values for clients up to 0.2.0; an edit that sends only
  `vehicle_type` keeps the finer `vehicle_kind` unless it names another type.
- Database: new column `vehicles.vehicle_kind`. Release 0.2.0 still runs on the updated database: it shows such a vehicle
  with the closest type it knows (e.g. an estate car as a car) and keeps the finer type unless another one is chosen.
- The dark colours stand once in `:root[data-theme='dark']` instead of a media query. A small script in `index.html`
  (allowed by its hash in the Content-Security-Policy) sets the theme before the first paint.
- The station is no longer in "More details" of the fuel stop form: it stands below the odometer, so the suggestions
  are at hand. Its coordinates are part of the form's values; a draft written by version 0.2.0 has none and still opens.

### Fixed

- The token of an opened invitation link no longer stays in the state of the browser's history entry; before, only the
  address was cleaned.
- A sheet that was opened again the moment it closed could close by itself.

## [0.2.0] - 2026-12-22

### Added

- Consumption and currency calculations (`gefuel-calc` and `frontend/src/lib/calc`, shared test vectors in
  `testdata/calc/`): segments between full fills with a known odometer, partial fills, missed stops and stops
  without odometer, consumption per stop and per period, cost per 100 km; exchange rates (same currency, ECB cross
  rate, typed rate) and the conversion of the amount paid into the vehicle's currency.
- Form to log a fuel stop (`/add`): litres, total price or price per litre, odometer with the last reading and the
  distance since then, full tank, coupon, date and time; folded away: currency with a typed rate, amount paid, odometer
  unknown, missing stop, fuel type, station, tags, note. The calculated price and the amount paid follow the typing.
  Unusual values are pointed out and have to be confirmed once. What is typed is kept on the device until it is saved,
  per account and vehicle, and trying again after a lost connection never saves a stop twice. After saving, a short
  message on the dashboard names the consumption since the last full tank.
- Vehicle pages: the list (own and shared vehicles with type, role, fuel type, plates and the default vehicle), a form
  to add a vehicle (name, vehicle type, fuel type and prefilled currency; tank size, plate, purchase date and odometer
  optional), and a page per vehicle where the owner edits it, manages up to 10 plates, makes it the default vehicle or
  deletes it for everyone. Members see it without the controls. An edit that meets a change from another device keeps
  what was typed and names what differs.
- Vehicle type (`vehicle_type`: car, motorbike, moped/scooter, van or other; car unless chosen): each has its own icon
  in the switcher, the lists, the settings and on the vehicle's page. It never affects a calculation.
- Another fuel can be named ("E85", "HVO100"): a text field appears when "Other fuel" is chosen, and the name is shown
  instead (`fuel_type_other` of vehicles and fuel stops, up to 50 characters, only with `fuel_type` `other`).
- The setup wizard ends with adding the first vehicle, which can be skipped; without a vehicle the dashboard and the
  form for a fuel stop lead straight to adding one.
- Settings: default vehicle and currency for new vehicles. `GET /me` also returns the instance's currency
  (`instance_currency`) for the form.
- Vehicles (API): `GET`/`POST /vehicles`, `GET`/`PUT`/`DELETE /vehicles/{vehicle_id}` and the plates
  (`/vehicles/{vehicle_id}/plates`, up to 10 per vehicle, stored in capitals). Each vehicle has exactly one owner;
  members and read-only members (shared vehicles) come with the sharing in 0.3.0 and are already part of the schema and
  of every access check: no role gives 404, a role that is too low 403, and an instance admin sees no vehicle contents.
  Edits send the `version` they read (`409 version_conflict` with the current vehicle otherwise); deleting is soft
  (purged later) and ends open invitations to the vehicle. A new vehicle's currency is the user's default, else the
  instance's; it can change only while the vehicle has no fuel stops. Audited as `vehicle_created`, `vehicle_updated`
  (field names only) and `vehicle_deleted`.
- Default vehicle and default currency: `PATCH /me` takes `default_vehicle_id` (any vehicle the user can see, owned or
  shared) and `default_currency`; `GET /me` returns both. A user needs no vehicle; one who sees exactly one vehicle and
  has no default gets that one, and when the default vehicle is deleted, left or no longer shared, the only remaining
  vehicle takes its place, else none.
- Fuel stops (API): `GET`/`POST /vehicles/{vehicle_id}/fuel-stops`, `GET`/`PUT`/`DELETE
  /vehicles/{vehicle_id}/fuel-stops/{stop_id}` and `POST .../restore`. Members and the owner add, edit, delete and
  restore every stop of a vehicle, read-only members only read. The server calculates the price per litre or the total,
  the amount paid (coupon, or typed from the receipt) and the amount in the vehicle's currency; a stop in another
  currency needs a typed exchange rate for now (`fx_rate_required`). Odometer (or "unknown"), full or partial, missed
  previous stop, fuel type, station with optional coordinates, tags and note; every answer has the consumption a full
  stop closes. A create with a client-made ID can be repeated safely; an odometer that does not lie between its
  neighbours is refused with both of them (`odometer_out_of_order`); edits send their `version`. With a stop, also a
  deleted one until it is purged, the vehicle's currency is locked. Audited with IDs and field names only.
- `./dev upgrade-check`: starts the published image of the previous release, fills it with made-up data, updates it to
  this version and goes back to the previous release, checking data and sign-in each time. Part of `./dev ci` and of
  the checks on GitHub.
- `./dev migrate-check <dump>`: tries an update on a copy of a real backup in a throwaway database without network
  (health, row counts, constraints), without printing any contents.
- Dashboard with real numbers: the last fuel stop (amount paid, litres, price per litre, consumption), average
  consumption and cost per 100 km over the last 12 months (or since the first stop), days since the last stop, cost of
  the last 30 days and a line of the last 6 pump prices per litre. It refreshes when the app comes back to the foreground.
- Summary (API): `GET /vehicles/{vehicle_id}/summary?today=YYYY-MM-DD` with the dashboard's numbers, the last odometer reading
  and the last coupon, and `GET /vehicles/{vehicle_id}/fuel-stops/months` with stops and amount paid per month.
- History: the vehicle's fuel stops by month with the number of stops and the amount paid, each with litres, price per
  litre and the consumption or why there is none; older stops load on scrolling. A stop's page shows everything that is
  set, marks what was calculated and explains a missing consumption; members and the owner edit it there (all fields,
  the station's coordinates from the device's location on request) or delete it, which can be undone for 10 seconds.
- New look and app shell: tab bar with the add button in the middle (side navigation from 1100 px), a top bar with the
  vehicle switcher, glass bars, gradients and shadows in light and dark, all teal derived from one accent token. Solid
  surfaces with "reduce transparency" or without browser support. The settings, administration, login, setup,
  password and invitation pages are restyled.
- Vehicle switcher: a sheet with the vehicles you own or that are shared with you; choosing one makes it the default
  vehicle. The dashboard shows what is missing: no vehicle yet, no vehicle chosen, or no fuel stop yet. The
  statistics are a placeholder until their step.
- The tab "More" with vehicles, settings, administration, language and signing out (before on the start page).
- The settings show the app's version at the bottom. It comes from `GET /me` (`app_version`), so only signed-in users
  learn it.

### Changed

- All texts say "Fahrzeug" / "vehicle" instead of "Auto" / "car", and so do the API, the routes and the
  database: Gefuel is also for motorbikes, mopeds and others. The columns that 0.1.x prepared for cars stay
  unused for now.
- Going back to the previous release works from this version on: the app ignores migrations a later version has
  applied (and logs that the database is newer) instead of refusing to start; a changed known migration still stops
  it. Before updating from 0.1.x, take a backup: 0.1.0 to 0.1.3 do not start on the updated database, so the way
  back to them is that dump.
- "Back" in the settings and the administration is now at the top and leads to the tab the page was opened from.

## [0.1.3] - 2026-12-21

### Fixed

- "Back" in the administration and the settings goes up one level: from an opened user to the user list, from
  there to the dashboard. The opened user is a history entry of its own, so the phone's back gesture leads to the
  same place.

## [0.1.2] - 2026-12-21

### Fixed

- `deploy/compose.yaml`: the `init` step failed at every start after the first on hosts that refuse a `chown` on a
  file that is read-only on the host (Docker Desktop with VirtioFS, since 4.103), so the app did not start. It now
  changes owners and modes only where they differ, never replaces an existing `secrets/db_password` (an empty one
  stops the start with a message instead), and the one-off backup (`run --rm --no-deps -e BACKUP_ONCE=1 backup`)
  no longer runs `init` at all.

## [0.1.1] - 2026-12-21

### Added

- Settings: a "Profile" section shows the username and lets you change your display name (`PATCH /me`; the
  same rules as at sign-up; audited as `display_name_changed`).
- An account that signs in through single sign-on only can set a password (settings: "Set a password", needs
  the sign-in at the provider within the last 10 minutes), so it can also sign in with username, password and
  the second factor while the provider is down.

### Fixed

- Sign-up through single sign-on with an invitation: when the display name was left empty, the name the provider
  sends is used (else the username); it was the username before.
- The invitation page makes the two ways clear: account details first, then "Register with {provider}", then
  "Or with a password:" with its own button; the display name hint says which name the provider option uses.
- `deploy/.env.example` says that `OIDC_ISSUER`, `OIDC_CLIENT_ID` and `OIDC_CLIENT_SECRET` go together: with only
  some of them set, the app refuses to start.
- `./dev clean` runs when Docker's disk is short (the disk guard refused it, although it frees space).

## [0.1.0] - 2026-12-21

### Added

- Quick start: `compose.yaml` alone in an empty folder and `docker compose up -d` give a working instance on
  `http://localhost:8080`. Without settings, `SECRET_KEY` is generated once into `secrets/secret_key` (mode 0600,
  never replaced) and the database password into `secrets/db_password` by a one-shot `init` container; a value set
  in `.env` always wins. `PUBLIC_URL` defaults to `http://localhost:8080` with a warning. The log names where each
  secret came from, never its value. Back up `secrets/` together with the dumps.
- The install keeps its data in folders next to `compose.yaml` (`postgres/`, `secrets/`, `backup/`) instead of
  Docker volumes (`POSTGRES_PATH` can move the database to a named volume, e.g. on Docker Desktop); the backup
  script is part of `compose.yaml`, so no other file is needed. Both compose networks have explicit subnets
  (`GEFUEL_SUBNET`, `GEFUEL_INTERNAL_SUBNET`), so Docker never picks one that overlaps the LAN. `.env.example` is grouped from "try it" to a
  full setup, the image version is set with `GEFUEL_VERSION`, and the README has a quick start and a prompt for
  setting Gefuel up with an AI agent.
- Release workflows: a tag `vX.Y.Z` builds the image natively for amd64 and arm64, tests it with the quick start
  (`./dev quickstart`), publishes it to GHCR (`X.Y.Z`, `X.Y`, `X`, `latest`, with provenance and SBOM) and creates
  the GitHub release with `compose.yaml` and `env.example`; a weekly rebuild brings base-image updates to the
  newest release.
- UI polish: list rows and dividers share one left edge, text fields are visible (filled, bordered, focus ring), the provider name no longer wraps at its hyphen, and the German texts use "du" throughout.
- `./dev`: heavy commands wait for each other (one lock per machine, also across worktrees), and the development
  containers have CPU and memory limits, set in `.env`. Heavy commands refuse to start when Docker's disk is
  nearly full, `./dev clean` removes the Rust build cache, and the build output is kept smaller.
- Logo (a fuel pump with a heart on its display) in light, dark and small versions under `docs/`, and a README
  with logo, badges and a feature overview.
- Milestone M0 (project skeleton), so far: repository setup, development stack in Docker (`./dev`),
  Rust backend skeleton with PostgreSQL (configuration, logging, health endpoint, migrations, security headers,
  static serving of the web app), SvelteKit frontend skeleton with German and English messages, pricing
  calculations in Rust and TypeScript sharing one set of test vectors, and the quality gate (`./dev check`,
  `./dev test`, `./dev ci`, repo checks, dependency audit, pre-push hook).
- Installable app (PWA): web manifest, icons (favicon in light and dark, 192 and 512 px for "any" and "maskable",
  apple-touch-icon; made reproducibly by `./dev npm run icons`), and a hand-written service worker that keeps the
  app shell for offline start. It never caches `/api` or `no-store` responses, removes old caches on update and
  waits for the person to tap "Reload" in a small notice before a new version takes over.
- Production image (multi-stage, distroless, non-root, multi-architecture), example install with Docker Compose
  (hardened containers, optional nightly backup with 30 daily and 12 monthly dumps) and `./dev e2e` smoke test.
- Password login (Argon2id) with server-side sessions in a host-only cookie (30 days idle, 180 days at most),
  logout, password change (ends all other sessions) and a list of one's own sessions with sign-out.
  Cross-site requests and non-JSON bodies are refused; logins and password changes are rate limited per
  client and overall and paused after repeated failures, without revealing whether an account exists. Networks
  the owner logged in from before are not locked out by attacks from elsewhere. Usernames are ASCII and
  case-insensitive.
- Central access layer: every API route is public (a short, fixed list), for signed-in users or for instance
  admins, decided in one place; a session that must change its password can do nothing else. The API is
  described by an OpenAPI document generated from the code (`backend/openapi.json`, also served at
  `/api/v1/openapi.json`), with TypeScript types generated from it for the web app (`./dev openapi`).
- `GET /api/v1/instance` (public facts for the login page) and the audit log for instance admins.
- Continuous integration: GitHub Actions workflow (`checks.yml`) running `./dev ci` on amd64 and the
  production image with its smoke checks on arm64, on GitHub-hosted runners; `./dev outdated` lists newer
  versions of crates, npm packages, base images and pinned actions; `./dev check` lints workflows with actionlint.
- First run: the first start creates the instance admin `admin` with `INITIAL_ADMIN_PASSWORD`, or with a
  generated password printed once to the log (a line starting with `GEFUEL FIRST RUN`; replaced at every start
  until it is used). Sign-in page, forced password change (admins may pick another username there), setup
  wizard (instance name, default language and currency; two-factor sign-in, single sign-on and the first car
  follow in later steps) and a minimal start page with sign-out. Admin API for the instance settings.
- `gefuel admin reset-password <user>` and `gefuel admin reset-totp <user>` for whoever runs the container
  (`docker compose exec app /app/gefuel admin …`).
- Two-factor sign-in with TOTP (authenticator apps): set up in the settings or in the setup wizard (QR code drawn
  by the app, the secret as text and an `otpauth://` link for the same phone), confirmed with a code, with 10
  single-use recovery codes shown once (new ones can be made in the settings). A code is accepted once only;
  wrong codes are paused like wrong passwords, three wrong codes end the login, and after 100 wrong codes only a
  recovery code or a reset helps. After signing in, the start page says how many wrong codes were typed since
  the last sign-in. Setting it up needs the password typed within the last 10 minutes; switching it off needs
  the password and a code; both sign out the user's other devices. Admins can reset another user's TOTP (with
  their own password typed within the last 10 minutes; ends that user's sessions); `gefuel admin reset-totp`
  now removes it.
- Single sign-on with OpenID Connect (e.g. Pocket ID), configured with `OIDC_ISSUER`, `OIDC_CLIENT_ID`,
  `OIDC_CLIENT_SECRET` and `OIDC_NAME`; off without them. Authorization code flow with PKCE, state and nonce kept
  on the server and bound to the browser; the ID token is checked (signature with the provider's keys, fetched
  again when they rotate, issuer, audience, expiry, nonce). Users connect their provider account in the settings
  or the setup wizard (needs the password typed within the last 10 minutes) and can disconnect it, unless it is
  their only way to sign in; accounts are never matched by email. Linking asks the provider for a new sign-in.
  A sign-in through the provider asks for no Gefuel TOTP code; it counts as the step-up only when the person
  signed in at the provider just now. Users can also confirm a step-up through the provider instead of the
  password. Admins can limit the password form to admins (break-glass setting; asks first when users without
  single sign-on would be locked out); `gefuel admin enable-password-login` opens it to everyone again.
- Invitations to the instance: an admin (or every user, if the new setting "invite new users" is "everyone")
  creates a link that works once within 7 days and shares it; there is no email. The invited person picks a
  username and a password, or signs up through the single sign-on provider, and is signed in. The token stays out
  of server logs, the audit log, the address bar and the Referer header; wrong, used, revoked and expired links
  get the same answer, and the invitation page is rate limited like the login. Open invitations can be listed and
  withdrawn; they end for good when their creator is disabled, gets a password or TOTP reset, or loses the admin
  role while only admins may invite. Official-sounding usernames (`admin`, `support`, …) are reserved for new
  accounts, and names and notes refuse invisible characters (bidi overrides, zero-width characters). New optional
  setting `OIDC_SIGNUP` (`invited` by default; `open` gives every unknown identity of the provider an account at
  its first sign-in).
- Administration page with the user list (role, sign-in methods, last activity): admins can disable and enable
  users (disabling ends their sessions), grant and remove admin rights, set a one-time password and reset
  two-factor sign-in. Every change needs the password typed (or a sign-in at the provider) within the last 10
  minutes and is audited; the last enabled admin, and under break-glass the last admin with a password, cannot be
  disabled or demoted. Another admin's password or TOTP cannot be reset by an admin (remove the role first, or use
  the host command line); this now also applies to the TOTP reset.
- New required setting `SECRET_KEY` (32 random bytes in base64, e.g. `openssl rand -base64 32`): it encrypts the
  TOTP secrets and keys the recovery code hashes. Add it to an existing `.env` (the development `.env.example`
  has a public development key, accepted only for a `PUBLIC_URL` on localhost).
