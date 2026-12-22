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

- First screen: add button, last price per litre, last stop's cost.
- MVP: fixed set of tiles. Later: editable.
- Advanced statistics live in a separate tab.

## Dashboard widget API (M3)

- Read-only, scoped API token for dashboard widgets (e.g. the gethomepage.dev widget).
- Numbers: days since last stop, litres and price of the last stop.
