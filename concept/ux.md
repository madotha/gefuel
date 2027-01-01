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
- **Tapping the tab of the open page** goes back to its top, quickly and calmly (at once with reduced motion); the history keeps what it has
  loaded. On a page below a tab, or with a filter, the tab leads to the tab's own page as before.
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

- Order: litres, price paid or price per litre (a switch above the field), price, odometer; then the station; then
  full tank, coupon, date and time; then "More details", folded: currency and exchange rate,
  odometer unknown, missing stop before this one, fuel type, tags, note. What is filled in or rejected there
  unfolds it.
- **Two prices** (0.7.0), both after the discount. "Price paid" is what the receipt says and the only total in the form at first.
  "Effective price" is litres times price minus discount, before the till rounds (27.03 and 27.05 paid); it is one of the hidden
  fields, for people who follow the rounding. It stands right below the price paid, and below it the difference with its sign:
  "Rounding: +0.02 CHF", from 1 unit of the currency on (10 in one without decimals, such as yen) "Difference". With a price per
  litre the effective price is only shown, and the amount paid can be typed beside it. With the discount on, a small text says that
  the price paid is after it.
- That is the standard; every user can move fields (0.7.0): in the form, below "More details", or hidden. The order stays, there is
  no dragging. A field that was moved into the form stands with the full tank and the coupon, the trip meters under the odometer.
- **Settings, "Fields for a fuel stop"**: one list in the order of the form, the place at the right. A tap opens a sheet with radio
  buttons and a line about each place; a choice counts at once, and the sheet stays open until "Done". A field that cannot be hidden
  says why. "Back to the standard" at the end. The link "Adjust fields" at the end of "More details" leads here; "Back" returns to
  the form, with what was typed.
- **Trip A and trip B** are number rows like the odometer, right below it. Under trip A: "Trip and odometer match (0.4 km apart)",
  or, from 2 km on, one notice with a question. If a stop is probably missing it has a button that sets the mark, and the same
  button takes it back. Under trip B: how far it went since the last stop that has one.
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
- The footer shows the calculated price per litre (or the price at the pump) and the amount paid while typing, and the save button. It
  stands on the keyboard of the phone, then on one line, and never covers the field that is being typed in.
  With very large text on a small phone it would hide the form: then it stands at the end of the form instead.
- Hints and warnings appear when a field is left, not at every key. Errors stand at their fields, the first one gets the
  focus; an odometer that does not fit names the stops before and after it with date and reading.
