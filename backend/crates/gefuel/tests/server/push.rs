//! Push messages from the reminder to the push service, which is a stand-in here: who gets which message
//! once, what a failure does, and what ends the messages to a device. All data is made up.

use crate::common;

use std::sync::{Arc, Mutex};

use aes_gcm::{
    Aes128Gcm, Nonce,
    aead::{Aead, KeyInit},
};
use axum::http::{Method, StatusCode};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use gefuel::{
    auth::throttle::LimiterClock,
    config::FxProvider,
    push::{
        self, Push, Pushed,
        service::{Outcome, Request, Sending, Transport},
    },
    rates::Rates,
    reminders,
    web::router,
};
use hkdf::Hkdf;
use p256::{PublicKey, SecretKey, elliptic_curve::sec1::ToSec1Point};
use serde_json::{Value, json};
use sha2::Sha256;
use sqlx::PgPool;
use time::{Duration, OffsetDateTime, format_description::well_known::Rfc3339};
use uuid::Uuid;

use common::{
    call,
    plans::{MEMBER, OWNER, PASSWORD, Setup, setup},
};

/// Takes the messages and answers as told.
struct StandIn {
    answer: Mutex<Outcome>,
    /// (address, body)
    taken: Mutex<Vec<(String, Vec<u8>)>>,
}

impl Transport for StandIn {
    fn send(&self, request: Request) -> Sending<'_> {
        assert!(request.authorization.starts_with("vapid t="));
        let taken = (request.endpoint.as_str().to_owned(), request.body);
        self.taken.lock().unwrap().push(taken);
        let answer = *self.answer.lock().unwrap();
        Box::pin(async move { answer })
    }
}

struct Bench {
    s: Setup,
    push: Arc<Push>,
    service: Arc<StandIn>,
}

/// The browser's side: a key per number.
fn browser(number: u8) -> (SecretKey, [u8; 16]) {
    (SecretKey::from_slice(&[number; 32]).unwrap(), [number; 16])
}

fn address(number: u8) -> String {
    format!("https://fcm.googleapis.com/fcm/send/browser-{number}")
}

pub(crate) fn subscription(number: u8) -> Value {
    let (key, auth) = browser(number);
    json!({
        "endpoint": address(number),
        "keys": {
            "p256dh": URL_SAFE_NO_PAD.encode(key.public_key().to_sec1_point(false).as_bytes()),
            "auth": URL_SAFE_NO_PAD.encode(auth),
        },
        "language": "en",
    })
}

/// What the browser reads (RFC 8291, the other way round).
pub(crate) fn read(number: u8, body: &[u8]) -> Value {
    let (key, auth) = browser(number);
    let (salt, rest) = body.split_at(16);
    let (server, sealed) = rest[5..].split_at(65);
    let shared = p256::ecdh::diffie_hellman(
        key.to_nonzero_scalar(),
        PublicKey::from_sec1_bytes(server).unwrap().as_affine(),
    );
    let own = key.public_key().to_sec1_point(false);
    let info = [b"WebPush: info\0".as_slice(), own.as_bytes(), server].concat();
    let expand = |salt: &[u8], from: &[u8], info: &[u8], length: usize| {
        let mut out = vec![0; length];
        Hkdf::<Sha256>::new(Some(salt), from)
            .expand(info, &mut out)
            .unwrap();
        out
    };
    let ikm = expand(&auth, shared.raw_secret_bytes(), &info, 32);
    let key = expand(salt, &ikm, b"Content-Encoding: aes128gcm\0", 16);
    let nonce: [u8; 12] = expand(salt, &ikm, b"Content-Encoding: nonce\0", 12)
        .try_into()
        .unwrap();
    let mut text = Aes128Gcm::new_from_slice(&key)
        .unwrap()
        .decrypt(&Nonce::from(nonce), sealed)
        .unwrap();
    assert_eq!(text.pop(), Some(2));
    serde_json::from_slice(&text).unwrap()
}

