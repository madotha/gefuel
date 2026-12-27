//! Mail: the settings of the server that takes it, addresses, and the message as it goes over the wire.
//!
//! - An address is read strictly (the plain form everybody uses, ASCII only), so nothing in it can end a
//!   header or name a second person.
//! - Text and subject are encoded (base64) unless they are harmless ASCII: whatever a title holds, it stays
//!   text.

use std::{fmt::Write, net::IpAddr};

use base64::{Engine, engine::general_purpose::STANDARD};
use openidconnect::url::Host;
use time::{OffsetDateTime, format_description::well_known::Rfc2822};

use crate::{auth::throttle::is_internal, secret::Secret, text::has_hidden};

const ADDRESS_MAX: usize = 254;
const LOCAL_MAX: usize = 64;
/// Longest name in `MAIL_FROM`, in characters.
const NAME_MAX: usize = 60;
/// Bytes of text in one encoded word: with everything around it below the 75 characters of RFC 2047.
const WORD_BYTES: usize = 42;

/// A mail address, `local@domain`.
#[derive(Clone, PartialEq, Eq)]
pub struct Address(String);

impl Address {
    /// `None`: not an address as people have one. Quoted names, comments, IP addresses as domain and anything
    /// outside ASCII are none here (a domain with other letters has a form in ASCII).
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim_matches(' ');
        if text.len() > ADDRESS_MAX {
            return None;
        }
        let (local, domain) = text.split_once('@')?;
        let local_fits = local.len() <= LOCAL_MAX
            && local.split('.').all(|part| {
                !part.is_empty()
                    && part.bytes().all(|byte| {
                        byte.is_ascii_alphanumeric() || b"!#$%&'*+-/=?^_`{|}~".contains(&byte)
                    })
            });
        let labels: Vec<&str> = domain.split('.').collect();
        let domain_fits = labels.len() >= 2
            && labels.iter().all(|label| {
                (1..=63).contains(&label.len())
                    && !label.starts_with('-')
                    && !label.ends_with('-')
                    && label
                        .bytes()
                        .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
            })
            // An IP address is no domain.
            && labels.last()?.bytes().any(|byte| byte.is_ascii_alphabetic());
        (local_fits && domain_fits)
            .then(|| Self(format!("{local}@{}", domain.to_ascii_lowercase())))
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    #[must_use]
    pub fn domain(&self) -> &str {
        self.0.split_once('@').map_or("", |(_, domain)| domain)
    }

    /// The mailbox behind it, to count by: in one spelling, without what many providers let people add after a
    /// plus sign.
    #[must_use]
    pub fn mailbox(&self) -> String {
        let (local, domain) = self.0.split_once('@').unwrap_or_default();
        let local = local.split('+').next().unwrap_or_default();
        format!("{}@{domain}", local.to_ascii_lowercase())
    }

    /// `a…@example.org`: enough to recognise one's own.
    #[must_use]
    pub fn masked(&self) -> String {
        format!("{}…@{}", &self.0[..1], self.domain())
    }
}

/// `SMTP_SECURITY`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Security {
    /// TLS from the first byte (usually port 465).
    Tls,
    /// TLS after `STARTTLS`, never without (usually port 587).
    StartTls,
    /// Unencrypted, only to this machine or a private address.
    None,
}

/// The mail server, from `SMTP_HOST`, `SMTP_PORT`, `SMTP_SECURITY`, `SMTP_USERNAME`, `SMTP_PASSWORD` and
/// `MAIL_FROM`.
#[derive(Debug, Clone)]
pub struct MailSettings {
    pub host: String,
    pub port: u16,
    pub security: Security,
    pub username: Option<String>,
    pub password: Option<Secret<String>>,
    /// The name beside the address, when one is given.
    pub from_name: Option<String>,
    pub from: Secret<Address>,
}

/// Whether plain SMTP to this host stays on this machine or in a private network. Names are none: where they
/// lead is decided elsewhere.
fn is_near(host: &str) -> bool {
    host == "localhost" || host.parse::<IpAddr>().is_ok_and(is_internal)
}

/// `gefuel@example.org` or `Name <gefuel@example.org>`.
fn parse_from(text: &str) -> Option<(Option<String>, Address)> {
    let text = text.trim();
    let Some((name, rest)) = text.split_once('<') else {
        return Some((None, Address::parse(text)?));
    };
    let address = Address::parse(rest.strip_suffix('>')?)?;
    let name = name.trim().trim_matches('"').trim();
    if name.chars().count() > NAME_MAX || has_hidden(name) || name.contains(['"', '\\']) {
        return None;
    }
    Some(((!name.is_empty()).then(|| name.to_owned()), address))
}

