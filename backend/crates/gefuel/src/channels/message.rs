//! What a mail, a Telegram message and a Discord message say. The words are those of push messages
//! ([`crate::push::message`]) and so are the rules: only that something is due, unless the person wants
//! details; then vehicle, title and when. Never amounts, providers, contract numbers, licence plates or names
//! of people. All of them end with a link into the app.

use std::fmt::Write;

use sha2::{Digest, Sha256};
use uuid::Uuid;

use super::{
    ChannelKind,
    mail::{Address, Mail},
};
use crate::{
    db::push::Due,
    push::message::{Language, line, shortened, texts},
};

/// Characters for the lines about plans; Discord takes 2000 in all, and escaping can double them.
const LINES_MAX: usize = 1500;

/// One person's plans as lines: a sentence, and with details one line per plan. `clean` makes a line of
/// foreign text safe where it is shown.
fn lines(language: Language, detail: bool, dues: &[Due], clean: fn(&str) -> String) -> String {
    let (_, hint) = texts(language, false, dues);
    if !detail {
        return hint;
    }
    let named = |due: &Due| {
        let vehicle = shortened(&due.vehicle);
        clean(&format!("{vehicle}: {}", line(language, due)))
    };
    if let [due] = dues {
        return named(due);
    }
    let mut text = format!("{}:", hint.trim_end_matches('.'));
    for (index, due) in dues.iter().enumerate() {
        let next = named(due);
        if text.chars().count() + next.chars().count() > LINES_MAX {
            let left = dues.len() - index;
            let more = language.pick("weitere", "more");
            let _ = write!(text, "\n… {left} {more}");
            break;
        }
        text.push_str("\n- ");
        text.push_str(&next);
    }
    text
}

fn as_it_is(text: &str) -> String {
    text.to_owned()
}

/// Discord takes a backslash before any sign as "just this sign": no formatting, mentions or links.
fn escaped(text: &str) -> String {
    let mut out = String::new();
    for letter in text.chars() {
        if letter.is_ascii_punctuation() {
            out.push('\\');
        }
        out.push(letter);
    }
    out
}

fn inbox(public_url: &str) -> String {
    format!("{public_url}/inbox")
}

#[must_use]
pub fn telegram(language: Language, detail: bool, dues: &[Due], public_url: &str) -> String {
    let text = lines(language, detail, dues, as_it_is);
    format!("{text}\n{}", inbox(public_url))
}

#[must_use]
pub fn discord(language: Language, detail: bool, dues: &[Due], public_url: &str) -> String {
    let text = lines(language, detail, dues, escaped);
    format!("{text}\n<{}>", inbox(public_url))
}

/// Who gets the mail, and the two ways to end them.
pub struct Reader<'a> {
    pub to: Address,
    pub channel_id: Uuid,
    /// For the mail program (RFC 8058).
    pub one_click: String,
    /// For the person: a page of the app.
    pub page: String,
    pub public_url: &'a str,
}

fn mail(language: Language, reader: Reader<'_>, subject: String, text: &str, seed: &[u8]) -> Mail {
    let why = language.pick(
        "Du bekommst diese Mail, weil du in Gefuel Erinnerungen per Mail eingeschaltet hast.",
        "You get this mail because you switched on reminders by mail in Gefuel.",
    );
    let stop = language.pick("Abbestellen", "Unsubscribe");
    let mut hash = Sha256::new();
    hash.update(reader.channel_id.as_bytes());
    hash.update(seed);
    Mail {
        text: format!("{text}\n\n-- \n{why}\n{stop}: {}\n", reader.page),
        to: reader.to,
        subject,
        unsubscribe: Some(reader.one_click),
        id: Uuid::from_slice(&hash.finalize()[..16])
            .unwrap_or_default()
            .simple()
            .to_string(),
    }
}