- **On the phone it is a sheet from the bottom, too** (0.7.2, the owner's decision): almost to the top edge, the page it was opened from stays in
  sight above it. It is solid, not glass: numbers are typed here. At its top "Cancel" and the vehicle with its switcher stay while the form scrolls; the footer stands at its lower edge.
  - The whole block can be pulled down, wherever the finger is, but only while the form stands at its very top; further down the same way
    scrolls. A finger on the save button never pulls. Nothing typed: it closes at once. Something typed: the same question as "Cancel".
  - "Back" closes it, keeps what is typed and says so. "Adjust fields" leads to its page, and "Back" from there to the form again.
  - After saving the phone still goes to the dashboard, to its top, wherever the form was opened: the new stop and its consumption are there.
  - Editing a stop on its page stays a page.

## Costs (0.10.0)

- **The switch** "Fuel stop | Costs" stands above the form for a new stop. The add button always opens the fuel stop, with the litres ready to
  type: *a fuel stop costs no extra tap*. Each form has its own draft, so changing back and forth loses nothing. On the desktop the sidebar has a
  second, quiet button "Costs".
- **The form:** amount, then the kinds as chips (one tap, the last used first, none chosen beforehand: *a wrong kind that nobody noticed would be worse
  than a tap*), title, date, odometer; the rest under "More details". The warranty asks for the odometer reading at which it ends, says so and refuses one that
  is not above the current reading.
- **After saving** the page stays, on the phone too. *Why not the dashboard as for a stop: it says nothing about costs.*
- **The history** holds both. The filter "All | Fuel | Costs" appears with the vehicle's first cost and is remembered on the device; "Fuel" is
  the history as it was. Among costs every row has an icon, and a cost its kind as an outlined pill where a stop has its consumption. The head of a
  month gives the total and, with both kinds, what each of them is. The filter has a line of its own above the list, also on the desktop. *Why: in the line of
  the title there is no room for it beside search, years and CSV from 1100 px, or beside an open sheet.*
- **In the table** the station's column is called "What", the consumption's "Consumption / kind". Only costs: no litres and no price per litre.
- **A cost's page** reads like a stop's; its odometer says when it does not fit the stops around it. Swiping, selecting, deleting and undo work
  as for stops. Stops and costs of one selection are two requests: when one fails, the report says what is done and what is not, and
  the rest stays selected. A station can only be set when no cost is among them. Stops and costs are two CSV files; where both are meant, the app
  asks which one.
- **Without a connection** the history shows the newest stops and says that other costs need one.
- **The page "Costs"** is described in [statistics.md](statistics.md). For whoever only logs fuel one line at its end mentions other costs and can be hidden
  on the device.
- **Not for everybody:** "Log other costs" in the settings (on the phone among the vehicles, on the desktop below the fields of the form) and the admin's
  switch under "Features" take away the switch, the second button and that line. What was logged stays in the history and in every total.
- **Colours of the parts** are never alone: every part has its name and its number, the chosen month is underlined.

## Dates, contracts and parts (0.12.0)

- **Under "Costs"**, not in a tab of their own: "Dates" with the next three and "All", then the rows "Contracts" and "Parts and equipment" with their number,
  each a page below (`/costs/plans`, `/costs/contracts`, `/costs/parts`). Without contracts or parts their row is not there. On the desktop money stands at the left and
  the three as cards at the right, as long as an open sheet leaves room; "Date" and "Contract" are buttons in the title's line.
- **The first one:** with other costs but no date yet, the card "Dates" says what it is for and has the two buttons. Whoever only logs fuel sees them in the one line at
  the end of the page, which can be hidden; the way that then remains is "Dates" under "Reminders" in the settings.
- **A row** says what, when ("6 Jan · every 2 years", "at 71,700 km · about 800 km left") and in a pill how long it still takes: red outline when late, amber when it is
  before long, outlined when later. Whatever is an estimate says "about". Without an estimate the kilometres since the last reading are not known: "at most 1,200 km left".
- **"Dates"** also holds a contract while its notice deadline or payment presses. *Why: that list answers what is to be done.*
- **A plan opens as a sheet**, wherever it is tapped: what is known, then "Done, log the cost", "Done without a cost", "Remind me later", "Edit", "Delete". Every one of
  them closes the sheet and says so in a message; done and deleted have an undo, and done says what comes next. A payment that Gefuel enters by itself has no "done" until that
  failed. Read-only members only have "Remind me later".
- **Done with a cost** opens the form for a cost with everything known filled in, on the plan's vehicle, whichever is shown. It has a draft of its own.
- **A cost typed first** asks "Does this complete a date?" when an open plan has its kind. The switch starts off. *Why: a wrong guess would move the date unseen.*
- **Remind me later** is for oneself: in a week, two weeks, a month, or a day. Until then the plan is not on that person's overview either; the lists say from when it is back.
- **The form** asks few things first: kind, title, day or reading (one is enough), after how many months or kilometres it comes back. A contract: kind, title, provider, until when it
  runs, notice period, renewal, payment. A field that needs another one appears with it; the footer works out until when notice can be given. Under "More details" the rest: amount,
  whether Gefuel enters the payment, whether the next one counts from the day it was done or from its date (a fee starts with the date, a service with the day), lead time, and for
  the owner "Only visible to me", which is on for a new contract.
- **A plan for the owner only:** its cost is seen by everybody who sees the vehicle. So title and provider are not filled in, and the form says why.
- **The overview** has a slim card above the tiles with at most two plans, only while one is late or inside its lead time, and a line when there are more.
- **Costs that Gefuel entered** say "automatic", in the history and on their page. A cost that completed a plan names it as a button to its sheet.
- **Costs switched off:** by the admin, what is there can be seen, changed and deleted, nothing new and nothing done. For oneself: the overview, the buttons and the reminders are gone,
  the lists stay under "Costs".
- **Handing a vehicle over** says before how many contracts and dates only the owner sees, and that the new owner sees them then and the old one does not.

## Inbox (0.12.0)

- **"Notifications"** holds what the app said to a person. Nothing is ticked off there: an entry leads to the plan, the cost or the vehicle.
- **The bell** stands at the top right of the overview, on the desktop beside the app's name (on the rail below it). It has a number only while something is unread. On the phone "More"
  has a row as well. There it is a page (`/inbox`), on the desktop a sheet at the right edge.
- **Read by being seen:** what is new stands on top with a dot as long as the inbox is open. Leaving it, or the app, marks what was shown.
- The words count from the day they are read: "in 11 days" is "due today" later. What was done meanwhile stands back and says when.
- **Without a connection** the bell keeps its last number, and the page says that it needs one.
- **Settings, "Reminders":** how early (empty: 30 days, 1,000 km) and the time zone, which is the device's and only shown. On a vehicle's page one switch for one's own reminders.

## Push messages (0.13.0)

- **Settings, below "Reminders":** a switch for this device, "Show details", a button for a test message, and the other devices with "Remove". Each counts at once.
- The browser's question comes only after the tap on the switch. If it is refused, the text says where to allow it.
- **On the iPhone and iPad** the switch is there only in the installed app; in the browser a row leads to the page for installing.
- **On the lock screen:** "Something is due." With details the vehicle's name, the title and the date or odometer; for several plans up to three titles. Never amounts, providers, contract numbers, licence plates or names of people.
- A tap opens the inbox. When messages to a device end by themselves, the inbox says which device and what to do.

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
- **"Is a stop missing?"** (0.7.0) is one question with one button, wherever it comes from: trip A, or numbers that are unusual for the vehicle.
  In the form it is a notice below the numbers (with trip A at its field); the notes about a very long way and a very low consumption then stay away.
  On the page of a stored stop it is a quiet line below the group "Fill-up", with the button for whoever may edit: one tap sets the
  mark, "Undo" takes it back. No badge in the history and no notification. *Why: it is a guess; only the person knows.*
- With a trip meter the page has a group "Distance": trip A, the distance by the odometer, the difference with "Matches" or the
  question from the form, and trip B with its increase.
- The price group leads from the pump to the price paid (0.7.0): with a discount "Price at the pump" and "Discount" (the whole
  amount); if something else was paid "Effective price" and "Rounding" or "Difference" with its sign, as in the form; "Price paid"
  always. All in the stop's currency; only the amount paid is also shown in the vehicle's currency.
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

## Motion

Movement shows where something comes from and where it goes, and that a tap has arrived. Two characters (0.6.1):

- **Liquid for what is touched**: buttons, switches and checkboxes give under the finger and spring back; the marker of the
  tab bar, the sidebar and the segmented control glides to the new choice and stretches on the way like a drop. A tab of the tab bar gives
  too, its mark starts with the tap and not only when the page has loaded, and its icon hops once (0.7.2).
- **Calm for what appears**: sheets and messages come in within 240 ms and leave within 180 ms, without a bounce.
- **Sheets** slide in from the bottom on the phone and can be pulled down at their top (grabber and title). A short pull springs
  back; a third of the height or a flick closes, the same way as the close button. If something typed would be lost, the question comes
  and the sheet goes back into place. The content scrolls and never pulls the sheet, except in the form for a new stop. On the desktop a sheet slides in at the right edge;
  the page beside it gets its new width at once, and what stands on it moves over; a table keeps its place and does not fade, or it would flicker with every stop that is opened. *Why not width by width: a
  table laid out anew for every frame stutters.*
- **Pages** (0.7.1): only the new page moves; the old one is gone at once, and the frame (tab bar, sidebar, messages) stands still. Into a page it
  comes a short way from the right (3 rem, on wide windows 0.75 rem; 300 ms), back a short way from the left (280 ms), both out of a fade.
  Between pages beside each other it only fades (210 ms): the four tabs, a tap on the tab of another area, from stop to stop, and signing in,
  setup and signing out. *Why not both pages: a picture of the old one costs time and memory, and is one more thing that can be tapped by mistake.*
  - What lies below what: a stop below the history; vehicles, prices, settings,
    administration, install and about below "More"; a vehicle and the form for a new one below the vehicles; the fields of the form and the
    export below the settings. A step back turns the way around that led there, so a stop opened from the dashboard goes back to it from the left.
  - On the desktop the sections of "More" are beside each other and their list stands still. A stop beside the table, a sheet, the selection and
    the form for a new stop (on the phone from 0.7.2) change no page: nothing moves then.
  - A swipe back that the system has shown itself (iPhone) is not shown again.
- **Lists** (0.7.0): in the phone's history the entries close the gap of one that goes and make room for one that comes back (300 ms,
  without a bounce); what is new or loaded at the end fades in at its place. The deleted entry itself is gone at once. What changes above
  the part that is seen moves nothing. The desktop's table keeps its place.
- **Charts** (0.7.0): the line of the prices draws itself once (420 ms) when the page is opened, points and area fade in with it. New numbers in
  the same chart are just there.
- **Limits**: nobody waits for a movement. What was closed is gone at once, for taps and for the keyboard, and only a picture of it
  slides out. About a quarter of a second for what appears, 0.3 s for a page (0.22 s felt rushed on a phone), at most 0.42 s until a marker has settled.
- With "reduce motion" in the system nothing moves by itself. A sheet still follows the finger that pulls it.

## Reading a chart

From 0.8.0, for the line of the prices per litre on the dashboard, from 0.10.0 for the months of the page "Costs", and from 0.16.0 for the pages behind the tiles.