/// The setup of the plans, with a stand-in for the push services.
async fn bench(pool: PgPool) -> Bench {
    let mut s = setup(pool).await;
    let service = Arc::new(StandIn {
        answer: Mutex::new(Outcome::Sent),
        taken: Mutex::default(),
    });
    let clock = LimiterClock::manual();
    let mut state = common::state(common::config(), s.pool.clone(), &clock);
    let push = Arc::new(Push::with(&state.config, service.clone()));
    state.push = push.clone();
    s.app = router(state);
    Bench { s, push, service }
}

impl Bench {
    async fn subscribe(&self, who: usize, number: u8) -> Value {
        self.s
            .create(who, "/me/push/devices", &subscription(number))
            .await
    }

    async fn devices(&self, who: usize) -> Vec<Value> {
        let found = self.s.get(who, "/me/push").await;
        found["devices"].as_array().unwrap().clone()
    }

    fn answer(&self, outcome: Outcome) {
        *self.service.answer.lock().unwrap() = outcome;
    }

    /// The reminders at this instant.
    async fn remind(&self, when: &str) {
        let rates = Arc::new(Rates::new(FxProvider::None));
        let done = reminders::run(&self.s.pool, &rates, at(when)).await;
        done.unwrap().expect("no other run is at it");
    }

    async fn push_at(&self, when: OffsetDateTime) -> Pushed {
        push::run(&self.s.pool, &self.push, when).await.unwrap()
    }

    /// The reminders, and what goes out a minute later.
    async fn remind_and_push(&self, when: &str) -> Pushed {
        self.remind(when).await;
        self.push_at(at(when) + Duration::MINUTE).await
    }

    /// (browser, title, text) of the messages since the last look.
    fn taken(&self) -> Vec<(u8, String, String)> {
        let taken = std::mem::take(&mut *self.service.taken.lock().unwrap());
        taken
            .into_iter()
            .map(|(to, body)| {
                let number: u8 = to.rsplit_once('-').unwrap().1.parse().unwrap();
                let shown = &read(number, &body)["notification"];
                let text = |name: &str| shown[name].as_str().unwrap().to_owned();
                (number, text("title"), text("body"))
            })
            .collect()
    }

    async fn kinds(&self, who: usize) -> Vec<String> {
        let inbox = self.s.get(who, "/inbox").await;
        let entries = inbox["entries"].as_array().unwrap();
        let kind = |entry: &Value| entry["kind"].as_str().unwrap().to_owned();
        entries.iter().map(kind).collect()
    }
}

fn at(text: &str) -> OffsetDateTime {
    OffsetDateTime::parse(text, &Rfc3339).unwrap()
}

fn sent(sent: u64) -> Pushed {
    Pushed {
        sent,
        ..Pushed::default()
    }
}

fn hint(number: u8) -> (u8, String, String) {
    let text = "Something is due.";
    (number, "Gefuel".to_owned(), text.to_owned())
}

/// Due on 2028-03-31, typed long before.
fn inspection() -> Value {
    json!({
        "kind": "task", "category": "inspection", "title": "Inspection", "due_date": "2028-03-31",
        "repeat_months": 24
    })
}

