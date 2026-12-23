//! The euro reference rates of the European Central Bank: fetching and reading its
//! files.
//!
//! - Only the three fixed `https://` addresses below, no redirects, a time limit and
//!   a size limit. The request says nothing about the instance or its users.
//! - Reading is strict: a file with anything unexpected in it gives no rates at all.
//!   Rates are exact decimals.

use std::{collections::BTreeSet, pin::Pin, time::Duration};

use gefuel_calc::{EurRate, fx::EUR};
use openidconnect::reqwest;
use quick_xml::{
    Reader,
    events::{BytesStart, Event},
};
use rust_decimal::Decimal;
use time::{Date, Month};

/// The day of the first reference rates.
pub const FIRST_DAY: Date = match Date::from_calendar_date(1999, Month::January, 4) {
    Ok(date) => date,
    Err(_) => panic!("a valid date"),
};

const DIRECTORY: &str = "https://www.ecb.europa.eu/stats/eurofxref/";
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

/// The files the ECB publishes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum File {
    /// The newest day.
    Daily,
    /// The last 90 days.
    NinetyDays,
    /// Every day since 1999 (several megabytes).
    History,
}

impl File {
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Daily => "eurofxref-daily.xml",
            Self::NinetyDays => "eurofxref-hist-90d.xml",
            Self::History => "eurofxref-hist.xml",
        }
    }

    /// The largest answer that is read, several times what the file has today.
    fn max_bytes(self) -> usize {
        match self {
            Self::Daily => 64 << 10,
            Self::NinetyDays => 2 << 20,
            Self::History => 32 << 20,
        }
    }

    /// For the whole answer.
    fn timeout(self) -> Duration {
        Duration::from_secs(match self {
            Self::Daily | Self::NinetyDays => 30,
            Self::History => 120,
        })
    }
}

/// Why there is no file. No message holds what the answer said.
#[derive(Debug, thiserror::Error)]
pub enum FetchError {
    #[error("the answer has status {0}")]
    Status(u16),
    #[error("the answer is too large")]
    TooLarge,
    #[error("no answer: {0}")]
    Request(&'static str),
}

impl From<reqwest::Error> for FetchError {
    fn from(error: reqwest::Error) -> Self {
        Self::Request(if error.is_timeout() {
            "timed out"
        } else if error.is_connect() {
            "cannot connect"
        } else {
            "the connection broke"
        })
    }
}

pub type Fetched<'a> = Pin<Box<dyn Future<Output = Result<Vec<u8>, FetchError>> + Send + 'a>>;

/// Where the files come from: the ECB ([`Ecb`]), or saved files in tests.
pub trait Source: Send + Sync {
    fn fetch(&self, file: File) -> Fetched<'_>;
}

/// The ECB's own server.
pub struct Ecb {
    client: reqwest::Client,
    directory: String,
}

impl Ecb {
    #[must_use]
    pub fn new() -> Self {
        Self::at(DIRECTORY, true)
    }

    /// `https_only` is false only for the server of the tests below.
    fn at(directory: &str, https_only: bool) -> Self {
        Self {
            client: reqwest::Client::builder()
                .https_only(https_only)
                .redirect(reqwest::redirect::Policy::none())
                .connect_timeout(CONNECT_TIMEOUT)
                .build()
                .expect("the HTTP client builds"),
            directory: directory.to_owned(),
        }
    }

    async fn get(&self, file: File) -> Result<Vec<u8>, FetchError> {
        let mut response = self
            .client
            .get(format!("{}{}", self.directory, file.name()))
            .timeout(file.timeout())
            .send()
            .await?;
        if response.status() != reqwest::StatusCode::OK {
            return Err(FetchError::Status(response.status().as_u16()));
        }
        let mut body = Vec::new();
        while let Some(chunk) = response.chunk().await? {
            if body.len() + chunk.len() > file.max_bytes() {
                return Err(FetchError::TooLarge);
            }
            body.extend_from_slice(&chunk);
        }
        Ok(body)
    }
}

impl Default for Ecb {
    fn default() -> Self {
        Self::new()
    }
}

impl Source for Ecb {
    fn fetch(&self, file: File) -> Fetched<'_> {
        Box::pin(self.get(file))
    }
}

