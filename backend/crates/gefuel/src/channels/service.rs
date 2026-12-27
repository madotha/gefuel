//! The way out: the mail server, Telegram's Bot API and Discord's webhooks.
//!
//! - The mail server and the bot come from the settings of the instance. Only a Discord address comes from a
//!   user: it is taken apart, checked and written anew, so the server never asks anything but
//!   `https://discord.com/api/webhooks/…`; no redirect is followed.
//! - The bot's token is part of the address of every request to Telegram, a webhook's secret of that to
//!   Discord. Errors are logged without the address, and answers of a server not at all: they can quote what
//!   was sent.

use std::{error::Error as _, pin::Pin, time::Duration};

use lettre::{
    Address,
    transport::smtp::{
        authentication::{Credentials, Mechanism},
        client::{AsyncSmtpConnection, TlsParameters},
        commands::{Data, Mail as MailCommand, Rcpt},
        extension::ClientId,
    },
};
use openidconnect::{reqwest, url::Url};
use serde_json::{Value, json};
use time::OffsetDateTime;

use super::mail::{Mail, MailSettings, Security};
pub use crate::push::service::{Outcome, Sending};
use crate::secret::Secret;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
const TIMEOUT: Duration = Duration::from_secs(10);
/// Mail servers let strangers wait: per step, and in all.
const MAIL_STEP_TIMEOUT: Duration = Duration::from_secs(15);
const MAIL_TIMEOUT: Duration = Duration::from_secs(30);
const TELEGRAM: &str = "https://api.telegram.org";
const DISCORD: &str = "https://discord.com";
/// Updates in one answer of Telegram.
const UPDATES_MAX: u32 = 50;

/// `TELEGRAM_BOT_TOKEN`: digits, a colon, and a secret. Nothing else: it becomes part of an address.
#[must_use]
pub fn is_bot_token(text: &str) -> bool {
    text.split_once(':').is_some_and(|(id, secret)| {
        (1..=20).contains(&id.len())
            && id.bytes().all(|byte| byte.is_ascii_digit())
            && (20..=100).contains(&secret.len())
            && secret.bytes().all(is_word)
    })
}

fn is_word(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-'
}

/// The parts of a Discord webhook that differ. Whoever knows them can write into the channel.
#[derive(Clone, PartialEq, Eq)]
pub struct Webhook {
    id: String,
    secret: String,
}

impl Webhook {
    /// Reads an address as Discord shows it, and nothing else.
    ///
    /// # Errors
    ///
    /// `invalid`: no address; `unsupported`: not one of a Discord webhook.
    pub fn parse(text: &str) -> Result<Self, &'static str> {
        let text = text.trim();
        if text.len() > 300 {
            return Err("invalid");
        }
        let url = Url::parse(text).map_err(|_| "invalid")?;
        if url.scheme() != "https"
            || url.host_str() != Some("discord.com")
            || url.port().is_some()
            || !url.username().is_empty()
            || url.password().is_some()
            || url.query().is_some()
            || url.fragment().is_some()
        {
            return Err("unsupported");
        }
        let parts = url.path().strip_prefix("/api/webhooks/");
        parts.and_then(Self::from_parts).ok_or("unsupported")
    }

    /// `<digits>/<secret>`, as it is stored.
    #[must_use]
    pub fn from_parts(text: &str) -> Option<Self> {
        let (id, secret) = text.split_once('/')?;
        let fits = (1..=25).contains(&id.len())
            && id.bytes().all(|byte| byte.is_ascii_digit())
            && (20..=200).contains(&secret.len())
            && secret.bytes().all(is_word);
        fits.then(|| Self {
            id: id.to_owned(),
            secret: secret.to_owned(),
        })
    }

    #[must_use]
    pub fn parts(&self) -> String {
        format!("{}/{}", self.id, self.secret)
    }

    #[must_use]
    pub fn address(&self) -> String {
        format!("{DISCORD}/api/webhooks/{}", self.parts())
    }
}

/// A message someone sent to the bot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Update {
    pub id: i64,
    pub chat: i64,
    /// Between one person and the bot; no group, no channel.
    pub private: bool,
    /// The first name of who wrote, as they chose it.
    pub name: Option<String>,
    pub text: String,
}

