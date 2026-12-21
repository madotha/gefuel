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

## Cars in the app shell

- The car switcher at the top opens a sheet with the user's cars (fuel type, whose car it is, the role on a shared
  car); a tap makes one the default car. From there also: add a car, manage all cars.
- Without a car the dashboard offers "Add your own car" and says that a shared car appears by itself; the app looks
  again whenever it comes back to the foreground. The add button is dimmed.

## Settings and invitations

- Settings start with a "Profile" section: the username (read-only) and the display name, which the person can
  change at any time (`PATCH /me`; the same rules as at sign-up; empty means the username; no step-up, audit
  `display_name_changed`). Then the password: a change asks for the current one; an account that signs in through
  single sign-on only gets "Set a password" instead (confirmed with the provider, with a hint why: signing in
  also when the provider is down). Two-factor sign-in, the provider link and invitations follow.
  The app's version stands at the very bottom, so an update can be checked.
- The invitation page, when single sign-on is on: first the account (username, optional display name; the hint says
  the provider's name is used when it is left empty), then the provider button as the main action, then "Or
  with a password:" and the password fields with their own "Create account" button. Under `break_glass` only
  the provider button is shown.

## Help

- Not in the app: help lives in the GitHub wiki, linked from the app (together with a link to the repo).

## Future native apps

- Native iOS and Android apps (offline use, sync) are possible later on the same API; not a current priority. A native app could also work offline on its own and sync to iCloud or to a Gefuel instance of the user's choice.
