# UX, design and language

## Look

- iOS-native look, simple, modern, natural; reference: the Apple Health app.
- Default colour: bright teal. Custom colours after the MVP, later perhaps more of the app's look (not only colours).
- Light and dark mode, following the system by default.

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

## Settings and invitations

- Settings start with a "Profile" section: the username (read-only) and the display name, which the person can
  change at any time (`PATCH /me`; the same rules as at sign-up; empty means the username; no step-up, audit
  `display_name_changed`). Then the password: a change asks for the current one; an account that signs in through
  single sign-on only gets "Set a password" instead (confirmed with the provider, with a hint why: signing in
  also when the provider is down). Two-factor sign-in, the provider link and invitations follow.
- The invitation page, when single sign-on is on: first the account (username, optional display name; the hint says
  the provider's name is used when it is left empty), then the provider button as the main action, then "Or
  with a password:" and the password fields with their own "Create account" button. Under `break_glass` only
  the provider button is shown.

## Help

- Not in the app: help lives in the GitHub wiki, linked from the app (together with a link to the repo).

## Future native apps

- Native iOS and Android apps (offline use, sync) are possible later on the same API; not a current priority. A native app could also work offline on its own and sync to iCloud or to a Gefuel instance of the user's choice.
