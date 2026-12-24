//! Where each user wants the fields of a form: in the form, below "more details", or
//! hidden. Stored on the account, and only what differs from the standard, so a
//! standard that changes later reaches everyone who did not choose.
//!
//! The web app has the same list (`src/lib/stops/fields.ts`), with the names. A key
//! that only one side knows does no harm: the server leaves out what it does not know,
//! and so does the app.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

/// Where a field stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum FieldPlace {
    /// Always in view.
    Form,
    /// Below "more details".
    More,
    /// Not shown, unless it has a value.
    Hidden,
}

use FieldPlace::{Form, Hidden, More};

/// A field of the form for a fuel stop that can be moved.
struct Field {
    key: &'static str,
    standard: FieldPlace,
    can_hide: bool,
}

const fn field(key: &'static str, standard: FieldPlace, can_hide: bool) -> Field {
    Field {
        key,
        standard,
        can_hide,
    }
}

/// In the order of the form. Litres, price, odometer and full tank always stand in it.
const FUEL_STOP: [Field; 12] = [
    field("effective", Hidden, true),
    field("trip_a", Hidden, true),
    field("trip_b", Hidden, true),
    field("station", Form, true),
    field("coupon", Form, true),
    field("date", Form, false),
    field("currency", More, false),
    field("odometer_unknown", More, false),
    field("missed_previous", More, false),
    field("fuel", More, true),
    field("tags", More, true),
    field("note", More, true),
];

/// The user's choice for every form.
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct FormFields {
    /// The form for a fuel stop, by field: `effective`, `trip_a`, `trip_b`, `station`,
    /// `coupon`, `date`, `currency`, `odometer_unknown`, `missed_previous`, `fuel`, `tags`, `note`.
    /// A field that is not in here stands where the standard has it.
    pub fuel_stop: BTreeMap<String, FieldPlace>,
}

/// A change of the choice: only what is sent changes.
#[derive(Debug, Default, Deserialize, ToSchema)]
#[allow(clippy::option_option)]
pub struct ChangeFormFields {
    /// By field: its new place. A field the server does not know is ignored. `null` instead of the object: every field back to the standard.
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<BTreeMap<String, FieldPlace>>)]
    pub fuel_stop: Option<Option<BTreeMap<String, serde_json::Value>>>,
}

/// Tells a field that was left out (`None`) from `null` (`Some(None)`).
#[allow(clippy::option_option)]
fn present<'de, T, D>(deserializer: D) -> Result<Option<Option<T>>, D::Error>
where
    T: Deserialize<'de>,
    D: serde::Deserializer<'de>,
{
    Option::<T>::deserialize(deserializer).map(Some)
}

impl FormFields {
    /// As stored; whatever cannot be read (written by a newer release) counts as the standard.
    #[must_use]
    pub fn stored(json: &str) -> Self {
        let read = |form: &str| -> BTreeMap<String, FieldPlace> {
            let forms: BTreeMap<String, serde_json::Value> =
                serde_json::from_str(json).unwrap_or_default();
            let Some(serde_json::Value::Object(places)) = forms.get(form) else {
                return BTreeMap::new();
            };
            FUEL_STOP
                .iter()
                .filter_map(|field| {
                    let place = allowed(field, places.get(field.key)?)?;
                    (place != field.standard).then(|| (field.key.to_owned(), place))
                })
                .collect()
        };
        Self {
            fuel_stop: read("fuel_stop"),
        }
    }

    /// Takes the change over; `Err` with `invalid` for a place that a field cannot have.
    pub fn change(&mut self, change: ChangeFormFields) -> Result<(), &'static str> {
        let Some(wanted) = change.fuel_stop else {
            return Ok(());
        };
        let Some(wanted) = wanted else {
            self.fuel_stop.clear();
            return Ok(());
        };
        for field in &FUEL_STOP {
            let Some(value) = wanted.get(field.key) else {
                continue;
            };
            let place = allowed(field, value).ok_or("invalid")?;
            if place == field.standard {
                self.fuel_stop.remove(field.key);
            } else {
                self.fuel_stop.insert(field.key.to_owned(), place);
            }
        }
        Ok(())
    }
}

/// The place, if the field may stand there.
fn allowed(field: &Field, value: &serde_json::Value) -> Option<FieldPlace> {
    let place = FieldPlace::deserialize(value).ok()?;
    (field.can_hide || place != Hidden).then_some(place)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn changed(from: &str, change: serde_json::Value) -> Result<serde_json::Value, &'static str> {
        let mut fields = FormFields::stored(from);
        fields.change(serde_json::from_value(change).unwrap())?;
        Ok(serde_json::to_value(fields).unwrap())
    }

    #[test]
    fn only_what_differs_from_the_standard_is_kept() {
        let one = r#"{"fuel_stop":{"trip_a":"form","note":"hidden"}}"#;
        for (change, after) in [
            (json!({}), json!({ "trip_a": "form", "note": "hidden" })),
            // Only what is sent changes; the standard is not stored.
            (
                json!({ "fuel_stop": { "trip_a": "hidden", "effective": "form" } }),
                json!({ "note": "hidden", "effective": "form" }),
            ),
            (json!({ "fuel_stop": null }), json!({})),
            // Unknown, whatever the value: ignored.
            (
                json!({ "fuel_stop": { "trip_c": 5 }, "cost_entry": {} }),
                json!({ "trip_a": "form", "note": "hidden" }),
            ),
        ] {
            let sent = change.to_string();
            assert_eq!(
                changed(one, change),
                Ok(json!({ "fuel_stop": after })),
                "{sent}"
            );
        }
    }

    #[test]
    fn a_field_stands_only_where_it_may() {
        for key in ["date", "currency", "odometer_unknown", "missed_previous"] {
            let to = |place: &str| changed("{}", json!({ "fuel_stop": { key: place } }));
            assert_eq!(to("hidden"), Err("invalid"), "{key}");
            assert!(to("form").is_ok() && to("more").is_ok(), "{key}");
        }
        assert_eq!(
            changed("{}", json!({ "fuel_stop": { "note": "top" } })),
            Err("invalid")
        );
    }

    #[test]
    fn what_a_newer_release_stored_does_no_harm() {
        let stored =
            r#"{"fuel_stop":{"trip_a":"form","tags":"footer","date":"hidden","new":1},"x":[]}"#;
        let read = FormFields::stored(stored);
        assert_eq!(
            read.fuel_stop,
            BTreeMap::from([("trip_a".to_owned(), Form)])
        );
        assert_eq!(FormFields::stored("[]"), FormFields::default());
    }
}