- **Touch it to read the date and the price** of the nearest fuel stop: they stand in the chart's title line in place of "last 6 fuel stops
  in ...", and a line marks the point. *Why there and not beside the finger: no finger covers them, they never stick out of the card, and
  nothing moves, because the line has room for the longest of them from the start.*
- **A finger** that moves across goes from point to point. Up and down scrolls the page as everywhere, and a finger that only scrolls past
  shows nothing. The phone's own swipe back from the edge is left alone: the chart starts further in and does not listen beside itself.
- **Lifting the finger leaves what was read**, until something else on the page is touched. *Why: a tap is enough to read, and only
  then the hand is out of the way. Something that vanishes by itself has to be read in a hurry.*
- **The mouse** reads by pointing; away from the chart the title line is back.
- **Keyboard and screen readers:** the chart takes the focus and starts at the newest stop; the arrow keys go from point to point, Home and End
  to the ends, Escape ends it. A screen reader reads date and price each time.
- Nothing of it is animated.

## The page behind a tile (0.16.0)

A tile of the overview with a number opens the history behind it; one without a number opens nothing and has no arrow. The first four such pages are:
consumption (`/stats/consumption`), fuel costs (`/stats/fuel-costs`, behind "Fuel / 100 km" and "Last 30 days"), price per litre (`/stats/price`, behind the pump price) and fuel
stops (`/stats/stops`, behind "Since the last fill-up"). All of them follow one pattern (`src/lib/stats/StatPage.svelte`); the rules of the numbers are
in [statistics.md](statistics.md), "The history behind each number".

- **"Back"** leads to where the person came from, after a reload to the overview, which stays marked in the navigation.
- **The period** stands below the title, on the desktop at the end of its line: "3 months | 12 months | Year | All". "Year" opens the newest year with a
  stop; the others are beside the title. The period is in the address (`?period=3m`, `?year=2025`, nothing for 12 months) and is no step of its own for "Back".
- **One number**, with its dates and what it is made of ("from 16 stretches, 9,554 km"), below it that of the span before. "0.2 less" or "about
  the same" only by the verdict of the server, never with an arrow, red or green; with too little data both numbers stand there without a word. The difference
  is that of the numbers as shown. If logging began inside the span before, a mean says since when, and a sum is not compared.
- **The chart** (`src/lib/ui/LineChart.svelte`) is read as described above; its key is text, and its edges are round values that do not make small differences look
  large. Consumption shows every stretch as a point where it ends and the line of three through them, for 3 months, 12 months and a year alike.
  *Why no means per month: a month holds one to three stretches, so its mean is the same noise as a point, but looks like more.* The line stops at a
  calendar month without a measured stretch. The dashed line is the mean of the span before, only where the two may be compared.
- **"All" with three or more years** has a column per year: its mean as a line, the stretches as small points behind it. Only the means can be read.
  *Why: hundreds of points cannot be told apart by a finger, and the question is whether the years differ.* Two years are shown like a shorter period.
- **The price tile** has its own touch reading in its chart, so only its title line is the link, at least 44 px high. On the phone that is the tile below the
  tiles, on the desktop the chart in the teal card.
- **Fuel costs and fuel stops** show bars with `MonthBars`: one bar for each stop for 3 months (its day below it), else one for each month, one for each year
  from three years on ("’24" where there are more than six). The chart begins with the first month that was logged; months still to come have a name and
  nothing to read, as months after the archive of a vehicle. The first of the 12 months is cut where something was logged before it, and the page says from
  which day it counts; the last one is "so far". Each of these pages reads one bar in the line of the title.
- **Price** draws the pump as a solid line with round marks and the price paid dotted with square marks. Touching a stop reads both, and marks both.
- **All statistics** (`/stats/all`, a row below the tiles of the overview, "Back" leads there): a list of the pages, each with one short line.
- **Facts, notes, table:** a few facts, then what the page does not count and why, then "As a table" with the numbers of the chart, newest first; closed on
  the phone, open on the desktop, where facts and table stand at the right.
- **Too little data:** without a stop the page offers to log one; without a measured stretch it says what is missing.
- **Another period:** the old numbers step back until the new ones are there, also while a problem is shown; they have their own dates, so nothing is said wrongly.
- **Without a connection** the last answer for this vehicle and period is shown with "As of ...", else the page says that it could not load. The device keeps
  the 80 newest answers; they go with the sign-out.

### Kilometres, savings and stations (0.18.0)

Three more pages of the same pattern: `/stats/distance`, `/stats/savings`, `/stats/stations`. The rules of their numbers are in [statistics.md](statistics.md).

- **Kilometres** have bars for quarters. A quarter is named in whole words where it is read ("4th quarter 2026", "4. Quartal 2026"); below its bar stands "Q4 ’26", without the
  year when all bars are of one year. A quarter whose kilometres nobody knows has a dash in place of the bar, is read as "not known" and is explained in a note; 0 km has neither
  bar nor dash and is read as "0 km".
- **The two readings** the number lies between stand below it with their dates, as the first one is often before the period. "A year at today's pace" says "about" and "estimate"
  and names its two readings. The way from the last reading of a stop to the archive is a fact of its own that says it is counted nowhere else.
- **Savings** show the sum with its share of the price at the pump, and as facts the discount, the vouchers for a whole stop (only when there are some) and the rest without these vouchers: the three
  add up to the sum. In the table "Other" holds the vouchers, too. Where more was paid than at the pump the bar hangs below a line. *Nothing is praised or blamed.*
- **Savings are not offered** for a vehicle that never had any: no row in "All statistics", no tile, no switch, and who opens the address reads why, without a choice of a period. The
  list asks the page's own answer for it; the row is the last one, so nothing moves when it comes, and it is not there while nobody knows.
- **Stations** are a list in the place of the chart, in the order of the server: name, visits, litres and amount paid, and "Last 1.839 CHF/L on 13 Dec 2026". 12 at first, all
  with a button. It has no table, because the list is one. *No sorting to choose: by price it would be the ranking the owner does not want.*
- **A station opens its fuel stops** (0.24.0): the history with only the stops there, all of them, or those of the year when the page shows one. The same link stands in a stop's details ("All fuel stops here") and
  in the details of a station on the page "Fuel stations". Above the list stands "Only: name" with "Show all fuel stops", in every window; search and year go on working, costs and their choice are not there (no cost
  has a station). Another vehicle shows its whole history. *Why the history and not a page of its own: it can already search, select, change and export. Why all stops and not those of "12 months": the history knows
  years only, and whoever taps a station wants to see the place, not the period.*
- **An older server** (up to 0.17.0) answers `404` for these pages. The app asks once which vehicles there are, as always; when the vehicle is still there, the page says that the server needs
  a newer version, and has neither periods nor a switch.

## The tiles each user chooses (0.17.0)

