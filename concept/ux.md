# UX, design and language

## Look

- iOS-native look, simple, modern, natural; reference: the Apple Health app.
- Default colour: bright teal. Custom colours after the MVP, later perhaps more of the app's look (not only colours).
- Light and dark mode, following the system by default; a switch in "More" (see "Theme" below).
- Chosen on 2026-12-21 from mock-ups: a balanced phone layout with the rich finish. The finish may become calmer later;
  its values are therefore kept in one place (see [architecture.md](architecture.md) section 8, design system).
  - Bold and calm at once: large titles (34 px), key numbers in rounded, heavy digits (60 px on the hero card, 30 px on
    tiles and in the form, 26 px in the history), everything else in the system font.
  - One dark teal hero card per page (last stop, empty states, the chosen vehicle) with a gradient, a light sheen and a
    light edge; the form's footer with the calculated price is the same teal. All other content sits on light cards
    with rounded corners (16 px) and soft, slightly teal shadows.
  - The page has a faint two-colour wash at the top; the bars, the sheet and the form footer are glass above it.
  - Tab bar with rounded top corners, the active tab in a tinted capsule, and the round 64 px add button standing out
    of its middle with a glow ring. The top bar shows only the vehicle switcher (a pill) until the page scrolls; then it
    turns to glass and shows the page title small.
- The labelled button "Log a fuel stop" is on the dashboard only while the vehicle has no stop yet. Afterwards the add
  button in the tab bar is enough.
- The app shows real data only: an empty state says what is missing and what to do, never sample numbers.

## Theme

- **Switch**: "Appearance" (German "Darstellung") with three options, System, Light, Dark (German: System, Hell, Dunkel),
  a segmented control in the tab "More" above the language, so it is two taps away. It is the only place for it. It
  applies at once, with no save button and no reload; arrow keys change it like any radio group.
- **Saved in the account** (`users.color_mode`, `PATCH /me` with `color_mode`: `system`, `light` or `dark`; anything else
  is `422`; no audit entry, as it is a display preference), so it follows the person to other devices. It is also kept
  on the device, so the first paint is right and so is a start without a connection.
- **Which value counts**: until the account is loaded and on the pages without an account (login, setup, invitation),
  the device's. Once the account is loaded, the account's, and the device takes it over. The one exception is a choice
  that could not be saved yet (no connection, server error): the page says "The appearance applies to this device only:
  it could not be saved to your account.", the theme stays, and the choice is saved again at the next load, as long as
  the same account is signed in. *Why: the newest choice is the person's.*
- **Signed out, and another account on the same device**: the login page shows the device's last choice, nothing of the
  account is readable (the device keeps only the bare word `system`, `light` or `dark`, and the id of an account whose
  choice is unsaved). Someone else signing in gets their own account's choice at once.
- **Status bar** and `color-scheme` follow the chosen theme, also while "System" is chosen and the system changes. The page
  starts in exactly the bar's colour across its whole width and fades into the wash below, so there is no edge. The colour is set
  twice, as `theme-color` and as the background of `<html>`. *Why: the app on the iPhone's home screen takes the second one.* The app
  does not draw under the bar. *Why: the bar's text would then always be white, unreadable in the light theme.* The favicon stays tied to the browser's own theme (its tab bar does not follow the page).

## Form for a fuel stop

- Order: litres, total price or price per litre (a switch above the field), price, odometer; then the station; then
  full tank, coupon, date and time; then "More details", folded: currency and exchange rate, amount paid if the receipt
  differs, odometer unknown, missing stop before this one, fuel type, tags, note. What is filled in or rejected there
  unfolds it.
- The station stands outside the fold, in a group of its own after the numbers: the stations used before must be one tap
  away, and the field (one row, the list only while it is used) does not push the save button, which stands in the
  footer.
- The station field is a combobox. Reaching it opens a flat list of the most visited stations (up to 5) right below the
  field, scrolled into view above the footer: name and "Visited 3 times, last on 15 Nov 2025" on each row, rows of at
  least 44 px, a solid surface without blur. Typing narrows it, a tap or Enter takes a station over (name and place),
  Escape or leaving the field closes it. Stations of the same name are told apart by the date. A small note says that
  the place is saved too. Without a list (no answer, no stations yet) it is an ordinary text field.
- The exchange rate (only for another currency) is a field with one text below it: "If you leave this empty, the ECB rate of
  13 Mar 2026 is used: 0.9412.", "Your entry is used. ECB rate of ...", or why there is none and that it has to be typed.
  Next to it, or below it on a phone, the amount paid in the vehicle's currency, live. When editing it names the stored rate and its day.