/// Why a file was not taken: what is wrong and about where, never its text.
#[derive(Debug, PartialEq, Eq, thiserror::Error)]
#[error("not a file of ECB rates: {problem} (byte {position})")]
pub struct ParseError {
    pub problem: &'static str,
    pub position: u64,
}

/// The elements of a file, from the outside in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Element {
    Envelope,
    /// Subject and sender: not read.
    Heading,
    Sender,
    /// `<Cube>`: all days.
    Days,
    /// `<Cube time="...">`: one day.
    Day,
    /// `<Cube currency="..." rate="..."/>`
    Rate,
}

const NAMESPACE: &str = "http://www.ecb.int/vocabulary/2002-08-01/eurofxref";

/// The attributes of an element, which must be exactly these.
fn attributes<const N: usize>(
    element: &BytesStart,
    names: [&str; N],
) -> Result<[String; N], &'static str> {
    let mut values: [Option<String>; N] = [const { None }; N];
    for attribute in element.attributes() {
        let attribute = attribute.map_err(|_| "a malformed attribute")?;
        let index = names
            .iter()
            .position(|name| *name == attribute.key.as_ref())
            .ok_or("an unknown attribute")?;
        values[index] = Some(attribute.value.into_owned());
    }
    if values.iter().any(Option::is_none) {
        return Err("a missing attribute");
    }
    Ok(values.map(Option::unwrap_or_default))
}

fn parse_date(text: &str) -> Option<Date> {
    let digits = |range: std::ops::Range<usize>| -> Option<u16> {
        let part = text.get(range)?;
        part.bytes().all(|b| b.is_ascii_digit()).then_some(())?;
        part.parse().ok()
    };
    let bytes = text.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return None;
    }
    let month = Month::try_from(u8::try_from(digits(5..7)?).ok()?).ok()?;
    Date::from_calendar_date(
        digits(0..4)?.into(),
        month,
        u8::try_from(digits(8..10)?).ok()?,
    )
    .ok()
}

/// A plain positive decimal that fits the column `NUMERIC(18,8)`.
fn parse_rate(text: &str) -> Option<Decimal> {
    let (whole, fraction) = text.split_once('.').unwrap_or((text, "0"));
    let digits = |part: &str, most: usize| {
        (1..=most).contains(&part.len()) && part.bytes().all(|b| b.is_ascii_digit())
    };
    if !digits(whole, 10) || !digits(fraction, 8) {
        return None;
    }
    Decimal::from_str_exact(text)
        .ok()
        .filter(|rate| *rate > Decimal::ZERO)
}

fn parse_currency(text: &str) -> Option<String> {
    let is_code = text.len() == 3 && text.bytes().all(|b| b.is_ascii_uppercase());
    (is_code && text != EUR).then(|| text.to_owned())
}

/// What has been read so far.
struct Reading {
    file: File,
    today: Date,
    open: Vec<Element>,
    /// The envelope and the list of days may come only once.
    begun: bool,
    listed: bool,
    day: Option<Date>,
    /// The currencies of `day`.
    currencies: BTreeSet<String>,
    days: BTreeSet<Date>,
    rates: Vec<EurRate>,
}