Which tiles stand on the overview, and in which order, is the choice of each person. What each tile says and what the server does: [statistics.md](statistics.md),
"The tiles each user chooses". The standard is the five tiles of 0.16.0 in their order; nobody who changes nothing sees another overview, except that a vehicle
with a cost besides fuel gets the two tiles about all costs after the others.

- **The board** (`src/lib/dashboard/board.ts`, `tiles.ts`): the last stop, the card of what is due and the right column of the desktop are fixed; below them stand the
  chosen tiles in their order. A tile is small (half the width of a phone) or wide (the whole width, two columns on the desktop): `price`, `fuel_month` and (0.18.0) `stations` are wide, and
  that belongs to the tile, not to the person. A wide tile after an odd number of small ones leaves no hole: the next small tile takes the place (`grid-auto-flow: dense`).
  *Why no sizes: they would be one more thing to set up, and a tile knows how much room it needs.*
- **A tile without a number** stays with a dash and what is missing ("needs three months"), and opens nothing. A tile that is not possible for this vehicle (the two
  about all costs, without a cost; the savings, without any) is left out without a word. A tile the server does not know is not shown either.
- **On the desktop the price** stands in the green card beside the last stop when it is chosen (it is its line); the other tiles stand in the grid.
- **The year comparison** says in its name that it is fuel ("Fuel 2026"), opens the fuel page of that year and has no "so far" for an archived vehicle.
- **Before the numbers are there** the tiles of the choice stand there without visible numbers, so nothing moves. The two cost tiles of the standard are not known
  before: they come at the end.
- **The page "Adjust the overview"** (`/settings/board`): a row at the end of the overview and a cell in the settings (on the phone) and in the list of "More" (on the
  desktop, where the page stands beside that list, like the fields of the form). One list "On the overview" with up, down and remove for each tile, one list
  "More tiles" with a hint and add for each, and "Back to the standard". On the standard the first list has the two cost tiles, too, and so has the first list that is
  saved: a first change never takes a tile away that nobody removed. A vehicle without a cost still leaves them out.
  - A server that has no tiles yet (after a way back to 0.16.0): the row and the entries are not there, and the page itself says what it needs.
  - A change counts at once and is saved at once, one request after the other, each with the whole list; the last state is the one that stays. When a request fails
    the ones behind it are dropped, the page shows what the server has and says so; when another page or vehicle is shown by then, a message of the app says it. Without a connection the buttons are disabled and the page says it needs one.
  - The buttons are ordinary buttons with the name of the tile ("Move pump price up"). After a move the focus stays on the same button of the moved row, and a line says
    "Pump price, place 4 of 5" (`role="status"`); at the ends the button is disabled, not gone, and the focus goes to the other move button. After "remove" the
    focus is on the add button of that tile in the other list, after "add" on its remove button.
  - On the standard the page says so; the first change turns the standard into a list.
- **A choice of its own for one vehicle** (0.18.0): above the lists a switch "A choice of its own for Kombi", for the vehicle that is shown. Off, the page changes the choice for all vehicles; on, only
  that of Kombi, and the first sentence says which. *Why one switch and not two lists to pick from: it is always the overview of the vehicle in view that changes.*
  - Switching on starts from the tiles that count now, so the overview stays as it is until something is changed.
  - Switching off deletes the vehicle's list and the common one counts again. The line below the switch says so before, a notice says so after, and "Bring back its own choice" there undoes it
    while the page is open. *Why no question first: it can be taken back.* When that is not saved the button is there again.
  - "Back to the standard" gives a vehicle's own list the tiles of the standard and says that the vehicle keeps a list of its own: that one does not follow a later standard.
  - With one vehicle the switch is not there, unless that one has a list of its own from before. Where other vehicles have their own the page names them.
  - The switches on the statistic pages change the list that counts for the vehicle shown, and say below when that is only for this one.
  - A server up to 0.17.0 says nothing about a vehicle's list: the switch is not there and the choice for all counts, also with an older copy without a connection.
- **Dragging a row** (0.18.0), only with a mouse: each row of "On the overview" has a handle at its start. The held row follows the pointer up and down inside the list, the
  others make room, and dropped it is saved as after a tap on the buttons. Escape, a context menu or a window that loses the focus gives up. Until then nothing in the layout changes, so the page does not
  jump; near the edge of the window it scrolls slowly. *Why not with a finger: dragging fails on a page that scrolls. On a computer with a touch screen a finger on the handle scrolls the page.* The handle is hidden from screen readers and the keyboard: the
  buttons do the same.
- **The switch "Show on the overview"** at the end of each statistic that has tiles: with one tile one switch; with several (the fuel costs have four, the fuel
  stops two) a list with one switch for each, named after the tile. On adds the tile at the end, off removes it. *The costs page has none: it is no statistic with
  a page of its own, and its two tiles are chosen in the list.*
- **Older servers** (up to 0.16.0) have no `board` in `GET /me` and refuse `tiles` in the summary. The app asks for tiles only when `board` is there, asks once more
  without them after such a `422`, and builds the five tiles from the older fields of the answer. A copy of an older answer without `tiles` does the same.
- **A server that does not know a tile** (0.17.0 and the three of 0.18.0) refuses the change with `422`. The app then says that the server needs a newer version, and shows what is saved.
- **The tiles of 0.18.0:** "Kilometres" (last 12 months), "Saved 2026" with its share of the pump price (opens that year), and "Most visited station", wide, with its visits and the last price
  beside its date. They are only in the list "More tiles": nobody gets one without choosing it.
- **"New" marks** for tiles of a later release are not built: the list of changes does not say which tile came with which release.

## Search and shortcuts (0.21.0)

- **One search for pages, settings and the administration**, not for fuel stops. On the phone a field at the top of "More", whose results take the
  place of the page while something is typed; on the desktop a small window, opened by the field above the list of "More" or by the shortcut.
  Empty, that window offers a new fuel stop, the history, the export, the theme and the list of the keys.
- **The list is part of the app** (`frontend/src/lib/search/entries.ts`), with other words in German and English. Nothing typed is sent, stored or put into an
  address, and it works without a connection. Admin options and switched-off features are not found by those who do not have them; the server checks as
  before. A unit test fails when an option of the settings has no entry.
- **A result says where it lives.** Choosing it opens the page, brings the option into view, puts the focus there and outlines it for a moment, without
  movement. Options that load late are waited for; whoever scrolls or types meanwhile is left alone.
- **Nothing found** says that this search knows no fuel stops, and offers to search the history for the same words.
- **Two shortcuts:** Cmd or Ctrl with K opens and closes the search, with Enter saves the form that has the focus. *Why these: no combination is free in every
  browser; pages may take over the first, and the second is free outside the address bar.* Not while a question or a modal sheet is open. A
  switch in the list of the keys ("More") turns both off, on this device: another device has another keyboard. The list has no key of its own and is offered only
  where there is a mouse.

## Phone rules