- "Nearby" (0.4.0) is the first row of that list, a button with the pin icon, also when the vehicle has no station yet. Not
  in the form for editing: that is mostly done elsewhere, and it has "Use my location".
  - The browser asks for the location only on this tap. While it looks, the row says so; the rest of the form stays usable.
  - Then the list shows up to 5 of the vehicle's stations within 5 km, the nearest first, each with its distance ("120 m",
    "1.3 km") instead of the visits. A tap takes the station over with its saved place, not with the phone's.
  - None within 5 km, or a new one: "None of your stations is nearby. Type the name, the place is saved with it." A name
    typed after that gets the phone's location, with the same small note as for a picked station and a way to remove it.
    So does a name that stood there without a place when the button was tapped. Once the name has the place, the button
    is gone until the place is removed.
  - The place is not saved when it would be wrong: the location is less exact than 200 m, or the stop's time is more than an
    hour away from the moment the location was taken. The form then says that only the name is kept. The stations nearby
    are listed all the same.
  - An answer that comes late never replaces what was typed or picked meanwhile.
  - The location stays in the open form until the stop is sent: a form that is closed before and comes back has the name
    only.
  - Refused, not found or not in time: a short text says why, and the list of the most visited stations is back. It is
    also back when the field is reached again.
- The footer shows the calculated price per litre (or total) and the amount paid while typing, and the save button. It
  stands on the keyboard of the phone, then on one line, and never covers the field that is being typed in.
  With very large text on a small phone it would hide the form: then it stands at the end of the form instead.
- Hints and warnings appear when a field is left, not at every key. Errors stand at their fields, the first one gets the
  focus; an odometer that does not fit names the stops before and after it with date and reading.
- The vehicle stays in the top bar while scrolling.

## Stops that are not synced yet

- Dashboard, above the last stop: a light card with the crossed-out cloud, "2 fuel stops not synced yet" and "Sync now"; no card
  when nothing waits. Without a connection the card also says that the numbers are old, and there is no second notice. Above it "Please check": one row per refused stop with amount, day, vehicle and the reason in plain words; a
  tap opens it.
- History: the stop stands where it belongs in time, with the pill "Not synced yet" (cloud, amber) or "Please check" (red
  outline) in place of the consumption.
- Its page: the same as for a stored stop, with the state and "Sync now" above and the consumption marked as provisional.
  A refused one shows the reason above, and at the end "Correct" and "Discard".

## History and a stop's page

- History: one card of rows per month, the month's number of stops and total above it. A row shows the amount paid large,
  one pill (the consumption, or in an outlined pill why there is none), litres, paid price per litre and the day.
- A stop's page is for reading: the teal card with the amount paid, below it the plain reason if there is no consumption,
  then groups for the fill-up, the price and the rest. Only what is set has a row; what the app calculated says so. A stop
  in another currency shows the rate, where it came from, and the amount in the vehicle's currency.
- "Edit" and "Delete" stand at the end of the page; who may only read sees neither.

- **Deleting** happens at once, with "Undo" in the message. Only when the consumption would look too low afterwards, a sheet
  asks first whether this was a real fuel stop. Its two answers have the same weight: "Yes, delete and leave the stretch
  out" and "No, just delete" (entered twice or by mistake); below them "Cancel". Close button, Escape, the area beside it
  and the back gesture cancel too, and the focus returns to "Delete". *Why a question about the stop and not about
  the calculation: that is what the user knows.*

## Messages

- One short message at the bottom, above the tab bar and never over its add button, e.g. after saving. It is announced to
  screen readers, stays about 6 seconds, waits while it is hovered or focused, can be closed and may have one button
  (undo).

## Phone rules

- Mobile-first, installable PWA from the first version (own icon, no browser bars).
- Everything tappable is at least 44 px; inputs use 16 px text so iOS does not zoom.
- Number keypads or number/date/currency rollers where sensible; no dropdowns for things typed daily.
- Few fixed breakpoints, tested on a real phone, also sideways.
- Accessible (contrast, labels), checked automatically in tests.

## Languages

- German first, English second; others maybe later on demand.
- All texts in translation files from day one, never hard-coded; a test checks both languages have the same keys.
- Code, comments, docs, changelog and commit messages in English.

## Wording: vehicles

- Gefuel is also for motorbikes, mopeds and other vehicles: texts, code, API, routes and this concept say "vehicle"
  ("Fahrzeug" in German). "Car" ("Auto") is only the name of one vehicle type.

## Vehicles in the app shell

- The vehicle switcher at the top opens a sheet with the user's vehicles (with the icon of its type, the fuel type,
  whose vehicle it is, the first plate, the role on a shared vehicle); a tap makes one the default vehicle. From there
  also: add a vehicle, manage all vehicles.
- Without a vehicle the dashboard offers "Add your own vehicle", which leads straight to the form, and says that a
  shared vehicle appears by itself once its owner shares it; the app looks again whenever it comes back to the
  foreground. The add button is dimmed.

