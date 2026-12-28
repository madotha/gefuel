//! Reminders by mail, Telegram and Discord, which are stand-ins here: how a channel is set up, who gets which
//! message once, what a failure does, and what ends it. All data is made up.

use crate::{
    common,
    push::{read, subscription},
};

use std::sync::{Arc, Mutex};

use axum::http::{Method, StatusCode};
use gefuel::{
    auth::throttle::LimiterClock,
    channels::{
        self, Channels,
        mail::Mail,
        service::{Asking, Outcome, Sending, Transport, Update, Updates, Webhook},
        telegram,
    },
    config::FxProvider,
    db::channels::{end_lease, lease},
    push::{self, Push, Pushed},
    rates::Rates,
    reminders,
    web::router,
};
use serde_json::{Value, json};
use sqlx::PgPool;
use time::{Duration, OffsetDateTime, format_description::well_known::Rfc3339};

use common::{
    Reply, call,
    plans::{MEMBER, OWNER, PASSWORD, READER, Setup, setup},
};

const ADDRESS: &str = "anna@example.org";
/// Made up.
const HOOK: &str = "https://discord.com/api/webhooks/1234567890/TEST-not-a-real-webhook-secret";
const TOKEN: &str = "123456:TEST-not-a-real-token-at-all"; // repo-check: allow (test value)

/// Takes the messages and answers as told.
struct StandIn {
    answer: Mutex<Outcome>,
    mails: Mutex<Vec<Mail>>,
    /// (`telegram` and the chat, or `discord` and the address; text)
    texts: Mutex<Vec<(String, String)>>,
    updates: Mutex<Vec<Updates>>,
    /// The offsets asked for.
    asked: Mutex<Vec<Option<i64>>>,
    /// What Discord calls the webhook.
    webhook_name: Mutex<Option<String>>,
    /// (address, body) of the push messages.
    pushed: Mutex<Vec<(String, Vec<u8>)>>,
}

/// The push services: they take everything.
impl push::service::Transport for StandIn {
    fn send(&self, request: push::service::Request) -> Sending<'_> {
        let taken = (request.endpoint.as_str().to_owned(), request.body);
        self.pushed.lock().unwrap().push(taken);
        Box::pin(async { Outcome::Sent })
    }
}

impl StandIn {
    fn answer(&self) -> Sending<'_> {
        let answer = *self.answer.lock().unwrap();
        Box::pin(async move { answer })
    }
}

impl Transport for StandIn {
    fn mail(&self, mail: Mail) -> Sending<'_> {
        self.mails.lock().unwrap().push(mail);
        self.answer()
    }

    fn telegram(&self, chat: i64, text: String) -> Sending<'_> {
        let taken = (format!("telegram {chat}"), text);
        self.texts.lock().unwrap().push(taken);
        self.answer()
    }

    fn discord(&self, webhook: Webhook, text: String) -> Sending<'_> {
        let taken = (format!("discord {}", webhook.address()), text);
        self.texts.lock().unwrap().push(taken);
        self.answer()
    }

    fn webhook_name(&self, _: Webhook) -> Asking<'_, String> {
        let name = self.webhook_name.lock().unwrap().clone();
        Box::pin(async move { name.ok_or(Outcome::Unreachable) })
    }

    fn bot_name(&self) -> Asking<'_, String> {
        let answer = *self.answer.lock().unwrap();
        Box::pin(async move {
            match answer {
                Outcome::Sent => Ok("gefuel_test_bot".to_owned()),
                other => Err(other),
            }
        })
    }

    fn updates(&self, offset: Option<i64>, _: std::time::Duration) -> Asking<'_, Updates> {
        self.asked.lock().unwrap().push(offset);
        let mut waiting = self.updates.lock().unwrap();
        let next = if waiting.is_empty() {
            Updates::default()
        } else {
            waiting.remove(0)
        };
        Box::pin(async move { Ok(next) })
    }
}

struct Bench {
    s: Setup,
    channels: Arc<Channels>,
    push: Arc<Push>,
    out: Arc<StandIn>,
    clock: LimiterClock,
}

const CONFIGURED: [(&str, &str); 3] = [
    ("SMTP_HOST", "mail.example.org"),
    ("MAIL_FROM", "Gefuel <gefuel@example.org>"),
    ("TELEGRAM_BOT_TOKEN", TOKEN),
];

/// The setup of the plans, everything switched on, with stand-ins for the services.
async fn bench(pool: PgPool) -> Bench {
    let b = bench_with(pool, &CONFIGURED).await;
    b.s.run_sql(
        "UPDATE instance_settings
         SET mail_reminders = true, telegram_reminders = true, discord_reminders = true",
    )
    .await;
    b
}

async fn bench_with(pool: PgPool, settings: &[(&str, &str)]) -> Bench {
    let mut s = setup(pool).await;
    let out = Arc::new(StandIn {
        answer: Mutex::new(Outcome::Sent),
        mails: Mutex::default(),
        texts: Mutex::default(),
        updates: Mutex::default(),
        asked: Mutex::default(),
        webhook_name: Mutex::default(),
        pushed: Mutex::default(),
    });
    let clock = LimiterClock::manual();
    let mut state = common::state(common::config_with(settings), s.pool.clone(), &clock);
    let channels = Arc::new(Channels::with(&state.config, out.clone(), &clock));
    state.channels = channels.clone();
    let push = Arc::new(Push::with(&state.config, out.clone()));
    state.push = push.clone();
    s.app = router(state);
    Bench {
        s,
        channels,
        push,
        out,
        clock,
    }
}

fn mail_body() -> Value {
    json!({ "address": ADDRESS, "language": "en" })
}

fn discord_body() -> Value {
    json!({ "webhook": HOOK, "language": "en" })
}

/// The six digits in a mail.
fn code_in(mail: &Mail) -> String {
    let after = mail.text.split_once("code: ").unwrap().1;
    after[..6].to_owned()
}

impl Bench {
    async fn post(&self, who: usize, path: &str, body: &Value) -> Reply {
        let path = format!("/me/channels/{path}");
        self.s.send(who, Method::POST, &path, Some(body)).await
    }

    async fn shown(&self, who: usize, kind: &str) -> Value {
        let found = self.s.get(who, "/me/channels").await;
        let found = found["channels"].as_array().unwrap().clone();
        let one = found.into_iter().find(|one| one["kind"] == kind);
        one.unwrap()
    }

    /// Asks for a code; the code.
    async fn ask_for_code(&self, who: usize) -> String {
        let reply = self.post(who, "mail", &mail_body()).await;
        reply.assert(StatusCode::CREATED);
        code_in(&self.mails()[0])
    }

    async fn confirmed(&self, who: usize) -> usize {
        let found = self.s.get(who, "/me/channels").await;
        let found = found["channels"].as_array().unwrap().iter();
        found.filter(|one| one["state"] == "confirmed").count()
    }

