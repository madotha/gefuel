//! Automatic exchange rates through the API, from saved files in the ECB's format
//! (`tests/ecb/`, made-up rates). No test asks the ECB. Which rate counts is tested with
//! the vectors of `testdata/calc/fx.json`; here run those that need stored rates.

use crate::common;

use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
};

use axum::{
    Router,
    http::{Method, StatusCode},
};
use gefuel::{
    db::{JobLock, try_job_lock},
    ecb::{FetchError, Fetched, File, Source},
    rates::{NoRate, Rates, RatesError},
    web::router,
};
use serde_json::{Value, json};
use sqlx::PgPool;
use time::{Date, Duration, OffsetDateTime};
use uuid::Uuid;

use common::{NewUser, Reply, call, config, create_user, get, get_as, login, state};

const PASSWORD: &str = "correct horse battery";

/// Answers with these files and remembers what was asked for.
#[derive(Default)]
struct Saved {
    files: Mutex<Vec<(File, String)>>,
    asked: Mutex<Vec<File>>,
}

impl Saved {
    fn with(files: &[(File, &str)]) -> Arc<Self> {
        let files = files.iter().map(|(f, xml)| (*f, (*xml).to_owned()));
        Arc::new(Self {
            files: Mutex::new(files.collect()),
            asked: Mutex::default(),
        })
    }

    fn asked(&self) -> Vec<File> {
        std::mem::take(&mut *self.asked.lock().unwrap())
    }
}

impl Source for Saved {
    fn fetch(&self, file: File) -> Fetched<'_> {
        self.asked.lock().unwrap().push(file);
        let files = self.files.lock().unwrap();
        let found = files.iter().find(|(name, _)| *name == file);
        let answer = found.map(|(_, xml)| xml.clone().into_bytes());
        Box::pin(async move { answer.ok_or(FetchError::Request("cannot connect")) })
    }
}

/// The ECB cannot be reached.
fn unreachable() -> Arc<Saved> {
    Saved::with(&[])
}

const HISTORY: &str = include_str!("../ecb/hist.xml");

struct Setup {
    pool: PgPool,
    app: Router,
    token: String,
    owner: Uuid,
}

/// Signed in; automatic rates from `source`, or switched off.
async fn setup(pool: PgPool, source: Option<Arc<Saved>>) -> Setup {
    let owner = create_user(&pool, "owner", PASSWORD, NewUser::default()).await;
    let clock = gefuel::auth::throttle::LimiterClock::manual();
    let mut state = state(config(), pool.clone(), &clock);
    if let Some(source) = source {
        state.rates = Arc::new(Rates::with_source(source));
    }
    let app = router(state);
    let token = login(&app, "owner", PASSWORD).await;
    Setup {
        pool,
        app,
        token,
        owner,
    }
}

async fn store(pool: &PgPool, date: &str, currency: &str, rate: &str) {
    sqlx::query("INSERT INTO exchange_rates (rate_date, currency, eur_rate) VALUES ($1::date, $2, $3::numeric)")
        .bind(date)
        .bind(currency)
        .bind(rate)
        .execute(pool)
        .await
        .unwrap();
}

fn stop(date: &str, currency: &str, total: &str) -> Value {
    json!({
        "occurred_at": format!("{date}T12:00:00+01:00"), "odometer_km": null, "volume_l": "40",
        "price_entry": "total", "pump_total": total, "currency": currency
    })
}

/// (field, code) of the first rejected field.
fn rejected(reply: &Reply) -> (&str, &str) {
    reply.assert(StatusCode::UNPROCESSABLE_ENTITY);
    let error = &reply.json["errors"][0];
    (
        error["field"].as_str().unwrap(),
        error["code"].as_str().unwrap(),
    )
}

impl Setup {
    async fn vehicle(&self, currency: &str) -> Uuid {
        sqlx::query_scalar(
            "INSERT INTO vehicles (owner_id, name, fuel_type, currency)
             VALUES ($1, 'Vehicle', 'petrol', $2) RETURNING id",
        )
        .bind(self.owner)
        .bind(currency)
        .fetch_one(&self.pool)
        .await
        .unwrap()
    }

    async fn create(&self, vehicle: Uuid, body: &Value) -> Reply {
        call(
            Method::POST,
            &format!("/api/v1/vehicles/{vehicle}/fuel-stops"),
        )
        .token(&self.token)
        .json(body)
        .send(&self.app)
        .await
    }