pub type Asking<'a, T> = Pin<Box<dyn Future<Output = Result<T, Outcome>> + Send + 'a>>;

/// The ways out ([`Services`]), or a stand-in in tests.
pub trait Transport: Send + Sync {
    fn mail(&self, mail: Mail) -> Sending<'_>;
    fn telegram(&self, chat: i64, text: String) -> Sending<'_>;
    fn discord(&self, webhook: Webhook, text: String) -> Sending<'_>;
    /// The name of the webhook, as its owner chose it.
    fn webhook_name(&self, webhook: Webhook) -> Asking<'_, String>;
    /// The bot's user name.
    fn bot_name(&self) -> Asking<'_, String>;
    /// Messages to the bot from `offset` on; those before it are done with. Waits up to `wait` for one.
    fn updates(&self, offset: Option<i64>, wait: Duration) -> Asking<'_, Updates>;
}

/// Messages to the bot, and the offset that says they are done with.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Updates {
    pub messages: Vec<Update>,
    pub next: Option<i64>,
}

struct Smtp {
    settings: MailSettings,
    /// How this server names itself.
    own_name: ClientId,
}

/// How far a mail came: a refusal means something else at each step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    /// Up to and with the sender: nothing of the recipient was said yet.
    Before,
    Recipient,
    /// `DATA`, the mail server getting ready.
    Data,
    /// The answer to the whole mail.
    Message,
}

type SmtpError = lettre::transport::smtp::Error;

/// The enhanced status code (RFC 3463) an answer starts with, `5.1.1`: its last two numbers.
fn enhanced(answer: &str) -> Option<(u16, u16)> {
    let word = answer.split_whitespace().next()?;
    let mut parts = word.split('.');
    let class = parts.next()?;
    let numbers = (parts.next()?.parse().ok()?, parts.next()?.parse().ok()?);
    (matches!(class, "4" | "5") && parts.next().is_none()).then_some(numbers)
}

impl Smtp {
    fn new(settings: &MailSettings, public_url: &str) -> Self {
        let own = Url::parse(public_url).ok();
        let host = own.as_ref().and_then(Url::host_str);
        Self {
            settings: settings.clone(),
            own_name: ClientId::Domain(host.unwrap_or("localhost").to_owned()),
        }
    }

    /// Step by step instead of by `lettre`'s own transport, whose errors do not tell the step.
    async fn deliver(
        &self,
        from: &Address,
        to: &Address,
        text: &str,
    ) -> Result<(), (Step, SmtpError)> {
        let before = |error| (Step::Before, error);
        let settings = &self.settings;
        let tls = || TlsParameters::new(settings.host.clone()).map_err(before);
        let wrapper = match settings.security {
            Security::Tls => Some(tls()?),
            Security::StartTls | Security::None => None,
        };
        let server = (settings.host.as_str(), settings.port);
        let mut connection = AsyncSmtpConnection::connect_tokio1(
            server,
            Some(MAIL_STEP_TIMEOUT),
            &self.own_name,
            wrapper,
            None,
        )
        .await
        .map_err(before)?;
        if settings.security == Security::StartTls {
            // Fails when the server does not offer it: nothing goes out unencrypted.
            let done = connection.starttls(tls()?, &self.own_name).await;
            done.map_err(before)?;
        }
        if let (Some(name), Some(password)) = (&settings.username, &settings.password) {
            let credentials = Credentials::new(name.clone(), password.expose().clone());
            let mechanisms = [Mechanism::Plain, Mechanism::Login];
            let done = connection.auth(&mechanisms, &credentials).await;
            done.map_err(before)?;
        }
        let sender = MailCommand::new(Some(from.clone()), Vec::new());
        connection.command(sender).await.map_err(before)?;
        let recipient = Rcpt::new(to.clone(), Vec::new());
        let done = connection.command(recipient).await;
        done.map_err(|error| (Step::Recipient, error))?;
        let done = connection.command(Data).await;
        done.map_err(|error| (Step::Data, error))?;
        let done = connection.message(text.as_bytes()).await;
        done.map_err(|error| (Step::Message, error))?;
        // It is taken; how the goodbye ends does not matter.
        let _ = tokio::time::timeout(Duration::from_secs(1), connection.abort()).await;
        Ok(())
    }