/// The mail about these plans (at least one). A repeat after a lost answer has the same ID.
#[must_use]
pub fn reminder_mail(language: Language, detail: bool, dues: &[Due], reader: Reader<'_>) -> Mail {
    let (title, short) = texts(language, detail, dues);
    let open = language.pick("Öffnen", "Open");
    let text = format!(
        "{}\n\n{open}: {}",
        lines(language, detail, dues, as_it_is),
        inbox(reader.public_url)
    );
    let mut seed = Vec::new();
    for due in dues {
        seed.extend_from_slice(due.entry_id.as_bytes());
        seed.extend_from_slice(&due.version.to_be_bytes());
    }
    let subject = format!("{title}: {}", short.trim_end_matches('.'));
    mail(language, reader, subject, &text, &seed)
}

/// The text of the button "Test".
#[must_use]
pub fn test(language: Language) -> &'static str {
    language.pick(
        "Erinnerungen von Gefuel kommen hier an.",
        "Reminders from Gefuel arrive here.",
    )
}

#[must_use]
pub fn test_mail(language: Language, reader: Reader<'_>) -> Mail {
    let subject = language.pick("Gefuel: Testnachricht", "Gefuel: test message");
    let seed = Uuid::now_v7();
    mail(
        language,
        reader,
        subject.to_owned(),
        test(language),
        seed.as_bytes(),
    )
}

/// The mail with the code that confirms an address. Nothing in it was typed by anybody: it can go to a
/// stranger.
#[must_use]
pub fn code_mail(language: Language, to: Address, code: &str, public_url: &str) -> Mail {
    let text = match language {
        Language::German => format!(
            "Dein Code: {code}\n\nGib ihn in den Einstellungen von Gefuel ein ({public_url}). Er gilt 30 \
             Minuten.\n\nDu hast keinen Code verlangt? Dann musst du nichts tun: Ohne ihn kommen keine \
             weiteren Mails.\n"
        ),
        Language::English => format!(
            "Your code: {code}\n\nType it into the settings of Gefuel ({public_url}). It is valid for 30 \
             minutes.\n\nYou did not ask for a code? Then there is nothing to do: without it no more mails \
             come.\n"
        ),
    };
    Mail {
        to,
        subject: language
            .pick("Gefuel: Dein Code", "Gefuel: your code")
            .to_owned(),
        text,
        unsubscribe: None,
        id: Uuid::now_v7().simple().to_string(),
    }
}

/// Said to the other channels when one was added. If it was not the person, someone else is in their account.
#[must_use]
pub fn added(language: Language, kind: ChannelKind) -> String {
    let kind = match kind {
        ChannelKind::Mail => language.pick("Mail", "mail"),
        ChannelKind::Telegram => "Telegram",
        ChannelKind::Discord => "Discord",
    };
    match language {
        Language::German => format!(
            "Deine Erinnerungen von Gefuel kommen jetzt auch per {kind}. Warst du das nicht? Dann entferne es in \
             den Einstellungen und ändere dein Passwort."
        ),
        Language::English => format!(
            "Your reminders from Gefuel now also go by {kind}. Was that not you? Then remove it in the settings \
             and change your password."
        ),
    }
}

#[must_use]
pub fn added_mail(language: Language, kind: ChannelKind, reader: Reader<'_>) -> Mail {
    let subject = language.pick(
        "Gefuel: neuer Weg für Erinnerungen",
        "Gefuel: a new way for reminders",
    );
    let open = language.pick("Einstellungen", "Settings");
    let text = format!(
        "{}\n\n{open}: {}/settings",
        added(language, kind),
        reader.public_url
    );
    let seed = Uuid::now_v7();
    mail(language, reader, subject.to_owned(), &text, seed.as_bytes())
}

/// The first message in a chat or channel that was just linked. `account`: the user name, for a chat, where a
/// stranger can have followed somebody's link.
#[must_use]
pub fn linked(language: Language, account: Option<&str>, public_url: &str) -> String {
    if let Some(account) = account {
        return match language {
            Language::German => format!(
                "Dieser Chat ist jetzt mit dem Gefuel-Konto „{account}“ verbunden ({public_url}): Hier kommen dessen \
                 Erinnerungen. Das ist nicht dein Konto? Dann blockiere diesen Bot, das beendet die Verbindung."
            ),
            Language::English => format!(
                "This chat is now linked to the Gefuel account \"{account}\" ({public_url}): its reminders arrive \
                 here. Not your account? Then block this bot, that ends the link."
            ),
        };
    }
    let text = language.pick(
        "Verbunden: Hier kommen ab jetzt Erinnerungen von Gefuel. Beenden kannst du sie in den Einstellungen:",
        "Connected: reminders from Gefuel arrive here from now on. End them in the settings:",
    );
    format!("{text} {public_url}/settings")
}