impl MailSettings {
    /// The password goes to the mail server unencrypted.
    #[must_use]
    pub fn sends_password_open(&self) -> bool {
        self.security == Security::None && self.password.is_some()
    }

    /// `Ok(None)`: no mail. `Err`: a problem was reported.
    #[allow(clippy::too_many_lines)] // one flat list of settings reads best
    pub(crate) fn read(
        get: &impl Fn(&str) -> Option<String>,
        fail: &mut impl FnMut(&'static str, &str),
    ) -> Result<Option<Self>, ()> {
        let mut ok = true;
        let mut fail = |variable, message: &str| {
            fail(variable, message);
            ok = false;
        };
        let Some(host) = get("SMTP_HOST") else {
            for variable in [
                "SMTP_PORT",
                "SMTP_SECURITY",
                "SMTP_USERNAME",
                "SMTP_PASSWORD",
                "MAIL_FROM",
            ] {
                if get(variable).is_some() {
                    fail(
                        variable,
                        "is set, but mail is off: set SMTP_HOST and MAIL_FROM too",
                    );
                }
            }
            return if ok { Ok(None) } else { Err(()) };
        };
        let host = host.trim().trim_matches(['[', ']']).to_ascii_lowercase();
        if host.parse::<IpAddr>().is_err() && Host::parse(&host).is_err() {
            fail(
                "SMTP_HOST",
                "must be a host name or IP address, without port",
            );
        }
        let security = match get("SMTP_SECURITY")
            .map(|value| value.trim().to_ascii_lowercase())
            .as_deref()
        {
            None | Some("starttls") => Security::StartTls,
            Some("tls") => Security::Tls,
            Some("none") => {
                if !is_near(&host) {
                    fail(
                        "SMTP_SECURITY",
                        "none is allowed only with an SMTP_HOST of localhost or a private IP address: \
                         mails and the password would cross the network unencrypted",
                    );
                }
                Security::None
            }
            Some(_) => {
                fail("SMTP_SECURITY", "must be tls, starttls or none");
                Security::StartTls
            }
        };
        let port = match get("SMTP_PORT") {
            None => match security {
                Security::Tls => 465,
                Security::StartTls => 587,
                Security::None => 25,
            },
            Some(value) => match value.trim().parse::<u16>() {
                Ok(port) if port > 0 => port,
                _ => {
                    fail("SMTP_PORT", "must be a port, 1 to 65535");
                    0
                }
            },
        };
        let username = get("SMTP_USERNAME").map(|name| name.trim().to_owned());
        // Never echoed, and not trimmed: a space can be part of it.
        let password = get("SMTP_PASSWORD");
        if username.is_some() != password.is_some() {
            let missing = if username.is_none() {
                "SMTP_USERNAME"
            } else {
                "SMTP_PASSWORD"
            };
            fail(missing, "SMTP_USERNAME and SMTP_PASSWORD go together");
        }
        for (variable, value) in [("SMTP_USERNAME", &username), ("SMTP_PASSWORD", &password)] {
            if value
                .as_deref()
                .is_some_and(|value| value.chars().any(char::is_control))
            {
                fail(variable, "must not contain control characters");
            }
        }
        let from = match get("MAIL_FROM") {
            None => {
                fail(
                    "MAIL_FROM",
                    "required for mail: the sender, e.g. Gefuel <gefuel@example.org>",
                );
                None
            }
            Some(value) => {
                let from = parse_from(&value);
                if from.is_none() {
                    fail(
                        "MAIL_FROM",
                        "must be a mail address, or a name and an address: Gefuel <gefuel@example.org>",
                    );
                }
                from
            }
        };
        match from {
            Some((from_name, from)) if ok => Ok(Some(Self {
                host,
                port,
                security,
                username,
                password: password.map(Secret::new),
                from_name,
                from: Secret::new(from),
            })),
            _ => Err(()),
        }
    }
}

/// A mail to one person.
#[derive(Clone)]
pub struct Mail {
    pub to: Address,
    pub subject: String,
    /// Lines end with `\n`.
    pub text: String,
    /// The address a mail program calls to end the mails (RFC 8058).
    pub unsubscribe: Option<String>,
    /// Letters and digits; the same for a repeat of the same message, so programs can drop the copy.
    pub id: String,
}

/// A header's text: as it is when nothing in it can be misread, else as encoded words (RFC 2047).
fn header_text(text: &str) -> String {
    let harmless = text.len() <= 60
        && text
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b" .,:-".contains(&byte));
    if harmless {
        return text.to_owned();
    }
    encoded_words(text)
}

