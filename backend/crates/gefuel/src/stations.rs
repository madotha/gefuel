//! The stations of a vehicle, derived from its stops: nothing is stored.
//!
//! - Stops with the same OSM ID are one station, whatever their names: the newest name counts.
//!   Two IDs are two stations, also with the same name side by side.
//! - Otherwise a station is a name, ignoring case and repeated spaces. The same name at
//!   clearly different places (a chain has many) is several stations: stops whose
//!   coordinates are further apart than [`SAME_PLACE_M`] are split.
//!   A stop without an ID also joins a station with an ID by its name and place, never by the place alone.
//! - Stops without coordinates join the group of that name that is nearest in time.
//! - Distances are integers (millionths of a degree), no floating point: a
//!   table of cosines stands in for the narrowing of the longitudes.

use std::collections::BTreeMap;

use rust_decimal::{Decimal, prelude::ToPrimitive};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

/// Stops of one name closer than this (metres) are one station.
pub const SAME_PLACE_M: i128 = 500;
/// An own station this close (metres) to one of the map may be the same: the app asks.
pub const MAYBE_SAME_M: i128 = 100;
/// Metres of one degree of latitude.
const M_PER_DEGREE: i128 = 111_195;
/// Cosine of whole degrees (0 to 90) in ten-thousandths.
const COS_E4: [i128; 91] = [
    10000, 9998, 9994, 9986, 9976, 9962, 9945, 9925, 9903, 9877, 9848, 9816, 9781, 9744, 9703,
    9659, 9613, 9563, 9511, 9455, 9397, 9336, 9272, 9205, 9135, 9063, 8988, 8910, 8829, 8746, 8660,
    8572, 8480, 8387, 8290, 8192, 8090, 7986, 7880, 7771, 7660, 7547, 7431, 7314, 7193, 7071, 6947,
    6820, 6691, 6561, 6428, 6293, 6157, 6018, 5878, 5736, 5592, 5446, 5299, 5150, 5000, 4848, 4695,
    4540, 4384, 4226, 4067, 3907, 3746, 3584, 3420, 3256, 3090, 2924, 2756, 2588, 2419, 2250, 2079,
    1908, 1736, 1564, 1392, 1219, 1045, 872, 698, 523, 349, 175, 0,
];
const MICRO: i64 = 1_000_000;

/// What a stop tells about its station.
#[derive(Debug, Clone)]
pub struct StationStop {
    pub id: Uuid,
    pub name: String,
    pub occurred_at: OffsetDateTime,
    pub local_date: Date,
    pub lat: Option<Decimal>,
    pub lon: Option<Decimal>,
    pub osm_id: Option<String>,
    /// In `currency`.
    pub pump_price_per_l: Decimal,
    pub currency: String,
    /// Only when it was not the vehicle's.
    pub fuel_type: Option<String>,
    pub fuel_type_other: Option<String>,
}

/// One station of the vehicle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Station {
    /// As written on the newest stop.
    pub name: String,
    /// Of the newest stop that has some.
    pub position: Option<(Decimal, Decimal)>,
    pub visits: usize,
    /// The date as entered on the newest stop.
    pub last_visit: Date,
    /// When its stops were taken over from the map.
    pub osm_id: Option<String>,
    /// `None`: the fuel was free every time.
    pub last_price: Option<LastPrice>,
}

/// What a litre cost at the pump on the newest stop that cost something.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LastPrice {
    pub per_l: Decimal,
    pub currency: String,
    /// As entered; before the last visit when the fuel was free since.
    pub date: Date,
    /// The fuel of that stop, only when it was not the vehicle's.
    pub fuel: Option<String>,
    pub fuel_other: Option<String>,
}