#[cfg(test)]
mod tests {
    use time::macros::date;

    use super::*;

    const URL: &str = "https://gefuel.example.org";

    fn due(vehicle: &str, title: &str) -> Due {
        Due {
            entry_id: Uuid::nil(),
            version: 1,
            subject: "due".to_owned(),
            stage: 2,
            due_date: Some(date!(2028 - 03 - 31)),
            due_km: None,
            vehicle_id: Uuid::nil(),
            vehicle: vehicle.to_owned(),
            category: "inspection".to_owned(),
            title: Some(title.to_owned()),
        }
    }

    fn reader() -> Reader<'static> {
        Reader {
            to: Address::parse("a@example.org").unwrap(),
            channel_id: Uuid::nil(),
            one_click: format!("{URL}/one-click"),
            page: format!("{URL}/unsubscribe#x"),
            public_url: URL,
        }
    }

    #[test]
    fn a_hint_tells_nothing_about_the_plan() {
        use Language::{English, German};
        let dues = [due("Kombi", "Secret"), due("Kombi", "Secret")];
        for text in [
            telegram(German, false, &dues, URL),
            discord(English, false, &dues, URL),
            reminder_mail(German, false, &dues, reader()).text,
            reminder_mail(German, false, &dues, reader()).subject,
        ] {
            assert!(
                !text.contains("Secret") && !text.contains("Kombi"),
                "{text}"
            );
        }
        assert_eq!(
            telegram(German, false, &dues[..1], URL),
            format!("Ein Termin steht an.\n{URL}/inbox")
        );
        let mail = reminder_mail(English, false, &dues, reader());
        assert_eq!(mail.subject, "Gefuel: 2 things are due");
        assert!(
            mail.text
                .starts_with(&format!("2 things are due.\n\nOpen: {URL}/inbox\n"))
        );
        assert!(
            mail.text
                .ends_with(&format!("Unsubscribe: {URL}/unsubscribe#x\n"))
        );
    }

    #[test]
    fn details_have_a_line_per_plan() {
        let dues = [due("Kombi", "Prüfung"), due("Roller", "Öl")];
        assert_eq!(
            telegram(Language::German, true, &dues, URL),
            format!(
                "2 Termine stehen an:\n- Kombi: Prüfung: fällig am 31.3.2028\n- Roller: Öl: fällig am \
                 31.3.2028\n{URL}/inbox"
            )
        );
        let mail = reminder_mail(Language::German, true, &dues[..1], reader());
        assert_eq!(mail.subject, "Kombi: Prüfung: fällig am 31.3.2028");
    }

    #[test]
    fn a_title_cannot_format_mention_or_link_in_discord() {
        let dues = [due("*Kombi*", "@everyone [x](https://example.org) `#`")];
        let text = discord(Language::English, true, &dues, URL);
        let expected =
            r"\*Kombi\*\: \@everyone \[x\]\(https\:\/\/example\.org\) \`\#\`\: due on 31 Mar 2028";
        assert_eq!(text, format!("{expected}\n<{URL}/inbox>"));
    }

    #[test]
    fn the_longest_message_fits() {
        let long = "*".repeat(100);
        let dues: Vec<Due> = (0..60).map(|_| due(&long, &long)).collect();
        let text = discord(Language::German, true, &dues, URL);
        assert!(text.chars().count() < 2000);
        assert!(text.contains("weitere"));
    }

    #[test]
    fn a_repeat_has_the_same_id_and_news_another() {
        let id = |dues: &[Due]| reminder_mail(Language::German, false, dues, reader()).id;
        let newer = Due {
            version: 2,
            ..due("a", "b")
        };
        assert_eq!(id(&[due("a", "b")]), id(&[due("a", "b")]));
        assert_ne!(id(&[due("a", "b")]), id(&[newer]));
    }
}