- Mobile-first, installable PWA from the first version (own icon, no browser bars).
- Everything tappable is at least 44 px (the edges to drag on the desktop are 24 px wide, or they would lie over what is beside them; the keys do the same); inputs use 16 px text so iOS does not zoom.
- Number keypads or number/date/currency rollers where sensible; no dropdowns for things typed daily.
- Few fixed breakpoints, tested on a real phone, also sideways.
- Accessible (contrast, labels), checked automatically in tests.

## Desktop

For windows from 1100 px (0.6.0). Below that everything stays the phone layout, centred.

- **Sidebar** at the left, always visible: the four places of the tab bar (dashboard, history, costs, more), below
  them every vehicle, then the button for a new stop and one for costs. The bell (0.12.0) stands beside the app's name. The vehicle list is the switcher: one click shows another
  vehicle; the chosen one is a teal card with a check mark, its fuel, role or "default", and its first plate. From 1100 to
  1279 px the sidebar is a rail of icons with their names as tooltips and for screen readers, unless the person has chosen otherwise (below).
- **History is a table**, and only a table: day, station, litres, price per litre, odometer, consumption, paid. Months are
  group rows with their number of stops and total. Newest first, no sorting. The numbers are right-aligned with digits of
  equal width, the station takes the room that is left. When it gets narrow, columns leave in a fixed order: first the
  odometer, then the price per litre, then (0.24.1) the station, before it is too narrow to read: that happens only beside an open sheet, which names it. With costs
  in the list "What" stays and the litres leave instead. That is the standard, for everybody who has not chosen columns.
- **Chosen columns** (0.22.0): "Columns" beside "CSV" opens a sheet with a switch for each; it counts at once, and the table beside it shows it. Also there: fuel, price at
  the pump, discount, Trip A, tags, note. The day always stays, the order is fixed. The choice is about the person, so it is saved in the account and counts for all
  vehicles. Chosen columns never leave: where they do not fit, the table scrolls sideways. A list of costs alone leaves out what only fuel stops have and always
  keeps the kind.
- **Widths:** the line beside a heading is dragged, or moved with the arrow keys (Shift: further; Home or a double click: the standard). No column gets narrower than its numbers
  need. One column of words takes the room that is left (the station, else the note, the tags, the day), so it has no line of its own. As long as nobody has chosen columns, a column can only
  be widened as far as none has to leave. Widths depend on the screen and stay on the device.
- **The sidebar's edge** (0.22.0) is moved in the same way, between 200 and 480 px, and the page keeps 650 px. Far to the left, with Enter or with the button at its bottom it folds to the rail. Until
  somebody chooses, the window decides (rail below 1280 px); a choice that is what the window would do anyway is not kept. All of it stays on the device.
- **Search and years** stand at the end of the title's line: a field for station, tag and note, and the years with stops (up to
  three side by side, more in a list). "All" is where it starts, as on the phone. A line says how many stops match, with their
  litres and total; nothing found is said in plain words with a way back. The filter stands in the address, so a reload, "Back" and a
  link keep it. The phone has no fields for it yet: with a filter on it says so and offers to show everything.
- Without a connection the table shows the newest stops of the device and says that searching needs a connection.
- **A click opens the stop in a sheet at the right edge**, first for reading; "Edit" turns the same sheet into the form. The
  table stays where it was. The rule for all of the desktop: what is a sheet from the bottom on the phone is a sheet at
  the right edge here.
  Questions and sharing keep the page behind them dimmed and out of reach, as on the phone; only what is opened from a table stands
  beside a page that stays usable.
- **A new stop** opens in the same sheet, over whatever page is shown; saving leaves the person there. Order of the fields, also
  when editing: litres, price, odometer, station, full tank, discount, date, more details. Tab follows that order, Enter saves from
  any field; in the open station list it takes the marked station first. The switch between total and price per litre stands above
  the first field, so Tab does not stop there. The station list lies over the fields below it.
- **Unsaved input:** links, another row, another vehicle, Escape, "Back" and the cross ask before changes to a stop are lost. A new stop
  is a draft: Escape, "Cancel" and the cross ask, "Back" and links close the sheet, keep the draft and say so. The form for a new
  stop may lie over a form that is open; that one is still there afterwards.
- **The form shows the consumption while typing**, next to the price per litre and the amount paid, only once it can be
  calculated from what the server said since the form was opened. Without a connection it is left out: somebody else may have logged a
  stop in between. While the phone's keyboard is open there is no room for a third value next to the button. The same on the phone (the owner's decision).
- **"More" has two columns:** the sections at the left, the open one at the right; no separate page for the settings. The
  account with its sign-in and the export are sections of their own, and so are the parts of the administration; "More" opens on the vehicles. Appearance,
  language and signing out are always in view below the sections, in two low rows: signs with their names for the mouse and for screen readers. *Why: the
  sections of an admin need the height.* Defaults for new vehicles are under "Vehicles".
- **Administration:** a section for each part (see "Settings and invitations"). The users are a table, one opens in the sheet; the list of the sections
  steps aside for it in windows below 1700 px, and a narrow table leaves out what the sheet shows anyway. The switch for signing in with a password moves here from the admin's own settings, on the phone too, and the
  instance's name, language and currency can be changed here.
- **Several stops at once:** a checkbox in each row, one in the head for all loaded rows (a dash while only some are
  ticked). A teal bar at the bottom says how many are selected, their litres and what was paid, and holds the actions with
  the number on them: set the station, export as CSV, delete. When all loaded rows are ticked and more match, a line offers
  to select all that match (up to 5000). Read-only members can select and export; the bar says why there is nothing else. Shift with a click or with
  Space takes all rows from the last one ticked. Without a connection nothing can be ticked, and the page says why.
- **What a selection holds** are the stops as they looked when they were ticked, so a change by someone else is noticed. It ends
  with Escape, its cross, another vehicle, signing out and **another filter**. *Why the filter: the ticked stops would mostly not
  be on the screen any more, and nobody should delete what they cannot see.* It stays when a stop is opened, more rows
  are loaded, the list is loaded again or the window changes.
- **Setting the station** replaces name and place on all selected stops and cannot be undone; the sheet says so before. *Why no undo:
  the stops had different stations, or none.*
- **CSV** in the title's line exports what the filter shows, without a filter the whole vehicle.
- **The answer tells the truth:** all done is one line with undo. Otherwise it is a small report that stays until it is
  closed, with a word, an icon and the reason for each outcome: done, skipped (the stop changed or vanished after it was
  selected), refused (the server said no). What was sent without an answer is "not known". Everything that is still there stays selected; for skipped ones "Delete anyway (2)" is one click,
  after the numbers were loaded again.
- **Deleting that would distort consumption** gives the same note as for a single stop, once for the whole selection and before anything is
  deleted. If only some of them were real, the way is to cancel and delete the two kinds separately; the note says so.