const EARLY: &str = "2028-03-10T10:00:00Z";

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_reminder_goes_to_every_device_once(pool: PgPool) {
    let b = bench(pool).await;
    b.subscribe(OWNER, 1).await;
    b.subscribe(OWNER, 2).await;
    // The member has not switched reminders on.
    b.subscribe(MEMBER, 3).await;
    b.s.create(OWNER, "plans", &inspection()).await;

    b.remind(EARLY).await;
    // The run may still be at it.
    assert_eq!(b.push_at(at(EARLY)).await, sent(0));
    assert_eq!(b.push_at(at(EARLY) + Duration::MINUTE).await, sent(2));
    let mut taken = b.taken();
    taken.sort();
    assert_eq!(taken, [hint(1), hint(2)]);
    // Nothing again, neither at once nor with the next runs.
    assert_eq!(b.push_at(at(EARLY) + Duration::MINUTE * 2).await, sent(0));
    assert_eq!(b.remind_and_push("2028-03-10T11:00:00Z").await, sent(0));
    // The next stage is news.
    assert_eq!(b.remind_and_push("2028-03-31T10:00:00Z").await, sent(2));
    assert!(b.devices(OWNER).await[0]["last_sent_at"].is_string());
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn details_only_by_choice_and_several_plans_are_one_message(pool: PgPool) {
    let b = bench(pool).await;
    b.subscribe(OWNER, 1).await;
    let body = json!({ "notify_detail": "detail" });
    let me = b.s.send(OWNER, Method::PATCH, "/me", Some(&body)).await;
    assert_eq!(me.assert(StatusCode::OK).json["notify_detail"], "detail");
    let body = json!({ "notify_detail": "all" });
    let me = b.s.send(OWNER, Method::PATCH, "/me", Some(&body)).await;
    me.assert(StatusCode::UNPROCESSABLE_ENTITY);

    b.s.create(OWNER, "plans", &inspection()).await;
    assert_eq!(b.remind_and_push(EARLY).await, sent(1));
    let text = "Inspection: due on 31 Mar 2028".to_owned();
    assert_eq!(b.taken(), [(1, "Vehicle".to_owned(), text)]);

    for (title, date) in [("Tyres", "2028-04-20"), ("Oil", "2028-04-21")] {
        let mut plan = inspection();
        plan["title"] = json!(title);
        plan["due_date"] = json!(date);
        b.s.create(OWNER, "plans", &plan).await;
    }
    assert_eq!(b.remind_and_push("2028-03-25T10:00:00Z").await, sent(1));
    let text = "2 things are due: Tyres, Oil".to_owned();
    assert_eq!(b.taken(), [(1, "Vehicle".to_owned(), text)]);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn what_is_read_done_or_not_wanted_any_more_is_not_sent(pool: PgPool) {
    let b = bench(pool).await;
    b.subscribe(OWNER, 1).await;
    b.subscribe(MEMBER, 2).await;
    let on = json!({ "enabled": true });
    let path = "reminders";
    let reply = b.s.send(MEMBER, Method::PUT, path, Some(&on)).await;
    assert!(reply.status.is_success(), "{}", reply.json);
    let plan = b.s.create(OWNER, "plans", &inspection()).await;
    b.remind(EARLY).await;
    // The owner reads it in the app; the member loses the vehicle.
    let entry = b.s.get(OWNER, "/inbox").await["entries"][0].clone();
    let seen = json!({ "entries": [{ "id": entry["id"], "version": entry["version"] }] });
    let reply =
        b.s.send(OWNER, Method::POST, "/inbox/seen", Some(&seen))
            .await;
    reply.assert(StatusCode::OK);
    b.s.run_sql("DELETE FROM vehicle_members WHERE role = 'member'")
        .await;
    assert_eq!(b.push_at(at(EARLY) + Duration::MINUTE).await, sent(0));
    assert_eq!(b.taken(), []);
    let waiting = "SELECT count(*) FROM push_outbox";
    assert_eq!(b.s.number(waiting).await, 0, "nothing is left behind");

    // Done between the reminder and the message.
    b.remind("2028-03-31T10:00:00Z").await;
    assert_eq!(b.s.number(waiting).await, 1);
    b.s.done(&plan, "2026-12-20", &json!({})).await;
    let later = at("2028-03-31T10:01:00Z");
    assert_eq!(b.push_at(later).await, sent(0));
    assert_eq!(b.taken(), []);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn without_a_connection_it_is_tried_again_for_two_days(pool: PgPool) {
    let b = bench(pool).await;
    b.subscribe(OWNER, 1).await;
    b.s.create(OWNER, "plans", &inspection()).await;
    b.answer(Outcome::Unreachable);
    let failed = Pushed {
        failed: 1,
        ..Pushed::default()
    };
    let mut now = at(EARLY) + Duration::MINUTE;
    assert_eq!(b.remind_and_push(EARLY).await, failed);
    // After 1, 5, 30 and 120 minutes, not before.
    for minutes in [1, 5, 30, 120, 120] {
        let next = now + Duration::minutes(minutes);
        assert_eq!(b.push_at(next - Duration::SECOND).await, sent(0));
        assert_eq!(b.push_at(next).await, failed);
        now = next;
    }
    // That is never a reason to pause; and nothing goes out at night.
    assert_eq!(b.devices(OWNER).await[0]["paused"], false);
    b.taken();
    b.answer(Outcome::Sent);
    assert_eq!(b.push_at(at("2028-03-10T23:00:00Z")).await, sent(0));
    assert_eq!(b.push_at(at("2028-03-11T09:00:00Z")).await, sent(1));
    assert_eq!(b.taken(), [hint(1)]);

    b.answer(Outcome::Unreachable);
    b.remind_and_push("2028-03-31T10:00:00Z").await;
    b.answer(Outcome::Sent);
    assert_eq!(b.push_at(at("2028-04-02T10:00:01Z")).await, sent(0));
    assert_eq!(b.kinds(OWNER).await, ["plan_due"], "the inbox has it");
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_crash_while_sending_repeats_it_later(pool: PgPool) {
    let b = bench(pool).await;
    b.subscribe(OWNER, 1).await;
    b.s.create(OWNER, "plans", &inspection()).await;
    b.remind(EARLY).await;
    // Claimed by a run that ended there.
    b.s.run_sql("UPDATE push_devices SET next_attempt_at = '2028-03-10T10:05:30Z'")
        .await;
    assert_eq!(b.push_at(at("2028-03-10T10:02:00Z")).await, sent(0));
    assert_eq!(b.push_at(at("2028-03-10T10:06:00Z")).await, sent(1));
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn two_runs_at_once_send_it_once(pool: PgPool) {
    let b = bench(pool).await;
    for number in 1..=9 {
        b.subscribe(OWNER, number).await;
    }
    b.s.create(OWNER, "plans", &inspection()).await;
    b.remind(EARLY).await;
    let now = at(EARLY) + Duration::MINUTE;
    let (one, two) = tokio::join!(b.push_at(now), b.push_at(now));
    assert_eq!(one.sent + two.sent, 9);
    assert_eq!(b.taken().len(), 9);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_device_that_is_gone_or_refused_ends_and_the_inbox_says_so(pool: PgPool) {
    let b = bench(pool).await;
    b.subscribe(OWNER, 1).await;
    b.s.create(OWNER, "plans", &inspection()).await;
    b.answer(Outcome::Gone);
    let stopped = Pushed {
        stopped: 1,
        ..Pushed::default()
    };
    assert_eq!(b.remind_and_push(EARLY).await, stopped);
    assert_eq!(b.devices(OWNER).await.len(), 0);
    assert_eq!(b.kinds(OWNER).await, ["channel_stopped", "plan_due"]);

    b.subscribe(OWNER, 2).await;
    b.answer(Outcome::Refused(403));
    let mut now = at("2028-03-31T10:01:00Z");
    assert_eq!(b.remind_and_push("2028-03-31T10:00:00Z").await.failed, 1);
    for minutes in [1, 5, 30] {
        now += Duration::minutes(minutes);
        assert_eq!(b.push_at(now).await.failed, 1);
    }
    now += Duration::hours(2);
    assert_eq!(b.push_at(now).await, stopped);
    assert_eq!(b.devices(OWNER).await[0]["paused"], true);
    let kinds = b.kinds(OWNER).await;
    assert_eq!(
        kinds
            .iter()
            .filter(|kind| *kind == "channel_stopped")
            .count(),
        2
    );
    // Nothing more goes there, until it is switched on again.
    b.answer(Outcome::Sent);
    assert_eq!(b.remind_and_push("2028-04-07T10:00:00Z").await, sent(0));
    let body = subscription(2);
    let path = "/me/push/devices";
    let again = b.s.send(OWNER, Method::POST, path, Some(&body)).await;
    assert_eq!(again.assert(StatusCode::OK).json["paused"], false);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn subscribing_takes_only_real_push_services_and_tells_no_address(pool: PgPool) {
    let b = bench(pool).await;
    let path = "/me/push/devices";
    for (field, value, code) in [
        ("endpoint", json!("https://192.0.2.1/x"), "unsupported"),
        ("endpoint", json!("http://fcm.googleapis.com/x"), "invalid"),
        ("language", json!("fr"), "unsupported"),
        (
            "keys",
            json!({ "p256dh": "AAAA", "auth": "AAAA" }),
            "invalid",
        ),
    ] {
        let mut body = subscription(1);
        body[field] = value;
        let reply = b.s.send(OWNER, Method::POST, path, Some(&body)).await;
        reply.assert(StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(
            reply.json["errors"],
            json!([{ "field": field, "code": code }])
        );
    }
    b.subscribe(OWNER, 1).await;
    let shown = b.s.get(OWNER, "/me/push").await;
    assert_eq!(shown["public_key"], b.push.public_key());
    assert_eq!(shown["devices"][0]["current"], true);
    assert!(!shown.to_string().contains("browser-1"));
    // Nor does the database.
    let row: String = sqlx::query_scalar("SELECT row_to_json(d)::text FROM push_devices d")
        .fetch_one(&b.s.pool)
        .await
        .unwrap();
    // As a column of bytes would show it.
    let hex = "62726f777365722d31";
    assert!(!row.contains("browser-1") && !row.contains(hex));

    for number in 2..=20 {
        b.subscribe(OWNER, number).await;
    }
    let reply =
        b.s.send(OWNER, Method::POST, path, Some(&subscription(21)))
            .await;
    reply.assert(StatusCode::CONFLICT);
    assert_eq!(reply.code(), "too_many_devices");
    // One that is there can still be confirmed.
    let reply =
        b.s.send(OWNER, Method::POST, path, Some(&subscription(1)))
            .await;
    reply.assert(StatusCode::OK);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_browser_belongs_to_whoever_switched_it_on_last(pool: PgPool) {
    let b = bench(pool).await;
    let device = b.subscribe(OWNER, 1).await;
    b.s.create(OWNER, "plans", &inspection()).await;
    b.remind(EARLY).await;
    let path = format!("/me/push/devices/{}", device["id"].as_str().unwrap());
    // Someone else's device can neither be removed nor tested.
    let reply = b.s.send(MEMBER, Method::DELETE, &path, None).await;
    reply.assert(StatusCode::NOT_FOUND);
    let test = format!("{path}/test");
    let reply =
        b.s.send(MEMBER, Method::POST, &test, Some(&json!({})))
            .await;
    reply.assert(StatusCode::NOT_FOUND);
    // The same browser under another account: nothing of the owner goes there.
    b.subscribe(MEMBER, 1).await;
    assert_eq!(b.devices(OWNER).await.len(), 0);
    assert_eq!(b.push_at(at(EARLY) + Duration::MINUTE).await, sent(0));
    assert_eq!(b.taken(), []);
    let id = b.devices(MEMBER).await[0]["id"].clone();
    let path = format!("/me/push/devices/{}", id.as_str().unwrap());
    let reply = b.s.send(MEMBER, Method::DELETE, &path, None).await;
    reply.assert(StatusCode::NO_CONTENT);
    assert_eq!(b.devices(MEMBER).await.len(), 0);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn signing_out_ends_the_messages(pool: PgPool) {
    let mut b = bench(pool).await;
    b.subscribe(OWNER, 1).await;
    let first = b.s.tokens[OWNER].clone();
    b.s.tokens[OWNER] = common::login(&b.s.app, "owner", PASSWORD).await;
    b.subscribe(OWNER, 2).await;
    assert_eq!(b.devices(OWNER).await.len(), 2);

    // A new password: the other device signs in again, this one goes on.
    let body = json!({ "current_password": PASSWORD, "new_password": "another horse battery" });
    let path = "/me/password";
    let reply = b.s.send(OWNER, Method::POST, path, Some(&body)).await;
    assert!(reply.status.is_success(), "{}", reply.json);
    b.s.tokens[OWNER] = reply.token().unwrap();
    let left = b.devices(OWNER).await;
    assert_eq!(left.len(), 1);
    assert_eq!(left[0]["current"], true);
    let old = call(Method::GET, "/api/v1/me").token(&first);
    old.send(&b.s.app).await.assert(StatusCode::UNAUTHORIZED);

    // Ended from another device.
    let sessions = b.s.get(OWNER, "/me/sessions").await;
    let list = sessions.as_array().or(sessions["sessions"].as_array());
    let id = list.unwrap()[0]["id"].as_str().unwrap().to_owned();
    b.s.tokens[OWNER] = common::login(&b.s.app, "owner", "another horse battery").await;
    b.subscribe(OWNER, 3).await;
    let path = format!("/me/sessions/{id}");
    let reply = b.s.send(OWNER, Method::DELETE, &path, None).await;
    reply.assert(StatusCode::NO_CONTENT);
    let left = b.devices(OWNER).await;
    assert_eq!(left.len(), 1);
    assert_eq!(left[0]["current"], true);

    // A session that ran out is not signed out: the messages go on.
    b.s.run_sql("UPDATE sessions SET idle_expires_at = now()")
        .await;
    let devices = "SELECT count(*) FROM push_devices";
    assert_eq!(b.s.number(devices).await, 1);
    b.s.tokens[OWNER] = common::login(&b.s.app, "owner", "another horse battery").await;
    let path = "/me/push/devices";
    let reply =
        b.s.send(OWNER, Method::POST, path, Some(&subscription(3)))
            .await;
    reply.assert(StatusCode::OK);
    let reply =
        b.s.send(OWNER, Method::POST, "/auth/logout", Some(&json!({})))
            .await;
    reply.assert(StatusCode::NO_CONTENT);
    assert_eq!(b.s.number(devices).await, 0);
}

/// Sessions that ran out leave their devices without one. The app links its own again at the sign-in; the others end
/// with "sign out all others", because nobody can tell whose hands they are in.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn signing_out_the_others_ends_the_messages_of_sessions_that_ran_out(pool: PgPool) {
    let mut b = bench(pool).await;
    b.subscribe(OWNER, 1).await;
    b.s.tokens[OWNER] = common::login(&b.s.app, "owner", PASSWORD).await;
    b.subscribe(OWNER, 2).await;
    b.s.run_sql("UPDATE sessions SET idle_expires_at = now()")
        .await;
    b.s.tokens[OWNER] = common::login(&b.s.app, "owner", PASSWORD).await;
    let unlinked = "SELECT count(*) FROM push_devices WHERE session_id IS NULL";
    assert_eq!(b.s.number(unlinked).await, 2);
    // What the app does after a sign-in.
    let path = "/me/push/devices";
    let reply =
        b.s.send(OWNER, Method::POST, path, Some(&subscription(2)))
            .await;
    reply.assert(StatusCode::OK);
    let mine = reply.json["id"].clone();
    let reply = b.s.send(OWNER, Method::DELETE, "/me/sessions", None).await;
    reply.assert(StatusCode::NO_CONTENT);
    let left = b.devices(OWNER).await;
    assert_eq!(left.len(), 1);
    assert_eq!(left[0]["id"], mine);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_test_message_says_what_became_of_it(pool: PgPool) {
    let b = bench(pool).await;
    let device = b.subscribe(OWNER, 1).await;
    let path = format!("/me/push/devices/{}/test", device["id"].as_str().unwrap());
    let ask = async || b.s.send(OWNER, Method::POST, &path, Some(&json!({}))).await;
    for (outcome, result) in [
        (Outcome::Sent, "sent"),
        (Outcome::Refused(400), "refused"),
        (Outcome::Unreachable, "unreachable"),
        (Outcome::Sent, "sent"),
    ] {
        b.answer(outcome);
        assert_eq!(ask().await.assert(StatusCode::OK).json["result"], result);
    }
    assert_eq!(b.taken()[0].2, "Push messages arrive on this device.");
    b.answer(Outcome::Gone);
    assert_eq!(ask().await.assert(StatusCode::OK).json["result"], "gone");
    assert_eq!(b.devices(OWNER).await.len(), 0);
    let device = b.subscribe(OWNER, 1).await;
    let path = format!("/me/push/devices/{}/test", device["id"].as_str().unwrap());
    let reply = b.s.send(OWNER, Method::POST, &path, Some(&json!({}))).await;
    reply.assert(StatusCode::TOO_MANY_REQUESTS);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn switched_off_nothing_goes_out(pool: PgPool) {
    let b = bench(pool).await;
    let device = b.subscribe(OWNER, 1).await;
    b.s.create(OWNER, "plans", &inspection()).await;
    b.remind(EARLY).await;
    // Without costs nothing is due.
    b.s.run_sql("UPDATE instance_settings SET costs_enabled = false")
        .await;
    assert_eq!(b.push_at(at(EARLY) + Duration::MINUTE).await, sent(0));
    b.s.run_sql("UPDATE instance_settings SET costs_enabled = true, push_enabled = false")
        .await;
    assert_eq!(b.push_at(at(EARLY) + Duration::MINUTE).await, sent(0));
    assert_eq!(b.s.get(OWNER, "/me").await["push_enabled"], false);
    assert_eq!(b.s.get(OWNER, "/me/push").await["enabled"], false);
    let id = device["id"].as_str().unwrap();
    for (path, body) in [
        ("/me/push/devices".to_owned(), subscription(2)),
        (format!("/me/push/devices/{id}/test"), json!({})),
    ] {
        let reply = b.s.send(OWNER, Method::POST, &path, Some(&body)).await;
        reply.assert(StatusCode::FORBIDDEN);
        assert_eq!(reply.code(), "push_off");
    }
    assert_eq!(b.taken(), []);
}

/// Someone signs in over the session of another person, in the same browser.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn the_next_person_at_a_browser_does_not_get_the_messages_of_the_last(pool: PgPool) {
    let mut b = bench(pool).await;
    b.subscribe(OWNER, 1).await;
    let over = async |token: &str, name: &str| {
        call(Method::POST, "/api/v1/auth/login")
            .token(token)
            .json(&common::credentials(name, PASSWORD))
            .send(&b.s.app)
            .await
            .token()
            .unwrap()
    };
    // The same person: they go on.
    let token = over(&b.s.tokens[OWNER], "owner").await;
    let devices = "SELECT count(*) FROM push_devices";
    assert_eq!(b.s.number(devices).await, 1);
    b.s.tokens[OWNER] = token.clone();
    let path = "/me/push/devices";
    let reply =
        b.s.send(OWNER, Method::POST, path, Some(&subscription(1)))
            .await;
    reply.assert(StatusCode::OK);
    let over = call(Method::POST, "/api/v1/auth/login")
        .token(&token)
        .json(&common::credentials("member", PASSWORD))
        .send(&b.s.app)
        .await;
    over.assert(StatusCode::OK);
    assert_eq!(b.s.number(devices).await, 0);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_reset_or_a_disabled_account_ends_the_messages(pool: PgPool) {
    let b = bench(pool).await;
    b.s.run_sql("UPDATE users SET is_admin = true WHERE username = 'owner'")
        .await;
    b.subscribe(OWNER, 1).await;
    let member = b.s.member;
    for (number, method, path, body) in [
        (2, Method::POST, "password-reset", json!({})),
        (3, Method::PUT, "disabled", json!({ "disabled": true })),
    ] {
        // Signed in anew: the reset ended the session before.
        let token = common::login(&b.s.app, "reader", PASSWORD).await;
        let reply = call(Method::POST, "/api/v1/me/push/devices")
            .token(&token)
            .json(&subscription(number))
            .send(&b.s.app)
            .await;
        reply.assert(StatusCode::CREATED);
        assert_ne!(member, b.s.reader);
        let path = format!("/admin/users/{}/{path}", b.s.reader);
        let reply = b.s.send(OWNER, method, &path, Some(&body)).await;
        assert!(reply.status.is_success(), "{}", reply.json);
        let devices = "SELECT count(*) FROM push_devices";
        assert_eq!(b.s.number(devices).await, 1, "only the admin's own");
        sqlx::query(
            "UPDATE users SET must_change_password = false, password_hash =
                 (SELECT password_hash FROM users WHERE id = $1) WHERE id = $2",
        )
        .bind(member)
        .bind(b.s.reader)
        .execute(&b.s.pool)
        .await
        .unwrap();
    }
}

/// A run of the reminders that is still at it has stored more by the time a message was sent.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn what_is_queued_while_a_message_is_sent_is_not_lost(pool: PgPool) {
    let b = bench(pool).await;
    b.subscribe(OWNER, 1).await;
    b.s.create(OWNER, "plans", &inspection()).await;
    b.s.create(OWNER, "plans", &inspection()).await;
    b.remind(EARLY).await;
    let queued = gefuel::db::push::queued(
        &b.s.pool,
        b.devices(OWNER).await[0]["id"]
            .as_str()
            .unwrap()
            .parse()
            .unwrap(),
    )
    .await
    .unwrap();
    assert_eq!(queued.len(), 2);
    let device: Uuid = sqlx::query_scalar("SELECT id FROM push_devices")
        .fetch_one(&b.s.pool)
        .await
        .unwrap();
    let mut tx = b.s.pool.begin().await.unwrap();
    // Only one of them was in the message, and the same time says nothing about the other.
    assert_eq!(queued[0].created_at, queued[1].created_at);
    gefuel::db::push::settle(&mut tx, device, &queued[..1], Some(at(EARLY)))
        .await
        .unwrap();
    tx.commit().await.unwrap();
    assert_eq!(b.push_at(at(EARLY) + Duration::MINUTE).await, sent(1));
    assert_eq!(b.taken(), [hint(1)]);
}

/// A dump, or a row copied to another person, does not give an address away.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_subscription_is_bound_to_its_person(pool: PgPool) {
    let b = bench(pool).await;
    b.subscribe(OWNER, 1).await;
    b.s.create(OWNER, "plans", &inspection()).await;
    b.remind(EARLY).await;
    sqlx::query("UPDATE push_devices SET sealed = $1")
        .bind(Uuid::now_v7().as_bytes().repeat(8))
        .execute(&b.s.pool)
        .await
        .unwrap();
    let done = b.push_at(at(EARLY) + Duration::MINUTE).await;
    assert_eq!((done.sent, done.stopped), (0, 1));
    assert_eq!(b.taken(), []);
}

/// What was queued when the vehicle was archived is not sent while it is, and still is when it is back within the
/// two days that everything waits at most.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn an_archived_vehicle_sends_nothing(pool: PgPool) {
    let b = bench(pool).await;
    b.subscribe(OWNER, 1).await;
    b.s.create(OWNER, "plans", &inspection()).await;
    let waiting = "SELECT count(*) FROM push_outbox";
    let mut version = json!(1);
    for (back, expected) in [(Duration::hours(26), 1), (Duration::hours(49), 0)] {
        b.s.run_sql("DELETE FROM reminders_sent").await;
        b.remind(EARLY).await;
        let day = OffsetDateTime::now_utc().date().to_string();
        let body = json!({ "version": version, "reason": "sold", "date": day });
        let reply = b.s.send(OWNER, Method::POST, "archive", Some(&body)).await;
        version = reply.assert(StatusCode::OK).json["version"].clone();
        let archived = at(EARLY) + Duration::MINUTE;
        assert_eq!(b.push_at(archived).await, sent(0));
        assert_eq!(b.s.number(waiting).await, 1, "it stays where it is");
        // Another vehicle's reminder would go out alone; here the device is not even tried.
        assert_eq!(
            b.devices(OWNER).await[0]["last_sent_at"].is_string(),
            expected == 0
        );
        assert_eq!(b.push_at(at(EARLY) + back).await, sent(0));
        let body = json!({ "version": version });
        let reply =
            b.s.send(OWNER, Method::POST, "reactivate", Some(&body))
                .await;
        version = reply.assert(StatusCode::OK).json["version"].clone();
        assert_eq!(b.push_at(at(EARLY) + back).await, sent(expected));
        assert_eq!(b.s.number(waiting).await, 0);
        b.taken();
    }
}
