# Gefuel concept

Gefuel is a self-hosted, phone-first fuel log that also tracks other vehicle expenses, to show what driving a vehicle really costs. It is fast at the pump (a stop in under 15 seconds), modern on the desktop, and available in German and English. Users can share vehicles with each other. It is built for a household first and installable by anyone later.

## Goals

- Log a fuel stop quickly and see recent fuel prices at a glance.
- Overview of all expenses of a vehicle or several vehicles.
- Several users manage the same vehicle, by inviting each other.

## Non-goals

- No business fleet manager; Gefuel stays a personal/household app.

## Success criteria

- A fuel stop is logged in under 15 seconds at the pump.
- The statistics are checked monthly and the numbers can be trusted.
- No vital information is forgotten when entering data or reading stats.

## Files

- [users-and-access.md](users-and-access.md): users, roles, sign-in, setup wizard
- [flows.md](flows.md): core flows
- [scope.md](scope.md): MVP vs later, milestones
- [data-model.md](data-model.md): fields and calculations
- [statistics.md](statistics.md): statistics, dashboard, widget API
- [access-keys.md](access-keys.md): access keys for other programs and the dashboard widget (0.25.0)
- [ux.md](ux.md): look, phone rules, languages, help
- [architecture.md](architecture.md): stack direction
- [security-and-privacy.md](security-and-privacy.md): requirements
- [operations.md](operations.md): backups, releases, workflow, testing, licence
- [research/](research/): import formats; stations, maps and fuel prices (sources linked)

The concept is the source of truth; app and concept are kept in sync both ways. Name: Gefuel (Fuel + Gefühl); logo: a fuel pump whose display shows a heart, with two price lines below it (`docs/logo-light.svg`, `docs/logo-dark.svg`; a simplified drawing without the price lines for 32 px and below, `docs/icon-small.svg`). Colours: teal `#007A7A` (dark mode `#3FD0CB`) as the interface accent and logo colour, coral `#F2644A` for the heart.

## Decision log

Newest first.

