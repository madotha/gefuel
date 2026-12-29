# Statistics and dashboard

## Statistics

| Statistic | Period |
|---|---|
| Price per litre over time (line; pump and paid price) | 3 months, 12 months, a year, all time |
| Fuel cost per month | Same periods |
| Fuel stops per month, days between stops | Same periods |
| Consumption L/100 km over time, average, lowest, highest | Same periods |
| Cost per 100 km | Same periods |
| Distance per month or year | Month, year |
| Cheapest / most expensive station | All time, per period |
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
- *Later (M3):* tiles that each user can choose, on the overview. Full statistics have their own pages below `/stats/`, and `/stats/all` lists them (0.16.0, next section).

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
- Nothing is predicted. Where data is too little the number that can be proven is given with its base (stretches, kilometres, how many values).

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
- MVP: a fixed set of parts, in the order of the list in `src/lib/dashboard/parts.ts`. Later each person chooses them; the overview is that board.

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
- The tiles are about fuel; all costs are on the page "Costs".

## Dashboard widget API (M3)

- Read-only, scoped API token for dashboard widgets (e.g. the gethomepage.dev widget).
- Numbers: days since last stop, litres and price of the last stop.
