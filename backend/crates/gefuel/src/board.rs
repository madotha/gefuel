//! The tiles each user chooses for the overview, in their order. Stored on the account, and only
//! by those who chose: everyone else follows the standard, also when a later release changes it.
//! A vehicle can have a list of its own for a user, by the same rules; without one the common choice counts.
//!
//! The server knows the IDs. It refuses an unknown one when a choice is written, and drops it when
//! one is read: a newer release may have stored it, and its choice is still there after the next
//! update as long as nobody chooses anew. What a tile shows is in `api::tiles`.

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

/// The most tiles a board holds.
pub const MAX_TILES: usize = 16;

/// A tile of the overview.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum TileId {
    /// Litres per 100 km, the last 12 months.
    Consumption,
    /// Fuel per 100 km, the last 12 months.
    #[serde(rename = "fuel_per_100")]
    FuelPer100,
    /// Days since the last fuel stop.
    SinceLast,
    /// Paid for fuel in the last 30 days.
    #[serde(rename = "last_30_days")]
    Last30Days,
    /// The newest prices at the pump.
    Price,
    /// Fuel per month: the mean and the bars of the last 12 months.
    FuelMonth,
    /// Kilometres from one stop to the next: the median of the last 12 months.
    PerTank,
    /// Paid for fuel this year, and up to the same day last year.
    YearCompare,
    /// Everything paid this year.
    CostsYear,
    /// Everything paid this year by its kilometres.
    CostPerKm,
    /// Kilometres of the last 12 months.
    Distance,
    /// Paid less than at the pump this year.
    Savings,
    /// The most visited station of the last 12 months and its last price.
    Stations,
}

impl TileId {
    /// `None`: this release does not know it.
    #[must_use]
    pub fn parse(id: &str) -> Option<Self> {
        Self::deserialize(serde::de::value::StrDeserializer::<serde::de::value::Error>::new(id))
            .ok()
    }
}

/// The user's choice of tiles.
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct Board {
    /// The chosen tiles in their order; empty: none. `null`: nothing chosen, the standard counts.
    pub tiles: Option<Vec<TileId>>,
}

/// A new choice.
#[derive(Debug, Default, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[allow(clippy::option_option)]
pub struct ChangeBoard {
    /// Every tile in its order, each once; it replaces the whole list, and an empty one is a choice, too.
    /// `null`: no choice any more; for all vehicles the standard counts then, for one vehicle the common choice.
    /// Left out: nothing changes.
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<Vec<TileId>>, max_items = 16)]
    pub tiles: Option<Option<Vec<String>>>,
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

impl ChangeBoard {
    /// `None`: left out. `Some(None)`: no choice any more. `Err` as for [`Board::choose`].
    #[allow(clippy::option_option)]
    pub fn check(&self) -> Result<Option<Option<Board>>, &'static str> {
        let choose = |ids: &Option<Vec<String>>| ids.as_deref().map(Board::choose).transpose();
        self.tiles.as_ref().map(choose).transpose()
    }
}

impl Board {
    /// The own list of a vehicle, as stored. `None`: it has none, or nothing is left of it (see
    /// [`Board::stored`]), and the common choice counts.
    #[must_use]
    pub fn own(json: Option<&str>) -> Option<Self> {
        json.map(Self::stored).filter(|board| board.tiles.is_some())
    }

    /// As stored. Whatever this release does not know is left out; a choice of which nothing is left
    /// counts as the standard, because an empty overview is not what was chosen.
    #[must_use]
    pub fn stored(json: &str) -> Self {
        let json: serde_json::Value = serde_json::from_str(json).unwrap_or_default();
        let Some(chosen) = json.get("tiles").and_then(serde_json::Value::as_array) else {
            return Self::default();
        };
        let mut tiles = Vec::new();
        for tile in chosen.iter().filter_map(|id| TileId::parse(id.as_str()?)) {
            if !tiles.contains(&tile) && tiles.len() < MAX_TILES {
                tiles.push(tile);
            }
        }
        Self {
            tiles: (chosen.is_empty() || !tiles.is_empty()).then_some(tiles),
        }
    }

    /// As it is stored: `{}` for the standard.
    #[must_use]
    pub fn to_stored(&self) -> serde_json::Value {
        match &self.tiles {
            Some(tiles) => serde_json::json!({ "tiles": tiles }),
            None => serde_json::json!({}),
        }
    }

    /// The list as a choice; `Err` with `too_many`, `unknown` or `duplicate`.
    pub fn choose(ids: &[String]) -> Result<Self, &'static str> {
        if ids.len() > MAX_TILES {
            return Err("too_many");
        }
        let mut tiles = Vec::with_capacity(ids.len());
        for id in ids {
            let tile = TileId::parse(id).ok_or("unknown")?;
            if tiles.contains(&tile) {
                return Err("duplicate");
            }
            tiles.push(tile);
        }
        Ok(Self { tiles: Some(tiles) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use TileId::{Consumption, FuelPer100, Last30Days, Price};

    fn choose(ids: &[&str]) -> Result<Board, &'static str> {
        Board::choose(&ids.iter().map(|id| (*id).to_owned()).collect::<Vec<_>>())
    }

    fn board(tiles: &[TileId]) -> Board {
        Board {
            tiles: Some(tiles.to_vec()),
        }
    }

    #[test]
    fn a_choice_is_a_list_of_known_tiles_each_once() {
        assert_eq!(
            choose(&["price", "fuel_per_100", "last_30_days"]),
            Ok(board(&[Price, FuelPer100, Last30Days]))
        );
        assert_eq!(choose(&[]), Ok(board(&[])));
        for (ids, code) in [
            (vec!["price", "from_the_future"], "unknown"),
            (vec!["Price"], "unknown"),
            (vec!["price", "consumption", "price"], "duplicate"),
            (vec!["price"; MAX_TILES], "duplicate"),
            (vec!["price"; MAX_TILES + 1], "too_many"),
        ] {
            assert_eq!(choose(&ids), Err(code), "{ids:?}");
        }
    }

    #[test]
    fn what_is_stored_is_read_again() {
        for chosen in [Board::default(), board(&[]), board(&[Price, Consumption])] {
            assert_eq!(Board::stored(&chosen.to_stored().to_string()), chosen);
        }
        assert_eq!(Board::default().to_stored(), serde_json::json!({}));
        assert_eq!(Board::own(None), None);
        assert_eq!(Board::own(Some(r#"{"tiles":[]}"#)), Some(board(&[])));
    }

    #[test]
    fn what_a_newer_release_stored_does_no_harm() {
        for (stored, read) in [
            (
                r#"{"tiles":["new","price",7,"consumption","price"],"sizes":{}}"#,
                board(&[Price, Consumption]),
            ),
            // Nothing left of it: no empty overview that nobody chose.
            (r#"{"tiles":["new","newer"]}"#, Board::default()),
            (r#"{"tiles":{"price":1}}"#, Board::default()),
            (r#"{"sizes":{}}"#, Board::default()),
            ("[]", Board::default()),
            ("", Board::default()),
        ] {
            assert_eq!(Board::stored(stored), read, "{stored}");
            // A vehicle's own list with nothing left follows the common choice.
            let own = read.tiles.is_some().then_some(read);
            assert_eq!(Board::own(Some(stored)), own, "{stored}");
        }
    }
}