## Vehicle pages

- The list shows every vehicle the user sees: the icon of its type, fuel type, whose vehicle it is, the first plate, the
  role on a shared vehicle and which one is the default.
- Adding a vehicle asks for the name, the vehicle type (starts as "Car"), the fuel type (never preselected) and the
  currency (prefilled). The fuel type is a native picker, so an iPhone shows its own roller. "Other fuel" opens a text
  field right below to name it (optional); the text is dropped when another fuel is saved, but comes back when
  "Other fuel" is chosen again before that. Everything else is folded away as "More details (optional)", with room
  for one plate; more plates are added on the vehicle's page. Saving or cancelling leads back to where "add" was tapped.
  A second vehicle does not become the default by itself; a switch in the form does that.
- The vehicle type is chosen from pictures (approved mock-up, 2026-12-22): its row shows icon and name and opens a sheet
  with the 15 types in three columns, fewer when the names need the room. One tap chooses and closes; the chosen type is
  also marked by a check mark and bold text. "Car" is preselected, so nobody has to open the sheet to add a vehicle.
  With a keyboard the arrow keys move between the pictures, Enter or Space chooses.
- The vehicle type only chooses the icon (and allows motorbikes and mopeds a lower consumption before the form asks);
  every type has its own. "Other" and "no vehicle" get a neutral one (a steering wheel).
- In the list and in the switcher the icon stands on a small tinted square, always in the same teal: no colours per
  vehicle.
- Photos come after M1. A photo is only added on the vehicle's own page and never replaces the icon: the list and the
  switcher always show the icon.
- Plates look like plates: a white badge with dark narrow text, a white rim and a dark line inside it, the same in light
  and dark mode; no coats of arms, flags or country strips. The list, the switcher and the teal card show the first
  plate and "+2" for the others; without a plate there is no empty line. A plate that is too long is cut with an
  ellipsis there, never in the plates section of the vehicle's page. Screen readers hear it once, as a sentence
  ("Plate ZH 123 456, 2 more").
- A vehicle's page shows its details to everyone; only the owner has the controls: edit, plates (add, change, order with
  arrow buttons, remove), delete. Everyone can make it their default vehicle. Members read who can change it.
- Deleting asks first and says that the vehicle disappears for everyone it is shared with and that this cannot be
  undone. The app has no way to restore a vehicle, so no text may hint at one.
- When a vehicle changed on another device while its form was open, nothing is saved yet: the form keeps what was typed,
  takes the current value where nothing was typed, and names every field that differs. The user saves again or takes
  the current values. A fuel and its typed name count as one field.
- A vehicle that is gone (deleted, or no longer shared) says so on its page and leads to the list. Anywhere else a short
  message names the vehicle and says that it is gone, or that the role is another one now.

## Sharing a vehicle

Chosen on 2026-12-22 from mock-ups.

- "Shared with" on the vehicle's page: one card with everyone who has access, a circle with the initials, the name, "(you)"
  at one's own, and the role as a pill (owner filled, member tinted, read-only outlined). Everyone sees it; the owner's
  rows open a sheet. Below it for the owner "Add a person" and "Create a link", each only while its way is on, or a note
  that an admin has switched sharing off; for members "Leave the vehicle".
- Sheet "Add a person": search field, the list right away (it scrolls by itself, so role and button stay in view), role with
  one line that explains it, a button with the person's name. Nobody is chosen in advance. The username stands only under
  people with the same name. The keyboard does not open by itself; when it is open, the sheet stands on it.
- Sheet "Link to share": QR code (always dark on white), until when it works, the address, copy and share (where the phone
  has a share sheet), and the open links with "Revoke".
- Sheet "Change access": the role counts as soon as it is tapped; removing asks in the same sheet; handing over is a block
  of its own below a line and asks once more.
- The page of a link to a vehicle: who shares which vehicle, the role with its explanation, one button.
- Administration, "Sharing vehicles": two switches that count at once, with what they mean for the names of all users.
  Switching links off asks first, because the open ones end.

## Settings and invitations

- People appear with their display name first. Where the account matters (tab "More", user list of the administration,
  accepting an invitation), the username stands small below or behind it as `@username`, unless both are the same.
