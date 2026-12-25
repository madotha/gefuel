# Scope

MVP = what is needed at the pump and for the monthly look at the stats. Everything else ships as small releases after.

| Idea | Scope |
|---|---|
| Fuel stop: date, litres, total price, price per litre | MVP |
| Full / partial fill-up switch | MVP |
| "Missed previous stop" reset | MVP |
| Odometer per stop (required), consumption (L/100 km) | MVP |
| Currency per stop with exchange rate to the vehicle's currency | MVP |
| Coupon per litre | MVP |
| Several vehicles per user, default vehicle | MVP |
| Shared vehicles with roles | MVP |
| Fuel type / station / tags per stop (station as text or map pin; nearest-station lookup later) | MVP (M1) |
| Offline entry and later sync | MVP |
| CSV / JSON export and backup | MVP |
| Other costs: insurance, tax, vignette, car wash | MVP (M2) |
| Service and repair records | MVP (M2) |
| Reminders by date or km, web push | MVP (M2) |
| Statistics charts and periods | Later (M3) |
| Gas stations from OpenStreetMap, picked on a map | 0.8.0, before M2 |
| Station prices from all users of the instance, on a map | Later (M3) |
| Page with links to fuel price services per country (e.g. the TCS radar) | Being worked out |
| Official prices for DE, FR and IT fetched by the server | Optional, later |
| API with scoped tokens, dashboard widget | Later (M3) |
| Attachments: receipt photos | Later |
| Import of fuel stops from spreadsheets (CSV, XLSX, ODS), several vehicles at once, with undo | 0.9.0 |
| Ready-made import from other apps | Later (M4) |
| Electric vehicles (kWh) | Later |
| Reminders by email or Telegram channel | Later |
| Wiki, step 1: installing and running Gefuel, a short user guide without pictures, in English; help links in the app | 0.5.0 |
| Wiki, step 2: the full user guide with screenshots, and German | With 1.0.0 (M4) |
| Webhooks / notifications | Later |
| Nearest-station lookup among all stations | After 0.8.0, with its station data |
| Custom colours, editable dashboard | Later |
| Planner, inspections, supplies, equipment | Later |

## Milestones

| Milestone | Contents | Done when |
|---|---|---|
| M0 Foundation | Concept in repo, stack, layout, dev containers, CI, multi-arch image, password + optional OIDC login, first-run wizard, empty PWA | The empty app runs behind its public address with OIDC |
| M1 Fuel log | Several vehicles, default vehicle, sharing with roles, fuel stops incl. currency/coupon/full/missed, consumption, basic fixed dashboard, offline entry, CSV/JSON export | Real stops are logged for two weeks |
| M2 Vehicle costs | Other costs, service/repair records, reminders with web push | Costs and reminders replace other notes |
| M3 Statistics | Charts and periods, station prices on the map (the map itself comes earlier, with 0.8.0), read-only API + dashboard widget | Stats are trusted and checked monthly |
| M4 Import and public release | Imports, legal pages, sign-up, wiki step 2 | v1.0.0 released |
