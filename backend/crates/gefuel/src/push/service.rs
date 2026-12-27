//! The push services of the browsers: which addresses count, and the request to them.
//!
//! The address of a subscription comes from the browser, so from a user. The server only calls the services
//! the browsers really use, over `https`, on the standard port, and never follows a redirect: nobody can
//! make it ask an address inside its own network.

use std::{pin::Pin, time::Duration};

use openidconnect::{reqwest, url::Url};

/// Longest address of a subscription, in bytes.
pub const ENDPOINT_MAX: usize = 1024;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
const TIMEOUT: Duration = Duration::from_secs(10);
/// How long a push service keeps a message for a device that is switched off.
const KEEP_SECONDS: &str = "172800";

/// Apple; Google (Chrome and most others); Mozilla; Microsoft, with a name per region.
const HOSTS: [&str; 3] = [
    "web.push.apple.com",
    "fcm.googleapis.com",
    "updates.push.services.mozilla.com",
];
const HOST_SUFFIXES: [&str; 2] = [".notify.windows.com", ".push.apple.com"];

/// The checked address of a subscription.
#[derive(Clone)]
pub struct Endpoint(Url);

impl Endpoint {
    /// # Errors
    ///
    /// `invalid`: no such address; `unsupported`: not one of the known push services.
    pub fn parse(text: &str) -> Result<Self, &'static str> {
        if text.len() > ENDPOINT_MAX {
            return Err("invalid");
        }
        let url = Url::parse(text).map_err(|_| "invalid")?;
        if url.scheme() != "https"
            || url.port().is_some()
            || !url.username().is_empty()
            || url.password().is_some()
            || url.fragment().is_some()
        {
            return Err("invalid");
        }
        let host = url.host_str().ok_or("invalid")?;
        let known = HOSTS.contains(&host)
            || HOST_SUFFIXES.iter().any(|suffix| {
                host.strip_suffix(suffix)
                    .is_some_and(|name| !name.is_empty())
            });
        if known {
            Ok(Self(url))
        } else {
            Err("unsupported")
        }
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        self.0.as_str()
    }

    /// Whom the signature is for.
    #[must_use]
    pub fn origin(&self) -> String {
        self.0.origin().ascii_serialization()
    }

    /// For the log: one of the known services, nothing of the person.
    #[must_use]
    pub fn host(&self) -> &str {
        self.0.host_str().unwrap_or_default()
    }
}

/// What became of a message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// The push service took it. Whether the device shows it, nobody tells.
    Sent,
    /// The subscription does not exist any more.
    Gone,
    /// The push service does not want it, with this status.
    Refused(u16),
    /// No connection, or the push service is busy: later.
    Unreachable,
}

impl Outcome {
    fn of(status: u16) -> Self {
        match status {
            200..=299 => Self::Sent,
            404 | 410 => Self::Gone,
            408 | 429 | 500..=599 => Self::Unreachable,
            other => Self::Refused(other),
        }
    }
}

/// An encrypted message, ready to go.
pub struct Request {
    pub endpoint: Endpoint,
    pub authorization: String,
    pub body: Vec<u8>,
}

pub type Sending<'a> = Pin<Box<dyn Future<Output = Outcome> + Send + 'a>>;

/// The way to the push services ([`Https`]), or a stand-in in tests.
pub trait Transport: Send + Sync {
    fn send(&self, request: Request) -> Sending<'_>;
}

pub struct Https(reqwest::Client);

impl Https {
    #[must_use]
    pub fn new() -> Self {
        Self::with(true)
    }

    /// `https_only` is false only for the server of the tests below.
    fn with(https_only: bool) -> Self {
        Self(
            reqwest::Client::builder()
                .https_only(https_only)
                .redirect(reqwest::redirect::Policy::none())
                .connect_timeout(CONNECT_TIMEOUT)
                .timeout(TIMEOUT)
                .build()
                .expect("the HTTP client builds"),
        )
    }
}

impl Default for Https {
    fn default() -> Self {
        Self::new()
    }
}

