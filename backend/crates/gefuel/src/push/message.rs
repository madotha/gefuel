//! What a push message says, in the two languages of the app. It lies open on a lock screen: without a
//! choice of the person only that something is due. With details: the vehicle's name, the plan's title and
//! when it is due. Never amounts, providers, contract numbers, licence plates or names of people.

use rust_decimal::Decimal;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use time::Date;
use uuid::Uuid;

use crate::db::push::Due;

/// Titles named in a message about several plans.
const NAMED_MAX: usize = 3;
/// A title is at most 100 characters; a lock screen shows less.
const NAME_MAX: usize = 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Language {
    German,
    English,
}

impl Language {
    #[must_use]
    pub fn new(stored: &str) -> Self {
        if stored == "de" {
            Self::German
        } else {
            Self::English
        }
    }

    pub(crate) fn pick(self, german: &'static str, english: &'static str) -> &'static str {
        match self {
            Self::German => german,
            Self::English => english,
        }
    }
}

pub(crate) fn shortened(text: &str) -> String {
    if text.chars().count() <= NAME_MAX {
        return text.to_owned();
    }
    let start: String = text.chars().take(NAME_MAX - 1).collect();
    format!("{}…", start.trim_end())
}

/// As the app names a plan without a title.
pub(crate) fn category(language: Language, category: &str) -> &'static str {
    let (german, english) = match category {
        "service" => ("Service", "Service"),
        "repair" => ("Reparatur", "Repair"),
        "tyres" => ("Reifen", "Tyres"),
        "part" => ("Teil", "Part"),
        "inspection" => ("Prüfung", "Inspection"),
        "insurance" => ("Versicherung", "Insurance"),
        "tax" => ("Steuer", "Tax"),
        "toll" => ("Maut, Vignette", "Toll"),
        "parking" => ("Parken", "Parking"),
        "wash" => ("Wäsche", "Car wash"),
        "finance" => ("Kredit, Leasing", "Loan, lease"),
        "membership" => ("Mitgliedschaft", "Membership"),
        "fine" => ("Bußgeld", "Fine"),
        _ => ("Sonstiges", "Other"),
    };
    language.pick(german, english)
}

fn name(language: Language, due: &Due) -> String {
    due.title
        .as_deref()
        .map_or_else(|| category(language, &due.category).to_owned(), shortened)
}

fn date(language: Language, day: Date) -> String {
    match language {
        Language::German => format!("{}.{}.{}", day.day(), u8::from(day.month()), day.year()),
        Language::English => {
            let month = &day.month().to_string()[..3];
            format!("{} {month} {}", day.day(), day.year())
        }
    }
}

fn kilometres(km: Decimal) -> String {
    let digits = km.trunc().normalize().to_string();
    let mut text = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            // A narrow space that does not break: read the same in both languages.
            text.push('\u{202f}');
        }
        text.push(digit);
    }
    format!("{text} km")
}

/// "Reifen: fällig am 31.3.2028". Days, not "tomorrow": a message can lie there for a while.
pub(crate) fn line(language: Language, due: &Due) -> String {
    let what = name(language, due);
    if due.subject == "notice"
        && let Some(day) = due.due_date
    {
        let until = language.pick("kündbar bis", "give notice by");
        return format!("{what}: {until} {}", date(language, day));
    }
    let on = due.due_date.map(|day| {
        let on = language.pick("am", "on");
        format!("{on} {}", date(language, day))
    });
    let at = due.due_km.map(|km| {
        let at = language.pick("bei", "at");
        format!("{at} {}", kilometres(km))
    });
    let when: Vec<String> = [on, at].into_iter().flatten().collect();
    let when = when.join(language.pick(" oder ", " or "));
    let is = if due.stage >= 3 {
        language.pick("überfällig, war fällig", "overdue, was due")
    } else {
        language.pick("fällig", "due")
    };
    format!("{what}: {is} {when}").trim_end().to_owned()
}

/// Title and text.
pub(crate) fn texts(language: Language, detail: bool, dues: &[Due]) -> (String, String) {
    let count = dues.len();
    let hint = if count == 1 {
        language
            .pick("Ein Termin steht an.", "Something is due.")
            .to_owned()
    } else {
        format!(
            "{count} {}",
            language.pick("Termine stehen an.", "things are due.")
        )
    };
    let plain = "Gefuel".to_owned();
    if !detail {
        return (plain, hint);
    }
    if let [due] = dues {
        return (shortened(&due.vehicle), line(language, due));
    }
    let mut names: Vec<String> = dues
        .iter()
        .take(NAMED_MAX)
        .map(|due| name(language, due))
        .collect();
    if count > NAMED_MAX {
        names.push("…".to_owned());
    }
    let hint = hint.trim_end_matches('.');
    // All of one vehicle: its name says which.
    let one = dues.iter().all(|due| due.vehicle_id == dues[0].vehicle_id);
    let title = if one {
        shortened(&dues[0].vehicle)
    } else {
        plain
    };
    (title, format!("{hint}: {}", names.join(", ")))
}

/// The declarative format (`web_push` 8030): newer systems show it by themselves, for the others the
/// service worker reads the same fields.
fn declarative(language: Language, text: (String, String), navigate: &str, tag: &str) -> Vec<u8> {
    let (title, body) = text;
    let message: Value = json!({
        "web_push": 8030,
        "notification": {
            "title": title,
            "body": body,
            "lang": language.pick("de", "en"),
            "navigate": navigate,
            "tag": tag,
        },
    });
    message.to_string().into_bytes()
}