    /// Waits for so many messages that tell of a new channel, and takes them away: (where, text).
    async fn notices(&self, count: usize) -> Vec<(String, String)> {
        let is_notice = |text: &str| text.contains("now also go by");
        let mut found = Vec::new();
        for _ in 0..500 {
            self.out.mails.lock().unwrap().retain(|mail| {
                let notice = is_notice(&mail.text);
                if notice {
                    found.push((format!("mail {}", mail.to.as_str()), mail.text.clone()));
                }
                !notice
            });
            self.out.texts.lock().unwrap().retain(|one| {
                let notice = is_notice(&one.1);
                if notice {
                    found.push(one.clone());
                }
                !notice
            });
            if found.len() >= count {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        assert_eq!(found.len(), count, "{found:?}");
        found
    }

    async fn add_mail(&self, who: usize) {
        let others = self.confirmed(who).await;
        let code = self.ask_for_code(who).await;
        let reply = self
            .post(who, "mail/confirm", &json!({ "code": code }))
            .await;
        assert_eq!(reply.assert(StatusCode::OK).json["state"], "confirmed");
        self.notices(others).await;
    }

    async fn add_discord(&self, who: usize) {
        let others = self.confirmed(who).await;
        let reply = self.post(who, "discord", &discord_body()).await;
        reply.assert(StatusCode::CREATED);
        self.notices(others).await;
        assert_eq!(self.texts().len(), 1, "the first message");
    }

    fn answer(&self, outcome: Outcome) {
        *self.out.answer.lock().unwrap() = outcome;
    }

    /// The mails since the last look.
    fn mails(&self) -> Vec<Mail> {
        std::mem::take(&mut *self.out.mails.lock().unwrap())
    }

    fn texts(&self) -> Vec<(String, String)> {
        std::mem::take(&mut *self.out.texts.lock().unwrap())
    }

    async fn remind(&self, when: &str) {
        let rates = Arc::new(Rates::new(FxProvider::None));
        let done = reminders::run(&self.s.pool, &rates, at(when)).await;
        done.unwrap().expect("no other run is at it");
    }

    async fn send_at(&self, when: OffsetDateTime) -> Pushed {
        channels::run(&self.s.pool, &self.channels, when)
            .await
            .unwrap()
    }

    /// The reminders, and what goes out a minute later.
    async fn remind_and_send(&self, when: &str) -> Pushed {
        self.remind(when).await;
        self.send_at(at(when) + Duration::MINUTE).await
    }

    /// (kind of the entry, which channel) of the inbox.
    async fn stopped(&self, who: usize) -> Vec<Value> {
        let inbox = self.s.get(who, "/inbox").await;
        let entries = inbox["entries"].as_array().unwrap().iter();
        entries
            .filter(|entry| entry["kind"] == "channel_stopped")
            .map(|entry| entry["channel"].clone())
            .collect()
    }

    async fn unsubscribe(&self, token: &str) -> Reply {
        call(
            Method::POST,
            &format!("/api/v1/channels/unsubscribe/{token}"),
        )
        .no_fetch_metadata()
        .raw_body(
            Some("application/x-www-form-urlencoded"),
            "List-Unsubscribe=One-Click",
        )
        .send(&self.s.app)
        .await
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

/// Due on 2028-03-31, typed long before.
fn inspection() -> Value {
    json!({
        "kind": "task", "category": "inspection", "title": "Inspection", "due_date": "2028-03-31",
        "repeat_months": 24
    })
}

const EARLY: &str = "2028-03-10T10:00:00Z";
const INBOX: &str = "https://gefuel.example.org/inbox";

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_mail_address_counts_only_with_its_code(pool: PgPool) {
    let b = bench(pool).await;
    assert_eq!(b.shown(OWNER, "mail").await["state"], "none");
    let reply = b.post(OWNER, "mail", &mail_body()).await;
    reply.assert(StatusCode::CREATED);
    assert_eq!(reply.json["link"], Value::Null);
    let pending = b.shown(OWNER, "mail").await;
    assert_eq!(pending, reply.json["channel"]);
    assert_eq!(pending["state"], "pending");
    assert_eq!(pending["target"], "a…@example.org");
    let mails = b.mails();
    assert_eq!(mails.len(), 1);
    assert_eq!(mails[0].to.as_str(), ADDRESS);
    // It can have gone to a stranger: nothing about the person.
    assert!(!mails[0].text.contains("owner") && !mails[0].subject.contains(&code_in(&mails[0])));
    let code = code_in(&mails[0]);

    // Nothing goes there yet, and a test neither.
    b.s.create(OWNER, "plans", &inspection()).await;
    assert_eq!(b.remind_and_send(EARLY).await, sent(0));
    let reply = b.post(OWNER, "mail/test", &json!({})).await;
    reply.assert(StatusCode::NOT_FOUND);

    let code = {
        // That run was in 2028: the code had run out.
        assert_eq!(b.shown(OWNER, "mail").await["state"], "none");
        let reply = b
            .post(OWNER, "mail/confirm", &json!({ "code": code }))
            .await;
        assert_eq!(reply.assert(StatusCode::CONFLICT).code(), "code_expired");
        b.ask_for_code(OWNER).await
    };
    let wrong = if code == "000000" { "000001" } else { "000000" };
    for (typed, error) in [
        ("12345", "invalid"),
        ("12345a", "invalid"),
        (wrong, "wrong"),
    ] {
        let reply = b
            .post(OWNER, "mail/confirm", &json!({ "code": typed }))
            .await;
        reply.assert(StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(
            reply.json["errors"],
            json!([{ "field": "code", "code": error }])
        );
    }
    // Somebody else's code is none.
    let body = json!({ "code": code });
    let reply = b.post(MEMBER, "mail/confirm", &body).await;
    assert_eq!(reply.assert(StatusCode::CONFLICT).code(), "code_expired");
    let spaced = json!({ "code": format!(" {} {} ", &code[..3], &code[3..]) });
    let reply = b.post(OWNER, "mail/confirm", &spaced).await;
    let shown = reply.assert(StatusCode::OK).json.clone();
    assert_eq!(
        (&shown["state"], &shown["paused"]),
        (&json!("confirmed"), &json!(false))
    );
    assert_eq!(shown["code_expires_at"], Value::Null);
    // Once.
    let reply = b.post(OWNER, "mail/confirm", &body).await;
    reply.assert(StatusCode::CONFLICT);
    // A confirmed one is not replaced by mistake, and no mail goes out for that.
    let reply = b.post(OWNER, "mail", &mail_body()).await;
    assert_eq!(reply.assert(StatusCode::CONFLICT).code(), "channel_exists");
    assert_eq!(b.mails().len(), 0);

    let row: String = sqlx::query_scalar("SELECT row_to_json(c)::text FROM notify_channels c")
        .fetch_one(&b.s.pool)
        .await
        .unwrap();
    // As a column of bytes would show it.
    assert!(
        !row.contains(ADDRESS) && !row.contains("616e6e6140"),
        "{row}"
    );
    let audit: String =
        sqlx::query_scalar("SELECT string_agg(row_to_json(a)::text, ' ') FROM audit_log a")
            .fetch_one(&b.s.pool)
            .await
            .unwrap();
    assert!(audit.contains("channel_added") && audit.contains("channel_confirmed"));
    assert!(!audit.contains("example.org"));
    let path = "/me/channels/mail";
    let reply = b.s.send(OWNER, Method::DELETE, path, None).await;
    reply.assert(StatusCode::NO_CONTENT);
    let reply = b.s.send(OWNER, Method::DELETE, path, None).await;
    reply.assert(StatusCode::NOT_FOUND);
    let actions = common::audit_actions(&b.s.pool).await;
    assert_eq!(actions.last().unwrap(), "channel_removed");
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn codes_and_mails_are_limited(pool: PgPool) {
    let b = bench(pool).await;
    let code = b.ask_for_code(OWNER).await;
    let wrong = json!({ "code": if code == "000000" { "000001" } else { "000000" } });
    // All at once: none of them slips through.
    let tries = (0..8).map(|_| b.post(OWNER, "mail/confirm", &wrong));
    let replies = futures_util::future::join_all(tries).await;
    assert_eq!(common::count(&replies, StatusCode::UNPROCESSABLE_ENTITY), 5);
    assert_eq!(common::count(&replies, StatusCode::CONFLICT), 3);
    let right = json!({ "code": code });
    let reply = b.post(OWNER, "mail/confirm", &right).await;
    assert_eq!(reply.assert(StatusCode::CONFLICT).code(), "code_expired");

    // Another code replaces the first.
    let code = b.ask_for_code(OWNER).await;
    b.ask_for_code(OWNER).await;
    let rows = "SELECT count(*) FROM notify_channels";
    assert_eq!(b.s.number(rows).await, 1);
    let reply = b
        .post(OWNER, "mail/confirm", &json!({ "code": code }))
        .await;
    assert_ne!(reply.status, StatusCode::OK);
    let reply = b.post(OWNER, "mail", &mail_body()).await;
    reply.assert(StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(b.mails().len(), 0);

    // Ten a minute for the instance: three are gone, others use up the rest.
    for _ in 0..7 {
        b.channels.take_mail().unwrap();
    }
    let own = json!({ "address": "ben@example.org", "language": "en" });
    for _ in 0..4 {
        let reply = b.post(MEMBER, "mail", &own).await;
        reply.assert(StatusCode::TOO_MANY_REQUESTS);
    }
    assert_eq!(b.mails().len(), 0);
    b.clock.advance(std::time::Duration::from_mins(1));
    // That used up nothing of their own three.
    for _ in 0..3 {
        let reply = b.post(MEMBER, "mail", &own).await;
        reply.assert(StatusCode::CREATED);
    }
    let code = code_in(b.mails().last().unwrap());
    let reply = b
        .post(MEMBER, "mail/confirm", &json!({ "code": code }))
        .await;
    reply.assert(StatusCode::OK);
    b.clock.advance(std::time::Duration::from_mins(1));

    // Reminders wait for their turn, too.
    let on = json!({ "enabled": true });
    let reply = b.s.send(MEMBER, Method::PUT, "reminders", Some(&on)).await;
    assert!(reply.status.is_success(), "{}", reply.json);
    b.s.create(OWNER, "plans", &inspection()).await;
    for _ in 0..9 {
        b.channels.take_mail().unwrap();
    }
    assert_eq!(b.remind_and_send(EARLY).await, sent(0));
    b.clock.advance(std::time::Duration::from_mins(1));
    assert_eq!(b.send_at(at(EARLY) + Duration::MINUTE * 2).await, sent(1));
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn what_is_no_address_is_refused_before_anything_is_sent(pool: PgPool) {
    let b = bench(pool).await;
    let long = format!("{}@example.org", "a".repeat(300));
    for (path, field, value, code) in [
        ("mail", "address", "anna", "invalid"),
        (
            "mail",
            "address",
            "a@example.org\r\nBcc: b@example.org",
            "invalid",
        ),
        ("mail", "address", long.as_str(), "invalid"),
        ("mail", "language", "fr", "unsupported"),
        ("mail", "webhook", HOOK, "not_allowed"),
        ("telegram", "address", ADDRESS, "not_allowed"),
        ("discord", "webhook", "nothing", "invalid"),
        (
            "discord",
            "webhook",
            "https://192.0.2.1/api/webhooks/1/x",
            "unsupported",
        ),
        ("discord", "webhook", "http://localhost/", "unsupported"),
    ] {
        let mut body = match path {
            "mail" => mail_body(),
            "discord" => discord_body(),
            _ => json!({ "language": "en" }),
        };
        body[field] = json!(value);
        let reply = b.post(OWNER, path, &body).await;
        reply.assert(StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(
            reply.json["errors"],
            json!([{ "field": field, "code": code }])
        );
    }
    let reply = b.post(OWNER, "mail", &json!({ "language": "en" })).await;
    assert_eq!(reply.json["errors"][0]["code"], "required");
    let reply = b.post(OWNER, "fax", &mail_body()).await;
    reply.assert(StatusCode::NOT_FOUND);
    assert_eq!((b.mails().len(), b.texts().len()), (0, 0));

    // What the services do not take is not stored.
    for (outcome, status, code) in [
        (Outcome::Gone, StatusCode::UNPROCESSABLE_ENTITY, "gone"),
        (
            Outcome::Refused(403),
            StatusCode::UNPROCESSABLE_ENTITY,
            "refused",
        ),
        (Outcome::Unreachable, StatusCode::SERVICE_UNAVAILABLE, ""),
    ] {
        b.answer(outcome);
        let reply = b.post(OWNER, "discord", &discord_body()).await;
        reply.assert(status);
        if code.is_empty() {
            assert_eq!(reply.code(), "channel_unreachable");
        } else {
            assert_eq!(reply.json["errors"][0]["code"], code);
        }
        assert!(!reply.json.to_string().contains("not-a-real"));
    }
    for path in ["mail", "telegram"] {
        let body = if path == "mail" {
            mail_body()
        } else {
            json!({ "language": "en" })
        };
        let reply = b.post(OWNER, path, &body).await;
        reply.assert(StatusCode::SERVICE_UNAVAILABLE);
    }
    assert_eq!(b.s.number("SELECT count(*) FROM notify_channels").await, 0);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_reminder_goes_to_every_channel_once(pool: PgPool) {
    let b = bench(pool).await;
    b.add_mail(OWNER).await;
    b.add_discord(OWNER).await;
    // The member has not switched reminders on.
    b.add_discord(MEMBER).await;
    b.s.create(OWNER, "plans", &inspection()).await;
    b.s.create(OWNER, "plans", &inspection()).await;

    b.remind(EARLY).await;
    // The run may still be at it.
    assert_eq!(b.send_at(at(EARLY)).await, sent(0));
    let now = at(EARLY) + Duration::MINUTE;
    let (one, two) = tokio::join!(b.send_at(now), b.send_at(now));
    assert_eq!(one.sent + two.sent, 2);
    let mails = b.mails();
    assert_eq!(mails.len(), 1);
    assert_eq!(mails[0].subject, "Gefuel: 2 things are due");
    assert!(
        mails[0]
            .text
            .starts_with(&format!("2 things are due.\n\nOpen: {INBOX}\n"))
    );
    let text = format!("2 things are due.\n<{INBOX}>");
    assert_eq!(b.texts(), [(format!("discord {HOOK}"), text)]);
    // Nothing again; the next stage is news.
    assert_eq!(b.send_at(now + Duration::MINUTE).await, sent(0));
    assert_eq!(b.remind_and_send("2028-03-10T11:00:00Z").await, sent(0));
    assert_eq!(b.remind_and_send("2028-03-31T10:00:00Z").await, sent(2));
    assert!(b.shown(OWNER, "mail").await["last_sent_at"].is_string());
    let waiting = "SELECT count(*) FROM channel_outbox";
    assert_eq!(b.s.number(waiting).await, 0);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn details_name_the_plan_but_never_money_or_partners(pool: PgPool) {
    let b = bench(pool).await;
    b.add_mail(OWNER).await;
    b.add_discord(OWNER).await;
    let body = json!({ "notify_detail": "detail" });
    let reply = b.s.send(OWNER, Method::PATCH, "/me", Some(&body)).await;
    reply.assert(StatusCode::OK);
    let plan = json!({
        "kind": "contract", "category": "insurance", "title": "Cover *all*", "due_date": "2028-03-31",
        "repeat_months": 12, "amount": "731.55", "currency": "CHF", "provider": "Provider Ltd",
        "contract_number": "C-4711"
    });
    b.s.create(OWNER, "plans", &plan).await;
    assert_eq!(b.remind_and_send(EARLY).await, sent(2));
    let mail = b.mails().remove(0);
    let line = "Vehicle: Cover *all*: due on 31 Mar 2028";
    assert_eq!(mail.subject, line);
    assert!(mail.text.starts_with(&format!("{line}\n")), "{}", mail.text);
    let (_, text) = b.texts().remove(0);
    assert!(text.contains(r"Cover \*all\*"), "{text}");
    for said in [&mail.text, &mail.subject, &text] {
        for secret in ["731", "CHF", "Provider", "4711", "owner"] {
            assert!(!said.contains(secret), "{said}");
        }
    }
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn what_is_read_or_taken_away_is_not_sent(pool: PgPool) {
    let b = bench(pool).await;
    b.add_discord(OWNER).await;
    b.add_discord(MEMBER).await;
    let on = json!({ "enabled": true });
    let reply = b.s.send(MEMBER, Method::PUT, "reminders", Some(&on)).await;
    assert!(reply.status.is_success(), "{}", reply.json);
    b.s.create(OWNER, "plans", &inspection()).await;
    b.remind(EARLY).await;
    let waiting = "SELECT count(*) FROM channel_outbox";
    assert_eq!(b.s.number(waiting).await, 2);
    let entry = b.s.get(OWNER, "/inbox").await["entries"][0].clone();
    let seen = json!({ "entries": [{ "id": entry["id"], "version": entry["version"] }] });
    let reply =
        b.s.send(OWNER, Method::POST, "/inbox/seen", Some(&seen))
            .await;
    reply.assert(StatusCode::OK);
    b.s.run_sql("DELETE FROM vehicle_members WHERE role = 'member'")
        .await;
    assert_eq!(b.send_at(at(EARLY) + Duration::MINUTE).await, sent(0));
    assert_eq!(b.texts(), []);
    assert_eq!(b.s.number(waiting).await, 0, "nothing is left behind");
}

/// Mail, Telegram and Discord ask the same as push messages (`push.rs` has the cases): once through.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn an_archived_vehicle_sends_nothing(pool: PgPool) {
    let b = bench(pool).await;
    b.add_discord(OWNER).await;
    b.s.create(OWNER, "plans", &inspection()).await;
    b.remind(EARLY).await;
    let waiting = "SELECT count(*) FROM channel_outbox";
    assert_eq!(b.s.number(waiting).await, 1);
    let day = OffsetDateTime::now_utc().date().to_string();
    let body = json!({ "version": 1, "reason": "scrapped", "date": day });
    let reply = b.s.send(OWNER, Method::POST, "archive", Some(&body)).await;
    let version = reply.assert(StatusCode::OK).json["version"].clone();
    let later = at(EARLY) + Duration::MINUTE;
    assert_eq!(b.send_at(later).await, sent(0));
    assert_eq!(b.texts(), []);
    assert_eq!(b.s.number(waiting).await, 1, "it stays where it is");
    let body = json!({ "version": version });
    let reply =
        b.s.send(OWNER, Method::POST, "reactivate", Some(&body))
            .await;
    reply.assert(StatusCode::OK);
    assert_eq!(b.send_at(later + Duration::MINUTE).await, sent(1));
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn failures_wait_longer_and_refusals_pause(pool: PgPool) {
    let b = bench(pool).await;
    b.add_mail(OWNER).await;
    b.s.create(OWNER, "plans", &inspection()).await;
    let failed = Pushed {
        failed: 1,
        ..Pushed::default()
    };
    // No connection: again and again, never a reason to pause.
    b.answer(Outcome::Unreachable);
    let mut now = at(EARLY) + Duration::MINUTE;
    assert_eq!(b.remind_and_send(EARLY).await, failed);
    for minutes in [1, 5, 30, 120, 120] {
        let next = now + Duration::minutes(minutes);
        b.clock.advance(std::time::Duration::from_mins(1));
        assert_eq!(b.send_at(next - Duration::SECOND).await, sent(0));
        assert_eq!(b.send_at(next).await, failed);
        now = next;
    }
    assert_eq!(b.shown(OWNER, "mail").await["paused"], false);
    // All of them the same mail; and nothing at night, nothing after two days.
    let ids: Vec<String> = b.mails().into_iter().map(|mail| mail.id).collect();
    assert_eq!(ids.len(), 6);
    assert!(ids.iter().all(|id| *id == ids[0]));
    b.answer(Outcome::Sent);
    b.clock.advance(std::time::Duration::from_mins(1));
    assert_eq!(b.send_at(at("2028-03-10T23:00:00Z")).await, sent(0));
    assert_eq!(b.send_at(at("2028-03-12T10:00:01Z")).await, sent(0));

    b.answer(Outcome::Refused(550));
    let mut now = at("2028-03-31T10:01:00Z");
    assert_eq!(b.remind_and_send("2028-03-31T10:00:00Z").await, failed);
    // Nothing has arrived since the first failure: the wait is as long as it was.
    for _ in 0..3 {
        now += Duration::hours(2);
        b.clock.advance(std::time::Duration::from_mins(1));
        assert_eq!(b.send_at(now).await, failed);
    }
    let stopped = Pushed {
        stopped: 1,
        ..Pushed::default()
    };
    assert_eq!(b.send_at(now + Duration::hours(2)).await, stopped);
    assert_eq!(b.shown(OWNER, "mail").await["paused"], true);
    assert_eq!(b.stopped(OWNER).await, ["mail"]);
    b.answer(Outcome::Sent);
    b.clock.advance(std::time::Duration::from_mins(1));
    assert_eq!(b.remind_and_send("2028-04-07T10:00:00Z").await, sent(0));
    // A test that arrives ends the pause.
    b.mails();
    let reply = b.post(OWNER, "mail/test", &json!({})).await;
    assert_eq!(reply.assert(StatusCode::OK).json["result"], "sent");
    let mails = b.mails();
    assert_eq!(mails[0].subject, "Gefuel: test message");
    assert!(mails[0].unsubscribe.is_some());
    assert_eq!(b.shown(OWNER, "mail").await["paused"], false);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_channel_that_is_gone_is_removed_and_the_inbox_says_so(pool: PgPool) {
    let b = bench(pool).await;
    b.add_discord(OWNER).await;
    b.s.create(OWNER, "plans", &inspection()).await;
    b.answer(Outcome::Gone);
    let done = b.remind_and_send(EARLY).await;
    assert_eq!((done.sent, done.stopped), (0, 1));
    assert_eq!(b.shown(OWNER, "discord").await["state"], "none");
    assert_eq!(b.stopped(OWNER).await, ["discord"]);

    // The answers of a test, five an hour with the first message.
    b.answer(Outcome::Sent);
    b.texts();
    b.add_discord(OWNER).await;
    for (outcome, result) in [
        (Outcome::Refused(400), "refused"),
        (Outcome::Unreachable, "unreachable"),
        (Outcome::Gone, "gone"),
    ] {
        b.answer(outcome);
        let reply = b.post(OWNER, "discord/test", &json!({})).await;
        assert_eq!(reply.assert(StatusCode::OK).json["result"], result);
    }
    assert_eq!(b.shown(OWNER, "discord").await["state"], "none");
    let actions = common::audit_actions(&b.s.pool).await;
    let removed = actions.iter().filter(|one| *one == "channel_removed");
    assert_eq!(removed.count(), 2, "by the run and by the test");
    b.answer(Outcome::Sent);
    let reply = b.post(OWNER, "discord", &discord_body()).await;
    reply.assert(StatusCode::TOO_MANY_REQUESTS);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn one_click_ends_the_mails_without_signing_in(pool: PgPool) {
    let b = bench(pool).await;
    b.add_mail(OWNER).await;
    b.s.create(OWNER, "plans", &inspection()).await;
    b.remind_and_send(EARLY).await;
    let mail = b.mails().remove(0);
    let address = mail.unsubscribe.unwrap();
    let path = address.strip_prefix(common::PUBLIC_URL).unwrap();
    let token = path
        .strip_prefix("/api/v1/channels/unsubscribe/")
        .unwrap()
        .to_owned();
    let page = format!("https://gefuel.example.org/unsubscribe#{token}\n");
    assert!(mail.text.ends_with(&page), "{}", mail.text);

    // Looking at the link ends nothing.
    for method in [Method::GET, Method::HEAD, Method::PUT, Method::DELETE] {
        let reply = call(method.clone(), path).send(&b.s.app).await;
        reply.assert(StatusCode::UNAUTHORIZED);
        let signed_in = call(method, path).token(&b.s.tokens[OWNER]);
        let reply = signed_in.send(&b.s.app).await;
        reply.assert(StatusCode::METHOD_NOT_ALLOWED);
    }
    // Every token gets the same answer, also a changed one.
    let last = if token.ends_with('A') { "E" } else { "A" };
    let changed = format!("{}{last}", &token[..token.len() - 1]);
    for wrong in ["x", "%00", &changed] {
        let reply = b.unsubscribe(wrong).await;
        reply.assert(StatusCode::NO_CONTENT);
        assert_eq!(reply.body.len(), 0);
    }
    assert_eq!(b.shown(OWNER, "mail").await["state"], "confirmed");
    // As a mail provider sends it: a form, no cookie; and even from another site.
    let reply = call(Method::POST, path)
        .no_fetch_metadata()
        .header("origin", "https://mail.example.com")
        .header("sec-fetch-site", "cross-site")
        .raw_body(
            Some("application/x-www-form-urlencoded"),
            "List-Unsubscribe=One-Click",
        )
        .send(&b.s.app)
        .await;
    reply.assert(StatusCode::NO_CONTENT);
    assert!(reply.body.is_empty() && reply.set_cookie().is_none());
    assert_eq!(b.shown(OWNER, "mail").await["state"], "none");
    assert_eq!(b.stopped(OWNER).await, ["mail"]);
    b.unsubscribe(&token).await.assert(StatusCode::NO_CONTENT);
    assert_eq!(b.stopped(OWNER).await, ["mail"], "once");
    // It does not count for an address set up later.
    b.add_mail(OWNER).await;
    b.unsubscribe(&token).await.assert(StatusCode::NO_CONTENT);
    assert_eq!(b.shown(OWNER, "mail").await["state"], "confirmed");

    // The exception is for this route alone.
    let reply = call(Method::POST, "/api/v1/me/channels/mail")
        .token(&b.s.tokens[OWNER])
        .no_fetch_metadata()
        .header("sec-fetch-site", "cross-site")
        .json(&mail_body())
        .send(&b.s.app)
        .await;
    assert_eq!(reply.assert(StatusCode::FORBIDDEN).code(), "cross_site");
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn ending_mails_is_limited_to_thirty_a_minute(pool: PgPool) {
    let b = bench(pool).await;
    for number in 1..=30 {
        let reply = b.unsubscribe("x").await;
        assert_eq!(reply.status, StatusCode::NO_CONTENT, "{number}");
    }
    let reply = b.unsubscribe("x").await;
    reply.assert(StatusCode::TOO_MANY_REQUESTS);
    assert!(reply.headers.contains_key("retry-after"));
}

fn update(id: i64, private: bool, text: &str) -> Update {
    Update {
        id,
        chat: if private { 4711 } else { -100 },
        private,
        name: Some("Anna\u{202e}\n B.".to_owned()),
        text: text.to_owned(),
    }
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_telegram_chat_is_linked_by_its_code(pool: PgPool) {
    let b = bench(pool).await;
    // Nobody waits: the bot is not asked.
    let listen = async || {
        telegram::listen(&b.s.pool, &b.channels, &b.push)
            .await
            .unwrap()
    };
    assert_eq!(listen().await, 0);
    assert_eq!(b.out.asked.lock().unwrap().len(), 0);

    let start = async || {
        let reply = b
            .post(OWNER, "telegram", &json!({ "language": "de" }))
            .await;
        reply.assert(StatusCode::CREATED);
        assert_eq!(reply.json["channel"]["state"], "pending");
        let link = reply.json["link"].as_str().unwrap().to_owned();
        let code = link.strip_prefix("https://t.me/gefuel_test_bot?start=");
        code.unwrap().to_owned()
    };
    let first = start().await;
    let code = start().await;
    let row: String = sqlx::query_scalar("SELECT row_to_json(c)::text FROM notify_channels c")
        .fetch_one(&b.s.pool)
        .await
        .unwrap();
    assert!(!row.contains(&code), "only a hash");

    // Another instance is listening; what it had is free when it ends, or some time after it died.
    let other = uuid::Uuid::now_v7();
    let minute = Duration::MINUTE;
    let pool = &b.s.pool;
    assert!(lease(pool, telegram::JOB, other, minute).await.unwrap());
    assert!(
        lease(pool, telegram::JOB, other, minute).await.unwrap(),
        "renewed"
    );
    assert_eq!(listen().await, 0);
    assert_eq!(b.out.asked.lock().unwrap().len(), 0);
    end_lease(pool, telegram::JOB, uuid::Uuid::now_v7())
        .await
        .unwrap();
    assert_eq!(listen().await, 0, "nobody ends the lease of another");
    b.s.run_sql("UPDATE job_leases SET expires_at = now()")
        .await;

    let messages = vec![
        update(1, true, "hello"),
        update(2, true, "/start"),
        update(3, true, "/start wrong"),
        // The code that was replaced, and the right one where others read along.
        update(4, true, &format!("/start {first}")),
        update(5, false, &format!("/start {code}")),
        update(6, true, &format!("/start {code}")),
        // Too late.
        update(7, true, &format!("/start {code}")),
    ];
    let next = Some(8);
    b.out
        .updates
        .lock()
        .unwrap()
        .push(Updates { messages, next });
    assert_eq!(listen().await, 1);
    // The second question says that the messages are done with; then it is quiet.
    assert_eq!(*b.out.asked.lock().unwrap(), [None, Some(8)]);
    let shown = b.shown(OWNER, "telegram").await;
    assert_eq!(b.s.number("SELECT count(*) FROM job_leases").await, 0);
    assert_eq!(
        (&shown["state"], &shown["target"]),
        (&json!("confirmed"), &json!("Anna  B."))
    );
    let texts = b.texts();
    assert_eq!(texts.len(), 1);
    assert_eq!(texts[0].0, "telegram 4711");
    // A stranger who pressed "Start" learns what it is.
    assert!(
        texts[0].1.contains("Gefuel-Konto „owner“"),
        "{}",
        texts[0].1
    );
    let actions = common::audit_actions(&b.s.pool).await;
    assert_eq!(actions.last().unwrap(), "channel_confirmed");

    b.s.create(OWNER, "plans", &inspection()).await;
    assert_eq!(b.remind_and_send(EARLY).await, sent(1));
    let text = format!("Ein Termin steht an.\n{INBOX}");
    assert_eq!(b.texts(), [("telegram 4711".to_owned(), text)]);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn switched_off_nothing_goes_out_and_the_channels_stay(pool: PgPool) {
    let b = bench_with(pool, &CONFIGURED).await;
    // Off until an admin wants it. The account says so, and the app does not even ask.
    let told = async || b.s.get(OWNER, "/me").await["reminder_channels"].clone();
    assert_eq!(told().await, false);
    for (kind, body) in [
        ("mail", mail_body()),
        ("telegram", json!({ "language": "en" })),
        ("discord", discord_body()),
    ] {
        assert_eq!(b.shown(OWNER, kind).await["offered"], false);
        let reply = b.post(OWNER, kind, &body).await;
        assert_eq!(reply.assert(StatusCode::FORBIDDEN).code(), "channel_off");
    }
    b.s.run_sql("UPDATE users SET is_admin = true WHERE username = 'owner'")
        .await;
    let settings = "/admin/instance";
    let now = b.s.get(OWNER, settings).await;
    for kind in ["mail", "telegram", "discord"] {
        assert_eq!(now[format!("{kind}_reminders")], false);
        assert_eq!(now[format!("{kind}_configured")], true);
    }
    let set = async |change: Value| {
        let mut body = json!({
            "instance_name": "Gefuel", "default_language": "en", "default_currency": "CHF"
        });
        for (key, value) in change.as_object().unwrap() {
            body[key] = value.clone();
        }
        let reply = b.s.send(OWNER, Method::PUT, settings, Some(&body)).await;
        reply.assert(StatusCode::OK).json.clone()
    };
    let now = set(json!({ "mail_reminders": true, "discord_reminders": true })).await;
    assert_eq!(now["mail_reminders"], true);
    assert_eq!(now["telegram_reminders"], false);
    let detail: Value = sqlx::query_scalar("SELECT detail FROM audit_log ORDER BY id DESC LIMIT 1")
        .fetch_one(&b.s.pool)
        .await
        .unwrap();
    assert_eq!(
        (&detail["mail_reminders"], &detail["telegram_reminders"]),
        (&json!(true), &Value::Null)
    );
    assert_eq!(told().await, true);
    b.add_mail(OWNER).await;
    b.add_discord(OWNER).await;
    b.s.create(OWNER, "plans", &inspection()).await;
    b.remind(EARLY).await;

    // Left out it stays; switched off nothing is sent, not even what waits.
    let now = set(json!({ "mail_reminders": false })).await;
    assert_eq!(now["discord_reminders"], true);
    assert_eq!(b.send_at(at(EARLY) + Duration::MINUTE).await, sent(1));
    assert_eq!((b.mails().len(), b.texts().len()), (0, 1));
    let shown = b.shown(OWNER, "mail").await;
    assert_eq!(
        (&shown["offered"], &shown["state"]),
        (&json!(false), &json!("confirmed"))
    );
    let reply = b.post(OWNER, "mail/test", &json!({})).await;
    assert_eq!(reply.assert(StatusCode::FORBIDDEN).code(), "channel_off");
    // What comes due meanwhile does not even wait.
    b.s.run_sql("DELETE FROM channel_outbox").await;
    b.remind("2028-03-31T10:00:00Z").await;
    assert_eq!(b.s.number("SELECT count(*) FROM channel_outbox").await, 1);
    // Without costs nothing is due.
    b.s.run_sql("UPDATE instance_settings SET costs_enabled = false")
        .await;
    assert_eq!(b.send_at(at("2028-03-31T10:01:00Z")).await, sent(0));
    // Removing is always possible: whoever has one is told, also with everything off.
    set(json!({ "discord_reminders": false })).await;
    assert_eq!(told().await, true);
    assert_eq!(b.s.get(MEMBER, "/me").await["reminder_channels"], false);
    let reply =
        b.s.send(OWNER, Method::DELETE, "/me/channels/mail", None)
            .await;
    reply.assert(StatusCode::NO_CONTENT);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn without_settings_mail_and_telegram_are_not_offered(pool: PgPool) {
    let b = bench_with(pool, &[]).await;
    b.s.run_sql(
        "UPDATE instance_settings
         SET mail_reminders = true, telegram_reminders = true, discord_reminders = true",
    )
    .await;
    assert_eq!(b.shown(OWNER, "mail").await["offered"], false);
    assert_eq!(b.shown(OWNER, "telegram").await["offered"], false);
    assert_eq!(b.shown(OWNER, "discord").await["offered"], true);
    let reply = b.post(OWNER, "mail", &mail_body()).await;
    assert_eq!(reply.assert(StatusCode::FORBIDDEN).code(), "channel_off");
}

/// A dump, or a row copied to another person or kind, does not lead anywhere.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_channel_is_bound_to_its_person_and_kind(pool: PgPool) {
    let b = bench(pool).await;
    b.add_mail(MEMBER).await;
    b.add_discord(OWNER).await;
    b.add_mail(OWNER).await;
    b.s.create(OWNER, "plans", &inspection()).await;
    b.remind(EARLY).await;
    let right: Vec<u8> = sqlx::query_scalar(
        "SELECT sealed FROM notify_channels WHERE user_id = $1 AND kind = 'mail'",
    )
    .bind(b.s.owner)
    .fetch_one(&b.s.pool)
    .await
    .unwrap();
    sqlx::query(
        "UPDATE notify_channels c SET sealed = (SELECT o.sealed FROM notify_channels o
             WHERE o.user_id = $2 AND o.kind = 'mail') WHERE c.user_id = $1",
    )
    .bind(b.s.owner)
    .bind(b.s.member)
    .execute(&b.s.pool)
    .await
    .unwrap();
    assert_eq!(b.shown(OWNER, "mail").await["target"], Value::Null);
    // Nothing goes out, and nothing is lost: with the right key they work again.
    let now = at(EARLY) + Duration::MINUTE;
    let rows = "SELECT count(*) FROM notify_channels WHERE attempts = 0 AND refusals = 0";
    for minutes in [0, 60, 120, 240] {
        let done = b.send_at(now + Duration::minutes(minutes)).await;
        assert_eq!(done, sent(0));
        assert_eq!(b.s.number(rows).await, 3);
    }
    let reply = b.post(OWNER, "mail/test", &json!({})).await;
    assert_eq!(reply.assert(StatusCode::OK).json["result"], "unreachable");
    assert_eq!((b.mails().len(), b.texts().len()), (0, 0));
    assert_eq!(b.stopped(OWNER).await, [Value::Null; 0]);
    assert_eq!(b.s.number("SELECT count(*) FROM channel_outbox").await, 2);
    sqlx::query("UPDATE notify_channels SET sealed = $1 WHERE user_id = $2 AND kind = 'mail'")
        .bind(right)
        .bind(b.s.owner)
        .execute(&b.s.pool)
        .await
        .unwrap();
    assert_eq!(b.send_at(now + Duration::hours(6)).await, sent(1));
}

/// Whoever wants to fill a stranger's mailbox needs more than several accounts and a plus sign.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn an_address_gets_three_codes_a_day_from_everybody_together(pool: PgPool) {
    let b = bench(pool).await;
    let ask = async |who: usize, address: &str| {
        let body = json!({ "address": address, "language": "en" });
        b.post(who, "mail", &body).await
    };
    // A mail server that is down uses up nothing.
    b.answer(Outcome::Unreachable);
    for _ in 0..3 {
        let reply = ask(OWNER, ADDRESS).await;
        reply.assert(StatusCode::SERVICE_UNAVAILABLE);
    }
    assert_eq!(b.s.number("SELECT count(*) FROM notify_channels").await, 0);
    b.answer(Outcome::Sent);
    b.mails();
    b.clock.advance(std::time::Duration::from_mins(60));
    for (who, address) in [
        (OWNER, ADDRESS),
        (MEMBER, "Anna+1@Example.org"),
        (READER, ADDRESS),
    ] {
        ask(who, address).await.assert(StatusCode::CREATED);
    }
    ask(OWNER, "ANNA+2@example.org")
        .await
        .assert(StatusCode::TOO_MANY_REQUESTS);
    ask(OWNER, "ben@example.org")
        .await
        .assert(StatusCode::CREATED);
    let mails = b.mails();
    assert_eq!(mails.len(), 4);
    let row: String = sqlx::query_scalar("SELECT string_agg(l::text, ' ') FROM mail_code_limits l")
        .fetch_one(&b.s.pool)
        .await
        .unwrap();
    assert!(
        !row.contains("example") && !row.contains("616e6e61"),
        "{row}"
    );
    // The next day.
    b.s.run_sql(
        "UPDATE mail_code_limits SET times = ARRAY(SELECT t - interval '24 hours' FROM unnest(times) t)",
    )
    .await;
    b.clock.advance(std::time::Duration::from_mins(60));
    ask(OWNER, ADDRESS).await.assert(StatusCode::CREATED);
    b.send_at(OffsetDateTime::now_utc()).await;
    let counted = "SELECT count(*) FROM mail_code_limits";
    assert_eq!(b.s.number(counted).await, 1, "old counts are cleaned up");
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn ten_wrong_codes_a_day_are_all_a_person_gets(pool: PgPool) {
    let b = bench(pool).await;
    let confirm = async |code: &str| {
        let body = json!({ "code": code });
        b.post(OWNER, "mail/confirm", &body).await
    };
    for _ in 0..2 {
        let code = b.ask_for_code(OWNER).await;
        let wrong = if code == "000000" { "000001" } else { "000000" };
        for _ in 0..5 {
            let reply = confirm(wrong).await;
            reply.assert(StatusCode::UNPROCESSABLE_ENTITY);
        }
    }
    let code = b.ask_for_code(OWNER).await;
    let reply = confirm(&code).await;
    reply.assert(StatusCode::TOO_MANY_REQUESTS);
    // Another person is not held up, and a right code does not count.
    let own = json!({ "address": "ben@example.org", "language": "en" });
    b.post(MEMBER, "mail", &own)
        .await
        .assert(StatusCode::CREATED);
    let body = json!({ "code": code_in(&b.mails()[0]) });
    let reply = b.post(MEMBER, "mail/confirm", &body).await;
    reply.assert(StatusCode::OK);
    let counted = "SELECT sum(cardinality(times)) FROM mail_code_limits WHERE what = 'wrong'";
    assert_eq!(b.s.number(counted).await, 10);
    b.s.run_sql(
        "UPDATE mail_code_limits SET times = ARRAY(SELECT t - interval '24 hours' FROM unnest(times) t)",
    )
    .await;
    confirm(&code).await.assert(StatusCode::OK);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn of_two_at_once_the_later_one_counts(pool: PgPool) {
    let b = bench(pool).await;
    let body = mail_body();
    let (one, two) = tokio::join!(b.post(OWNER, "mail", &body), b.post(OWNER, "mail", &body));
    one.assert(StatusCode::CREATED);
    two.assert(StatusCode::CREATED);
    let body = json!({ "language": "en" });
    let (one, two) = tokio::join!(
        b.post(OWNER, "telegram", &body),
        b.post(OWNER, "telegram", &body)
    );
    one.assert(StatusCode::CREATED);
    two.assert(StatusCode::CREATED);
    assert_eq!(b.s.number("SELECT count(*) FROM notify_channels").await, 2);
    // Exactly one of the two codes is open.
    let mails = b.mails();
    assert_eq!(mails.len(), 2);
    let mut right = 0;
    for mail in &mails {
        let body = json!({ "code": code_in(mail) });
        let reply = b.post(OWNER, "mail/confirm", &body).await;
        right += usize::from(reply.status == StatusCode::OK);
    }
    assert_eq!(right, 1);
    // Links to the bot have a limit of their own: five an hour.
    for _ in 0..3 {
        b.post(OWNER, "telegram", &body)
            .await
            .assert(StatusCode::CREATED);
    }
    let reply = b.post(OWNER, "telegram", &body).await;
    reply.assert(StatusCode::TOO_MANY_REQUESTS);
}

/// If somebody else is in the account, its person learns of what they set up.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_new_channel_is_told_everywhere_else(pool: PgPool) {
    let b = bench(pool).await;
    b.s.create(OWNER, "/me/push/devices", &subscription(1))
        .await;
    b.s.create(MEMBER, "/me/push/devices", &subscription(2))
        .await;
    b.add_mail(OWNER).await;
    b.add_discord(MEMBER).await;
    *b.out.webhook_name.lock().unwrap() = Some("Cars\u{200b}\n".to_owned());
    let reply = b.post(OWNER, "discord", &discord_body()).await;
    assert_eq!(
        reply.assert(StatusCode::CREATED).json["channel"]["target"],
        "Cars"
    );
    let told = b.notices(1).await;
    assert_eq!(told[0].0, format!("mail {ADDRESS}"));
    assert!(told[0].1.contains("go by Discord"), "{}", told[0].1);
    assert_eq!(
        b.texts().len(),
        1,
        "the first message, no notice to the member"
    );

    // One entry for each, in the inbox of the right person.
    let added = async |who: usize| {
        let inbox = b.s.get(who, "/inbox").await;
        let entries = inbox["entries"].as_array().unwrap().iter();
        let added = entries.filter(|entry| entry["kind"] == "channel_added");
        added
            .map(|entry| entry["channel"].clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(added(OWNER).await, ["discord", "mail"]);
    assert_eq!(added(MEMBER).await, ["discord"]);
    // The owner's device was told twice, the member's once.
    let mut pushed = Vec::new();
    for _ in 0..500 {
        pushed.append(&mut b.out.pushed.lock().unwrap());
        if pushed.len() >= 3 {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    assert_eq!(pushed.len(), 3);
    // Each is told beside the answer, so in any order.
    let mut said: Vec<(u8, String)> = pushed
        .iter()
        .map(|(address, body)| {
            let number = address.rsplit_once('-').unwrap().1.parse().unwrap();
            let shown = read(number, body)["notification"].clone();
            assert_eq!(shown["navigate"], "https://gefuel.example.org/settings");
            let text = shown["body"].as_str().unwrap();
            let kind = text.split_once("go by ").unwrap().1.split('.').next();
            (number, kind.unwrap().to_owned())
        })
        .collect();
    said.sort();
    let of = |number: u8, kind: &str| (number, kind.to_owned());
    assert_eq!(said, [of(1, "Discord"), of(1, "mail"), of(2, "Discord")]);
    // The name is encrypted like the rest, and gone when Discord does not tell one.
    let row: String = sqlx::query_scalar("SELECT string_agg(c::text, ' ') FROM notify_channels c")
        .fetch_one(&b.s.pool)
        .await
        .unwrap();
    assert!(!row.contains("Cars") && !row.contains("43617273"), "{row}");
    assert_eq!(b.shown(MEMBER, "discord").await["target"], Value::Null);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_reset_password_ends_the_channels_and_ones_own_change_does_not(pool: PgPool) {
    let mut b = bench(pool).await;
    b.s.run_sql("UPDATE users SET is_admin = true WHERE username = 'owner'")
        .await;
    b.add_discord(OWNER).await;
    b.add_mail(MEMBER).await;
    let telegram = json!({ "language": "en" });
    b.post(MEMBER, "telegram", &telegram)
        .await
        .assert(StatusCode::CREATED);

    let new = "another horse battery";
    let body = json!({ "current_password": PASSWORD, "new_password": new });
    let reply =
        b.s.send(MEMBER, Method::POST, "/me/password", Some(&body))
            .await;
    assert!(reply.status.is_success(), "{}", reply.json);
    b.s.tokens[MEMBER] = reply.token().unwrap();
    assert_eq!(b.shown(MEMBER, "mail").await["state"], "confirmed");
    assert_eq!(b.shown(MEMBER, "telegram").await["state"], "pending");

    let of_member = "SELECT count(*) FROM notify_channels c JOIN users u ON u.id = c.user_id
                     WHERE u.username = 'member'";
    let ended = "SELECT count(*) FROM inbox_entries e JOIN users u ON u.id = e.user_id
                 WHERE u.username = 'member' AND e.kind = 'channel_stopped' AND e.channel = 'mail'";
    let audited = "SELECT count(*) FROM audit_log WHERE action = 'channel_removed'";
    let path = format!("/admin/users/{}/password-reset", b.s.member);
    let reply = b.s.send(OWNER, Method::POST, &path, Some(&json!({}))).await;
    reply.assert(StatusCode::OK);
    assert_eq!(b.s.number(of_member).await, 0, "the open code, too");
    assert_eq!(b.s.number(ended).await, 1);
    assert_eq!(b.s.number(audited).await, 2);
    assert_eq!(b.shown(OWNER, "discord").await["state"], "confirmed");

    // The same on the server.
    let hasher = gefuel::auth::password::Hasher::default().cheap();
    gefuel::admin_cli::reset_password(&b.s.pool, &hasher, "owner", None)
        .await
        .unwrap();
    assert_eq!(b.s.number("SELECT count(*) FROM notify_channels").await, 0);
    assert_eq!(b.s.number(audited).await, 3);
    let by_nobody = "SELECT count(*) FROM audit_log
                     WHERE action = 'channel_removed' AND actor_user_id IS NULL";
    assert_eq!(b.s.number(by_nobody).await, 1);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_disabled_account_gets_nothing_not_even_later(pool: PgPool) {
    let b = bench(pool).await;
    b.s.run_sql("UPDATE users SET is_admin = true WHERE username = 'member'")
        .await;
    b.add_discord(OWNER).await;
    b.add_discord(MEMBER).await;
    b.ask_for_code(OWNER).await;
    b.s.create(OWNER, "plans", &inspection()).await;
    b.remind(EARLY).await;
    let waiting = "SELECT count(*) FROM channel_outbox";
    assert_eq!(b.s.number(waiting).await, 1);
    let path = format!("/admin/users/{}/disabled", b.s.owner);
    let set = async |disabled: bool| {
        let body = json!({ "disabled": disabled });
        let reply = b.s.send(MEMBER, Method::PUT, &path, Some(&body)).await;
        reply.assert(StatusCode::NO_CONTENT);
    };
    set(true).await;
    assert_eq!(b.s.number(waiting).await, 0);
    let rows = "SELECT count(*) FROM notify_channels";
    assert_eq!(
        b.s.number(rows).await,
        2,
        "the open code is gone, the channels stay"
    );
    set(false).await;
    assert_eq!(b.send_at(at(EARLY) + Duration::MINUTE).await, sent(0));
    assert_eq!(b.texts(), []);
}