impl Transport for Https {
    fn send(&self, request: Request) -> Sending<'_> {
        Box::pin(async move {
            let answer = self
                .0
                .post(request.endpoint.0)
                .header("authorization", request.authorization)
                .header("content-encoding", "aes128gcm")
                .header("content-type", "application/octet-stream")
                .header("ttl", KEEP_SECONDS)
                .header("urgency", "normal")
                .body(request.body)
                .send()
                .await;
            // The body of the answer is not read.
            answer.map_or(Outcome::Unreachable, |answer| {
                Outcome::of(answer.status().as_u16())
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use axum::{Router, http::HeaderMap, response::Redirect, routing::post};

    use super::*;

    #[test]
    fn only_the_push_services_of_browsers() {
        for good in [
            "https://web.push.apple.com/QGuQyavXutnMH",
            "https://fcm.googleapis.com/fcm/send/abc:def",
            "https://fcm.googleapis.com:443/wp/abc",
            "https://updates.push.services.mozilla.com/wpush/v2/gAAA",
            "https://wns2-par02p.notify.windows.com/w/?token=BQYAAA",
        ] {
            assert!(Endpoint::parse(good).is_ok(), "{good}");
        }
        for (bad, code) in [
            ("", "invalid"),
            ("fcm.googleapis.com/x", "invalid"),
            ("http://fcm.googleapis.com/x", "invalid"),
            ("https://fcm.googleapis.com:8443/x", "invalid"),
            ("https://user@fcm.googleapis.com/x", "invalid"),
            ("https://fcm.googleapis.com@192.0.2.1/x", "invalid"),
            ("https://192.0.2.1/x", "unsupported"),
            ("https://localhost/x", "unsupported"),
            ("https://[::1]/x", "unsupported"),
            ("https://fcm.googleapis.com.example.org/x", "unsupported"),
            ("https://evilnotify.windows.com/x", "unsupported"),
            ("https://.notify.windows.com/x", "unsupported"),
            ("https://notify.windows.com/x", "unsupported"),
            ("https://fcm.googleapis.com\\@example.org/x", "ok"),
        ] {
            let found = Endpoint::parse(bad);
            if code == "ok" {
                // Read as a path at the known host: harmless.
                assert_eq!(found.ok().unwrap().host(), "fcm.googleapis.com");
            } else {
                assert_eq!(found.err(), Some(code), "{bad}");
            }
        }
        let long = format!("https://fcm.googleapis.com/{}", "a".repeat(ENDPOINT_MAX));
        assert_eq!(Endpoint::parse(&long).err(), Some("invalid"));
    }

    #[tokio::test]
    async fn a_redirect_is_not_followed_and_the_answer_decides() {
        let app = Router::new()
            .route("/inside", post(async || "reached"))
            .route("/redirect", post(async || Redirect::temporary("/inside")))
            .route(
                "/message",
                post(async |headers: HeaderMap| {
                    assert_eq!(headers["content-encoding"], "aes128gcm");
                    assert_eq!(headers["ttl"], KEEP_SECONDS);
                    assert_eq!(headers["authorization"], "vapid");
                    axum::http::StatusCode::CREATED
                }),
            );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let server = tokio::spawn(async move { axum::serve(listener, app).await });
        let ask = async |https_only: bool, path: &str| {
            let endpoint = Endpoint(Url::parse(&format!("http://{address}{path}")).unwrap());
            let request = Request {
                endpoint,
                authorization: "vapid".to_owned(),
                body: vec![1],
            };
            Https::with(https_only).send(request).await
        };
        assert_eq!(ask(false, "/message").await, Outcome::Sent);
        assert_eq!(ask(false, "/redirect").await, Outcome::Refused(307));
        assert_eq!(ask(false, "/nothing").await, Outcome::Gone);
        // The client of the app does not speak http at all.
        assert_eq!(ask(true, "/message").await, Outcome::Unreachable);
        server.abort();
        assert_eq!(Outcome::of(429), Outcome::Unreachable);
        assert_eq!(Outcome::of(503), Outcome::Unreachable);
        assert_eq!(Outcome::of(410), Outcome::Gone);
        assert_eq!(Outcome::of(403), Outcome::Refused(403));
    }
}
