# Statistics and dashboard

## Statistics

| Statistic | Period |
|---|---|
| Price per litre over time (line; pump and paid price) | 3 months, 12 months, a year, all time |
| Fuel cost per month | Same periods |
| Fuel stops per month, days between stops | Same periods |
| Consumption L/100 km over time, average, lowest, highest | Same periods |
| Cost per 100 km | Same periods |
| Distance per quarter or year (never per month, see "Kilometres") | Quarter, year |
| Stations: visits, litres, paid, the last price with its date; no "cheapest" (see "Stations") | Same periods |
| Totals this year vs last year | Year |

- Stations: check free services to find the nearest station from the stop's location (later).
- All costs use the amount paid, in the vehicle's currency.

### Numbers per year (0.7.0)

On the page "Costs", below the chosen year. For each year with a stop, newest first: amount paid, kilometres, consumption, cost per 100 km, litres,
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
- Full statistics have their own pages below `/stats/`, and `/stats/all` lists them (0.16.0, next section).

### The history behind each number (0.16.0)

Four statistics, one behind each tile of the overview: consumption, fuel costs, price per litre, fuel stops. All rules are functions of
`gefuel-calc` (`stats.rs`, see [architecture.md](architecture.md), section 5); the day comes from the user, as for the overview. A week and a
month are no periods: they hold too few stops to show anything.

**Periods**

| Period | Dates (both included) | Compared with | Shown by |
|---|---|---|---|
| 3 months | the same day three months ago to today | the same period as it was on the same day a year before | single stops and stretches |
| 12 months | the same day a year ago to today: the span of the overview's averages | the 12 months that end the day before | months |
| A year | 1 January to 31 December | running: the year before up to the same day ("so far"); over: the whole year before | its twelve months |
| All | the first stop to today (to the last stop when that is dated later) | nothing | years; months while the stops touch fewer than three calendar years |

- A day that a month does not have is its last day: three months before 31 May is 28 or 29 February, a year before 29 February is 28 February.
- The last 12 months touch 13 calendar months; the first is cut at the period's first day and the last at today. *Why not twelve whole months: the
  number at the top has to be the tile's number, and that one runs from day to day.*
- A stop dated after today counts in its year and in "all", not in the last 3 or 12 months.
- Each month or year says where it lies: before the vehicle's first stop (nothing was logged, which is not "nothing paid"), over, running, still to
  come, or after the archive. A period before the first stop has its dates and no number.