/// The name without case and without repeated or surrounding spaces.
#[must_use]
pub fn name_key(name: &str) -> String {
    name.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// A coordinate in millionths of a degree.
fn micro(value: Decimal) -> Option<i64> {
    (value * Decimal::from(MICRO)).round().to_i64()
}

fn pin(stop: &StationStop) -> Option<(i64, i64)> {
    Some((micro(stop.lat?)?, micro(stop.lon?)?))
}

/// The cosine of a latitude in ten-thousandths: degrees of longitude are that much shorter.
#[must_use]
pub fn narrowing(lat: i64) -> i128 {
    let degrees = (i128::from(lat).abs() + 500_000) / i128::from(MICRO);
    COS_E4[usize::try_from(degrees).unwrap_or(90).min(90)]
}

/// The squared distance (1e-10 m squared) when it is within `metres`, else `None`.
fn near(a: (i64, i64), b: (i64, i64), metres: i128) -> Option<i128> {
    // Both axes are in 1e-10 metres: millionths of a degree times 111 195 m/degree
    // times 1e-6 degree, times 1e4 to keep the cosine's four digits.
    let limit = metres * 10_000_000_000;
    let dy = i128::from((a.0 - b.0).abs()) * M_PER_DEGREE * 10_000;
    // Over the 180th meridian the short way round.
    let around = i128::from((a.1 - b.1).abs());
    let dx = around.min(360 * i128::from(MICRO) - around)
        * narrowing(i64::midpoint(a.0, b.0))
        * M_PER_DEGREE;
    if dy > limit || dx > limit {
        return None;
    }
    let square = dx * dx + dy * dy;
    (square <= limit * limit).then_some(square)
}

/// The stops of one station, as indexes of the stops sorted by time.
struct Group {
    /// The newest member's position stands for the group.
    at: Option<(i64, i64)>,
    members: Vec<usize>,
}

/// Adds the stops `named`, which have one name and no OSM ID, to the groups: to those
/// in `same`, which have that name too, or to new ones.
fn add_by_name(
    stops: &[StationStop],
    named: &[usize],
    mut same: Vec<usize>,
    groups: &mut Vec<Group>,
) {
    let mut loose = Vec::new();
    for &index in named {
        let Some(here) = pin(&stops[index]) else {
            loose.push(index);
            continue;
        };
        let nearest = same
            .iter()
            .filter_map(|group| Some((near(here, groups[*group].at?, SAME_PLACE_M)?, *group)))
            .min();
        if let Some((_, group)) = nearest {
            groups[group].members.push(index);
            groups[group].at = Some(here);
        } else {
            same.push(groups.len());
            groups.push(Group {
                at: Some(here),
                members: vec![index],
            });
        }
    }
    if same.is_empty() {
        groups.push(Group {
            at: None,
            members: loose,
        });
        return;
    }
    // The gaps are measured to the stops that have a group by themselves.
    let own: Vec<(usize, Vec<usize>)> = same
        .into_iter()
        .map(|group| (group, groups[group].members.clone()))
        .collect();
    for index in loose {
        let time = stops[index].occurred_at;
        let nearest = own
            .iter()
            .enumerate()
            .min_by_key(|(order, (_, members))| {
                let gap = members
                    .iter()
                    .map(|member| (stops[*member].occurred_at - time).abs())
                    .min();
                (gap, usize::MAX - members.len(), *order)
            })
            .map(|(_, (group, _))| *group);
        if let Some(group) = nearest {
            groups[group].members.push(index);
        }
    }
}

/// The stations of the stops that match `query` (a part of the name, ignoring case
/// and repeated spaces; every character is an ordinary one), the most visited
/// first, then the most recently visited; at most `limit`.
#[must_use]
pub fn stations(stops: Vec<StationStop>, query: &str, limit: usize) -> Vec<Station> {
    let wanted = name_key(query);
    let mut stops = stops;
    stops.sort_by_key(|stop| (stop.occurred_at, stop.id));
    let keys: Vec<String> = stops.iter().map(|stop| name_key(&stop.name)).collect();

    let mut by_id = BTreeMap::<&str, Vec<usize>>::new();
    let mut by_name = BTreeMap::<&str, Vec<usize>>::new();
    for (index, stop) in stops.iter().enumerate() {
        match &stop.osm_id {
            Some(id) => by_id.entry(id).or_default().push(index),
            None => by_name.entry(&keys[index]).or_default().push(index),
        }
    }
    let mut groups: Vec<Group> = by_id
        .into_values()
        .map(|members| Group {
            at: members.iter().rev().find_map(|index| pin(&stops[*index])),
            members,
        })
        .collect();
    let with_id = groups.len();
    for (key, named) in by_name {
        let same = (0..with_id)
            .filter(|group| {
                groups[*group]
                    .members
                    .iter()
                    .any(|index| keys[*index] == key)
            })
            .collect();
        add_by_name(&stops, &named, same, &mut groups);
    }

    let mut found: Vec<(OffsetDateTime, Station)> = Vec::new();
    for Group { mut members, .. } in groups {
        members.sort_unstable();
        let Some(newest) = members.last().filter(|last| keys[**last].contains(&wanted)) else {
            continue;
        };
        let newest = &stops[*newest];
        let position = members
            .iter()
            .rev()
            .find_map(|index| Some((stops[*index].lat?, stops[*index].lon?)));
        found.push((
            newest.occurred_at,
            Station {
                name: newest.name.clone(),
                position,
                visits: members.len(),
                last_visit: newest.local_date,
                osm_id: members
                    .iter()
                    .find_map(|index| stops[*index].osm_id.clone()),
                last_price: members
                    .iter()
                    .rev()
                    .map(|index| &stops[*index])
                    .find(|stop| !stop.pump_price_per_l.is_zero())
                    .map(|stop| LastPrice {
                        per_l: stop.pump_price_per_l,
                        currency: stop.currency.clone(),
                        date: stop.local_date,
                        fuel: stop.fuel_type.clone(),
                        fuel_other: stop.fuel_type_other.clone(),
                    }),
            },
        ));
    }
    found.sort_by(|(at_a, a), (at_b, b)| {
        b.visits
            .cmp(&a.visits)
            .then(at_b.cmp(at_a))
            .then_with(|| a.name.cmp(&b.name))
            .then_with(|| a.position.cmp(&b.position))
    });
    found
        .into_iter()
        .take(limit)
        .map(|(_, station)| station)
        .collect()
}

/// What a vehicle knows of a station of the map.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Known<'a> {
    /// The same OSM ID: its name is the vehicle's name for the station.
    Same(&'a Station),
    /// No ID, but within [`MAYBE_SAME_M`]: only the user can tell.
    Maybe(&'a Station),
}

/// The vehicle's stations, made ready once for looking up many stations of the map.
#[derive(Debug)]
pub struct Own<'a> {
    by_id: BTreeMap<&'a str, &'a Station>,
    /// Those without an ID, with their place in millionths of a degree.
    without_id: Vec<((i64, i64), &'a Station)>,
}

impl<'a> Own<'a> {
    #[must_use]
    pub fn new(own: &'a [Station]) -> Self {
        Self {
            by_id: own
                .iter()
                .filter_map(|own| Some((own.osm_id.as_deref()?, own)))
                .collect(),
            without_id: own
                .iter()
                .filter(|own| own.osm_id.is_none())
                .filter_map(|own| {
                    let (lat, lon) = own.position?;
                    Some(((micro(lat)?, micro(lon)?), own))
                })
                .collect(),
        }
    }

    /// Looks for a station of the map; its place in millionths of a degree.
    #[must_use]
    pub fn known(&self, osm_id: &str, at: (i32, i32)) -> Option<Known<'a>> {
        if let Some(same) = self.by_id.get(osm_id) {
            return Some(Known::Same(same));
        }
        let at = (i64::from(at.0), i64::from(at.1));
        self.without_id
            .iter()
            .filter_map(|(place, own)| Some((near(at, *place, MAYBE_SAME_M)?, *own)))
            .min_by_key(|(away, _)| *away)
            .map(|(_, own)| Known::Maybe(own))
    }
}

#[cfg(test)]
mod tests {
    use time::{Month, macros::datetime};

    use super::*;

    fn stop(n: u128, name: &str, day: u8, pin: Option<(&str, &str)>) -> StationStop {
        let date = Date::from_calendar_date(2026, Month::March, day).unwrap();
        StationStop {
            id: Uuid::from_u128(n),
            name: name.to_owned(),
            occurred_at: datetime!(2026-03-01 08:00 UTC).replace_date(date),
            local_date: date,
            lat: pin.map(|(lat, _)| lat.parse().unwrap()),
            lon: pin.map(|(_, lon)| lon.parse().unwrap()),
            osm_id: None,
            pump_price_per_l: Decimal::new(1_700 + i64::from(day), 3),
            currency: "CHF".to_owned(),
            fuel_type: None,
            fuel_type_other: None,
        }
    }

    fn from_map(osm_id: &str, stop: StationStop) -> StationStop {
        StationStop {
            osm_id: Some(osm_id.to_owned()),
            ..stop
        }
    }

    const A: (&str, &str) = ("47.000000", "8.000000");
    /// About 220 m north of `A`.
    const NEAR_A: (&str, &str) = ("47.002000", "8.000000");
    /// About 1.1 km north of `A`.
    const FAR_A: (&str, &str) = ("47.010000", "8.000000");

    fn names(found: &[Station]) -> Vec<(&str, usize)> {
        found.iter().map(|s| (s.name.as_str(), s.visits)).collect()
    }

    #[test]
    fn the_key_ignores_case_and_repeated_spaces() {
        assert_eq!(name_key("  Alpha   Fuel\tStop "), "alpha fuel stop");
        assert_eq!(name_key("ÄRGER"), "ärger");
    }

    #[test]
    fn spellings_are_one_station_with_the_newest_spelling() {
        let found = stations(
            vec![
                stop(1, "alpha  fuel", 1, None),
                stop(2, "Alpha Fuel", 2, None),
                stop(3, "ALPHA FUEL", 3, None),
            ],
            "",
            5,
        );
        assert_eq!(names(&found), [("ALPHA FUEL", 3)]);
        assert_eq!(found[0].last_visit.day(), 3);
        assert_eq!(found[0].position, None);
    }

    #[test]
    fn the_last_price_is_that_of_the_newest_stop_with_its_currency_and_fuel() {
        let abroad = StationStop {
            currency: "EUR".to_owned(),
            fuel_type: Some("lpg".to_owned()),
            ..stop(3, "Alpha", 9, None)
        };
        let found = stations(
            vec![
                abroad,
                stop(1, "Alpha", 1, Some(A)),
                stop(2, "Alpha", 4, Some(A)),
            ],
            "",
            5,
        );
        // The stop without a place joined the station, and it is the newest.
        assert_eq!(names(&found), [("Alpha", 3)]);
        let price = found[0].last_price.as_ref().unwrap();
        assert_eq!(price.per_l.to_string(), "1.709");
        assert_eq!(price.currency, "EUR");
        assert_eq!(price.fuel.as_deref(), Some("lpg"));
    }

    #[test]
    fn free_fuel_is_a_visit_and_no_price() {
        let free = |n, day| StationStop {
            pump_price_per_l: Decimal::ZERO,
            fuel_type: Some("diesel".to_owned()),
            ..stop(n, "Alpha", day, None)
        };
        let found = stations(vec![stop(1, "Alpha", 1, None), free(2, 4)], "", 5);
        assert_eq!(names(&found), [("Alpha", 2)]);
        assert_eq!(found[0].last_visit.day(), 4);
        let price = found[0].last_price.as_ref().unwrap();
        assert_eq!(price.per_l.to_string(), "1.701");
        assert_eq!((price.date.day(), &price.fuel), (1, &None));
        assert_eq!(stations(vec![free(2, 4)], "", 5)[0].last_price, None);
    }

    #[test]
    fn the_same_name_far_apart_is_two_stations() {
        let found = stations(
            vec![
                stop(1, "Alpha", 1, Some(A)),
                stop(2, "Alpha", 2, Some(FAR_A)),
                stop(3, "Alpha", 3, Some(NEAR_A)),
            ],
            "",
            5,
        );
        assert_eq!(names(&found), [("Alpha", 2), ("Alpha", 1)]);
        // The newest stop with coordinates sets them.
        assert_eq!(found[0].position.unwrap().0.to_string(), "47.002000");
        assert_eq!(found[1].position.unwrap().0.to_string(), "47.010000");
    }

    #[test]
    fn stops_without_coordinates_join_the_group_nearest_in_time() {
        let found = stations(
            vec![
                stop(1, "Alpha", 1, Some(A)),
                stop(2, "Alpha", 10, Some(FAR_A)),
                stop(3, "Alpha", 3, None),
                stop(4, "Alpha", 9, None),
                stop(5, "Alpha", 11, None),
            ],
            "",
            5,
        );
        // Day 3 belongs to day 1, days 9 and 11 to day 10.
        assert_eq!(names(&found), [("Alpha", 3), ("Alpha", 2)]);
        assert_eq!(found[0].last_visit.day(), 11);
        assert_eq!(found[1].last_visit.day(), 3);
        // A stop without coordinates never gives any.
        assert_eq!(found[0].position.unwrap().0.to_string(), "47.010000");
    }

    #[test]
    fn only_stops_without_coordinates_are_one_station() {
        let found = stations(
            vec![stop(1, "Beta", 1, None), stop(2, "beta", 2, None)],
            "",
            5,
        );
        assert_eq!(names(&found), [("beta", 2)]);
    }

    #[test]
    fn a_stop_between_two_places_goes_to_the_nearer_one() {
        // 400 m from each of two stops that are 800 m apart.
        let found = stations(
            vec![
                stop(1, "Alpha", 1, Some(("47.000000", "8.000000"))),
                stop(2, "Alpha", 2, Some(("47.007200", "8.000000"))),
                stop(3, "Alpha", 3, Some(("47.003000", "8.000000"))),
                stop(4, "Alpha", 4, Some(("47.003700", "8.000000"))),
            ],
            "",
            5,
        );
        // Day 3 is 333 m from day 1 and 467 m from day 2: the first one. Day 4 follows
        // the newest member of that group (day 3).
        assert_eq!(names(&found), [("Alpha", 3), ("Alpha", 1)]);
    }

    #[test]
    fn distance_narrows_with_the_latitude_and_wraps_at_the_date_line() {
        // 0.0075 degrees of longitude: 830 m at the equator, 290 m at 70 degrees north.
        assert!(near((0, 0), (0, 7_500), SAME_PLACE_M).is_none());
        assert!(near((70_000_000, 0), (70_000_000, 7_500), SAME_PLACE_M).is_some());
        assert!(near((0, 179_999_000), (0, -179_999_500), SAME_PLACE_M).is_some());
        assert!(near((0, 179_000_000), (0, -179_000_000), SAME_PLACE_M).is_none());
        assert!(near((89_999_999, 0), (89_999_999, 180_000_000), SAME_PLACE_M).is_some());
    }

    #[test]
    fn the_limit_is_five_hundred_metres() {
        // 0.0044 degrees of latitude are 489 m, 0.0046 are 511 m.
        assert!(near((47_000_000, 0), (47_004_400, 0), SAME_PLACE_M).is_some());
        assert!(near((47_000_000, 0), (47_004_600, 0), SAME_PLACE_M).is_none());
    }

    #[test]
    fn the_most_visited_come_first_then_the_newest() {
        let found = stations(
            vec![
                stop(1, "Once old", 1, None),
                stop(2, "Twice", 2, None),
                stop(3, "Twice", 3, None),
                stop(4, "Once new", 9, None),
                stop(5, "Thrice", 4, None),
                stop(6, "Thrice", 5, None),
                stop(7, "Thrice", 6, None),
            ],
            "",
            20,
        );
        assert_eq!(
            names(&found),
            [
                ("Thrice", 3),
                ("Twice", 2),
                ("Once new", 1),
                ("Once old", 1)
            ]
        );
        assert_eq!(
            stations(vec![stop(1, "A", 1, None), stop(2, "B", 2, None)], "", 1).len(),
            1
        );
    }

    #[test]
    fn the_query_is_part_of_the_name_and_special_characters_are_plain() {
        let all = || {
            vec![
                stop(1, "Alpha 100% Fuel", 1, None),
                stop(2, "Alpha_Fuel", 2, None),
                stop(3, "AlphaXFuel", 3, None),
                stop(4, "Beta \\ Stop", 4, None),
            ]
        };
        assert_eq!(names(&stations(all(), " ALPHA ", 5)).len(), 3);
        assert_eq!(
            names(&stations(all(), "100%  FU", 5)),
            [("Alpha 100% Fuel", 1)]
        );
        assert_eq!(names(&stations(all(), "100%", 5)), [("Alpha 100% Fuel", 1)]);
        assert_eq!(names(&stations(all(), "a_f", 5)), [("Alpha_Fuel", 1)]);
        assert_eq!(names(&stations(all(), "%", 5)), [("Alpha 100% Fuel", 1)]);
        assert_eq!(names(&stations(all(), "_", 5)), [("Alpha_Fuel", 1)]);
        assert_eq!(names(&stations(all(), "\\", 5)), [("Beta \\ Stop", 1)]);
        assert_eq!(stations(all(), "gamma", 5).len(), 0);
    }

    #[test]
    fn the_same_osm_id_is_one_station_whatever_its_name_and_place() {
        let found = stations(
            vec![
                from_map("node/1", stop(1, "Alpha", 1, Some(A))),
                from_map("node/1", stop(2, "Village pump", 2, Some(FAR_A))),
                stop(3, "Village pump", 3, None),
            ],
            "",
            5,
        );
        assert_eq!(names(&found), [("Village pump", 3)]);
        assert_eq!(found[0].osm_id.as_deref(), Some("node/1"));
        assert_eq!(found[0].position.unwrap().0.to_string(), "47.010000");
    }

    #[test]
    fn two_osm_ids_are_two_stations_also_with_one_name_side_by_side() {
        let found = stations(
            vec![
                from_map("node/1", stop(1, "Alpha", 1, Some(A))),
                from_map("node/2", stop(2, "Alpha", 2, Some(NEAR_A))),
                // Without an ID: to the nearest one of its name.
                stop(3, "alpha", 3, Some(("47.001900", "8.000000"))),
            ],
            "",
            5,
        );
        assert_eq!(names(&found), [("alpha", 2), ("Alpha", 1)]);
        assert_eq!(found[0].osm_id.as_deref(), Some("node/2"));
    }

    #[test]
    fn the_distance_alone_never_merges() {
        let found = stations(
            vec![
                from_map("node/1", stop(1, "Alpha", 1, Some(A))),
                stop(2, "Village pump", 2, Some(A)),
            ],
            "",
            5,
        );
        assert_eq!(names(&found), [("Village pump", 1), ("Alpha", 1)]);
        assert_eq!(found[0].osm_id, None);
        // The same name far away is another station.
        let found = stations(
            vec![
                from_map("node/1", stop(1, "Alpha", 1, Some(A))),
                stop(2, "Alpha", 2, Some(FAR_A)),
            ],
            "",
            5,
        );
        assert_eq!(found.len(), 2);
    }

    #[test]
    fn a_station_of_the_map_is_known_by_its_id_or_maybe_by_its_place() {
        let own = stations(
            vec![
                from_map("node/1", stop(1, "Mine", 1, Some(A))),
                stop(2, "Old pump", 2, Some(("47.010000", "8.000000"))),
                stop(3, "Nowhere", 3, None),
            ],
            "",
            5,
        );
        let own = Own::new(&own);
        let name = |found: Option<Known>| match found {
            Some(Known::Same(own)) => format!("same {}", own.name),
            Some(Known::Maybe(own)) => format!("maybe {}", own.name),
            None => "unknown".to_owned(),
        };
        // The ID counts wherever the stop was logged.
        assert_eq!(name(own.known("node/1", (10_000_000, 0))), "same Mine");
        // About 89 m and 111 m from the old pump.
        assert_eq!(
            name(own.known("node/2", (47_010_800, 8_000_000))),
            "maybe Old pump"
        );
        assert_eq!(
            name(own.known("node/2", (47_011_000, 8_000_000))),
            "unknown"
        );
        // Side by side with a station that has another ID.
        assert_eq!(
            name(own.known("node/2", (47_000_000, 8_000_000))),
            "unknown"
        );
    }
}