/// The message about these plans (at least one). A repeat after a lost answer has the same tag, so it takes
/// the place of the first instead of standing beside it.
#[must_use]
pub fn reminder(language: Language, detail: bool, dues: &[Due], public_url: &str) -> Vec<u8> {
    let mut hash = Sha256::new();
    for due in dues {
        hash.update(due.entry_id.as_bytes());
        hash.update(due.version.to_be_bytes());
    }
    let digest = hash.finalize();
    let tag = format!(
        "due-{}",
        Uuid::from_slice(&digest[..16]).unwrap_or_default()
    );
    // Always the inbox: from there a tap opens the plan, and it is read by being seen.
    let navigate = format!("{public_url}/inbox");
    declarative(language, texts(language, detail, dues), &navigate, &tag)
}

/// Something about the account; a tap opens the settings.
#[must_use]
pub fn notice(language: Language, text: String, public_url: &str) -> Vec<u8> {
    let navigate = format!("{public_url}/settings");
    declarative(language, ("Gefuel".to_owned(), text), &navigate, "account")
}

/// The message of the button "Test".
#[must_use]
pub fn test(language: Language, public_url: &str) -> Vec<u8> {
    let text = language.pick(
        "Push-Nachrichten kommen auf diesem Gerät an.",
        "Push messages arrive on this device.",
    );
    let navigate = format!("{public_url}/settings");
    declarative(
        language,
        ("Gefuel".to_owned(), text.to_owned()),
        &navigate,
        "test",
    )
}

#[cfg(test)]
mod tests {
    use time::macros::date;

    use super::*;

    fn due(title: Option<&str>) -> Due {
        Due {
            entry_id: Uuid::nil(),
            version: 1,
            subject: "due".to_owned(),
            stage: 2,
            due_date: Some(date!(2028 - 03 - 31)),
            due_km: None,
            vehicle_id: Uuid::nil(),
            vehicle: "Kombi".to_owned(),
            category: "inspection".to_owned(),
            title: title.map(str::to_owned),
        }
    }

    fn said(language: Language, detail: bool, dues: &[Due]) -> (String, String) {
        let message = reminder(language, detail, dues, "https://gefuel.example.org");
        let message: Value = serde_json::from_slice(&message).unwrap();
        assert_eq!(message["web_push"], 8030);
        let shown = &message["notification"];
        assert_eq!(shown["navigate"], "https://gefuel.example.org/inbox");
        let text = |name: &str| shown[name].as_str().unwrap().to_owned();
        (text("title"), text("body"))
    }

    fn pair(title: &str, body: &str) -> (String, String) {
        (title.to_owned(), body.to_owned())
    }

    #[test]
    fn a_hint_tells_nothing_about_the_plan() {
        use Language::{English, German};
        let one = [due(Some("Secret"))];
        let two = [due(Some("Secret")), due(None)];
        assert_eq!(
            said(German, false, &one),
            pair("Gefuel", "Ein Termin steht an.")
        );
        assert_eq!(
            said(English, false, &one),
            pair("Gefuel", "Something is due.")
        );
        assert_eq!(
            said(German, false, &two),
            pair("Gefuel", "2 Termine stehen an.")
        );
        assert_eq!(
            said(English, false, &two),
            pair("Gefuel", "2 things are due.")
        );
    }

    #[test]
    fn details_name_the_plan_and_when() {
        use Language::{English, German};
        let body = |language, due: Due| said(language, true, &[due]).1;
        assert_eq!(
            said(German, true, &[due(None)]),
            pair("Kombi", "Prüfung: fällig am 31.3.2028")
        );
        assert_eq!(body(English, due(Some("MOT"))), "MOT: due on 31 Mar 2028");
        let km = |km: i64, date| Due {
            due_km: Some(Decimal::from(km)),
            due_date: date,
            stage: 3,
            ..due(None)
        };
        assert_eq!(
            body(German, km(120_000, None)),
            "Prüfung: überfällig, war fällig bei 120\u{202f}000 km"
        );
        assert_eq!(
            body(English, km(900, Some(date!(2028 - 03 - 31)))),
            "Inspection: overdue, was due on 31 Mar 2028 or at 900 km"
        );
        let notice = Due {
            subject: "notice".to_owned(),
            ..due(Some("Versicherung"))
        };
        assert_eq!(
            body(German, notice.clone()),
            "Versicherung: kündbar bis 31.3.2028"
        );
        assert_eq!(
            body(English, notice),
            "Versicherung: give notice by 31 Mar 2028"
        );
    }

    #[test]
    fn several_are_one_message() {
        let named = |names: &[&str]| names.iter().map(|name| due(Some(name))).collect::<Vec<_>>();
        let mut dues = named(&["A", "B", "C", "D"]);
        assert_eq!(
            said(Language::German, true, &dues),
            pair("Kombi", "4 Termine stehen an: A, B, C, …")
        );
        dues[1].vehicle_id = Uuid::max();
        assert_eq!(said(Language::German, true, &dues[..2]).0, "Gefuel");
    }

    #[test]
    fn the_longest_message_fits() {
        let long = "ü".repeat(100);
        let dues: Vec<Due> = (0..50)
            .map(|_| Due {
                vehicle: long.clone(),
                ..due(Some(&long))
            })
            .collect();
        let message = reminder(Language::German, true, &dues, &"x".repeat(500));
        assert!(message.len() < crate::push::crypto::PLAINTEXT_MAX);
    }

    #[test]
    fn a_repeat_has_the_same_tag_and_news_another() {
        let tag = |dues: &[Due]| {
            let message = reminder(Language::German, false, dues, "");
            let message: Value = serde_json::from_slice(&message).unwrap();
            message["notification"]["tag"].clone()
        };
        let newer = Due {
            version: 2,
            ..due(None)
        };
        assert_eq!(tag(&[due(None)]), tag(&[due(None)]));
        assert_ne!(tag(&[due(None)]), tag(&[newer]));
    }
}