    async fn send(&self, mail: &Mail) -> Outcome {
        let parse = |address: &str| address.parse::<Address>().ok();
        let parties = parse(self.settings.from.expose().as_str()).zip(parse(mail.to.as_str()));
        let Some((from, to)) = parties else {
            return Outcome::Refused(0);
        };
        let text = mail.compose(&self.settings, OffsetDateTime::now_utc());
        let sending = self.deliver(&from, &to, &text);
        let (step, error) = match tokio::time::timeout(MAIL_TIMEOUT, sending).await {
            Ok(Ok(())) => return Outcome::Sent,
            Ok(Err(failed)) => failed,
            Err(_) => {
                tracing::warn!("the mail server did not answer in time");
                return Outcome::Unreachable;
            }
        };
        let status = error.status().map(u16::from);
        let enhanced = error
            .source()
            .and_then(|answer| enhanced(&answer.to_string()));
        let code = enhanced.map(|(subject, detail)| format!("{subject}.{detail}"));
        // Never the answer itself: it can quote the address.
        tracing::warn!(
            ?step,
            status,
            code,
            tls = error.is_tls(),
            timeout = error.is_timeout(),
            "a mail was not sent"
        );
        Self::outcome(step, status, enhanced)
    }

    /// Only what is wrong with the recipient counts against the channel. A wrong password, a sender the server
    /// does not take, a block list or a server that is not ready are nothing the person can help.
    fn outcome(step: Step, status: Option<u16>, enhanced: Option<(u16, u16)>) -> Outcome {
        let Some(status @ 500..=599) = status else {
            return Outcome::Unreachable;
        };
        let recipient = match enhanced {
            // 5.7: policy. 5.1.7 and 5.1.8: the sender's address.
            Some((7, _) | (1, 7 | 8)) => false,
            // An address or a mailbox. Some servers say so only once they have the mail.
            Some((1 | 2, _)) => matches!(step, Step::Recipient | Step::Message),
            _ => step == Step::Recipient,
        };
        if recipient {
            Outcome::Refused(status)
        } else {
            Outcome::Unreachable
        }
    }
}

/// The real services.
pub struct Services {
    smtp: Option<Smtp>,
    bot_token: Option<Secret<String>>,
    http: reqwest::Client,
    telegram: String,
    discord: String,
}

impl Services {
    #[must_use]
    pub fn new(
        mail: Option<&MailSettings>,
        bot_token: Option<&Secret<String>>,
        public_url: &str,
    ) -> Self {
        Self {
            smtp: mail.map(|settings| Smtp::new(settings, public_url)),
            bot_token: bot_token.cloned(),
            http: Self::client(true),
            telegram: TELEGRAM.to_owned(),
            discord: DISCORD.to_owned(),
        }
    }

    /// `https_only` is false only for the server of the tests below.
    fn client(https_only: bool) -> reqwest::Client {
        reqwest::Client::builder()
            .https_only(https_only)
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(CONNECT_TIMEOUT)
            .timeout(TIMEOUT)
            .build()
            .expect("the HTTP client builds")
    }

    /// Asks the Bot API. The status and the answer; the address with the token stays in here.
    async fn ask(
        &self,
        method: &str,
        body: &Value,
        wait: Duration,
    ) -> Result<(u16, Value), Outcome> {
        let token = self.bot_token.as_ref().ok_or(Outcome::Unreachable)?;
        let address = format!("{}/bot{}/{method}", self.telegram, token.expose());
        let request = self.http.post(address).timeout(TIMEOUT + wait);
        Self::exchange(request, Some(body), "telegram").await
    }

    /// The request to a webhook: `body` is posted; without one it is asked about itself.
    async fn ask_webhook(
        &self,
        webhook: &Webhook,
        body: Option<&Value>,
    ) -> Result<(u16, Value), Outcome> {
        let address = format!("{}/api/webhooks/{}", self.discord, webhook.parts());
        let request = match body {
            Some(_) => self.http.post(address),
            None => self.http.get(address),
        };
        Self::exchange(request, body, "discord").await
    }

