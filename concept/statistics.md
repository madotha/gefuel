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
