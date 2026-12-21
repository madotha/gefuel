# UX, design and language

## Look

- iOS-native look, simple, modern, natural; reference: the Apple Health app.
- Default colour: bright teal. Custom colours after the MVP, later perhaps more of the app's look (not only colours).
- Light and dark mode, following the system by default.
- Chosen on 2026-12-21 from mock-ups: a balanced phone layout with the rich finish. The finish may become calmer later;
  its values are therefore kept in one place (see [architecture.md](architecture.md) section 8, design system).
  - Bold and calm at once: large titles (34 px), key numbers in rounded, heavy digits (60 px on the hero card, 30 px on
    tiles and in the form, 26 px in the history), everything else in the system font.
  - One dark teal hero card per page (last stop, empty states, the chosen car) with a gradient, a light sheen and a
    light edge; the form's footer with the calculated price is the same teal. All other content sits on light cards
    with rounded corners (16 px) and soft, slightly teal shadows.
  - The page has a faint two-colour wash at the top; the bars, the sheet and the form footer are glass above it.
  - Tab bar with rounded top corners, the active tab in a tinted capsule, and the round 64 px add button standing out
    of its middle with a glow ring. The top bar shows only the car switcher (a pill) until the page scrolls; then it
    turns to glass and shows the page title small.
- The labelled button "Log a fuel stop" is on the dashboard only while the car has no stop yet. Afterwards the add
  button in the tab bar is enough.
- The app shows real data only: an empty state says what is missing and what to do, never sample numbers.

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

- Gefuel is also for motorbikes, mopeds and other vehicles: every text a user sees says "Fahrzeug" (German) or
  "vehicle" (English), never "Auto" or "car". Code, API, routes and this concept still say car; renaming them is a
  separate, mechanical step.

## Cars in the app shell

- The car switcher at the top opens a sheet with the user's cars (fuel type, whose car it is, the role on a shared
  car); a tap makes one the default car. From there also: add a car, manage all cars.
- Without a car the dashboard offers "Add your own car", which leads straight to the form, and says that a shared car
  appears by itself (until sharing is released: that it arrives with an update); the app looks again whenever it
  comes back to the foreground. The add button is dimmed.

## Car pages

- The list shows every car the user sees: fuel type, whose car it is, the plates, the role on a shared car and which
  one is the default.
- Adding a car asks for the name, the fuel type (never preselected) and the currency (prefilled). Everything else is
  folded away as "More details (optional)", with room for one plate; more plates are added on the car's page. Saving
  or cancelling leads back to where "add" was tapped. A second car does not become the default by itself; a switch in
  the form does that.
- A car's page shows its details to everyone; only the owner has the controls: edit, plates (add, change, order with
  arrow buttons, remove), delete. Everyone can make it their default car. Members read who can change it.
- Deleting asks first and says that the car disappears for everyone it is shared with and that this cannot be undone.
  The app has no way to restore a car, so no text may hint at one.
- When a car changed on another device while its form was open, nothing is saved yet: the form keeps what was typed,
  takes the current value where nothing was typed, and names every field that differs. The user saves again or takes
  the current values.
- A car that is gone (deleted, or no longer shared) says so on its page and leads to the list.

## Settings and invitations

- Settings start with a "Profile" section: the username (read-only) and the display name, which the person can
  change at any time (`PATCH /me`; the same rules as at sign-up; empty means the username; no step-up, audit
  `display_name_changed`). Then the password: a change asks for the current one; an account that signs in through
  single sign-on only gets "Set a password" instead (confirmed with the provider, with a hint why: signing in
  also when the provider is down). Two-factor sign-in, the provider link and invitations follow.
  Between the profile and the password: the default car (a choice only with several cars) and the currency for new
  cars (empty means the instance's). The app's version stands at the very bottom, so an update can be checked.
- The invitation page, when single sign-on is on: first the account (username, optional display name; the hint says
  the provider's name is used when it is left empty), then the provider button as the main action, then "Or
  with a password:" and the password fields with their own "Create account" button. Under `break_glass` only
  the provider button is shown.

## Help

- Not in the app: help lives in the GitHub wiki, linked from the app (together with a link to the repo).

## Future native apps

- Native iOS and Android apps (offline use, sync) are possible later on the same API; not a current priority. A native app could also work offline on its own and sync to iCloud or to a Gefuel instance of the user's choice.