    async fn exchange(
        mut request: reqwest::RequestBuilder,
        body: Option<&Value>,
        service: &'static str,
    ) -> Result<(u16, Value), Outcome> {
        let unreachable = |error: reqwest::Error| {
            let error = error.without_url();
            tracing::warn!(service, %error, "a messaging service was not reached");
            Outcome::Unreachable
        };
        if let Some(body) = body {
            request = request
                .header("content-type", "application/json")
                .body(body.to_string());
        }
        let answer = request.send().await.map_err(unreachable)?;
        let status = answer.status().as_u16();
        let body = answer.bytes().await.map_err(unreachable)?;
        if !(200..=299).contains(&status) {
            tracing::warn!(service, status, "a messaging service refused a request");
        }
        Ok((status, serde_json::from_slice(&body).unwrap_or(Value::Null)))
    }

    fn telegram_outcome(status: u16) -> Outcome {
        match status {
            200..=299 => Outcome::Sent,
            // The person has blocked the bot, or deleted their account.
            403 => Outcome::Gone,
            // A wrong token is nothing the person can help.
            401 | 404 | 408 | 409 | 429 | 500..=599 => Outcome::Unreachable,
            other => Outcome::Refused(other),
        }
    }

    fn discord_outcome(status: u16) -> Outcome {
        match status {
            200..=299 => Outcome::Sent,
            // The webhook was deleted.
            401 | 404 => Outcome::Gone,
            408 | 429 | 500..=599 => Outcome::Unreachable,
            other => Outcome::Refused(other),
        }
    }

    /// What of Telegram's answer to `getUpdates` counts: messages with a text.
    fn read_updates(answer: &Value) -> Updates {
        let mut updates = Updates::default();
        for one in answer["result"].as_array().into_iter().flatten() {
            let Some(id) = one["update_id"].as_i64() else {
                continue;
            };
            updates.next = updates.next.max(Some(id.saturating_add(1)));
            let message = &one["message"];
            if let (Some(chat), Some(text)) =
                (message["chat"]["id"].as_i64(), message["text"].as_str())
            {
                updates.messages.push(Update {
                    id,
                    chat,
                    private: message["chat"]["type"] == "private",
                    name: message["chat"]["first_name"].as_str().map(str::to_owned),
                    text: text.to_owned(),
                });
            }
        }
        updates
    }
}

