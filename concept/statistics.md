# Statistics and dashboard

## Statistics

| Statistic | Period |
|---|---|
| Price per litre over time (line; pump and paid price) | Week, month, year, 2 years, 3 years, all time |
| Fuel cost per month | Month, year, all time |
| Fuel stops per month, days between stops | Month, year |
| Consumption L/100 km over time, average, best, worst | Same periods |
| Cost per 100 km | Same periods |
| Distance per month or year | Month, year |
| Cheapest / most expensive station | All time, per period |
| Totals this year vs last year | Year |

- Stations: check free services to find the nearest station from the stop's location (later).
- All costs use the amount paid, in the vehicle's currency.

### Numbers per year (0.7.0)

The first part of the statistics page. For each year with a stop, newest first: amount paid, kilometres, consumption, cost per 100 km, litres,
number of stops. Cards on the phone, a table on the desktop. The current year is marked "so far" ("bisher"), by the user's date.

- **Year** = the date as entered. Litres, money and the number of stops are those of every stop of the year; money is the amount paid, in the
  vehicle's currency.
- **Consumption and cost per 100 km**: litres (money) by kilometres of all measured stretches that end in the year, never a mean of the stops.
- **A stretch over New Year belongs to the year in which it ends**, for the kilometres too. *Why: the reading on 31 December is not known, and
  a guess would be an invented number.*
- **Kilometres** go by the odometer, from reading to reading, also where a stop is missing: they were driven. So litres and kilometres
  of a year do not give exactly the consumption beside them, and a line below says so. No two readings: a dash.
- **Bought with a full tank** (0.9.0): a vehicle can say that its tank was full at purchase. Together with the odometer at purchase this is a measuring
  point before the first stop: the way from there to the first full tank has a consumption, and its kilometres count, here, on the dashboard, in
  the list and for the averages. Its litres are those filled up on the way, as between any two full tanks. Without the switch, or without the odometer,
  nothing changes: the first full stop has no consumption. It does not count either while a stop is dated before the purchase or has a lower
  odometer, because then nobody knows what was in the tank.
- Without a stop the page says what will be here, with the button to log the first one. It needs a connection.
- *Later (M3):* tiles that each user can choose; the years become one of them (`src/lib/stats/Years.svelte` stands alone for that).

## Station prices (M3)

- Shows what fuel costs at stations, from the fuel stops of all users of the instance: price per litre at the pump
  (without coupons), fuel type and age ("1.839, 2 days ago"). Never who filled up, for which vehicle or how much.
- Needs the station search first, so that two people who fill up at the same place mean the same station.
- An instance admin switches it on or off (off by default); each user can keep their own stops out of it. With few
  users an old price says "usually cheap here", not "cheapest today": the age is always shown.
- Map: stations with the newest price, and when it was logged. One price per station and fuel type, no list of visits.
- Optional, not planned for M3: official prices where they are free to use, fetched by the server, each source switched
  on by the admin and named in the app: Germany (Tankerkönig, free key per instance, on request only), France and Italy (open data files). Switzerland
  has no official source; there only the instance's own prices count.
- No data from the TCS fuel price radar: no interface or licence is published, and the site's terms allow private use
  only. Gefuel only links to it (page with links to price services per country). Sources in [research](research/stations-maps-prices.md).

## Dashboard

- First screen: add button, last stop's cost, last price per litre.
- MVP: a fixed set of parts. Later: editable.

| Part | Shows |
|---|---|
| Card "last fuel stop" | Amount paid, date, litres (full tank or partial fill), price per litre actually paid (as in the history), consumption; all in the stop's currency. Leads to the stop |
| Average consumption, cost per 100 km | Last 12 months, named on the tile; with less data everything since the first stop ("since September 2026") |
| Since the last fill-up | Days, "today" on the same day |
| Last 30 days | Amount paid, today included |
| Pump price | Line of the last 6 prices per litre at the pump (without coupons); only stops in the last stop's currency |

- Consumption is shown with one decimal. Tiles use the vehicle's currency.
- Never an invented number: without a stretch between two full tanks the averages show a dash and what is missing; the
  line needs two prices; without a stop there are no tiles, only the button to log the first one.
- Advanced statistics live in a separate tab.

## Dashboard widget API (M3)

- Read-only, scoped API token for dashboard widgets (e.g. the gethomepage.dev widget).
- Numbers: days since last stop, litres and price of the last stop.