impl Reading {
    /// Opens an element, if it belongs where it stands.
    fn open(&mut self, element: &BytesStart) -> Result<(), &'static str> {
        let name = element.name();
        let next = match (self.open.last(), name.as_ref()) {
            (None, "gesmes:Envelope") if !self.begun => {
                let [_, namespace] = attributes(element, ["xmlns:gesmes", "xmlns"])?;
                if namespace != NAMESPACE {
                    return Err("another format");
                }
                self.begun = true;
                Element::Envelope
            }
            (Some(Element::Envelope), "gesmes:subject")
            | (Some(Element::Sender), "gesmes:name") => Element::Heading,
            (Some(Element::Envelope), "gesmes:Sender") => Element::Sender,
            (Some(Element::Envelope), "Cube") if !self.listed => {
                let [] = attributes(element, [])?;
                self.listed = true;
                Element::Days
            }
            (Some(Element::Days), "Cube") => {
                let [time] = attributes(element, ["time"])?;
                self.open_day(parse_date(&time).ok_or("a date that is none")?)?;
                Element::Day
            }
            (Some(Element::Day), "Cube") => {
                let [currency, rate] = attributes(element, ["currency", "rate"])?;
                self.add(
                    parse_currency(&currency).ok_or("a currency that is none")?,
                    parse_rate(&rate).ok_or("a rate that is none")?,
                )?;
                Element::Rate
            }
            _ => return Err("an unexpected element"),
        };
        self.open.push(next);
        Ok(())
    }

    fn open_day(&mut self, day: Date) -> Result<(), &'static str> {
        // A day ahead: the clock of this machine may be a little behind.
        if day < FIRST_DAY || day > self.today.next_day().unwrap_or(self.today) {
            return Err("a date out of range");
        }
        if !self.days.insert(day) {
            return Err("a date that comes twice");
        }
        if self.file == File::Daily && self.days.len() > 1 {
            return Err("more than one day in the daily file");
        }
        self.day = Some(day);
        self.currencies.clear();
        Ok(())
    }

    fn add(&mut self, currency: String, eur_rate: Decimal) -> Result<(), &'static str> {
        let rate_date = self.day.ok_or("a rate without a date")?;
        if !self.currencies.insert(currency.clone()) {
            return Err("a currency that comes twice");
        }
        self.rates.push(EurRate {
            rate_date,
            currency,
            eur_rate,
        });
        Ok(())
    }

    fn close(&mut self) -> Result<(), &'static str> {
        if self.open.pop() == Some(Element::Day) && self.currencies.is_empty() {
            return Err("a day without rates");
        }
        Ok(())
    }

    fn read(&mut self, event: &Event) -> Result<(), &'static str> {
        match event {
            Event::Start(element) => self.open(element),
            Event::Empty(element) => {
                self.open(element)?;
                self.close()
            }
            // The reader checks that the name is the one that was opened.
            Event::End(_) => self.close(),
            Event::Text(text) => {
                let blank = text.bytes().all(|b| b.is_ascii_whitespace());
                if blank || self.open.last() == Some(&Element::Heading) {
                    Ok(())
                } else {
                    Err("text between the elements")
                }
            }
            Event::Decl(_) | Event::Comment(_) => Ok(()),
            // No DTD, entities, CDATA or processing instructions.
            _ => Err("something that does not belong in it"),
        }
    }
}

/// The rates in a file: all of them, or none when anything in it is not as expected.
/// `today` (UTC) is the newest day that can be right.
pub fn parse(xml: &[u8], file: File, today: Date) -> Result<Vec<EurRate>, ParseError> {
    let xml = std::str::from_utf8(xml).map_err(|_| ParseError {
        problem: "not UTF-8",
        position: 0,
    })?;
    let mut reader = Reader::from_str(xml);
    let mut state = Reading {
        file,
        today,
        open: Vec::new(),
        begun: false,
        listed: false,
        day: None,
        currencies: BTreeSet::new(),
        days: BTreeSet::new(),
        rates: Vec::new(),
    };
    loop {
        let event = reader.read_event();
        let position = reader.buffer_position();
        let problem = |problem| ParseError { problem, position };
        match event.map_err(|_| problem("malformed XML"))? {
            // A file that was cut off also ends here.
            Event::Eof if state.open.is_empty() && !state.rates.is_empty() => {
                return Ok(state.rates);
            }
            Event::Eof => return Err(problem("it ends too early")),
            event => state.read(&event).map_err(problem)?,
        }
    }
}