- **Keyboard:** everything works without a mouse. In the table the arrow keys move between rows, Enter opens, Space
  selects, Esc closes the sheet or ends the selection and gives the focus back. No shortcuts with a single letter and none
  that the browser keeps for itself or that people need on our pages (such as Cmd or Ctrl with a digit). *Why: letters fire by accident and
  disturb speech input (WCAG 2.1.4); the browser's own keys switch its tabs.* The two shortcuts there are: see "Search and shortcuts".
- A selection, an open stop and the filter survive resizing the window across the 1100 px line; below it a selection goes on in
  the phone's mode.

### On the phone

- **A mode of its own:** the button "Select" at the top of the history starts it. A tap anywhere on an entry then ticks it and opens nothing.
  "Select all" is at the top left ("Select none" once all are ticked), "Done" at the top right. After "Select all" the line that offers all
  that match stays below the top bar while the list scrolls.
- **A long press** (half a second) on an entry starts it as well, with that entry ticked. *Why: that is how phones do it elsewhere; "Select" stays,
  because nobody sees a long press.* A finger that moves scrolls or swipes instead. iOS shows no preview of the page and selects no text on these
  rows; the menu of a mouse stays. Without a connection a message says why nothing happens.
- **The bar takes the place of the tab bar:** how many, litres, money, and "Set station", "Export", "Delete". *Why: more room for
  the list, and nobody changes the page by accident while selecting.* With nothing selected it only says "Tap the fuel stops": no greyed-out
  buttons. Read-only members see "Export" and one sentence why.
- **It ends** with "Done", the back gesture and leaving the page, and the selection with it. Setting the station and deleting end it
  too once nothing is left selected; what was skipped or refused stays selected and the mode stays, and so it does after an export: like the
  desktop's bar. The focus goes back to "Select".
- **Not selectable:** stops that still wait on this device; they stay in the list without a box. Without a connection "Select" is
  off and says why; when it goes away meanwhile, the bar says so.
- The questions, the report, the undo and all rules above are the same as on the desktop.
- With very large text on a narrow phone the buttons show their icons only; the names stay for screen readers.

### Swiping an entry

- On the phone an entry of the history that is swiped from right to left uncovers a red "Delete". It follows the finger. **Only a tap on the
  button deletes;** a long or fast swipe uncovers it, too, and no more. *Why: deleting by a swipe alone happens by accident while scrolling.*
- Deleting then goes the way of the stop's page: at once with an undo, or first the question about consumption. A stop on this device that the
  server refused is discarded after the same question as on its page. One that still waits to be sent cannot be swiped, as its page cannot delete
  it either.
- One entry is open at a time. Swiping back, a tap elsewhere (which does nothing else), scrolling, Escape, selecting and leaving the page
  close it.
- Not for read-only members, not while selecting, not in the desktop's table. Up and down always scrolls unless the finger clearly goes
  across, and to the right a closed entry does not move, so the phone's own swipe back is left alone.
- **An extra:** the button does not exist for the keyboard and screen readers while it is covered; the stop's page and selecting do the same.

## Installing as an app

- **A small card on the dashboard**, on phones and tablets in the browser only: "Gefuel as an app: without the browser's bars, one
  tap away at the pump", with "How it works" and "Not now".
- **Not in the way:** never in the installed app, over a form, before signing in, on the first visit, without a connection, or
  together with "What's new" (that comes first, the card on a later visit).
- **At the end of the dashboard**, so nothing moves when it appears.
- **"Not now" is final** and saved with the account, so it counts on every device. Whoever installs the app sees the card no more:
  opening the installed app counts like "Not now".
- **"How it works"** opens the page "Install as an app", always to be found under "More" as well (in the installed app it is not
  shown there): the steps for iPhone and iPad, for Android and for the desktop, those of the person's own device first, and a
  button "Install now" where the browser offers it, in one card with the logo and what it is good for (0.7.2). Safari offers none, so there the steps are the way.

### Pulling down to refresh (0.13.1)

- Only in the installed app; a browser has this gesture itself. At the very top of a page a round mark comes down with the finger, takes the accent colour where letting go
  refreshes, and turns until the page is loaded, at least 0.6 s. A short pull does nothing.
- The page is loaded again in place, not started anew: what is typed stays, and so does the scroll position. On "Find fuel stations" the location is asked for again, too, unless a place was chosen.
- Not with a sheet or form open, on a map, or in a list that scrolls by itself. Without a connection a message says that the last known state is shown.
- With "reduce motion" the mark stands still while the page loads.

## What's new after an update

- After an update every person sees a sheet once, with the three to five most important changes in plain words, a button "Got
  it" and a link to all changes (release notes on GitHub, in a new tab). The same list stays in "About Gefuel".
- **Never in the way:** only on the dashboard and only when nothing else is open; never over the form for a stop, never while a
  stop waits for the person's attention, never without a connection. Someone who opens the app at the pump and goes straight to
  the form sees it the next time. It is decided when the dashboard opens; a sheet never comes up later, under a finger that is on its way to
  something else.
- **Once per person, not per device:** closing it in any way counts as seen, on the phone and on the desktop.
- **Only when it is worth it:** a release that only corrects errors has no list and shows nothing. Whoever skipped several
  releases sees the newest list, with the older ones in "About Gefuel". New accounts see nothing: for them everything is new.
- Changes that only concern admins are marked and shown to admins only.
- The texts are part of the app, in both languages. The app asks GitHub nothing.

## Picking a station on a map

Since 0.8.0. For a station one is not at.

- **It opens only on its button** in the station field, next to "Nearby": "Search on the map", without a picture "Search more
  stations". The form itself goes on suggesting the stations used before and those nearby. Without station data and without a picture there is no
  button; without a connection a sentence stands in its place, and the own stations are there as always.
- **One dialog over the form**, on the phone the whole screen, with a switch "Map | List", the map first. *Why a switch and not
  a sheet over the map: each has the whole small screen, and dragging has one meaning.* Without a picture the switch is not there and the rest is
  the same. "Back", Escape and the cross close it and leave the form as it was.
- **Where it starts:** it asks for the location when it opens. Refused or not answered, it starts at the vehicle's last station, without
  distances, and does not ask again by itself on this device; "My location" stays. The answer of the device moves the map only when no place was chosen meanwhile.
- **Search** by place or station name, above both; the results are a list. A place leads there, a station opens.
- **A tap on a station** shows its name, address (else the nearest place) and distance; "Use this station" takes it into the form. The map's
  pins of the vehicle's own stations are drops with a check mark, the others signs with a pump, so colour alone tells nothing. Many close together
  are a circle with their number.
- **An own name wins** over the map's, everywhere. "Rename" in the station's panel gives it one for this stop, and so for the
  station; with an own name set, one line there takes the map's name back.
- **"Do you mean this one?"** Gefuel never decides by itself that two stations are one. It asks when a tapped station lies within about 100 m of an own
  one that is not linked to it (yes: the own name stays and is linked; no: the one of the map), and when a new pin lies that close to a known station.