- Settings start with a "Profile" section: the username (read-only) and the display name, which the person can change at
  any time (`PATCH /me`; the same rules as at sign-up; empty means the username; no step-up, audit
  `display_name_changed`). Then the password: a change asks for the current one; an account that signs in through single
  sign-on only gets "Set a password" instead (confirmed with the provider, with a hint why: signing in also when the
  provider is down). Two-factor sign-in, the provider link and invitations follow. Between the profile and the password:
  the default vehicle (a choice only with several vehicles) and the currency for new vehicles (empty means the
  instance's). The app's version is on the page "About Gefuel" (see "Help").
- The invitation page, when single sign-on is on: first the account (username, optional display name; the hint says
  the provider's name is used when it is left empty), then the provider button as the main action, then "Or
  with a password:" and the password fields with their own "Create account" button. Under `break_glass` only
  the provider button is shown.

## Export

- "Export" at the end of the settings: "All my data" (the JSON backup) and, as a second list, every
  vehicle the user sees with its CSV. On a vehicle's page a list "Export" after "Shared with" has the CSV of that vehicle
  (every role sees it). The footers say what the files hold and that text starting with `= + - @` gets a `'` in the CSV.
- A tap starts the download: a progress bar and the bytes received while it runs; then "Saved: name (size)" with "Save
  again" in a browser, or, in the installed app, "Ready: name (size)" with the button "Save or share" (the share sheet).
  A failure is a red message under the row ("The export did not work." and the reason). The page never changes.

## Fuel price links

- A page "Fuel prices" (`/prices`) lists services that show current prices, per country, with links to their websites.
  Gefuel itself fetches, embeds, copies and sends nothing: no logos, no previews, no frames, and no data of the person
  (location, stops) goes along. Links open in a new tab with `rel="noopener noreferrer"`; the app sends
  `Referrer-Policy: same-origin`, so nothing about the visit leaves in any way. The accessible name of a link says that
  it opens the provider's website in the browser. A short note on the page says all this, and a second line that Gefuel
  is not connected to the providers and that the prices are theirs.
- The page starts with a teal card naming the country and why it was picked, then its services: name as plain text,
  the operator, a small label for the kind (official, motoring club, community, private, official list), a short note,
  the address's host and the month of the last check. Below, the other countries; tapping one puts it on top and the
  device remembers it (on the device only, not per account). A country without a known service says so.
- The country needs no location and no request: what was picked on the device; else the active vehicle's currency
  (CHF is Switzerland, GBP the United Kingdom); for the euro, and without a vehicle, the region of the browser's
  languages, then the device's time zone; else none, and the page asks to choose. The page says which of these it used.
- A provider that asks to be asked before it is linked (France) is shown as text with a button to copy the address,
  never as a link, not even a hidden one.
- Ways in: a cell "Fuel prices nearby" in the tab "More" that names the country, and a row at the end of the dashboard.
  The row has the same size whatever it opens and is there from the first frame, under every state of the dashboard,
  also without a vehicle or a stop. With exactly one linkable service for the country (Switzerland, Austria, Italy, Spain,
  Portugal, United Kingdom) the row opens that service directly, with an arrow that says it leaves the app; otherwise it
  opens the page. Not in the fuel-stop form: the person is paying there.
- An instance setting switches the page off for everyone (on by default); then neither entry is shown and `/prices`
  leads back to "More".

## Help

- Not in the app: help lives in the GitHub wiki. The app only links to it and never asks GitHub for anything itself, not even
  whether there is a new version.
- **In "More"**, an own group "Help" after the appearance and before the language, with two rows:
  - "User guide": the guide in the wiki, in a new tab, with the arrow that says it leaves the app. The guide is in English for
    now; the German app says so on the row.
  - "About Gefuel": the page `/about`.
- **About Gefuel** (`/about`): the version, what's new (the release notes of exactly that version; a development version leads to
  the list of releases), the source code, the licence (AGPL-3.0 or later, without any warranty) and "Report a problem" (the
  list of issues). The version stands here and no longer in the settings. It is told to signed-in users only.
- Each of these links has the same arrow and `rel="noopener noreferrer"`, and its accessible name says that it opens GitHub or
  another website in the browser. A line below says that the links need a connection. *Why a fixed line and not a check: whether the
  phone reaches GitHub is not something the app can know without asking GitHub.*
- **The source of a modified version** (`SOURCE_URL`, see [architecture.md](architecture.md) section 8, "Source code"): the page
  About then links to that address, and so do the sign-in page and the invitation page, small at the end. Without the
  setting these two pages show nothing more than before.
- Looked at for this (2026-12-23): Immich links documentation, source and problems in one small dialog, and whoever runs a changed
  version can add addresses of their own there; Home Assistant has a page of its own with the versions and links to
  release notes, issues and licence; Paperless-ngx makes the version itself the way to "what's new"; Mealie has a link to
  the source in its footer, and Vaultwarden links from single settings to the matching wiki page. Taken from it: one page of
  its own instead of links in several places, release notes next to the version, an address of one's own for changed versions. Not
  taken: asking for new versions, because the app contacts nobody.

## Future native apps

- Native iOS and Android apps (offline use, sync) are possible later on the same API; not a current priority. A native app could also work offline on its own and sync to iCloud or to a Gefuel instance of the user's choice.
