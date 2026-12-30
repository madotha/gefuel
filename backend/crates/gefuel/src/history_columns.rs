//! The columns each user chooses for the history as a table (on wide windows). Stored on the account, and only by
//! those who chose: everyone else follows the standard, also when a later release changes it. How wide
//! a column is depends on the screen, so the app keeps that on the device.
//!
//! As with the tiles (`crate::board`), an unknown ID is refused when a choice is written and dropped
//! when one is read: a newer release may have stored it.

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

/// The most columns a choice holds.
pub const MAX_COLUMNS: usize = 24;

/// A column of the history besides the day, which always stands there.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum HistoryColumn {
    /// The station; with other costs in the list, what an entry was.
    Station,
    /// The fuel's type.
    FuelType,
    Litres,
    /// Paid per litre.
    Price,
    /// The price per litre at the pump.
    PumpPrice,
    /// The discount per litre.
    Discount,
    Odometer,
    /// Trip meter A.
    Trip,
    Consumption,
    Tags,
    Note,
    Paid,
}

impl HistoryColumn {
    fn parse(id: &str) -> Option<Self> {
        Self::deserialize(serde::de::value::StrDeserializer::<serde::de::value::Error>::new(id))
            .ok()
    }
}

/// As stored; `None`: the standard. Whatever this release does not know is left out, and a choice of
/// which nothing is left counts as the standard: a table without columns is not what was chosen.
#[must_use]
pub fn stored(json: Option<&str>) -> Option<Vec<HistoryColumn>> {
    let chosen: Vec<serde_json::Value> = serde_json::from_str(json?).ok()?;
    let mut columns = Vec::new();
    for column in chosen
        .iter()
        .filter_map(|id| HistoryColumn::parse(id.as_str()?))
    {
        if !columns.contains(&column) {
            columns.push(column);
        }
    }
    (chosen.is_empty() || !columns.is_empty()).then_some(columns)
}

/// The list as a choice; `Err` with `too_many`, `unknown` or `duplicate`.
pub fn choose(ids: &[String]) -> Result<Vec<HistoryColumn>, &'static str> {
    if ids.len() > MAX_COLUMNS {
        return Err("too_many");
    }
    let mut columns = Vec::with_capacity(ids.len());
    for id in ids {
        let column = HistoryColumn::parse(id).ok_or("unknown")?;
        if columns.contains(&column) {
            return Err("duplicate");
        }
        columns.push(column);
    }
    Ok(columns)
}

#[cfg(test)]
mod tests {
    use super::*;
    use HistoryColumn::{FuelType, Paid, Station};

    #[test]
    fn a_choice_is_a_list_of_known_columns_each_once() {
        let choose =
            |ids: &[&str]| choose(&ids.iter().map(|id| (*id).to_owned()).collect::<Vec<_>>());
        assert_eq!(
            choose(&["station", "fuel_type"]),
            Ok(vec![Station, FuelType])
        );
        assert_eq!(choose(&[]), Ok(vec![]));
        // The day is no choice.
        assert_eq!(choose(&["day"]), Err("unknown"));
        assert_eq!(choose(&["paid", "paid"]), Err("duplicate"));
        assert_eq!(choose(&["paid"; MAX_COLUMNS + 1]), Err("too_many"));
    }

    #[test]
    fn what_a_newer_release_stored_does_no_harm() {
        for (json, read) in [
            (None, None),
            (Some("[]"), Some(vec![])),
            (
                Some(r#"["new","paid",7,"station","paid"]"#),
                Some(vec![Paid, Station]),
            ),
            (Some(r#"["new"]"#), None),
            (Some("{}"), None),
        ] {
            assert_eq!(stored(json), read, "{json:?}");
        }
    }
}
