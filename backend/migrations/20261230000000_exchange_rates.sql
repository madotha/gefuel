-- M1 step 13: the euro reference rates of the European Central Bank.
-- Forward only. A released migration is never edited. Expand only: release 0.3.0 does not
-- know this table and works on without it.

-- Units of the currency per 1 EUR, as published. The euro itself has no row (always 1).
-- Public data, nothing about users. fuel_stops does not refer to it: a stop keeps its own
-- copy of the rate and its date, so nothing here ever changes a saved stop.
CREATE TABLE exchange_rates (
    -- The first reference rates are of 4 January 1999.
    rate_date   date           NOT NULL CHECK (rate_date >= DATE '1999-01-04'),
    currency    char(3)        NOT NULL CHECK (currency ~ '^[A-Z]{3}$' AND currency <> 'EUR'),
    eur_rate    numeric(18, 8) NOT NULL CHECK (eur_rate > 0),
    fetched_at  timestamptz    NOT NULL DEFAULT now(),
    PRIMARY KEY (rate_date, currency)
);