impl Transport for Services {
    fn mail(&self, mail: Mail) -> Sending<'_> {
        Box::pin(async move {
            match &self.smtp {
                Some(smtp) => smtp.send(&mail).await,
                None => Outcome::Unreachable,
            }
        })
    }

    fn telegram(&self, chat: i64, text: String) -> Sending<'_> {
        Box::pin(async move {
            let body = json!({
                "chat_id": chat, "text": text, "link_preview_options": { "is_disabled": true }
            });
            match self.ask("sendMessage", &body, Duration::ZERO).await {
                Ok((status, _)) => Self::telegram_outcome(status),
                Err(outcome) => outcome,
            }
        })
    }

    fn discord(&self, webhook: Webhook, text: String) -> Sending<'_> {
        Box::pin(async move {
            // No mentions whatever the text says, and no previews of links.
            let body = json!({
                "content": text, "allowed_mentions": { "parse": [] }, "flags": 4
            });
            match self.ask_webhook(&webhook, Some(&body)).await {
                Ok((status, _)) => Self::discord_outcome(status),
                Err(outcome) => outcome,
            }
        })
    }

    fn webhook_name(&self, webhook: Webhook) -> Asking<'_, String> {
        Box::pin(async move {
            let (status, answer) = self.ask_webhook(&webhook, None).await?;
            match answer["name"].as_str() {
                Some(name) if status == 200 => Ok(name.to_owned()),
                _ => Err(Self::discord_outcome(status)),
            }
        })
    }

    fn bot_name(&self) -> Asking<'_, String> {
        Box::pin(async move {
            let (status, answer) = self.ask("getMe", &json!({}), Duration::ZERO).await?;
            let name = answer["result"]["username"].as_str().unwrap_or_default();
            // It becomes part of a link.
            if status == 200 && !name.is_empty() && name.bytes().all(is_word) {
                Ok(name.to_owned())
            } else {
                Err(Outcome::Unreachable)
            }
        })
    }

    fn updates(&self, offset: Option<i64>, wait: Duration) -> Asking<'_, Updates> {
        Box::pin(async move {
            let mut body = json!({
                "timeout": wait.as_secs(), "limit": UPDATES_MAX, "allowed_updates": ["message"]
            });
            if let Some(offset) = offset {
                body["offset"] = json!(offset);
            }
            let (status, answer) = self.ask("getUpdates", &body, wait).await?;
            if status == 200 {
                Ok(Self::read_updates(&answer))
            } else {
                Err(Outcome::Unreachable)
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use std::{
        io::Write,
        sync::{
            Arc, Mutex,
            atomic::{AtomicU32, Ordering},
        },
    };

    use axum::{
        Json, Router,
        extract::Path,
        http::StatusCode,
        response::{IntoResponse, Redirect, Response},
        routing::{any, post},
    };
    use tokio::{
        io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
        net::TcpListener,
    };

    use super::*;
    use crate::channels::mail::{Address, tests::settings};

    /// Made up.
    const TOKEN: &str = "123456:TEST-not-a-real-token-at-all"; // repo-check: allow (test value)
    const SECRET: &str = "TEST-not-a-real-webhook-secret";

    #[test]
    fn only_webhooks_of_discord() {
        let good = format!("https://discord.com/api/webhooks/1234567890/{SECRET}");
        let found = Webhook::parse(&format!(" {good}\n")).ok().unwrap();
        assert_eq!(found.address(), good);
        assert!(Webhook::from_parts(&found.parts()).is_some_and(|again| again == found));
        let same = format!("https://discord.com:443/api/webhooks/1234567890/{SECRET}");
        assert!(Webhook::parse(&same).is_ok_and(|same| same.address() == good));
        for bad in [
            "http://discord.com/api/webhooks/1/{}",
            "https://discord.com:8443/api/webhooks/1/{}",
            "https://me@discord.com/api/webhooks/1/{}",
            "https://discord.com@192.0.2.1/api/webhooks/1/{}",
            "https://discord.com.example.org/api/webhooks/1/{}",
            "https://discordapp.com/api/webhooks/1/{}",
            "https://192.0.2.1/api/webhooks/1/{}",
            "https://localhost/api/webhooks/1/{}",
            "https://discord.com/api/webhooks/1/{}?wait=true",
            "https://discord.com/api/webhooks/1/{}#x",
            "https://discord.com/api/webhooks/1/{}/slack",
            "https://discord.com/api/webhooks/1/../{}",
            "https://discord.com/api/webhooks/x/{}",
            "https://discord.com/api/webhooks/1/%2e%2e{}",
            "https://discord.com/api/channels/1/{}",
            "https://discord.com/api/webhooks/{}",
        ] {
            let bad = bad.replace("{}", SECRET);
            assert_eq!(Webhook::parse(&bad).err(), Some("unsupported"), "{bad}");
        }
        for bad in ["", "discord.com/api/webhooks/1/x"] {
            assert_eq!(Webhook::parse(bad).err(), Some("invalid"), "{bad}");
        }
        assert!(Webhook::from_parts("1/short").is_none());
    }

    #[test]
    fn a_token_fits_into_an_address() {
        assert!(is_bot_token(TOKEN));
        for bad in [
            "",
            "123456",
            "123456:short",
            "x:TEST-not-a-real-token-at-all",
            "123456:TEST-not-a-real/token-at-all",
            "123456:TEST-not-a-real-token?at=all",
        ] {
            assert!(!is_bot_token(bad), "{bad}");
        }
    }

    #[test]
    fn only_messages_with_a_text_are_read() {
        let answer = json!({ "ok": true, "result": [
            { "update_id": 7, "message": { "chat": { "id": 5, "type": "private", "first_name": "Anna" },
                "text": "/start x" } },
            { "update_id": 9, "message": { "chat": { "id": -6, "type": "group" }, "text": "hi" } },
            { "update_id": 8, "message": { "chat": { "id": 5, "type": "private" }, "photo": [] } },
        ]});
        let found = Services::read_updates(&answer);
        let seen: Vec<_> = found
            .messages
            .iter()
            .map(|one| (one.chat, one.private))
            .collect();
        assert_eq!(seen, [(5, true), (-6, false)]);
        assert_eq!(found.messages[0].name.as_deref(), Some("Anna"));
        assert_eq!(found.next, Some(10));
        assert_eq!(Services::read_updates(&Value::Null), Updates::default());
    }

    #[test]
    fn whose_fault_a_refusal_is() {
        use Outcome::{Gone, Refused, Sent, Unreachable};
        for (status, telegram, discord) in [
            (200, Sent, Sent),
            (204, Sent, Sent),
            (400, Refused(400), Refused(400)),
            (401, Unreachable, Gone),
            (403, Gone, Refused(403)),
            (404, Unreachable, Gone),
            (429, Unreachable, Unreachable),
            (502, Unreachable, Unreachable),
        ] {
            assert_eq!(Services::telegram_outcome(status), telegram, "{status}");
            assert_eq!(Services::discord_outcome(status), discord, "{status}");
        }
    }

    #[test]
    fn the_enhanced_code_is_read_where_it_stands() {
        assert_eq!(enhanced("5.1.1 nobody here"), Some((1, 1)));
        assert_eq!(enhanced("4.7.0 later"), Some((7, 0)));
        for none in [
            "",
            "nobody 5.1.1",
            "5.1",
            "5.1.1.1",
            "2.1.5 fine",
            "5.x.1 no",
        ] {
            assert_eq!(enhanced(none), None, "{none}");
        }
    }

    #[derive(Clone, Default)]
    struct Captured(Arc<Mutex<Vec<u8>>>);

    impl Write for Captured {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(buf);
            Ok(buf.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    /// Everything the server and its libraries say at the most talkative level.
    fn capture() -> (Captured, tracing::subscriber::DefaultGuard) {
        let captured = Captured::default();
        let writer = captured.clone();
        let subscriber = tracing_subscriber::fmt()
            .with_max_level(tracing::Level::TRACE)
            .with_writer(move || writer.clone())
            .finish();
        (captured, tracing::subscriber::set_default(subscriber))
    }

    /// The secret in the address is in no error, log line or trace, whatever goes wrong.
    #[tokio::test]
    async fn the_secrets_in_the_addresses_are_never_logged() {
        let (captured, _guard) = capture();
        let elsewhere = Arc::new(AtomicU32::new(0));
        let telegram = async |Path((_, method)): Path<(String, String)>| -> Response {
            match method.as_str() {
                "getMe" => Redirect::temporary("/elsewhere").into_response(),
                "getUpdates" => "no JSON".into_response(),
                _ => (StatusCode::FORBIDDEN, Json(json!({ "ok": false }))).into_response(),
            }
        };
        let app = Router::new()
            .route("/{bot}/{method}", post(telegram))
            .route(
                "/api/webhooks/{id}/{secret}",
                post(
                    async |Path((id, _)): Path<(String, String)>, Json(body): Json<Value>| {
                        assert_eq!(body["allowed_mentions"], json!({ "parse": [] }));
                        if id == "404" {
                            StatusCode::NOT_FOUND.into_response()
                        } else {
                            Redirect::temporary("/elsewhere").into_response()
                        }
                    },
                )
                .get(async |Path((id, _)): Path<(String, String)>| {
                    if id == "404" {
                        Json(json!({ "name": "Captain", "token": "x" })).into_response()
                    } else {
                        Redirect::temporary("/elsewhere").into_response()
                    }
                }),
            )
            .route("/elsewhere", {
                let hits = elsewhere.clone();
                any(async move || {
                    hits.fetch_add(1, Ordering::SeqCst);
                    Json(json!({ "ok": true, "name": "x", "result": { "username": "x" } }))
                })
            });
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let server = tokio::spawn(async move { axum::serve(listener, app).await });
        let services = |address: &str, https_only| Services {
            smtp: None,
            bot_token: Some(Secret::new(TOKEN.to_owned())),
            http: Services::client(https_only),
            telegram: address.to_owned(),
            discord: address.to_owned(),
        };
        let webhook = Webhook::from_parts(&format!("404/{SECRET}")).unwrap();
        let moved = Webhook::from_parts(&format!("307/{SECRET}")).unwrap();
        let wait = Duration::ZERO;

        let there = services(&address, false);
        assert_eq!(there.telegram(5, "x".to_owned()).await, Outcome::Gone);
        assert_eq!(there.bot_name().await, Err(Outcome::Unreachable));
        assert_eq!(there.updates(None, wait).await, Ok(Updates::default()));
        let sent = there.discord(webhook.clone(), "x".to_owned()).await;
        assert_eq!(sent, Outcome::Gone);
        assert_eq!(
            there.webhook_name(webhook.clone()).await,
            Ok("Captain".to_owned())
        );
        let sent = there.discord(moved.clone(), "x".to_owned()).await;
        assert_eq!(sent, Outcome::Refused(307));
        assert_eq!(there.webhook_name(moved).await, Err(Outcome::Refused(307)));
        assert_eq!(
            elsewhere.load(Ordering::SeqCst),
            0,
            "a redirect was followed"
        );
        // The count counts.
        let hit = there.http.get(format!("{address}/elsewhere")).send().await;
        assert!(hit.is_ok() && elsewhere.load(Ordering::SeqCst) == 1);
        server.abort();
        let _ = server.await;
        // Nobody there any more; an address the client of the app does not ask at all; no address.
        for (address, https_only) in [
            (address.as_str(), false),
            (&address, true),
            ("nowhere", true),
        ] {
            let gone = services(address, https_only);
            let sent = gone.telegram(5, "x".to_owned()).await;
            assert_eq!(sent, Outcome::Unreachable);
            assert!(gone.updates(None, wait).await.is_err());
            let sent = gone.discord(webhook.clone(), "x".to_owned()).await;
            assert_eq!(sent, Outcome::Unreachable);
            assert!(gone.webhook_name(webhook.clone()).await.is_err());
        }
        let log = String::from_utf8(captured.0.lock().unwrap().clone()).unwrap();
        assert!(log.contains("was not reached"), "the capture works");
        for secret in [TOKEN, SECRET, "not-a-real"] {
            assert!(!log.contains(secret), "{log}");
        }
        assert!(!format!("{:?}", there.bot_token).contains("real"));
    }

    /// A mail server that answers the commands as told; returns what it was given.
    async fn mail_server(replies: Vec<(&'static str, &'static str)>) -> (u16, Arc<Mutex<String>>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let taken = Arc::new(Mutex::new(String::new()));
        let log = taken.clone();
        tokio::spawn(async move {
            let (stream, _) = listener.accept().await.unwrap();
            let (reader, mut writer) = stream.into_split();
            let mut reader = BufReader::new(reader).lines();
            // The answer to nothing: the greeting.
            let greeting = replies.iter().find(|(command, _)| command.is_empty());
            let greeting = greeting.map_or("220 test", |(_, reply)| reply);
            let greeting = format!("{greeting}\r\n");
            writer.write_all(greeting.as_bytes()).await.unwrap();
            let mut data = false;
            while let Ok(Some(line)) = reader.next_line().await {
                log.lock().unwrap().push_str(&(line.clone() + "\n"));
                if data && line != "." {
                    continue;
                }
                data = line == "DATA";
                let reply = replies
                    .iter()
                    .find(|(command, _)| !command.is_empty() && line.starts_with(command))
                    .map_or(if data { "354 go on" } else { "250 fine" }, |(_, reply)| {
                        reply
                    });
                writer
                    .write_all(format!("{reply}\r\n").as_bytes())
                    .await
                    .unwrap();
            }
        });
        (port, taken)
    }

    fn mail() -> Mail {
        Mail {
            to: Address::parse("anna@example.org").unwrap(),
            subject: "Gefuel: test".to_owned(),
            text: "A test.\n".to_owned(),
            unsubscribe: None,
            id: "abc".to_owned(),
        }
    }

    #[tokio::test]
    async fn a_mail_goes_to_the_server_of_the_settings() {
        let (captured, _guard) = capture();
        let ask = async |replies| {
            let (port, taken) = mail_server(replies).await;
            let settings = settings("127.0.0.1", port);
            let services = Services::new(Some(&settings), None, "https://gefuel.example.org");
            let outcome = services.mail(mail()).await;
            let taken = taken.lock().unwrap().clone();
            (outcome, taken)
        };
        let (outcome, taken) = ask(vec![]).await;
        assert_eq!(outcome, Outcome::Sent);
        assert!(taken.starts_with("EHLO gefuel.example.org\nMAIL FROM:<gefuel@example.org>"));
        assert!(taken.contains("RCPT TO:<anna@example.org>"));
        assert!(taken.contains("Subject: Gefuel: test\n"));

        // The first answer that is no "yes" decides, by its step and its code.
        for (command, reply, expected) in [
            (
                "RCPT",
                "550 5.1.1 anna@example.org is nobody here",
                Outcome::Refused(550),
            ),
            ("RCPT", "550 nobody here", Outcome::Refused(550)),
            (
                "RCPT",
                "552 5.2.2 anna@example.org is full",
                Outcome::Refused(552),
            ),
            ("RCPT", "451 later, anna@example.org", Outcome::Unreachable),
            (
                "RCPT",
                "554 5.7.1 relay access denied",
                Outcome::Unreachable,
            ),
            ("RCPT", "550 5.7.1 on a block list", Outcome::Unreachable),
            (
                "RCPT",
                "550 5.1.8 the sender's domain is unknown",
                Outcome::Unreachable,
            ),
            ("", "554 no service here", Outcome::Unreachable),
            ("EHLO", "550 5.1.1 not you", Outcome::Unreachable),
            (
                "MAIL",
                "550 5.1.1 not from this address",
                Outcome::Unreachable,
            ),
            ("MAIL", "553 sender refused", Outcome::Unreachable),
            (
                "DATA",
                "554 5.1.1 no valid recipients",
                Outcome::Unreachable,
            ),
            (".", "554 looks like spam", Outcome::Unreachable),
            (".", "550 5.7.1 looks like spam", Outcome::Unreachable),
            (
                ".",
                "550 5.1.1 anna@example.org is nobody here",
                Outcome::Refused(550),
            ),
            (
                ".",
                "552 5.2.2 anna@example.org is full",
                Outcome::Refused(552),
            ),
        ] {
            let (outcome, taken) = ask(vec![(command, reply)]).await;
            assert_eq!(outcome, expected, "{command:?} {reply}");
            if command != "." {
                assert!(!taken.contains("Subject"), "{command:?} {reply}");
            }
        }
        // Nobody listens on port 1.
        let services = Services::new(Some(&settings("127.0.0.1", 1)), None, "");
        assert_eq!(services.mail(mail()).await, Outcome::Unreachable);

        let log = String::from_utf8(captured.0.lock().unwrap().clone()).unwrap();
        assert!(log.contains("a mail was not sent") && log.contains("550"));
        assert!(!log.contains("anna") && !log.contains("A test"), "{log}");
    }

    /// The password of the instance is refused: nobody's address is to blame.
    #[tokio::test]
    async fn a_refused_password_counts_against_nobody() {
        for (offers, reply) in [
            ("250 AUTH PLAIN", "535 5.7.8 wrong password"),
            ("250 AUTH PLAIN", "535 5.1.1 wrong password"),
            ("250 no sign-in here", ""),
        ] {
            let (port, taken) = mail_server(vec![("EHLO", offers), ("AUTH", reply)]).await;
            let settings = MailSettings {
                username: Some("me".to_owned()),
                password: Some(Secret::new("hush".to_owned())),
                ..settings("127.0.0.1", port)
            };
            let services = Services::new(Some(&settings), None, "https://gefuel.example.org");
            assert_eq!(services.mail(mail()).await, Outcome::Unreachable);
            assert!(!taken.lock().unwrap().contains("MAIL FROM"));
        }
    }

    /// Without TLS nothing is sent when the settings ask for it.
    #[tokio::test]
    async fn starttls_is_never_left_out() {
        let (port, taken) = mail_server(vec![]).await;
        let settings = MailSettings {
            security: Security::StartTls,
            ..settings("127.0.0.1", port)
        };
        let services = Services::new(Some(&settings), None, "https://gefuel.example.org");
        assert_eq!(services.mail(mail()).await, Outcome::Unreachable);
        assert!(!taken.lock().unwrap().contains("MAIL FROM"));
    }
}