    async fn put(&self, vehicle: Uuid, id: &Value, body: &Value) -> Reply {
        let id = id.as_str().unwrap();
        call(
            Method::PUT,
            &format!("/api/v1/vehicles/{vehicle}/fuel-stops/{id}"),
        )
        .token(&self.token)
        .json(body)
        .send(&self.app)
        .await
    }

    async fn rate(&self, from: &str, to: &str, date: &str) -> Value {
        let path = format!("/api/v1/exchange-rates?from={from}&to={to}&date={date}");
        let reply = get_as(&path, &self.token).send(&self.app).await;
        reply.assert(StatusCode::OK);
        reply.json
    }
}

/// F1 to F9 and their variants with the rates in the table: the form's question and the
/// saved stop agree with the vectors. The table is empty around the vectors' dates
/// otherwise, and the ECB does not answer.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn currency_vectors_against_stored_rates(pool: PgPool) {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../testdata/calc/fx.json");
    let vectors: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let s = setup(pool, Some(unreachable())).await;
    let mut automatic = 0;
    for case in vectors["cases"].as_array().unwrap() {
        let input = &case["input"];
        let text = |key: &str| input[key].as_str().unwrap();
        let id = case["id"].as_str().unwrap();
        sqlx::query("DELETE FROM exchange_rates")
            .execute(&s.pool)
            .await
            .unwrap();
        for rate in input["rates"].as_array().unwrap() {
            let text = |key: &str| rate[key].as_str().unwrap();
            store(
                &s.pool,
                text("rate_date"),
                text("currency"),
                text("eur_rate"),
            )
            .await;
        }
        let vehicle = s.vehicle(text("vehicle_currency")).await;
        let (from, date) = (text("stop_currency"), text("local_date"));
        let mut body = stop(date, from, text("paid_total"));
        let typed = &input["typed_rate"];
        if !typed.is_null() {
            body["fx_rate"] = typed.clone();
        }
        let saved = s.create(vehicle, &body).await;
        let asked = s.rate(from, text("vehicle_currency"), date).await;
        let Some(expected) = case["expected"].as_object() else {
            let error = &case["errors"][0];
            let code = (
                error["field"].as_str().unwrap(),
                error["code"].as_str().unwrap(),
            );
            assert_eq!(rejected(&saved), code, "{id}");
            continue;
        };
        saved.assert(StatusCode::CREATED);
        let same = |a: &Value, b: &Value| {
            let number = |v: &Value| {
                v.as_str()
                    .map(|t| t.parse::<rust_decimal::Decimal>().unwrap())
            };
            number(a) == number(b)
        };
        assert!(same(&saved.json["fx_rate"], &expected["fx_rate"]), "{id}");
        assert_eq!(saved.json["fx_source"], expected["fx_source"], "{id}");
        assert_eq!(saved.json["fx_rate_date"], expected["fx_rate_date"], "{id}");
        assert_eq!(
            saved.json["paid_total_vehicle"], expected["paid_total_vehicle"],
            "{id}"
        );
        if expected["fx_source"] == "ecb" {
            automatic += 1;
            assert!(same(&asked["rate"], &expected["fx_rate"]), "{id}");
            assert_eq!(asked["rate_date"], expected["fx_rate_date"], "{id}");
            assert_eq!(asked["reason"], Value::Null, "{id}");
        }
    }
    assert!(automatic >= 4, "{automatic} vectors used stored rates");
}