- **Not there?** A long press sets a pin, which then gets a name. "Set here" does the same for the cross in the middle of the map: the way with the
  keyboard. *Why: a long press is hard to discover and impossible with a keyboard or a screen reader.* The pin can be dragged until it is
  taken. One line says who will see it: everyone who sees this vehicle, and nothing goes to OpenStreetMap.
- **The list is the way without seeing the map**, with the same stations and the same steps. A device that cannot draw the map, or takes it
  away in between, gets the list and one sentence why.
- **Live picture of OpenStreetMap:** before the first map, once per device and sign-in, the dialog says that OpenStreetMap learns the IP address and
  the area, with "Show the map" and "List only"; a short line stays below the map.
- OpenStreetMap is credited in a line below the map and the list.
- **Administration, "Map":** the three choices with what each one means, and "Save map". With "Own map" the countries: those that are there or
  on their way first, the others folded away, each with size, date, progress and its buttons; what went wrong is said in words at the country. Fixed by the
  installation, the choice is only shown. The setup has the same three choices as a step of its own, "None" being chosen; it is left out when
  the choice is fixed.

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
- Archived vehicles are not in the switcher ("The archive" below).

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
- **Photo** (0.23.0): only on the vehicle's own page, as a card below the head (on the desktop at the top of the left column), 16:9, cut in the middle. It never replaces the icon: list, switcher and
  overview always show that. A tap opens all of it in a sheet, with choosing another, downloading and removing (asked once more, because nobody can bring it back); members and readers only download. Without a
  photo the owner has one row, "Add a photo", which says who will see it; everybody else sees nothing. So it is without a connection, too: the picture is not kept for that, and the page looks as if there were none.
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

### The archive (0.15.0)

For a vehicle that was sold or scrapped. What the server allows is in `architecture.md`, "Archive".

- **Archiving** is a tinted button above "Delete vehicle", for the owner. Its sheet says in two sentences what happens, asks for the reason (sold, scrapped, other), the date
  (today), the final odometer and, only for "sold", the sale price; both are optional. Contracts and dates that are still open are named, contracts first, at most three and then a count,
  with "Remember to cancel". When they cannot be loaded the sheet says so, and archiving still works.
- **The page of an archived vehicle** says at its top since when and why it is archived, then what was typed, then "View history and costs". No editing, plates, sharing, default vehicle or
  reminders; removing a member, leaving, the export and deleting stay. The owner can reactivate it; that asks once and says that one is reminded of what came due meanwhile, and that payments of the time in between are not entered afterwards.
- **In the list** archived vehicles are a folded group "Archive (n)" at the end, the newest first, with a grey icon and "Sold 2026". They are in no switcher, sidebar, form, choice of the default
  vehicle or import. The export of all vehicles has them at its end, marked. One rule decides everywhere: `activeVehicles`.
- **Looking at one:** "View history and costs" shows it in the whole app, until another vehicle is chosen or "Close" is tapped. A strip under the title says "Archive: Polo, view only" on the overview, history,
  costs with their pages, and the stations. It scrolls with the page, so it never lies over anything. *Why this way: every page shows one vehicle, the default one, and an archived vehicle is never
  that. So the choice stays in this tab: the server does not know it, and signing out ends it, as does reactivating or losing the vehicle.*
- Whatever would change something is not there, and where a read-only member reads "You can only view this vehicle", the text names the archive instead. What is due is not on the overview: the plans rest.
- **Only archived vehicles left:** "No vehicle in use", with a new vehicle and the way to the archive.
- **Members** get an entry in the inbox, and a message when it happens while the app is open. It is no loss of access and does not sound like one.
- **A stop that waited** and was made before the archiving still arrives. One the archive refuses comes back under "Please check" and says what helps: another vehicle, having this one reactivated, or
  discarding the stop. Correcting it offers the vehicles in use; the archived one only when the reason is another, such as the odometer, marked as archived.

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

- **Groups (0.8.0).** Both pages have a few large headings, and below them the lists with smaller ones. What concerns the person or is used most
  comes first. A list keeps its own heading only where the group's does not say it already.
  - Settings: "Profile"; "Vehicles and fuel stops" (default vehicle, currency for new vehicles, the fields of the form); "Sign-in and
    security" (password, two-factor sign-in, single sign-on); "Invitations" for those who may invite; "Import"; "Export". On the desktop the second and the
    last two are sections of "More" of their own, and password and two-factor sign-in stand side by side.
  - Administration, a page for each part since 0.8.1 (`/admin/users` and so on; one long page before): "Users"; "Access" (invitations, who may invite, signing
    in with a password); "Features" (sharing vehicles, fuel prices: what the app offers everybody and an admin can switch off, also the place for later
    ones); "Map" (its picture, the countries); "Instance" (name, language, currency). On the phone "Administration" is the list of them, on the desktop they
    stand in the list of "More". A step-up at the identity provider comes back to the page it started on.
  - Every group and option has a short, stable `id`, so that an address, or later a search, can point to it.
- People appear with their display name first. Where the account matters (tab "More", user list of the administration,
  accepting an invitation), the username stands small below or behind it as `@username`, unless both are the same.