/// Text as encoded words (RFC 2047), folded between them.
fn encoded_words(text: &str) -> String {
    let mut words = vec![String::new()];
    for letter in text.chars() {
        // Never in the middle of a letter.
        if words.last().map_or(0, String::len) + letter.len_utf8() > WORD_BYTES {
            words.push(String::new());
        }
        if let Some(word) = words.last_mut() {
            word.push(letter);
        }
    }
    let words: Vec<String> = words
        .iter()
        .map(|word| format!("=?UTF-8?B?{}?=", STANDARD.encode(word)))
        .collect();
    words.join("\r\n ")
}

impl Mail {
    /// The whole message, headers and text, in ASCII with `\r\n`.
    #[must_use]
    pub fn compose(&self, settings: &MailSettings, now: OffsetDateTime) -> String {
        let from = settings.from.expose();
        let sender = match &settings.from_name {
            Some(name) if name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b' ') => {
                format!("{name} <{}>", from.as_str())
            }
            // Anything else can mean something in an address: encoded, whatever it is.
            Some(name) => format!("{} <{}>", encoded_words(name), from.as_str()),
            None => from.as_str().to_owned(),
        };
        let date = now.format(&Rfc2822).unwrap_or_default();
        let mut out = String::new();
        let mut line = |name: &str, value: &str| {
            let _ = write!(out, "{name}: {value}\r\n");
        };
        line("From", &sender);
        line("To", self.to.as_str());
        line("Subject", &header_text(&self.subject));
        line("Date", &date);
        line("Message-ID", &format!("<{}@{}>", self.id, from.domain()));
        // No answers from holiday notices.
        line("Auto-Submitted", "auto-generated");
        if let Some(address) = &self.unsubscribe {
            line("List-Unsubscribe", &format!("<{address}>"));
            line("List-Unsubscribe-Post", "List-Unsubscribe=One-Click");
        }
        line("MIME-Version", "1.0");
        line("Content-Type", "text/plain; charset=utf-8");
        line("Content-Transfer-Encoding", "base64");
        out.push_str("\r\n");
        let text = STANDARD.encode(self.text.replace('\n', "\r\n"));
        for start in (0..text.len()).step_by(76) {
            out.push_str(&text[start..text.len().min(start + 76)]);
            out.push_str("\r\n");
        }
        out
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::collections::HashMap;

    use time::macros::datetime;

    use super::*;

    #[test]
    fn addresses_are_read_strictly() {
        for (good, stored) in [
            ("a@example.org", "a@example.org"),
            (
                " First.Last+car@Mail.Example.ORG ",
                "First.Last+car@mail.example.org",
            ),
            (
                "o'neil@xn--bcher-kva.example",
                "o'neil@xn--bcher-kva.example",
            ),
        ] {
            assert_eq!(Address::parse(good).unwrap().as_str(), stored);
        }
        for bad in [
            "",
            "a",
            "@example.org",
            "a@",
            "a@localhost",
            "a@example..org",
            "a@-example.org",
            "a@192.0.2.1",
            "a@[192.0.2.1]",
            ".a@example.org",
            "a.@example.org",
            "a b@example.org",
            "\"a b\"@example.org",
            "a@example.org, b@example.org",
            "a@example.org\r\nBcc: b@example.org",
            "a@example.org\nBcc: b@example.org",
            "a\r\n@example.org",
            "\ta@example.org",
            "<a@example.org>",
            "a@example.org>",
            "a(b)@example.org",
            "a@b@example.org",
            "ä@example.org",
            "a@bücher.example",
            "a@example.org\0",
        ] {
            assert!(Address::parse(bad).is_none(), "{bad:?}");
        }
        assert!(Address::parse(&format!("{}@example.org", "a".repeat(65))).is_none());
        assert_eq!(
            Address::parse("anna@example.org").unwrap().masked(),
            "a…@example.org"
        );
    }

    /// The settings, or the variables with a problem.
    fn read(pairs: &[(&str, &str)]) -> Result<Option<MailSettings>, Vec<(String, String)>> {
        let map: HashMap<&str, &str> = pairs.iter().copied().collect();
        let mut problems = Vec::new();
        let get = |name: &str| map.get(name).map(|value| (*value).to_owned());
        MailSettings::read(&get, &mut |variable, message: &str| {
            problems.push((variable.to_owned(), message.to_owned()));
        })
        .map_err(|()| problems)
    }