/// An old date needs the full history: fetched once, by the form's question or by the
/// save, and used by both.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn an_older_date_fetches_the_history_once(pool: PgPool) {
    let source = Saved::with(&[(File::History, HISTORY)]);
    let s = setup(pool, Some(Arc::clone(&source))).await;
    let vehicle = s.vehicle("CHF").await;
    // A Sunday: Friday's rates.
    let saved = s
        .create(vehicle, &stop("2020-06-14", "EUR", "100.00"))
        .await;
    saved.assert(StatusCode::CREATED);
    assert_eq!(saved.json["fx_rate"], "1.0697");
    assert_eq!(saved.json["fx_source"], "ecb");
    assert_eq!(saved.json["fx_rate_date"], "2020-06-12");
    assert_eq!(saved.json["paid_total_vehicle"], "106.97");
    assert_eq!(source.asked(), [File::History]);

    let first_day = json!({ "rate": "1.6168", "rate_date": "1999-01-04", "reason": null });
    assert_eq!(s.rate("EUR", "CHF", "1999-01-05").await, first_day);
    // Before the first rates, for a currency the ECB does not have, and where the file has a
    // gap: never a second download.
    let none = |reason: &str| json!({ "rate": null, "rate_date": null, "reason": reason });
    assert_eq!(
        s.rate("EUR", "CHF", "1999-01-03").await,
        none("not_covered")
    );
    assert_eq!(
        s.rate("AED", "CHF", "2020-06-15").await,
        none("not_covered")
    );
    assert_eq!(
        s.rate("EUR", "CHF", "2015-06-15").await,
        none("unavailable")
    );
    assert_eq!(source.asked(), []);
}

/// A cost gets its rate the same way, and an edit can ask for it again.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_cost_gets_the_rate_of_its_date(pool: PgPool) {
    let source = Saved::with(&[(File::History, HISTORY)]);
    let s = setup(pool, Some(Arc::clone(&source))).await;
    let vehicle = s.vehicle("CHF").await;
    let path = format!("/api/v1/vehicles/{vehicle}/costs");
    let send = |method: Method, path: String, body: Value| {
        call(method, &path).token(&s.token).json(&body).send(&s.app)
    };
    let mut body = json!({
        "occurred_at": "2020-06-14T12:00:00+01:00", "category": "toll", "amount": "100.00",
        "currency": "EUR"
    });
    let saved = send(Method::POST, path.clone(), body.clone()).await;
    saved.assert(StatusCode::CREATED);
    let rate = |cost: &Value| {
        json!([
            cost["fx_rate"],
            cost["fx_source"],
            cost["fx_rate_date"],
            cost["amount_vehicle"]
        ])
    };
    let automatic = json!(["1.0697", "ecb", "2020-06-12", "106.97"]);
    assert_eq!(rate(&saved.json), automatic);
    assert_eq!(source.asked(), [File::History]);

    let path = format!("{path}/{}", saved.json["id"].as_str().unwrap());
    // Another date: its rate, without a word. (A fuel stop keeps the one it has.)
    body["version"] = json!(1);
    body["occurred_at"] = json!("1999-01-05T12:00:00+01:00");
    let moved = send(Method::PUT, path.clone(), body.clone()).await;
    moved.assert(StatusCode::OK);
    assert_eq!(
        rate(&moved.json),
        json!(["1.6168", "ecb", "1999-01-04", "161.68"])
    );
    body["version"] = json!(2);
    body["occurred_at"] = json!("2020-06-14T12:00:00+01:00");
    let back = send(Method::PUT, path.clone(), body.clone()).await;
    assert_eq!(rate(&back.json), automatic);

    body["version"] = json!(3);
    body["fx_rate"] = json!("1.1");
    let typed = send(Method::PUT, path.clone(), body.clone()).await;
    assert_eq!(rate(&typed.json), json!(["1.1", "manual", null, "110.00"]));
    // A typed rate stays, whatever the date.
    body["version"] = json!(4);
    body["occurred_at"] = json!("1999-01-05T12:00:00+01:00");
    body.as_object_mut().unwrap().remove("fx_rate");
    let kept = send(Method::PUT, path.clone(), body.clone()).await;
    assert_eq!(rate(&kept.json), json!(["1.1", "manual", null, "110.00"]));
    body["version"] = json!(5);
    body["occurred_at"] = json!("2020-06-14T12:00:00+01:00");
    body["fx_rate"] = json!("1.1");
    body["refresh_fx_rate"] = json!(true);
    let both = send(Method::PUT, path.clone(), body.clone()).await;
    assert_eq!(rejected(&both), ("refresh_fx_rate", "not_allowed"));
    body.as_object_mut().unwrap().remove("fx_rate");
    let fresh = send(Method::PUT, path, body).await;
    assert_eq!(rate(&fresh.json), automatic);
    assert_eq!(source.asked(), [], "the rates are stored");
}

/// Answers only when it is told to.
struct Slow {
    begun: tokio::sync::Notify,
    go: tokio::sync::Notify,
}