- A month after today that has a stop already (dated ahead, or the device's clock is behind) is running: its numbers are in the total, so they are shown.
- **An archived vehicle** has nothing after the day it was sold or scrapped, or after its last stop when that is dated later: "All" ends there, the months
  of a mean are counted up to there, and bars and table show nothing after it. The month and the year in which it ended are over, never "so far";
  that year is compared up to the same day of the year before, as half a year does not stand beside a whole one. 3 and 12 months stay counted from today. *Why: the page has to begin with the number of its tile.*

**Rules for every statistic**

- Totals and means are those of the overview and of "Numbers per year", added up by the same code: litres, money and stops of a month are those of
  every stop dated in it; consumption and fuel per 100 km are litres (money) by kilometres of the measured stretches that end in it, never a mean of
  stops or of months. A stretch belongs to the month and year in which it ends.
- A month without a stop is zero money and zero stops, and a gap in a line of consumption, not zero.
- One stretch is noise (the pump's cut-off differs by 1 to 2 litres, which is 0.2 L/100 km on 700 km and 1 on 150 km). So a chart shows every stretch
  as a point and a line through the mean of three: litres by kilometres of the stretch and the two measured ones before it, also when those end
  before the period. The vehicle's first two stretches have no line. A stretch that does not count is skipped, it does not break the line.
- A comparison in words needs 3 measured stretches and 1,000 km on both sides and a difference of at least 3 % of the earlier value (from the
  exact sums, not from the rounded numbers). With enough on both sides and a smaller difference the page says "about the same"; with too little both
  numbers stand side by side without a word. Money is never given a verdict.
- Nothing is predicted (one estimate, named as such: "A year at today's pace" under Kilometres). Where data is too little the number that can be proven is given with its base (stretches, kilometres, how many values).

**Consumption**

- The page draws every stretch in every period, and the mean of each year instead of the line from three years with a stretch on; the months of the
  answer are not drawn. *Why: [ux.md](ux.md), "The page behind a tile".*
- Lowest and highest stretch from two stretches on, by the exact value; of equal ones the newest.
- Summer are the stretches of the period that end from April to September, winter those from October to March; each mean needs 3 stretches.
- What does not count is listed with its reason: a stretch with a stop marked "a stop before this one is missing" (its litres are not all known;
  its kilometres were driven, its money counts), a stretch without distance, the stops up to and including the first full tank with a reading
  (nothing to measure from), and the stops after the last one (they count once the next full tank closes their stretch).

**Fuel costs**

- The page shows the sum paid as its number, beside it the sum of the span before (never with a verdict, and not at all where logging began inside that span),
  and as facts the fuel per 100 km (with the server's words), the mean per month, the mean price paid per litre and what was not counted. The bars are one for
  each stop for 3 months, else one for each month, and one for each year from three years on. The chart begins with the first month that was logged:
  what lies before it is not "nothing paid". *Why a sum above a mean: the sum is what the person remembers; the mean is the answer to "what does it cost
  me", and says so.*
- Paid per month or year, and stop by stop for 3 months; beside it the amount of the span compared with.
- **Mean per month**: paid by the calendar months from the vehicle's first stop (not before the period) to the period's end (not after today or the
  archive, but up to the last stop when that is dated later). A month that has begun counts as one, the running one too, as on the page "Costs". The last
  3 and 12 months never count more than 3 and 12: their two cut months make one. Months without a stop count. Below 3 months there is no mean.
- **Mean price paid per litre**: paid by the litres it was paid for, 3 decimals, in the vehicle's currency. Stops with nothing paid (free fuel, a
  voucher) are left out of the litres and counted beside it; in every other number they stay.

**Price per litre**

- Two lines, both stop by stop and joined from one stop to the next: the pump as a solid line with round marks, the price paid dotted with square marks, so
  they differ by their shape and not by colour alone. Where the price paid was always that of the pump there is one line and the page says so. The lines
  say which fuel and currency they show, and each stop that is not in them is named with its reason. No comparison with another period.
- Price at the pump (3 decimals) and price paid (paid by litres, as a stop shows it), stop by stop in every period. *Why no mean per month: it
  would be a price nobody saw.*
- The lines are in the currency and of the fuel of the period's last stop that was not free. Left out and counted, each stop once: free fuel,
  another currency, another fuel. The page names the fuel. A stop names its fuel only when it is not that of the vehicle, so one without is of the
  vehicle's fuel, as everywhere in the app: after the vehicle's fuel is changed, of the new one. "Other" without a name and a named one ("E85") are
  two fuels; upper and lower case make no difference.
- A stop paid with 0 at a normal price at the pump (a voucher for the whole amount) has no price paid: it stays on the line of the pump, leaves a
  gap in the line of the price paid, and is never the lowest or highest price paid. *Why: 0.000 per litre is no price anybody asked for.*
- Lowest and highest of each line from two prices of that line on; of equal ones the newest.

**Fuel stops**

- The number is the count of stops, with the litres; the span before stands beside it without a verdict. A median that is missing says why instead of
  a number: fewer than three fuel stops in the period, a missing stop between them each time, or no two in a row with a reading and a distance between
  them. Bars: the litres of each stop for 3 months, else the stops of each month or year.
- Stops per month or year. Three medians, from 3 stops in the period: days from one stop to the next (by their dates; two on one day are 0), litres
  per stop (partial fills too), and kilometres from one stop to the next where both have a reading and something was driven. The last is called
  "distance per tank", never "range": it says how the person fills up.
- The way to a stop belongs to the period that holds this stop, like a stretch. The way to a stop marked "a stop before this one is missing" counts
  for neither days nor kilometres, and the page says how many there are.
- A median is exact: the middle value, or the half between the two in the middle.

### Kilometres (0.18.0)

How far the vehicle was driven, with the periods and the rules above. All rules are in `distance.rs` of `gefuel-calc`.

- **From reading to reading** of the fuel stops, a purchase with a full tank included: the same function as the kilometres in "Numbers per year", so the
  page, the tile and the cost per km never differ. A way belongs to the period and the bucket in which it ends, like a stretch.
- **Quarters and years, never months**: quarters where the other statistics have months, the single ways for 3 months. *Why: a way over the end of a month lies
  wholly in the later month. With two or three stops a month such bars would show when somebody filled up, not how far they drove.*
- **A gap is not zero.** A quarter in which no way ends has no number: how far the vehicle went is not known, and its kilometres are in the next one that has a
  reading. Two equal readings are 0 km, which is known.
- A stop without a reading ends no way; its kilometres are in the next one, and the page says how many such stops there are. A way with a missing stop on it counts: it
  was driven.
- **An odometer that was replaced or corrected.** A stop with a reading below the one before is refused, so the readings only rise; after a new instrument
  the old count goes on or the reading stays unknown. Should there be a lower reading all the same, no way ends with it and the next one starts from it: nothing is taken off.
- **Readings of costs do not count for the kilometres** of a period. *Why: they are no measure in "Numbers per year" either, they may contradict the stops, and one year
  must not have two numbers of kilometres.* They do count for the estimate below, as for the dates and contracts.
- **The reading typed when the vehicle was archived** is in no period either. The way to it from the last reading of a stop is given apart, beside a period that has a number.
- **Kilometres per day**: those of the period by the days between the readings at both ends of its ways, not by the days of the period. *Why: the first way
  mostly begins before the period, and after the last reading nobody knows.* One decimal, from 14 days on.
- **A year at today's pace** is the only estimate in the statistics, and is called one: the kilometres from the newest reading back to the latest one that is
  at least 90 days older, by their days, times 365 (`Odometer::year` in `plans.rs`). None without such a reading, when that one is more than 400 days older (it would be the mean of years, not today's pace), when the newest is more than 90 days old, when nothing
  was driven, and for an archived vehicle. *Why not the speed of the dates and contracts: that may come from two weeks, which is enough for a reminder and no measure of a year.* It
  comes with the dates of its two readings. It looks at today, whatever the period, so it is not shown beside a year that is over.
- **It is shown rounded**: to tens below 1,000 km, to hundreds below 100,000, else to thousands. The server's number is exact.
- **A purchase with a full tank whose day nobody entered** starts the first way, too. Then no day is named before which there was no reading, on the page and on the tile.
- **The table** has one decimal in every row as soon as one of them has a decimal, so that it adds up. The bars and the number are whole kilometres.
- The span before stands beside it without a verdict, and only when the readings go back to its first day.

### Savings (0.18.0)

What was paid less than at the pump, with the periods and the rules above, in the vehicle's currency. All rules are in `savings.rs` of `gefuel-calc`.

- **Per stop** they are what the stop's page shows (`savings`, [architecture.md](architecture.md) section 5): the *discount* per litre, and the *rest*, which is rounding or any other
  difference between the amount calculated and the amount paid. Both are only added up. The rest is negative where more was paid, and so a sum can be negative, too.
- **Abroad** the totals are exchanged with the rate of the stop, not the savings: so the price at the pump is always paid + discount + rest, for a stop and for every sum. What was no
  saving in the stop's currency is none in the vehicle's, whatever the cents do.
- **A voucher for the whole amount** is a rest like any other and is in the sum, but it is also given apart. *Why: it is paid less than at the pump, but nobody would call 84.00 "rounding".*
  Free fuel has no price at the pump and saves nothing.
- **The app** shows the discount, these vouchers, and the rest without them, which add up to the sum.
- **The share** is the savings in percent of what the fuel cost at the pump, not of what was paid; one decimal.
- **Only for a vehicle with savings.** One that never had a discount or a difference, in whichever period, is told so: the page is not offered and the tile is left out. Once there was one,
  a year without any says 0, which is true.
- Months and years, and the stops for 3 months, as for the fuel costs. The span before stands beside it without a verdict (it is money), and only when the log goes back to its first day.

### Stations (0.18.0)

Where the vehicle was fuelled: for each station the visits, litres, amount paid in the vehicle's currency, and the last price at the pump with its date and currency. A list, no chart.

- **What is one station** is decided as for the stations offered in the form ([architecture.md](architecture.md), "Stations (API, 11b)"), by the same function (`src/stations.rs`): the same station of the map
  is one whatever its name; else the name, and the same name more than about 500 m apart is two. A name typed without a place belongs to the station of that name visited nearest in time.
  *Why the same function: the form and the page would otherwise count the visits of one station differently. Why the name alone is not enough: chains have many
  stations of one name. Why a typed name does not join a station of the map by the place alone: many stations stand side by side.*
- **All stops of the vehicle decide** what is one station, and only then the stops of the period are counted. *Why: otherwise a station would fall apart in a year in which its place was never logged.*
  Its name is the newest one, whatever the period.
- **No order by price and no "cheapest" (decided by the owner).** Most visits first, then the latest visit. *Why: prices move, so a station visited in a cheap month would look cheap.* So a price never
  stands without its date. It is that of the last stop of the period that was not free.
- At most 100 stations are listed; how many are left out, with their visits, litres and money, stands beside them. Stops that name no station are counted, too.
- Each station names its newest stop (`last_stop_id`, 0.24.0), with which the history shows the stops there ([architecture.md](architecture.md), "The stops of a station").
- Only this vehicle's stops, as everywhere below `/stats`: nothing from other vehicles or users. It is not the page of station prices below.

### The tiles each user chooses (0.17.0)

The tiles of the overview are the choice of each user: which ones, and in which order. One choice for all vehicles, and from 0.18.0 on a vehicle can have its own. How it is stored and sent:
[architecture.md](architecture.md), "The tiles each user chooses". A tile is the preview of a page and never has a number of its own: it is the page's number, from
the same function and for the same dates (`tiles.rs` in `gefuel-calc`).

| Tile | Number | Dates | Page |
|---|---|---|---|
| `consumption` | L/100 km | last 12 months | consumption |
| `fuel_per_100` | fuel per 100 km | last 12 months | fuel costs |
| `since_last` | days since the last stop | | fuel stops |
| `last_30_days` | paid for fuel | 30 days, today included | fuel costs |
| `price` | newest price at the pump, and a line of 6 at most | however old they are | price per litre |
| `fuel_month` | mean per month, and 12 bars | last 12 months | fuel costs |
| `per_tank` | median of the kilometres from one stop to the next | last 12 months | fuel stops |
| `year_compare` | paid for fuel, this year and last | the year so far, and up to the same day a year before | "Fuel costs" of this year |
| `costs_year` | everything paid, and how much of it was fuel | the year so far | "Costs" |
| `cost_per_km` | everything paid by the kilometres | the year so far | "Costs" |
| `distance` (0.18.0) | kilometres driven | last 12 months | kilometres |
| `savings` (0.18.0) | paid less than at the pump, by discount and by the rest, and its share | the year so far | savings |
| `stations` (0.18.0) | the most visited station with its last price and the date | last 12 months | stations |

- **The standard** are the first five, in this order. Who chose nothing follows it, also when a later release changes it; a new tile never comes by itself
  onto a board that somebody chose. No sizes to choose: small or wide belongs to the tile.
- **Two ways to have no number.** Not enough logged yet: the tile stays, with a dash and what is missing. Not possible for this vehicle: the tile is left
  out there and says nothing. That is only so for the two tiles about all costs, on a vehicle without a cost besides fuel (one without an amount is one,
  too; which year does not matter), and for `savings` on a vehicle that never had any. *Why: one choice counts for all vehicles, and on a vehicle that is only fuelled these tiles would say what the tiles about fuel
  say already.* A reading, a full tank or a month can still come, so their lack is never "not possible".
- **A vehicle's own list** (0.18.0) counts for it instead of the choice for all, as a whole: the two are never mixed. It is also only of the person who chose it, whatever
  their role. It says which tiles, not what they say.
- What is missing is one of: a stop at all, two full tanks, two prices, three months, three stops in the period, two readings, a log that goes back to 1 January of last
  year, 1,000 km in the year, a cost, a discount or a difference, a stop that names its station. The limits are those of the pages.
- **When the log began inside the dates** of a tile its number is from there on, and the tile gets that date to say so ("since September").
- **`fuel_month`**: the last 12 months touch 13 calendar months. The tile has the newest twelve bars; the oldest, a cut month, is only on the page. The mean is the
  page's and holds its days, too. Months before the first stop have no bar.
- **`price`** follows the rules of its page: one currency and one fuel. (The older field `recent_prices` of the summary looks at the currency only.)
- **`year_compare` is about fuel**, like every tile that says "paid". *Why not all costs: other costs are often logged from some later day on, and then this year with an
  insurance would stand beside a last year without one.* Both amounts stand side by side without a verdict. When the log began after 1 January of last year
  there is no second amount, because it would miss something; this year's stays.
- In a year without an entry yet the sums are 0, which is true. For an archived vehicle "this year" is the year of its archive.
- Archived and shared vehicles, free fuel, vouchers, stops in another currency: as on the pages. A tile is about the vehicle, so every role sees the same number.
  The switches for costs (the admin's and one's own) hide no cost that is there.

### Costs per year (0.10.0)

Everything paid for the vehicle, fuel apart from the rest. For each year with a fuel stop or a cost, newest first: the total, fuel, the
other costs by group and category ([data-model.md](data-model.md), "Cost"), cost per km, and fuel and other costs for each of the twelve months.

- A cost counts in the year and month of its date as entered, in the vehicle's currency, whatever period it covers. *Why: spreading an
  insurance over its months would show amounts nobody paid in them.* A cost without an amount is an entry like any
  other: it is counted in the number of entries of its month, year and group, and adds nothing to any amount of money, nor to the cost per km.
- **Cost per km** = everything paid in the year, fuel included, divided by the kilometres of the year as in "Numbers per year", 2 decimals. A
  dash without two readings of fuel stops (the reading of a cost is no measure) and below 1000 km in the year (`PER_KM_FROM_KM`), with the
  words "from 1,000 km". *Why: everything paid, the first fill included, over a first week gave 13 per km.*
- Fuel, litres, kilometres, consumption and cost of fuel per 100 km are the numbers of "Numbers per year", unchanged. Without other
  costs the total is what was paid for fuel.
- **The page "Costs"** (`/costs`) shows one year (the total, a bar with fuel and each group and their numbers, cost per km), its months as bars with
  fuel and the rest one above the other, and all years. A month is read by touch, mouse or arrow keys. While the vehicle has no other cost
  the page is about fuel: the year with the average per month and the cost per 100 km, the months, and the years as before.
- Below the months stand the next dates, contracts and parts (0.12.0, see [ux.md](ux.md)); on the desktop at the right of the money.
- **Average per month**: the total by the months that count: up to this month in the running year, and from the first month with an entry in the
  vehicle's first year.
- The history shows fuel stops and costs together or apart; the head of a month gives the total, fuel and costs of what is shown.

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
- Up to 0.16.0 a fixed set of parts, in the order of the list in `src/lib/dashboard/parts.ts`; from 0.17.0 the standard, and each person chooses the tiles (above). The
  last stop stays where it is.

| Part | Shows |
|---|---|
| Card "last fuel stop" | Amount paid, date, litres (full tank or partial fill), price per litre actually paid (as in the history), consumption; all in the stop's currency. Leads to the stop |
| Average consumption, fuel per 100 km ("Cost per 100 km" up to 0.9.0) | Last 12 months, named on the tile; with less data everything since the first stop ("since September 2026") |
| Since the last fill-up | Days, "today" on the same day |
| Last 30 days | Amount paid, today included |
| Pump price | Line of the last 6 prices per litre at the pump (without coupons); only stops in the last stop's currency |

- Consumption is shown with one decimal. Tiles use the vehicle's currency.
- Never an invented number: without a stretch between two full tanks the averages show a dash and what is missing; the
  line needs two prices; without a stop there are no tiles, only the button to log the first one.
- The tiles of the standard are about fuel; all costs are on the page "Costs", and since 0.17.0 in two tiles to choose.

## Dashboard widget API (0.25.0)

- `GET /widget` with an access key, e.g. for gethomepage.dev; its fields are in [access-keys.md](access-keys.md). It takes every number from the summary.
