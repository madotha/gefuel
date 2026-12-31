# User guide

A short guide to using Gefuel. The names are those of the English app; the language can be changed under "More". Pictures and a
German version will follow.

- [Log a fuel stop](#log-a-fuel-stop)
- [Log other costs](#log-other-costs)
- [Dates and contracts](#dates-and-contracts)
- [Notifications](#notifications)
- [How the consumption is calculated](#how-the-consumption-is-calculated)
- [Coupons and other currencies](#coupons-and-other-currencies)
- [Fuel stations and "Nearby"](#fuel-stations-and-nearby)
- [A station on the map](#a-station-on-the-map)
- [Find a fuel station](#find-a-fuel-station)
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

1. **Litres**, and the **price paid** or the **price per litre**. The switch above the field decides which; Gefuel calculates the other.
2. **Odometer**: the total reading in kilometres. The last reading stands next to it.
3. **Full tank** is on. Switch it off if you filled up only partly.
4. **Save**.

Date and time are filled in: the moment of saving, unless you change them. Everything under "More details" is optional: currency, fuel, tags, a note.

If something looks unusual, such as more litres than the tank holds or clearly more paid than calculated, the form says so and asks once. It never refuses because of
that. What you typed and did not save is still there the next time.

Changed your mind? Tap "Cancel", or on the phone pull the whole form down. If you have scrolled, go back to its top first. If you have
typed something, Gefuel asks before it is lost.

### Fuel you did not pay for

Type **0** as the price. The stop then says "Free": its litres count for the consumption, the money as 0, and it is left out of the fuel prices.

- **You do not know the litres**, for example when a garage gave the car back with a full tank: log nothing, and at the next stop switch on "A stop before this one is missing".
- **The garage billed the fuel:** log the stop with that price and the rest as a service, so nothing counts twice.
- **Paid with a voucher:** enter the price as usual, and 0 as the amount paid.

### Your own form

Under "More", "Settings", **"Fields for a fuel stop"** you choose for each field: in the form, under "More details", or hidden. The link
"Adjust fields" at the end of "More details" leads there too. The choice counts for you, for all vehicles. A hidden field that has something
in it is still shown when you edit the stop.

### Trip meters

Switch on **Trip A** or **Trip B** there if you write down the trip meter of your car. Reset trip A at every stop; trip B may run on. Gefuel
compares them with the odometer. If kilometres are missing in trip A, it asks whether a fuel stop is missing, and one tap notes that.
Without a connection nothing is compared.

## Log other costs

Service, insurance, tyres, a toll: tap the round button, then **"Costs"** above the form (on the computer also the button "Costs" in the
sidebar). Enter the **amount**, tap **what it was**, save. Title, date and odometer are there if you want them. "More details" holds the provider,
another currency, the period you paid for, tags and a note, and for a part or tyres the warranty.

- "Warranty until odometer reading" is the reading at which the warranty ends, not the distance.
- Without an amount the entry stands in the history and counts in no total.
- The rate of the European Central Bank follows the date: if you correct the date later, the rate of the new day is taken. A rate you typed stays.
- Costs need a connection. Without one, what you typed stays on the device until you save it.

The history then shows both, and above it you choose "All", "Fuel" or "Costs". You only log fuel? Switch off "Log other costs" in the settings (on the
computer under "Fields for a fuel stop"). What you logged already stays.

## Dates and contracts

Service, inspection, road tax, insurance: Gefuel tells you in good time. They stand on the page **"Costs"** under "Dates" and "Contracts". Tap "Date" or "Contract" there to add one.

- **A date** is due on a day, at an odometer reading, or at whichever comes first. "Repeat every" makes it come back. For a reading Gefuel estimates the day from your entries and then says "about".
- **A contract** knows until when it runs and the notice period, and works out the last day to give notice. At first only the owner of the vehicle sees it; "Only visible to me" under
  "More details" changes that. The costs of a contract are seen by everybody who sees the vehicle.
- **Enter the payment by itself:** with a day and an amount Gefuel enters the cost on every payment day. Such costs are marked "automatic".
- **Done:** tap the date, then "Done, log the cost" or "Done without a cost". The next date follows. "Undo", or deleting that cost later, opens the date again. You can also log a cost first: if a date of
  its kind is open, the form asks whether it completes it.
- **Remind me later** is only for you. The date stays, and the others are still reminded.

What is due soon also stands on the overview. Parts, tyres and everything with a warranty are listed under "Parts and equipment".

## Notifications

The bell at the top of the overview (on the computer beside the name Gefuel) shows what is due, which payments Gefuel entered, and changes about shared vehicles. The number counts what you have not seen; once you
looked, it is gone. Notifications stay for 90 days.

- Reminders come between 9:00 and 20:00, in the time zone of your device. How early, you set under "Reminders" in the settings (on the computer under "Vehicles").
- Every vehicle has a switch for your reminders on its page. It is on for your own vehicles and off for those shared with you.

### Push messages

Gefuel can remind you on the lock screen. Switch it on for each device, below "Reminders" in the settings (on the computer under "Vehicles"), and allow notifications when the device asks. "Send a test message" shows whether it works.

- **iPhone and iPad:** only with Gefuel on the home screen (iOS 16.4 or later). Install it first, then open it from there.
- A message only says that something is due. With "Show details" it names the vehicle, the title and the date. Amounts and contract numbers are never in it.
- Signing out ends the messages on that device.

### Mail, Telegram and Discord

If your instance offers them, "Other ways" stands below "Push messages". The same reminders then go there, too.

- **Mail:** enter your address and then the 6-digit code you get there. Every reminder has a link to end them.
- **Telegram:** tap "Set up", open the bot and tap "Start". Then come back to Gefuel.
- **Discord:** create a webhook in a channel of your own server (edit the channel, "Integrations", "Webhooks") and paste its address. Everyone in that channel can read along.

"Show details" counts for all of them. Mail providers, Telegram and Discord can read the messages; push messages are encrypted for your device. When a new way is added, the
inbox tells you: if that was not you, remove it and change your password.

## When a fuel stop was forgotten

Without a trip meter Gefuel compares with what is usual for the vehicle, once it has measured five stretches between two full tanks. It asks
**"Is a stop missing?"** when

- the consumption is far below the usual one (less than about two thirds, and lower than it was twice before), or
- you drove clearly further than one tank brings. For this, enter the size of the tank on the vehicle's page.

The question stands in the form and on the page of the stop. If you forgot to log a stop, tap **"Yes, a stop before this one is missing"**: the
stretch is then left out of the consumption. If nothing is missing, leave it. After a partial fill and without a connection Gefuel does not ask.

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

### How the consumption changes

Tap "Ø Consumption" on the overview to see the history behind the number: for 3 months, 12 months, one year or everything. The tile opens it as soon as there is
a number.

- Each point is one stretch from one full tank to the next. Single points go up and down, because the pump does not always stop at the same level. Trust the line, the mean of
  three stretches. With three or more years, "All" shows the mean of each year instead.
- Tap a point to read it, or open "As a table".
- The span before stands beside the number. "Less" or "more" is only said when there is enough data and the difference is more than chance.
- Below the chart you read what does not count and why, for example a stretch with a missing fuel stop.
- Without a connection you see the numbers of the last time, with their date.

### What fuelling costs, how often you fill up, what a litre cost

The same way, each tile of the overview opens the history behind its number, and "All statistics" below the tiles lists them. The period is chosen as above.

- **Fuel costs** ("Fuel / 100 km"): what you paid, with the span before beside it, the fuel per 100 km, the mean per month and the mean price per litre. The bars
  show each stop for 3 months, else each month, each year from three years on. Money per month jumps around, so rely on the mean. Nothing is said about
  the months before your first logged stop.
- **Fuel stops** ("Since the last fill-up"): how many stops, and the middle of the days between two stops, the litres per stop and the distance per tank. The
  distance per tank shows how you fill up, not how far the tank reaches. With fewer than three stops the page says what it still needs.
- **Price per litre** (the line of the pump price): the price at the pump as a solid line, what you paid dotted. Stops that were free, in another currency or
  with another fuel than the last one are not in the lines, and the page says how many. A stop paid with a voucher for the whole amount has no price paid.

### How far you drive, what you saved, where you fill up

Three more pages are under "All statistics" (from 0.18.0).

- **Kilometres**: how far you drove between the odometer readings of your fuel stops, per quarter, per year and per day. There are no months: a distance over the end of a month would count wholly in the
  later one. A dash means that a reading is missing, not that you drove 0 km. "A year at today's pace" is a rounded estimate and says from which readings it comes; it needs two that are 90 to 400 days apart.
- **Saved**: what you paid less than the pump asked, by discounts, by vouchers for a whole fuel stop, and by rounding and other differences. A minus means that more was paid. The page is there once a vehicle
  has had a discount or another amount paid.
- **Fuel stations**: where you filled up, the most visited first, with visits, litres, what you paid and the last price at the pump with its date. There is no "cheapest": prices change,
  so an old price would mislead. Fuel stops without a station are counted below the list.

## Choose your tiles

Under the last fuel stop the overview shows tiles, each with one number. **"Adjust the overview"** (the last row of the overview, and under "More" next to "Fields for a fuel stop") lets you
choose which ones, and in which order. It counts for all your vehicles and only for you.

- **"On the overview"** lists your tiles. The arrows move a tile up or down, the minus takes it off. **"More tiles"** has the others, each with a short hint; the plus adds one at the end.
  **"Back to the standard"** restores the tiles you got at the start. Every change is saved at once, and it needs a connection.
- **Thirteen tiles:** average consumption, fuel per 100 km, days since the last stop, the last 30 days, the price at the pump, fuel per month (with the last twelve months as small bars),
  the distance per tank, fuel this year next to the year before (fuel only), everything the vehicle cost this year, costs per kilometre, the kilometres of the last
  12 months, what you saved this year, and the station you visit most. New tiles never come by themselves; you find them under "More tiles".
- **Costs:** as long as you have not changed anything, a vehicle with a cost besides fuel gets the two tiles about costs after the others. Once you have chosen, only what you chose is shown; the two stay until you take them off.
  A tile that cannot be calculated for a vehicle, such as the costs or the savings of one without any, is left out there.
- **Not enough data yet:** a tile stays and says what it needs, for example "needs three months".
- **One vehicle differently:** your choice counts for all your vehicles. With more than one, the switch **"A choice of its own for …"** gives the vehicle in view its own tiles. It starts with the ones you have, and
  what you change then is only for this vehicle and only for you. Switching it off deletes that choice, and the one for all counts again; "Bring back its own choice" undoes that while the page is open.
- **With a mouse** you can also drag a tile of your list to its place, at the dots before its name. Escape stops it.
- **On each statistic** the switch "Show on the overview" adds its tile to the end of the overview or takes it off. The page of the fuel costs has one for each of its four tiles.
- **Old servers:** if your server is older than this version, the overview stays as it was, and the choice is there when it is updated.
  If it only lacks some of the tiles or pages, the app says so where you open or choose them.

## Costs: the year, the months and all years

The page "Costs" (up to 0.9.0 "Statistics") shows what a year cost and of what, and its months as bars: tap one to read it. Another year is chosen beside
the title. Below stand all years with what you paid, the kilometres, litres, consumption, cost of fuel per 100 km and the number of fuel stops. The
current year is marked "so far".

- A cost counts on the day you paid it, whatever period it covers.
- The cost per kilometre is everything paid, fuel included, by the kilometres of the year. It is there from 1,000 km in a year.

- A distance over New Year counts in the year in which it ends. So the first stop in January brings some kilometres of December.
- The kilometres come from the odometer, also where a fuel stop is missing. The consumption comes only from distances between two full tanks, so
  litres and kilometres of a year do not give exactly the same value.
- More statistics follow with a later version.

## Coupons and other currencies

**Discount (coupon)**: switch it on and enter the discount per litre. The **price paid** is the amount after the discount, as on the
receipt. The price per litre is the one at the pump. Statistics use the price paid.

**Effective price**: if you pay cash, the till may round 27.03 to 27.05. To keep both, switch on "Effective price" in the fields of
[your own form](#your-own-form): litres times price minus discount, before rounding. The form and the page of the stop show the rounding.

**Another currency**: choose it under "More details". If you leave the rate empty, the rate of the European Central Bank for that day is used,
and the form shows it. A rate you type, for example from your card, always counts instead. If there is no rate, the form asks for one.

## Fuel stations and "Nearby"

Tap the station field and the stations you visit most appear; tap one to take it over. Everyone who shares the vehicle sees the same list.

**All fuel stops at one station:** tap the station in the statistic "Fuel stations", in a fuel stop, or under "Filled up" on the page "Fuel stations". The history then shows only those, with
the litres and the money together. "Show all fuel stops" leads back.

**Nearby** lists the vehicle's own stations within 5 km. Your phone asks for permission the first time. For a new station type the name: the
place is saved with the stop, so it is known the next time. The location is compared on the phone and leaves it only with a stop you save.

"Fuel prices nearby" on the overview and under "More" leads to websites that show current prices in your country. Gefuel sends them
nothing. An admin can switch this off.

## A station on the map

For a station you are not at: tap the station field, then "Search on the map". If your admin has not chosen a map, the button is called "Search more
stations" and opens the list, which can do the same.

- The map starts where you are, or at your last station if you do not share your location. "Map | List" switches between the two.
- Search for a place or a station. Tap a station to see its address and distance, then "Use this station".
- Your own stations are drops with a check mark, the others signs with a pump. Your name for a station always wins. "Rename" gives a station another
  name, for everyone who sees the vehicle.
- "Do you mean this one?" appears when a station lies very close to one you have entered yourself. Gefuel never merges them without you.
- Not there? Press and hold the map, or move the map under the cross and tap "Set here". Give the pin a name. Everyone who sees the vehicle sees it,
  too; nothing goes to OpenStreetMap.

The map needs a connection. Without one you still have your own stations.

## Find a fuel station

"Find fuel stations" on the overview and under "More", if your admin has switched the page on.

- It shows the stations around you: first those your vehicle was at, with the last price you paid at the pump, then all others by distance, as the crow flies. "Only
  mine" leaves the others out.
- "All | On the motorway | Off it" chooses which stations you see. Expressways count as motorways. Gefuel works this out from the roads in OpenStreetMap; a station
  it cannot place for certain is only under "All". It does not know on which side of the motorway a station is. If the choice is missing, your server's
  station data is older: it comes with a later update.
- For another place, type it into the search. "Back to me" returns.
- Tap a station for its address and your visits. **Open route** hands it to your map app; the first time you choose which one, and each station lets you change
  it. When you stand there, **Log a fuel stop here** comes first and fills in the station.
- "List | Map" switches the view, if your admin has chosen a [picture of the map](Map.md). On the computer both stand side by side.
- Something is wrong or closed? "Report it there" leads to OpenStreetMap, whose volunteers keep the map up to date. Gefuel gets the fix with a later update.

The page shows no prices of today and does not know whether a station is open. It works without your location too: search for a place then. Your exact location
stays on your device; your Gefuel server gets it rounded to about 1 km and does not keep it. Without a connection you see your own stations.

## Without a connection

Log the stop as always. It is saved on this device, marked "Not synced yet", and sent by itself when the app is open and the server can be
reached, or with "Sync now". It is never stored twice.

- If the server refuses a stop, for example because the odometer does not fit, the overview shows it under "Please check" with the reason. Correct or
  discard it there.
- Changing and deleting stops needs a connection.
- If you sign out, stops that are not synced stay on the device until you sign in there again.
- You can sign out without a connection, too. Your data leaves the device at once; the server is told when you next open the app with a connection.

## Correct or delete a stop

Tap a stop in the history, then "Edit" or "Delete". An odometer reading must fit between the stops before and after it.

On the phone you can also swipe an entry of the history to the left and tap the red "Delete". The swipe alone deletes nothing.

After deleting, "Undo" brings the stop back for a few seconds.

To get back to the top of a long history, tap its tab at the bottom again.

**Several stops at once:** tap "Select" at the top of the history, or press an entry for half a second. Then tap the stops, or "Select all". The bar at the bottom sets the
station, exports the stops as CSV or deletes them. "Done" or going back ends it. "Undo" brings back what was deleted; setting the station cannot
be undone. It needs a connection, and stops that still wait on the phone cannot be selected.

Sometimes Gefuel asks first: **"Was this a real fuel stop?"** It does so when the consumption would look too low without the stop.

- **Yes, delete and leave the stretch out**: you did fill up there. The next stop is marked "A fuel stop before this one is missing", so
  no wrong number appears.
- **No, just delete**: the stop was entered twice or by mistake. Without it the numbers are right.

## On the computer

In a wide window Gefuel has a sidebar with all vehicles; one click switches to another. The history is a table: search for a
station, a tag or a word of the note, or choose a year. A stop opens beside the table, and so does the form for a new one.

"Columns" above the table sets what it shows, such as the note, tags or the price at the pump. The choice counts for all your vehicles and on all your
computers. Drag the line beside a heading to change a width; a double click on the line brings the normal width back. If the columns need more room than there
is, the table scrolls sideways.

The sidebar gets wider or narrower when you drag its edge, and the button at its bottom folds it to icons. The widths stay on this device.

**Several stops at once:** tick them, with Shift for a range, or tick the box at the top and choose all that match. The bar at the bottom then
sets the station, exports them as CSV or deletes them.

- If someone changed one of the stops meanwhile, it is left out and stays selected. "Delete anyway" deletes it as well.
- "Undo" brings back what was deleted. Setting the station cannot be undone.

**With the keyboard:** arrow up and down move between the stops, Enter opens one, Space ticks it, Esc closes or ends the selection. In
the form Tab leads through the fields and Enter saves.

Two shortcuts work on every page: **Ctrl+K** (on a Mac **Cmd+K**) opens the search, and Enter there starts a new fuel stop; **Ctrl+Enter**
(**Cmd+Enter**) saves the open form, also from the note. "More", "Keyboard shortcuts" lists all keys and switches these two off, for example
when you want the browser's own Ctrl+K back.

## Vehicles

The name at the top switches between your vehicles; on a wide screen they are all in the bar at the left. Under "More", "Vehicles" you add one and change its details and plates. The default
vehicle is the one the app opens with.

"Add a photo" on the vehicle's page gives it a picture (JPEG, PNG or WebP). Everyone you share the vehicle with sees it and nobody else; where and when it was taken is removed from the file. Tap the photo
to see all of it, to choose another one, to download or to remove it.

The currency of a vehicle can be changed only while it has no fuel stops. Deleting a vehicle removes it at once for everyone it is
shared with, and the app cannot bring it back.

### Sold or scrapped: the archive

On the vehicle's page the owner taps "Archive vehicle" and chooses the reason and the date; the final odometer reading and the sale price are optional. Gefuel names
contracts and dates that are still open, so you can cancel them.

- Everything stays readable for everyone who saw it, and can be exported. Nothing new can be logged or changed, and reminders stop.
- The vehicle is no longer among the others: you find it under "More", "Vehicles", "Archive". "View history and costs" on its page shows it in the whole app until you
  choose another vehicle or tap "Close".
- A stop that was logged before and still waits on a phone arrives. One logged later does not: move it to another vehicle or discard it, or reactivate the vehicle first.
- "Reactivate" takes the vehicle back into use at any time, also to correct something. You are then reminded of what came due meanwhile, but payments
  from the time in the archive are not entered afterwards.

## Share a vehicle

On the vehicle's page under "Shared with". The other person needs an account on the same Gefuel.

- **Create a link**: send it or show its QR code. It works once and for 7 days.
- **Add a person**: choose someone from the list, if an admin has switched that on.

| Role | May |
|---|---|
| Owner | Everything, including sharing and deleting the vehicle |
| Member | Log, change and delete all fuel stops of the vehicle |
| View only | See everything, change nothing |

Tap a person to change the role, remove them or hand the vehicle over to them. After that the new owner also sees the contracts that only you saw, and you do not any more. Members can leave a vehicle themselves.

## Import

Bring the fuel stops you have in a spreadsheet: "Import" in the settings, on a wide screen under "More". It is easier on a computer, where you see the whole
table.

1. **File:** CSV, XLSX or ODS, at most 10 MB. It is read on your device; only the fuel stops are sent.
2. **Vehicles:** each sheet goes to a new vehicle or to one you have. One sheet per vehicle and import; import a second one afterwards with the same file.
3. **Columns:** Gefuel recognises them by their names and values. Look at those marked "please check". Date, litres and a price are needed.
4. **Check:** rows with something odd, by reason. Gefuel changes nothing by itself: you change the value, leave the row out or import it as it is. A price of 0 is asked about, too: other apps write it when the price is not known. Fuel stops that are in Gefuel already are left out.
5. **Is this right?** Compare the sums per year with your spreadsheet, then import.

- A first row with only a date and an odometer reading becomes the purchase of a new vehicle. If the tank was full then, switch that on: the first distance counts, too.
- A fuel stop abroad with converted amounts: choose the currency and type the price per litre from there. The amount you paid stays.
- **Undo:** the whole import, at any time, under "Earlier imports". A vehicle that came with it goes, too, if nothing else is on it.
- At most 5000 fuel stops at once. XLS, Numbers and files with a password have to be saved as XLSX or CSV first. Miles and gallons are not converted.

## Export

- **One vehicle**: a CSV file for a spreadsheet with its fuel stops, and, if it has any, one with its other costs, on the vehicle's page or at the end of the settings.
- **Everything**: "All my data" in the settings, a JSON file with your vehicles, those shared with you, and all their stops and costs. Photos are not in it; you download them on the vehicle's page.

In the app on the home screen, tap "Save or share" when the file is ready. In the CSV, a text that starts with `=`, `+`, `-` or `@` gets a `'` in
front, so that a spreadsheet does not run it as a formula. Stops that are not synced yet and deleted ones are not in the files. The CSV
can be [imported](#import) again; the JSON file cannot yet.

## Find a setting

Type what you look for at the top of "More": "dark", "backup", "2FA". Gefuel opens the right page and marks the option for a moment. Admins also
find the options of the administration. The search knows pages and settings, not your fuel stops: those you find in the history.

## Your account

Under "More", "Settings" (on a wide screen "Account and sign-in") you change your display name and password, and set up two-factor sign-in with an authenticator app. Keep the
recovery codes: each one signs you in once if you lose the phone. If that fails too, ask whoever runs your Gefuel.

"Your devices" at the end of "Sign-in and security" shows where you are signed in. Lost a phone, or do you not know one of them? Sign it out
there, or all others at once, and change your password. A device that has no connection keeps what is stored on it until it is online again.

## Install as an app

Gefuel can sit on the home screen like an app and then opens without the browser's bars. "More", "Install as an app" has the steps for
iPhone and iPad, Android and the computer. In the app you sign in once more.

In the installed app, pull a page down at its top and let go to load it again. What you have typed but not saved stays.