impl Source for Slow {
    fn fetch(&self, _: File) -> Fetched<'_> {
        Box::pin(async {
            self.begun.notify_one();
            self.go.notified().await;
            Ok(HISTORY.as_bytes().to_vec())
        })
    }
}

/// The history takes longer than a request waits: the answer says that it is on its way.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_download_that_still_runs_is_not_called_unavailable(pool: PgPool) {
    let source = Arc::new(Slow {
        begun: tokio::sync::Notify::new(),
        go: tokio::sync::Notify::new(),
    });
    let rates = Arc::new(Rates::with_source(source.clone()));
    let date = Date::from_calendar_date(2020, time::Month::June, 12).unwrap();
    let request = tokio::spawn({
        let (rates, pool) = (Arc::clone(&rates), pool.clone());
        async move { rates.ensure(&pool, date).await }
    });
    source.begun.notified().await;
    let mut conn = pool.acquire().await.unwrap();
    let why = rates.why_none(&mut conn, date).await.unwrap();
    assert_eq!(why, NoRate::Loading);
    source.go.notify_one();
    request.await.unwrap().unwrap();
    let found = rates.stored(&mut conn, ["EUR", "CHF"], date).await.unwrap();
    assert_eq!(found.len(), 1);
}

/// The ECB does not answer: a stop is saved with a typed rate at once and stays `manual`;
/// without one the answer says so. It is not asked again by every request.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_typed_rate_works_without_the_ecb(pool: PgPool) {
    let source = unreachable();
    let s = setup(pool, Some(Arc::clone(&source))).await;
    let vehicle = s.vehicle("CHF").await;
    let body = stop("2026-03-15", "EUR", "100.00");
    let mut typed = body.clone();
    typed["fx_rate"] = json!("0.95");
    let saved = s.create(vehicle, &typed).await;
    saved.assert(StatusCode::CREATED);
    assert_eq!(source.asked(), [], "a typed rate needs no other");

    assert_eq!(
        s.rate("EUR", "CHF", "2026-03-15").await,
        json!({ "rate": null, "rate_date": null, "reason": "unavailable" })
    );
    assert_eq!(source.asked().len(), 1);
    let refused = s.create(vehicle, &body).await;
    assert_eq!(rejected(&refused), ("fx_rate", "fx_rate_required"));
    assert_eq!(source.asked(), [], "asked again too soon");

    // The rates arrive later: the typed one is not replaced, also by an edit.
    store(&s.pool, "2026-03-13", "CHF", "0.9412").await;
    let mut edit = typed.clone();
    edit["version"] = json!(1);
    edit["pump_total"] = json!("200.00");
    edit["is_full"] = json!(true);
    edit["missed_previous"] = json!(false);
    edit["paid_entry"] = json!("calculated");
    edit.as_object_mut().unwrap().remove("fx_rate");
    let id = &saved.json["id"];
    let edited = s.put(vehicle, id, &edit).await;
    edited.assert(StatusCode::OK);
    assert_eq!(edited.json["fx_source"], "manual");
    assert_eq!(edited.json["paid_total_vehicle"], "190.00");

    // Only when asked to: then the ECB rate of the stop's date.
    edit["version"] = json!(2);
    edit["refresh_fx_rate"] = json!(true);
    let refreshed = s.put(vehicle, id, &edit).await;
    refreshed.assert(StatusCode::OK);
    assert_eq!(refreshed.json["fx_rate"], "0.9412");
    assert_eq!(refreshed.json["fx_source"], "ecb");
    assert_eq!(refreshed.json["fx_rate_date"], "2026-03-13");
    assert_eq!(refreshed.json["paid_total_vehicle"], "188.24");
    // Another date keeps the rate, asking again takes the new date's.
    store(&s.pool, "2026-03-06", "CHF", "0.9380").await;
    edit["version"] = json!(3);
    edit["occurred_at"] = json!("2026-03-07T12:00:00+01:00");
    edit["refresh_fx_rate"] = json!(false);
    let moved = s.put(vehicle, id, &edit).await;
    assert_eq!(moved.json["fx_rate_date"], "2026-03-13");
    edit["version"] = json!(4);
    edit["refresh_fx_rate"] = json!(true);
    let moved = s.put(vehicle, id, &edit).await;
    assert_eq!(moved.json["fx_rate_date"], "2026-03-06");
    // Both wishes at once contradict each other.
    edit["fx_rate"] = json!("1");
    let refused = s.put(vehicle, id, &edit).await;
    assert_eq!(rejected(&refused), ("refresh_fx_rate", "not_allowed"));
}