#[cfg(test)]
mod tests {
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::TcpListener,
    };

    use super::*;

    const DAILY: &str = include_str!("../tests/ecb/daily.xml");
    const NINETY_DAYS: &str = include_str!("../tests/ecb/hist-90d.xml");

    fn day(text: &str) -> Date {
        parse_date(text).unwrap()
    }

    fn today() -> Date {
        day("2026-03-16")
    }

    fn daily(xml: &str) -> Result<Vec<EurRate>, ParseError> {
        parse(xml.as_bytes(), File::Daily, today())
    }

    #[test]
    fn files_are_read_exactly() {
        let rates = daily(DAILY).unwrap();
        assert_eq!(rates.len(), 5);
        assert!(rates.iter().all(|r| r.rate_date == day("2026-03-13")));
        let chf = rates.iter().find(|r| r.currency == "CHF").unwrap();
        assert_eq!(chf.eur_rate.to_string(), "0.9412");

        let rates = parse(NINETY_DAYS.as_bytes(), File::NinetyDays, today()).unwrap();
        let days: BTreeSet<Date> = rates.iter().map(|r| r.rate_date).collect();
        assert_eq!(days.len(), 6);
        // More than one day is not a daily file.
        assert!(parse(NINETY_DAYS.as_bytes(), File::Daily, today()).is_err());
    }

    /// One wrong thing anywhere, and nothing of the file is taken.
    #[test]
    fn a_file_with_anything_unexpected_gives_no_rates() {
        assert!(daily(DAILY).is_ok());
        let chf = "currency='CHF' rate='0.9412'";
        for (from, to) in [
            (chf, "currency='CHF' rate='0,9412'"),
            (chf, "currency='CHF' rate='N/A'"),
            (chf, "currency='CHF' rate=''"),
            (chf, "currency='CHF' rate='0'"),
            (chf, "currency='CHF' rate='0.0000'"),
            (chf, "currency='CHF' rate='-0.9412'"),
            (chf, "currency='CHF' rate='9.4e-1'"),
            (chf, "currency='CHF' rate=' 0.9412'"),
            (chf, "currency='CHF' rate='.9412'"),
            (chf, "currency='CHF' rate='0.'"),
            (chf, "currency='CHF' rate='0.123456789'"),
            (chf, "currency='CHF' rate='12345678901'"),
            (chf, "currency='CHF' rate='&#48;.9412'"),
            (chf, "currency='CHF' rate='0.9412' multiplier='100'"),
            (chf, "currency='CHF' currency='CHF' rate='0.9412'"),
            (chf, "currency='CHF'"),
            (chf, "rate='0.9412'"),
            (chf, "currency='chf' rate='0.9412'"),
            (chf, "currency='CHFX' rate='0.9412'"),
            (chf, "currency='EUR' rate='1'"),
            (chf, "currency='USD' rate='0.9412'"),
            (chf, "currency=CHF rate=0.9412"),
            ("2026-03-13", "2026-02-30"),
            ("2026-03-13", "13.03.2026"),
            ("2026-03-13", "2026-3-13"),
            ("2026-03-13", "2026-03-18"),
            ("2026-03-13", "1999-01-03"),
            ("<Cube time='2026-03-13'>", "<Cube>"),
            ("eurofxref\">", "something-else\">"),
            ("</gesmes:Envelope>", ""),
            ("</Cube>\n\t</Cube>\n</gesmes:Envelope>\n", ""),
            ("</Cube>\n\t</Cube>", "</Cube>"),
            ("</gesmes:Envelope>", "</gesmes:Envelope><Cube/>"),
            ("<gesmes:Sender>", "<script>1</script><gesmes:Sender>"),
            ("<Cube time=", "2.0<Cube time="),
            (
                "<gesmes:Envelope",
                "<!DOCTYPE x [<!ENTITY r \"1\">]><gesmes:Envelope",
            ),
        ] {
            let broken = DAILY.replacen(from, to, 1);
            assert_ne!(broken, DAILY, "nothing replaced: {from}");
            assert!(daily(&broken).is_err(), "taken: {from} -> {to}");
        }
        for other in ["", " ", "<html><body>Sorry</body></html>", "\u{0}", "{}"] {
            assert!(daily(other).is_err(), "taken: {other:?}");
        }
        // A day without rates, and the same day twice.
        let start = DAILY.find("<Cube currency").unwrap();
        let end = DAILY.rfind("<Cube currency").unwrap();
        let end = end + DAILY[end..].find("/>").unwrap() + 2;
        let empty = format!("{}{}", &DAILY[..start], &DAILY[end..]);
        assert_eq!(daily(&empty).unwrap_err().problem, "a day without rates");
        let twice = NINETY_DAYS.replace("2026-03-12", "2026-03-13");
        assert!(parse(twice.as_bytes(), File::NinetyDays, today()).is_err());
        // Cut off anywhere, there is never a part of it.
        let end = DAILY.rfind("</gesmes:Envelope>").unwrap() + "</gesmes:Envelope>".len();
        for length in 0..end {
            assert!(daily(&DAILY[..length]).is_err(), "taken: {length} bytes");
        }
    }

    /// Answers one request with `answer`; returns the address and what was asked.
    async fn server(answer: Vec<u8>) -> (String, tokio::task::JoinHandle<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = format!("http://{}/", listener.local_addr().unwrap());
        let asked = tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.unwrap();
            let mut request = vec![0; 4096];
            let length = stream.read(&mut request).await.unwrap();
            // The client may hang up before the end.
            let _ = stream.write_all(&answer).await;
            let _ = stream.shutdown().await;
            String::from_utf8_lossy(&request[..length]).into_owned()
        });
        (address, asked)
    }

    #[tokio::test]
    async fn the_request_says_nothing_about_the_instance() {
        let (address, asked) =
            server(b"HTTP/1.1 200 OK\r\ncontent-length: 2\r\n\r\nok".to_vec()).await;
        let body = Ecb::at(&address, false).fetch(File::Daily).await.unwrap();
        assert_eq!(body, b"ok");
        let asked = asked.await.unwrap().to_lowercase();
        let mut lines = asked.lines();
        assert_eq!(lines.next(), Some("get /eurofxref-daily.xml http/1.1"));
        let names: BTreeSet<&str> = lines
            .filter_map(|line| line.split_once(':'))
            .map(|(name, _)| name)
            .collect();
        assert_eq!(names, BTreeSet::from(["accept", "host"]));
    }

    #[tokio::test]
    async fn redirects_errors_and_large_answers_are_refused() {
        let (elsewhere, asked_elsewhere) = server(b"HTTP/1.1 200 OK\r\n\r\nother".to_vec()).await;
        let moved =
            format!("HTTP/1.1 302 Found\r\nlocation: {elsewhere}\r\ncontent-length: 0\r\n\r\n");
        let (address, _asked) = server(moved.into_bytes()).await;
        let refused = Ecb::at(&address, false).fetch(File::Daily).await;
        assert!(matches!(refused, Err(FetchError::Status(302))));
        assert!(!asked_elsewhere.is_finished(), "the redirect was followed");
        asked_elsewhere.abort();

        let (address, _asked) =
            server(b"HTTP/1.1 503 Busy\r\ncontent-length: 0\r\n\r\n".to_vec()).await;
        let refused = Ecb::at(&address, false).fetch(File::Daily).await;
        assert!(matches!(refused, Err(FetchError::Status(503))));

        // Without a length, so only counting stops it.
        let mut large = b"HTTP/1.1 200 OK\r\nconnection: close\r\n\r\n".to_vec();
        large.resize(large.len() + File::Daily.max_bytes() + 1, b' ');
        let (address, _asked) = server(large).await;
        let refused = Ecb::at(&address, false).fetch(File::Daily).await;
        assert!(matches!(refused, Err(FetchError::TooLarge)));

        // The real client speaks https only, and only to the ECB.
        let (address, _asked) = server(Vec::new()).await;
        assert!(Ecb::at(&address, true).fetch(File::Daily).await.is_err());
        assert_eq!(Ecb::new().directory, DIRECTORY);
        assert!(DIRECTORY.starts_with("https://www.ecb.europa.eu/"));
    }
}
