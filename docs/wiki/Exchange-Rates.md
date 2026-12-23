# Exchange rates

A fuel stop in another currency than the vehicle's is converted with the euro reference rate of the European Central Bank (ECB)
of that day. A rate typed in the form always counts instead.

- The ECB publishes rates on working days, around 16:00 Central European Time. For a weekend, a holiday, or today before that time
  the last rate before counts, at most 7 days back. The form names the day.
- The rate is saved with the stop and does not move afterwards. When editing, a button takes the rate of a changed date.
- If there is no rate (a currency the ECB does not cover, or it cannot be reached), the form asks for one.

## What is requested

The app, not the browser, fetches the published files from `https://www.ecb.europa.eu`. It looks a few times a day whether the newest
rates are there and asks only if not; once more, a few megabytes, when someone adds a much older stop. The request holds
nothing about you or your data.

## Switch it off

Set `FX_PROVIDER=none` in `.env` and run `docker compose up -d`. The app then requests nothing, and every rate is typed. Rates saved with
earlier stops stay.