/// `FX_PROVIDER=none` (the configuration of the tests): stored rates do not count either.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn switched_off_every_rate_is_typed(pool: PgPool) {
    let s = setup(pool, None).await;
    store(&s.pool, "2026-03-13", "CHF", "0.9412").await;
    let vehicle = s.vehicle("CHF").await;
    let refused = s
        .create(vehicle, &stop("2026-03-13", "EUR", "100.00"))
        .await;
    assert_eq!(rejected(&refused), ("fx_rate", "fx_rate_required"));
    assert_eq!(
        s.rate("EUR", "CHF", "2026-03-13").await,
        json!({ "rate": null, "rate_date": null, "reason": "off" })
    );
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn the_question_is_checked(pool: PgPool) {
    let s = setup(pool, None).await;
    let path = "/api/v1/exchange-rates?from=EUR&to=CHF&date=2026-03-13";
    get(&s.app, path).await.assert(StatusCode::UNAUTHORIZED);
    let same = json!({ "rate": "1", "rate_date": null, "reason": null });
    assert_eq!(s.rate("CHF", "CHF", "2026-03-13").await, same);
    let ask = |query: &str| {
        let path = format!("/api/v1/exchange-rates?{query}");
        let (token, app) = (s.token.clone(), s.app.clone());
        async move { get_as(&path, &token).send(&app).await }
    };
    let reply = ask("from=eur&date=2026-02-30").await;
    reply.assert(StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        reply.json["errors"],
        json!([
            { "field": "from", "code": "unknown_currency" },
            { "field": "to", "code": "required" },
            { "field": "date", "code": "invalid" }
        ])
    );
    for (query, expected) in [
        ("from=EUR&to=CHF&date=1885-12-31", ("date", "out_of_range")),
        ("from=EUR&to=CHF&date=9999-12-31", ("date", "out_of_range")),
        ("from=EUR&to=CHF&date=2026-03-13&x=1", ("date", "invalid")),
    ] {
        assert_eq!(rejected(&ask(query).await), expected, "{query}");
    }
}

/// A file in the ECB's format with one rate for each of the days.
fn file_of(days: &[Date], rate: &str) -> String {
    let start = HISTORY.find("<Cube time").unwrap();
    let end = HISTORY.rfind("</Cube>").unwrap();
    let mut file = HISTORY[..start].to_owned();
    for day in days {
        for part in [
            "<Cube time='",
            &day.to_string(),
            "'><Cube currency='CHF' rate='",
            rate,
            "'/></Cube>",
        ] {
            file.push_str(part);
        }
    }
    file + &HISTORY[end..]
}

async fn stored(pool: &PgPool) -> Vec<(Date, String)> {
    sqlx::query_as("SELECT rate_date, eur_rate::text FROM exchange_rates ORDER BY 1")
        .fetch_all(pool)
        .await
        .unwrap()
}

/// The regular job: the 90-day file first, nothing while the newest rates are there, no
/// file twice at once, and a bad file or no answer changes nothing.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn the_job_keeps_the_rates_up_to_date(pool: PgPool) {
    let today = OffsetDateTime::now_utc().date();
    let old = today - Duration::days(30);
    let source = unreachable();
    let rates = Rates::with_source(Arc::clone(&source) as Arc<dyn Source>);
    let set = |file: File, xml: String| *source.files.lock().unwrap() = vec![(file, xml)];

    assert!(matches!(
        rates.refresh(&pool).await,
        Err(RatesError::Fetch(_))
    ));
    // One wrong rate, and the good ones are not taken either.
    let good = file_of(&[today, old], "0.9412");
    set(File::NinetyDays, good.replacen("0.9412", "-1", 1));
    assert!(matches!(
        rates.refresh(&pool).await,
        Err(RatesError::Parse(_))
    ));
    assert_eq!(stored(&pool).await, []);
    source.asked();

    set(File::NinetyDays, good);
    // Another instance is at it: not asked, and no failure.
    let mut elsewhere = pool.begin().await.unwrap();
    assert!(
        try_job_lock(&mut elsewhere, JobLock::ExchangeRates)
            .await
            .unwrap()
    );
    rates.refresh(&pool).await.unwrap();
    assert_eq!(source.asked(), []);
    elsewhere.rollback().await.unwrap();

    rates.refresh(&pool).await.unwrap();
    assert_eq!(source.asked(), [File::NinetyDays]);
    let expected = vec![
        (old, "0.94120000".to_owned()),
        (today, "0.94120000".to_owned()),
    ];
    assert_eq!(stored(&pool).await, expected);
    // Up to date: no request at all.
    rates.refresh(&pool).await.unwrap();
    assert_eq!(source.asked(), []);

    // Without today's and yesterday's the old day is a gap: the 90-day file again. A rate the
    // ECB corrected is replaced.
    sqlx::query("DELETE FROM exchange_rates WHERE rate_date > $1")
        .bind(old)
        .execute(&pool)
        .await
        .unwrap();
    set(File::NinetyDays, file_of(&[today, old], "0.95"));
    rates.refresh(&pool).await.unwrap();
    assert_eq!(source.asked(), [File::NinetyDays]);
    assert_eq!(stored(&pool).await[0], (old, "0.95000000".to_owned()));
}