| Date | Decision | Why |
|---|---|---|
| 2027-01-01 | Access keys for other programs (0.25.0): read only, two kinds (the dashboard's numbers of one vehicle; everything one can see), at most 1 year with a reminder, on unless an admin switches them off; the next due date in the widget only when switched on for the key (see [access-keys.md](access-keys.md)) | A dashboard or script needs no password, and a key shows nobody more than they see already |
| 2026-12-27 | Reminders by mail, Telegram and Discord (0.14.0): one channel of each kind per person, off until an admin switches the kind on; a mail address is confirmed by a code that is typed, not by a link; every mail ends with one click without signing in (see [architecture.md](architecture.md) "Mail, Telegram and Discord") | Their providers can read them, so nobody gets them unasked; a link would open Safari instead of the installed app on an iPhone |
| 2026-12-27 | Plain `http://` at a private IP address (0.13.2): only when `PUBLIC_URL` says so, not for names or public addresses, with a warning in the log and for admins (see [security-and-privacy.md](security-and-privacy.md)) | People try an app at home by IP address first; a refused sign-in there looked like a wrong password |
| 2026-12-26 | Push messages (0.13.0): each person switches them on per device; a message says only that something is due unless the person wants details; only the push services of the four browser makers; the key for them is derived from `SECRET_KEY` (see [architecture.md](architecture.md) "Push messages") | A lock screen is read by others; nothing more to set up or back up |
| 2026-12-26 | When a vehicle is handed over, contracts and dates that only the owner saw go along to the new owner; the app says so before | They belong to the vehicle; whoever wants to keep one private deletes it first |
| 2026-12-26 | Dates, contracts and the inbox (0.12.0): one kind of thing, the plan, that a cost completes; contracts are visible to the owner alone unless shared; one switch per vehicle for reminders, on for the owner; the inbox is read by being seen and nothing is ticked off there; the app enters repeating payments where asked and marks them; with costs switched off plans rest, too (see [architecture.md](architecture.md) "Plans, reminders and inbox") | Two lists of open things would disagree; nothing the app says gets lost, also without push |
| 2026-12-26 | Costs start quietly: the form for a fuel stop stays one tap away and unchanged, the history offers its filter only once the vehicle has a cost, an admin can switch costs off and each person can hide them (see [ux.md](ux.md) "Costs") | Whoever only logs fuel must not pay for it with a tap |
| 2026-12-25 | Costs besides fuel: a switch "Fuel stop, Costs" above the form instead of a fifth tab; one history for both with a filter; the tab "Statistics" becomes "Costs", the first tab stays "Overview" (names and places may still change); a payment counts on the day it was made | One place for what was paid; the total of a month answers "what did December cost?" |
| 2026-12-24 | Fuel stations and places of Europe come with the image; the map's picture is chosen by the admin: none (default), maps of single countries fetched onto the own server with a button, or live from OpenStreetMap; the user's own name wins, linked by the OpenStreetMap ID (see [architecture.md](architecture.md) section 10) | Works without setting anything up and tells nobody where a user is, unless an admin decides otherwise |
| 2026-12-23 | After the desktop: 0.7.0 fields each user chooses, trip meters and small additions; 0.8.0 stations on a map; 0.9.0 import from spreadsheets; then M2 (see [architecture.md](architecture.md) section 13) | The fields must exist before old data with them can be imported, and the cost entries of M2 use the same settings |
| 2026-12-23 | Picking a gas station on a map, and setting an own pin, moves from M3 to 0.8.0, before the vehicle costs; prices on the map stay in M3 (see [ux.md](ux.md) and [architecture.md](architecture.md) section 10) | Needed when logging a stop later, away from the station |
| 2026-12-23 | Desktop from 1100 px: a sidebar with the vehicles and the history as a table, nothing but a table; sheets at the right edge; several stops at once with an honest report; no letter shortcuts; a choice of columns and their widths later (see [ux.md](ux.md) and [architecture.md](architecture.md) sections 5 and 8) | Comparing and correcting needs density, the sidebar keeps the phone's character and every vehicle in view |
| 2026-12-23 | Wiki in the repo (`docs/wiki/`), copied to GitHub's wiki with each release; "Help" and "About Gefuel" in "More"; `SOURCE_URL` for modified versions, then also linked before the sign-in (see [ux.md](ux.md) "Help" and [architecture.md](architecture.md) sections 8 and 9) | Pages are checked and reviewed like code and describe the version people run; the AGPL asks a modified version to offer its source to everyone who uses it over the network |
| 2026-12-23 | Deleting a stop asks only when the consumption would look too low without it, and offers to mark the next stop as "a stop before this one is missing"; the server decides that and does both at once (see [architecture.md](architecture.md) section 5, "Deleting a stop") | A lost stop falsifies the consumption unnoticed, a deleted duplicate corrects it; only the user knows which it is |
| 2026-12-23 | Offline: every new stop goes through an outbox on the device, also with a connection; only the server's answer with that very stop takes it out; signing out keeps waiting stops for their owner; an ended session clears the copies, not the stops (see [architecture.md](architecture.md) section 8) | One way for all cases is easier to trust than two, and a stop typed at the pump may exist nowhere else |
| 2026-12-22 | Final deletion after 30 days: hourly, first 15 minutes after a start, one transaction, a restore that comes first wins, only counts are logged; a vehicle takes all its stops along (see [architecture.md](architecture.md) section 4) | It is the only code that destroys user data; every doubt is decided for keeping |
| 2026-12-22 | ECB rates: asked for only when something is missing, the history file on demand, strict reading, `FX_PROVIDER=none` ignores stored rates too; an edit takes a new ECB rate only on request (see [architecture.md](architecture.md) section 5) | Few requests, no half-read file, saved numbers do not move |
| 2026-12-22 | "Nearby" for gas stations in two parts: in 0.4.0 the vehicle's own stations by distance, compared on the phone; any station, from OpenStreetMap, in M3 (see [architecture.md](architecture.md) section 10) | The stations used regularly are recognised soon, without map data and without sending the location anywhere |
| 2026-12-22 | 15 vehicle types with an icon each, chosen from a sheet of pictures instead of the native picker; "Car" stays preselected; all icons in the same teal on a small tinted square. A photo (after M1) is added on the vehicle's own page only and never replaces the icon | A picture is recognised faster than a word, and the list says at a glance which vehicle is which; the icon stays the constant sign of a vehicle |
| 2026-12-22 | Plates are shown as a plate badge (white, dark narrow text, the same in both modes, no national emblems): the first one, "+2" for more | Easy to spot, and right for every country |
| 2026-12-22 | The finer vehicle types live in a new column `vehicle_kind` and in an API field of the same name; `vehicle_type` keeps the five values of 0.2.0 (see [architecture.md](architecture.md) section 4) | The previous release and apps still cached on a phone must read and write every vehicle |
| 2026-12-22 | Station prices in M3: newest pump prices from all users of an instance without naming anyone, on a map, off by default; official prices for Germany, France and Italy stay optional for later; the TCS radar is only linked (see [statistics.md](statistics.md)) | Users of an instance see where fuel is cheap; a station and a time tell where someone was, so the admin decides |
| 2026-12-22 | Two ways to share a vehicle, each switched on or off by an admin: from a searchable list of accounts (off by default) and by link (on by default); an account always comes first, a vehicle link never creates one | Short for a private instance, and a public one does not reveal its users |
| 2026-12-22 | After a transfer the old owner stays as a member; everyone with access sees the member list (names and roles); a link never changes an existing role; adding, inviting and transferring need a recent sign-in (see [architecture.md](architecture.md) section 7) | People who share a vehicle know each other; a borrowed unlocked phone must not give a vehicle away |
| 2026-12-21 | Vehicles have a type (car by default, motorbike, moped or scooter, van, other) that only chooses the icon; fuel type and vehicle type are native pickers; "other fuel" can be named (`fuel_type_other`, on vehicles and stops) | A motorbike should look like one without an extra tap for everyone else; a picker is familiar and compact, a block of options did not look tappable |
| 2026-12-21 | "Vehicle" also in the database, the API, the routes and the code, before the first release with vehicles; the unused columns 0.1.x released (`default_car_id`, `invitations.car_id`) stay until 0.3.0 at the earliest, new ones stand next to them; no old API names are kept | Nothing released uses the old API names yet, later every client would; the previous release must stay startable on the new schema |
| 2026-12-21 | All texts say "Fahrzeug" / "vehicle" instead of "Auto" / "car"; code, API and routes follow in a separate step | Gefuel is also for motorbikes, mopeds and other vehicles |
| 2026-12-21 | Car pages: adding is its own page with three fields, the rest folded away; an edit conflict is merged field by field and named; deleting is final in the app; the app's version is told to signed-in users only (see [ux.md](ux.md), [architecture.md](architecture.md)) | Quick to start, and nothing typed or changed elsewhere is lost silently; a public version helps attackers |
| 2026-12-21 | Fuel stops API: members change every stop of a car; deleted stops keep the currency locked until the purge; a repeated create is recognised by a hash of the request and every other use of a known ID has a defined answer that tells nothing about other people's stops; equal odometer readings are allowed (see [architecture.md](architecture.md) section 4) | A retry after a lost answer must be safe even when someone edited the stop meanwhile; a restore must never bring back rates that point to another currency |
| 2026-12-21 | Look: balanced phone layout with the rich finish (glass bars, gradients, layered shadows, two-colour wash, glow ring on the add button), every finish value in one token block; the labelled "Log a fuel stop" button only while a car has no stop; own inline icons instead of an icon package; see [ux.md](ux.md) and [architecture.md](architecture.md) section 8 | Chosen from mock-ups, "for now": a calmer finish must be a change of values, not of components; with stops the round add button is enough |
| 2026-12-21 | Exchange rates: the same currency always gives rate 1, a typed rate wins over the ECB rate, and both ECB rates of a cross rate come from one publication date; a period's money counts every stop by its own date, its consumption and cost per 100 km only the valid segments ending in it (see [architecture.md](architecture.md) section 5) | A cross rate from two different days was never published; money spent stays complete even where consumption cannot be measured |
| 2026-12-21 | Who sees which car is one database view (`car_access`); the default car is kept by one database function run from triggers (a visible default stays, else the only visible car, else none); a user may have no car; car audit entries carry IDs and field names only | Delete, leave, remove, transfer and purge all change visibility, and none of them can forget the rule; admins read the audit log but never see car contents |
| 2026-12-21 | M1 build order in three releases: 0.2.0 log stops online, 0.3.0 family sharing, 0.4.0 job runner, exchange rates, offline and export; see [architecture.md](architecture.md) section 13 (reviewed independently) | Real stops can be logged early and sharing follows right after; offline comes after sharing because its error handling depends on roles |
| 2026-12-21 | Display name editable in the settings (`PATCH /me`); a provider sign-up with an empty display name takes the provider's `name`, else the username; the invitation page offers the provider and the password as two clearly separate ways; a provider-only account can set a first password after the step-up | A first install showed the optional display name was easy to miss and could not be fixed later; a second way in must not depend on the provider |
| 2026-12-21 | Quick start without settings: `SECRET_KEY` generated into `secrets/` (env always wins), database password written by a one-shot `init` container, `PUBLIC_URL` defaults to `http://localhost:8080` | Trying Gefuel is one file and `docker compose up -d`; a generated key is never replaced, so it cannot be lost by a restart |
| 2026-12-21 | Install data in bind-mounted folders next to `compose.yaml` (`postgres/`, `secrets/`, `backup/`); `POSTGRES_PATH` can switch the database to a named volume | Visible, easy to back up and move; Docker Desktop's shared folders do not keep owners reliably for PostgreSQL |
| 2026-12-21 | The backup script lives inside `compose.yaml`; releases attach `compose.yaml` and `env.example` | The install needs no other file; the quick start downloads the files of the newest release |
| 2026-12-21 | Release images built natively per architecture and tested with the quick start before publishing; weekly rebuild of the newest release on the newest distroless digest | Nothing untested is published; base-image fixes arrive without a new version |
| 2026-12-21 | First releases are v0.x; v1.0.0 after M4 | Early installs get updates through the `0` tag before the fuel log is complete |
| 2026-12-21 | Logo: fuel pump with a heart on its display and price lines; a simplified drawing for small sizes; teal with a coral heart | Chosen from six mock-ups; readable as an app icon and at 16 px |
| 2026-12-20 | Dependabot alerts only, no update pull requests; updates via a local `./dev outdated` | Its pull requests would create branches on GitHub |
| 2026-12-20 | A stop with unknown odometer counts its litres but is not a measuring point | Keeps consumption exact instead of dropping a whole stretch |
| 2026-12-20 | Car currency changeable only while the car has no stops; each stop keeps its own currency | Stored exchange rates point to the car's currency |
| 2026-12-20 | Amount paid can be typed instead of calculated | Receipts can differ by a cent |
| 2026-12-20 | OIDC login skips Gefuel's TOTP; sessions 30 days idle, 180 days at most | The identity provider secures its own login; few logins on the phone |
| 2026-12-20 | Money and quantities as exact decimals, never floating point | Sums and comparisons must be exact |
| 2026-12-20 | Technical design in [architecture.md](architecture.md) | Base for M0 and M1 |
| 2026-12-20 | Odometer is required for a normal stop; it can be marked unknown for a stop added later | Consumption needs distance |
| 2026-12-20 | Several cars per user are MVP, with a default car and a switcher in the top bar | Households own more than one car |
| 2026-12-20 | Plate is optional; a car can have several plates | Swapped or seasonal plates |
| 2026-12-20 | Coupon: user types pump total and coupon value per litre (default 0.05 in the main currency unit); app shows the amount paid before saving | The user can check the paid price before logging; stats use what was really paid |
| 2026-12-20 | Each stop stores its currency and the exchange rate to the car's currency on that day (ECB-like free daily rates, or typed in); stats in the car's currency | Fuelling abroad must give comparable numbers |
| 2026-12-20 | Reminders go out as web push to the installed PWA; email and Telegram later | No SMTP or bot setup needed for the MVP |
| 2026-12-20 | Instance admin role besides per-car roles; sign-up by invitation or OIDC first, open sign-up later with legal pages; first-run setup wizard with a default `admin` user | Safe by default, easy first install |
| 2026-12-20 | Licence AGPL-3.0-or-later; name "Gefuel" and logo excluded (all rights reserved) | Changes to hosted copies must be shared; the brand stays protected |
| 2026-12-20 | No branches on GitHub; only `main` | Share results, keep work in progress private |
| 2026-12-20 | Backups: nightly dumps kept 30 days plus 12 monthly; dashboard widget shows days since last stop and the last stop's litres and price; custom colours and editable dashboard after the MVP | Small irreplaceable data; keep the MVP focused |
| 2026-12-22 | Short gate before a push (about 15 minutes), full check on GitHub after it; `main` may be red there until a fix is pushed, a release needs the green full check of its commit | The full check took about 90 minutes on one machine and grows with every feature |
| 2026-12-20 | CI on GitHub-hosted runners | Free for public repos, no own runners to maintain |
| 2026-12-20 | Stack "full": Rust/Axum, SvelteKit PWA, PostgreSQL, API-first | Fast, typed, secure; native iOS/Android apps can follow on the same API |
| 2026-12-20 | Milestones M0 to M4 (see [scope.md](scope.md)) | Each ends in something usable |
| 2026-12-18 | Public GitHub repo, only `main` pushed, local development branches | Share the result, keep work in progress private |
| 2026-12-18 | Inspired by LubeLogger's feature set (ideas only, no code) | Features fit; no code reuse |
| 2026-12-18 | Own app instead of existing fuel-log apps | Some need a subscription, some are not phone-friendly |
| 2026-12-18 | Working title Gefuel (Fuel + Gefühl) | Short, memorable |