    pub(crate) fn settings(host: &str, port: u16) -> MailSettings {
        let port = port.to_string();
        read(&[
            ("SMTP_HOST", host),
            ("SMTP_PORT", &port),
            ("SMTP_SECURITY", "none"),
            ("MAIL_FROM", "Gefuel <gefuel@example.org>"),
        ])
        .unwrap()
        .unwrap()
    }

    #[test]
    fn the_settings_of_the_server() {
        assert!(read(&[]).unwrap().is_none());
        let base = [
            ("SMTP_HOST", "mail.example.org"),
            ("MAIL_FROM", "Gefuel <gefuel@example.org>"),
        ];
        let with = |more: &[(&'static str, &'static str)]| read(&[&base[..], more].concat());
        let found = with(&[]).unwrap().unwrap();
        assert_eq!((found.port, found.security), (587, Security::StartTls));
        assert_eq!(found.from_name.as_deref(), Some("Gefuel"));
        assert_eq!(found.from.expose().as_str(), "gefuel@example.org");
        let found = with(&[("SMTP_SECURITY", "TLS")]).unwrap().unwrap();
        assert_eq!((found.port, found.security), (465, Security::Tls));
        for host in ["localhost", "127.0.0.1", "::1", "[fd00::5]", "192.168.1.20"] {
            let found = with(&[("SMTP_HOST", host), ("SMTP_SECURITY", "none")]);
            let found = found.unwrap().unwrap();
            assert_eq!(found.port, 25, "{host}");
            assert!(!found.sends_password_open());
        }
        let password = [("SMTP_USERNAME", "me"), ("SMTP_PASSWORD", "hush")];
        let open = [("SMTP_HOST", "localhost"), ("SMTP_SECURITY", "none")];
        let found = with(&[&password[..], &open].concat()).unwrap().unwrap();
        assert!(found.sends_password_open());
        assert!(!with(&password).unwrap().unwrap().sends_password_open());

        let wrong = |more: &[(&'static str, &'static str)]| {
            let problems = with(more).unwrap_err();
            let names: Vec<String> = problems.iter().map(|(name, _)| name.clone()).collect();
            names.join(" ")
        };
        for host in ["mail.example.org", "mail", "203.0.113.5"] {
            let more = [("SMTP_HOST", host), ("SMTP_SECURITY", "none")];
            assert_eq!(wrong(&more), "SMTP_SECURITY", "{host}");
        }
        assert_eq!(wrong(&[("SMTP_HOST", "smtp://a b")]), "SMTP_HOST");
        assert_eq!(wrong(&[("SMTP_HOST", "mail.example.org:25")]), "SMTP_HOST");
        assert_eq!(wrong(&[("SMTP_SECURITY", "ssl")]), "SMTP_SECURITY");
        assert_eq!(wrong(&[("SMTP_PORT", "0")]), "SMTP_PORT");
        assert_eq!(wrong(&[("SMTP_USERNAME", "me")]), "SMTP_PASSWORD");
        assert_eq!(wrong(&[("SMTP_PASSWORD", "hush")]), "SMTP_USERNAME");
        assert_eq!(wrong(&[("MAIL_FROM", "")]), "MAIL_FROM");
        for from in [
            "Gefuel",
            "Gefuel <gefuel>",
            "A <a@example.org> b",
            "A\nB <a@example.org>",
            "a@example.org, b@example.org",
        ] {
            assert_eq!(wrong(&[("MAIL_FROM", from)]), "MAIL_FROM", "{from}");
        }
        // Something is set, but not what it needs.
        let problems = read(&[("MAIL_FROM", "a@example.org"), ("SMTP_PASSWORD", "hush")]);
        assert_eq!(problems.unwrap_err().len(), 2);
    }

    #[test]
    fn the_password_is_never_shown() {
        let found = read(&[
            ("SMTP_HOST", "mail.example.org"),
            ("MAIL_FROM", "gefuel@example.org"),
            ("SMTP_USERNAME", "me"),
            ("SMTP_PASSWORD", "hush hush"),
        ])
        .unwrap()
        .unwrap();
        assert!(!format!("{found:?}").contains("hush"));
        let problems = read(&[
            ("SMTP_HOST", "mail.example.org"),
            ("MAIL_FROM", "gefuel@example.org"),
            ("SMTP_PASSWORD", "hush\u{7}hush"),
        ]);
        assert!(!format!("{:?}", problems.unwrap_err()).contains("hush"));
    }