/// The rates of an import are there before anything is stored: one file for all its days.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn an_import_fetches_its_rates_once(pool: PgPool) {
    let source = Saved::with(&[(File::History, HISTORY)]);
    let s = setup(pool, Some(Arc::clone(&source))).await;
    let vehicle = s.vehicle("CHF").await;
    let rows: Vec<Value> = [
        ("2020-06-12", "EUR"),
        ("2020-06-15", "USD"),
        ("2020-06-12", "CHF"),
    ]
    .iter()
    .map(|(date, currency)| {
        let mut stop = stop(date, currency, "80.00");
        stop["id"] = json!(Uuid::now_v7());
        json!({ "row": 1, "stop": stop })
    })
    .collect();
    let body = json!({
        "id": Uuid::now_v7(), "mode": "store", "file_kind": "csv",
        "vehicles": [{ "vehicle_id": vehicle, "fuel_stops": rows }]
    });
    let reply = call(Method::POST, "/api/v1/imports")
        .token(&s.token)
        .json(&body)
        .send(&s.app)
        .await;
    reply.assert(StatusCode::CREATED);
    assert_eq!(source.asked(), [File::History]);
    let rates: Vec<(String, String)> = sqlx::query_as(
        "SELECT currency::text, trim_scale(fx_rate)::text FROM fuel_stops ORDER BY currency",
    )
    .fetch_all(&s.pool)
    .await
    .unwrap();
    // 1.0697 and 1.0720 / 1.1253.
    let expected = [("CHF", "1"), ("EUR", "1.0697"), ("USD", "0.95263485")];
    let expected = expected.map(|(currency, rate)| (currency.to_owned(), rate.to_owned()));
    assert_eq!(rates, expected);
}

/// A payment the app enters by itself takes the rate of its day, like a cost someone types.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_payment_of_a_plan_gets_the_rate_of_its_day(pool: PgPool) {
    let s = setup(pool, Some(unreachable())).await;
    let vehicle = s.vehicle("CHF").await;
    store(&s.pool, "2027-01-29", "CHF", "0.95").await;
    store(&s.pool, "2027-02-01", "CHF", "0.90").await;
    let plan = json!({
        "kind": "task", "category": "finance", "due_date": "2027-01-31", "repeat_months": 1,
        "amount": "200", "currency": "EUR", "auto_log": true
    });
    call(Method::POST, &format!("/api/v1/vehicles/{vehicle}/plans"))
        .token(&s.token)
        .json(&plan)
        .send(&s.app)
        .await
        .assert(StatusCode::CREATED);
    let now = time::macros::datetime!(2027-02-03 10:00 UTC);
    let rates = Arc::new(Rates::with_source(unreachable()));
    let done = gefuel::reminders::run(&s.pool, &rates, now).await.unwrap();
    assert_eq!(done.unwrap().payments, 1);
    let stored: (String, String, String) =
        sqlx::query_as("SELECT amount_vehicle::text, fx_source, fx_rate_date::text FROM costs")
            .fetch_one(&s.pool)
            .await
            .unwrap();
    let expected = ("190.000", "ecb", "2027-01-29");
    assert_eq!(
        (stored.0.as_str(), stored.1.as_str(), stored.2.as_str()),
        expected
    );
}