- Settings start with a "Profile" section: the username (read-only) and the display name, which the person can change at
  any time (`PATCH /me`; the same rules as at sign-up; empty means the username; no step-up, audit
  `display_name_changed`). Then the password: a change asks for the current one; an account that signs in through single
  sign-on only gets "Set a password" instead (confirmed with the provider, with a hint why: signing in also when the
  provider is down). Two-factor sign-in, the provider link and invitations follow. Between the profile and the password, on the phone:
  the default vehicle (a choice only with several vehicles) and the currency for new vehicles (empty means the
  instance's). The app's version is on the page "About Gefuel" (see "Help").
- **"Your devices" (0.20.0)**, the last list of "Sign-in and security": this device at the top with the pill "This device", then the others, the one used last first, each with
  its name (as for push messages: browser and system, "Unknown device" where it cannot be told), "Signed in since" and "last used". "Sign out" at a device counts at once, without
  a question; "Sign out all other devices" asks in a sheet first and is there only when there are others. This device has no button: that is the sign-out under "More". Without a
  connection the list says that it needs one, with "Try again". What signs other devices out elsewhere on the page (a new password, the second factor) loads the list again.
- The invitation page, when single sign-on is on: first the account (username, optional display name; the hint says
  the provider's name is used when it is left empty), then the provider button as the main action, then "Or
  with a password:" and the password fields with their own "Create account" button. Under `break_glass` only
  the provider button is shown.

## Export

- "Export" at the end of the settings: "All my data" (the JSON backup) and, as a second list, every
  vehicle the user sees with its CSV. On a vehicle's page a list "Export" after "Shared with" has the CSV of that vehicle
  (every role sees it). A vehicle with costs besides fuel has a second CSV with those, in both places; without any it is not
  offered, and with costs switched off it stays, so that what is recorded can be taken along (`has_costs` of the vehicle, 0.11.0). The footers say what the files hold and that text starting with `= + - @` gets a `'` in the CSV.
- A tap starts the download: a progress bar and the bytes received while it runs; then "Saved: name (size)" with "Save
  again" in a browser, or, in the installed app, "Ready: name (size)" with the button "Save or share" (the share sheet).
  A failure is a red message under the row ("The export did not work." and the reason). The page never changes.

## Import

From a spreadsheet (0.9.0): "Import" above "Export" in the settings, on the desktop a section of "More" (`/settings/import`). Also from the card "No
vehicle yet", from "New vehicle" and from an empty history: the import makes the vehicles, so nobody has to make one first.

- **Five steps**, each a step in the browser's history, so "Back" and the back gesture go one step back: file, vehicles, columns, check, summary. A line says
  where one is. Nothing is stored before the last button; leaving the page asks first. What was chosen lives as long as the page.
- **File:** read on the device, in a worker of its own. What cannot be read is refused with what to do instead. Below it "Earlier imports" with "Undo".
- **Vehicles:** a list per sheet with the number of stops found: a new vehicle, an existing one, or left out. Vehicles one may only view are listed, but cannot be
  chosen; a shared one says who will see the stops. A vehicle takes one sheet per import, the page says so at the second. The fuel is always asked for.
- **Columns:** every column of the file with some of its values and the field it goes to; the uncertain ones stand first with the reason. A line says which
  of date, litres, price and odometer are still missing; only the odometer may. On the desktop it is the table itself with a choice in the head of every column.
  Sheets with the same columns are chosen once. Below: full tank, time, currency of the amounts, header row.
- **A quick question** only for what the file does not say: day or month first, and whether the tank was always full. Nothing is chosen
  beforehand. *Why: a guess that nobody reads would change the numbers.*
- **Check:** the app checks the rows, and the server checks them again before the page opens. Groups by reason; what must be settled has a red border and the words
  "to settle", the rest may stay as it is. A group is answered at once, a row opens between its neighbours (on the desktop beside the list). Every answer is listed and can be taken back.
  With nothing to look at the step is left out.
- **A wrong odometer reading** falls between its neighbours, and one of them contradicts it. When leaving out only one of the two makes the order right, only that one has to be
  settled; else both, and each is answered by itself. What is calculated from the readings after it (trip A, distance, consumption) is asked once it is settled. *Why: one typing error
  made half a page of questions, and "leave out all" would have dropped a good row.*
- **Gefuel corrects nothing by itself:** a changed value, a left-out row, a mark or another currency is always the person's answer. Rows that are on the vehicle already
  stay out unless wanted. Rows that are no stops (totals, texts) are named in one line.
- **Summary:** per vehicle and year the stops, kilometres, litres, amount paid and consumption, calculated like the app's own, to compare with the sheet. The start row of a new
  vehicle becomes date and odometer at purchase, with the switch "The tank was full at purchase".
- **When the server refuses** (somebody logged a stop meanwhile), nothing is stored, and the row stands at "check" with the reason. When the answer is lost, the
  same button asks again; nothing is stored twice.
- **Afterwards:** to the history, undo, and the offer to show fields that the import filled and that this person's form hides.
- **Undo** asks with numbers: how many stops go, how many of them were changed since, which vehicle goes with them. No time limit.
- **Waiting stops** of a chosen vehicle are sent before the check; as long as one waits, the import does. Without a connection the first three steps work.

## Finding fuel stations (0.11.0)

- **One page, "Fuel stations" (`/stations`), about one point:** where the device is, or a place that was searched. Nearby and somewhere else are the
  same page with another point. It answers which stations are there, how far they are and which of them the vehicle knows. It calculates no route, shows no
  prices of today, never says "open now" and does nothing while somebody drives: for that it hands over to the phone's map app.
- **What only Gefuel knows stands first:** up to three of the vehicle's own stations nearby, with the last pump price, its currency and its date. Then all
  stations by distance, the own ones among them with the same shapes as on the map. "Only mine" shows just the own ones, however far. The visits are
  those of the vehicle that is chosen, whoever logged them.
- **The list first, on the phone too.** "List | Map" switches, and the device remembers the last view. *Why not the map first as in the form's dialog:
  there one looks for one known station, here the question is which ones and how far, which rows answer; and it needs no picture and no library.*
  On the desktop the list stands at the left and the map at the right. Without a picture there is the list alone.
- **"All | On the motorway | Off it" (0.19.0)** stands under the search and holds for the list, the map, the own stations and what is searched; the device
  remembers it. A line under it says that expressways count as motorways and that stations nobody can place are only under "All". *Why say it: the
  marks are worked out from the roads in OpenStreetMap, and a wrong promise costs a detour.* With nothing to show, a card in the list says so and offers "Show all", and a line on the map.
  A station on the motorway says so in its details, but never on which side: the data does not tell. When the server's data has no marks the choice is
  not there. The dialog in the form stays without it.
- **The location** is asked for when the page opens, by the same rules as in the dialog. Refused or without an answer: a card says so, and the
  vehicle's stations stand there by visits, without distances. It is not followed: "Update" asks again. When the device knows its place only to more than
  1 km, the distances say "about".
- **Search** as in the dialog: a place moves the point, a line says what the distances count from, and "Back to me" returns. All distances are as the crow
  flies, and one line says so.
- **A station** opens in a sheet, on the desktop in a panel on the map: names, address, distance, the visits with the vehicle, then the buttons. "Open
  route" comes first; within 300 m, as far as the device knows that well enough, "Log a fuel stop here" does. That one opens the form with name, place and
  OpenStreetMap ID filled in; a draft gets the station too. Whether an old station is the one of the map is still asked in the form's dialog only: this
  page links and renames nothing. Further down: the price services of the station's country, the station in OpenStreetMap, and a note to its volunteers.
- **"Open route"** asks once which map app: Apple Maps or Google Maps, on Android also whatever opens a `geo:` link. The device remembers it, and every station
  offers to change it. Copying the coordinates is there as well and is not remembered.
- **Without a connection** the vehicle's own stations with their distances. Where the data has no stations (it covers Europe) the page says so and offers
  to search in the map app.
- **Ways in:** a cell in "More" above the fuel prices and a row on the dashboard above theirs, of the same size and there from the first frame. No fifth
  tab. An admin switches the page on; until then there is no entry, and `/stations` leads back to "More".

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
- **In "More"**, an own group "Help" after the appearance and before the language, with these rows:
  - "User guide": the guide in the wiki, in a new tab, with the arrow that says it leaves the app. The guide is in English for
    now; the German app says so on the row.
  - "Install as an app": the page `/install`, not in the installed app.
  - "About Gefuel": the page `/about`.
- **About Gefuel** (`/about`): the version, what's new (the newest list, the earlier ones behind a tap, and a link to the release
  notes; a development version leads to the list of releases), the source code, the licence (AGPL-3.0 or later, without any warranty) and "Report a problem" (the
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