    #[test]
    fn nothing_in_a_title_becomes_a_header() {
        let mail = Mail {
            to: Address::parse("a@example.org").unwrap(),
            subject: "Kombi\r\nBcc: b@example.org\r\n\r\nPrüfung".to_owned(),
            text: "Prüfung\n.\nEnde\n".to_owned(),
            unsubscribe: Some(
                "https://gefuel.example.org/api/v1/channels/unsubscribe/x".to_owned(),
            ),
            id: "abc".to_owned(),
        };
        let now = datetime!(2028-03-10 10:00 UTC);
        let text = mail.compose(&settings("127.0.0.1", 25), now);
        assert!(text.is_ascii());
        let (head, body) = text.split_once("\r\n\r\n").unwrap();
        // Continued lines belong to the header before them.
        let head = head.replace("\r\n ", " ");
        let names: Vec<&str> = head
            .split("\r\n")
            .map(|line| line.split_once(": ").unwrap().0)
            .collect();
        assert_eq!(
            names,
            [
                "From",
                "To",
                "Subject",
                "Date",
                "Message-ID",
                "Auto-Submitted",
                "List-Unsubscribe",
                "List-Unsubscribe-Post",
                "MIME-Version",
                "Content-Type",
                "Content-Transfer-Encoding"
            ]
        );
        assert!(head.contains("From: Gefuel <gefuel@example.org>\r\n"));
        assert!(head.contains("Date: Fri, 10 Mar 2028 10:00:00 +0000\r\n"));
        assert!(head.contains("Message-ID: <abc@example.org>\r\n"));
        assert!(!text.replace("\r\n", "").contains(['\r', '\n']));
        let body = STANDARD.decode(body.replace("\r\n", "")).unwrap();
        assert_eq!(String::from_utf8(body).unwrap(), "Prüfung\r\n.\r\nEnde\r\n");
    }

    /// Outside encoded words a comma ends an address, a colon starts a group, and a dot is not allowed.
    #[test]
    fn a_name_with_signs_leaves_the_sender_one_address() {
        let from = |name: &str| {
            let settings = MailSettings {
                from_name: Some(name.to_owned()),
                ..settings("127.0.0.1", 25)
            };
            let mail = Mail {
                to: Address::parse("a@example.org").unwrap(),
                subject: String::new(),
                text: String::new(),
                unsubscribe: None,
                id: "abc".to_owned(),
            };
            let text = mail.compose(&settings, datetime!(2028-03-10 10:00 UTC));
            text.split("\r\n").next().unwrap().to_owned()
        };
        assert_eq!(
            from("My Gefuel 2"),
            "From: My Gefuel 2 <gefuel@example.org>"
        );
        for name in ["Anna, Ben", "Cars: ours", "J. Doe", "a-b", "Grüße"] {
            let line = from(name);
            let word = line.strip_prefix("From: =?UTF-8?B?").unwrap();
            let word = word.strip_suffix("?= <gefuel@example.org>").unwrap();
            assert_eq!(STANDARD.decode(word).unwrap(), name.as_bytes());
        }
        let read = |text| parse_from(text).unwrap().0.unwrap();
        assert_eq!(read("\"Anna, Ben\" <a@example.org>"), "Anna, Ben");
        assert_eq!(read("J. Doe <a@example.org>"), "J. Doe");
    }

    #[test]
    fn codes_are_counted_by_mailbox() {
        let mailbox = |text| Address::parse(text).unwrap().mailbox();
        assert_eq!(mailbox("Anna+x@Example.org"), "anna@example.org");
        assert_eq!(mailbox("anna@example.org"), "anna@example.org");
        assert_ne!(mailbox("anna@example.com"), "anna@example.org");
    }

    #[test]
    fn a_long_subject_is_folded_between_letters() {
        assert_eq!(
            header_text("Gefuel: Something is due."),
            "Gefuel: Something is due."
        );
        let long = "ü€𝄞".repeat(30);
        let words = header_text(&long);
        let mut read = String::new();
        for word in words.split("\r\n ") {
            assert!(word.len() <= 75, "{}", word.len());
            let inner = word.strip_prefix("=?UTF-8?B?").unwrap();
            let inner = STANDARD.decode(inner.strip_suffix("?=").unwrap()).unwrap();
            read.push_str(std::str::from_utf8(&inner).unwrap());
        }
        assert_eq!(read, long);
        // What looks like an encoded word is one more text.
        assert!(header_text("=?UTF-8?B?eA==?=").starts_with("=?UTF-8?B?PT9V"));
    }
}
