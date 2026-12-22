//! The stations of a vehicle, derived from its stops: nothing is stored.
//!
//! - A station is a name, ignoring case and repeated spaces. The same name at
//!   clearly different places (a chain has many) is several stations: stops whose
//!   coordinates are further apart than [`SAME_PLACE_M`] are split.
//! - Stops without coordinates join the group of that name that is nearest in time.
//! - Distances are integers (millionths of a degree), no floating point: a
//!   table of cosines stands in for the narrowing of the longitudes.

use rust_decimal::{Decimal, prelude::ToPrimitive};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

/// Stops of one name closer than this (metres) are one station.
pub const SAME_PLACE_M: i128 = 500;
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
/// Both axes below are in 1e-10 metres: millionths of a degree times 111 195 m/degree
/// times 1e-6 degree, times 1e4 to keep the cosine's four digits.
const LIMIT: i128 = SAME_PLACE_M * 10_000_000_000;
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

/// The squared distance (1e-10 m squared) when it is within [`SAME_PLACE_M`], else `None`.
fn near(a: (i64, i64), b: (i64, i64)) -> Option<i128> {
    let mid_lat = i128::midpoint(i128::from(a.0), i128::from(b.0));
    let degrees = usize::try_from((mid_lat.abs() + 500_000) / i128::from(MICRO))
        .unwrap_or(90)
        .min(90);
    let dy = i128::from((a.0 - b.0).abs()) * M_PER_DEGREE * 10_000;
    // Over the 180th meridian the short way round.
    let around = i128::from((a.1 - b.1).abs());
    let dx = around.min(360 * i128::from(MICRO) - around) * COS_E4[degrees] * M_PER_DEGREE;
    if dy > LIMIT || dx > LIMIT {
        return None;
    }
    let square = dx * dx + dy * dy;
    (square <= LIMIT * LIMIT).then_some(square)
}

/// The stops of one name, split into places. Each group holds indexes of `stops`,
/// which is sorted by time.
fn places(stops: &[StationStop]) -> Vec<Vec<usize>> {
    // The newest member's position stands for the group.
    let mut groups: Vec<Vec<usize>> = Vec::new();
    let mut at: Vec<(i64, i64)> = Vec::new();
    let mut loose = Vec::new();
    for (index, stop) in stops.iter().enumerate() {
        let Some(here) = pin(stop) else {
            loose.push(index);
            continue;
        };
        let nearest = at
            .iter()
            .enumerate()
            .filter_map(|(group, there)| Some((near(here, *there)?, group)))
            .min();
        if let Some((_, group)) = nearest {
            groups[group].push(index);
            at[group] = here;
        } else {
            groups.push(vec![index]);
            at.push(here);
        }
    }
    if groups.is_empty() {
        return vec![loose];
    }
    let located: Vec<Vec<usize>> = groups.clone();
    for index in loose {
        let time = stops[index].occurred_at;
        let gap = |group: &[usize]| {
            group
                .iter()
                .map(|member| (stops[*member].occurred_at - time).abs())
                .min()
                .unwrap_or_default()
        };
        let nearest = (0..located.len())
            .min_by_key(|group| {
                (
                    gap(&located[*group]),
                    usize::MAX - located[*group].len(),
                    *group,
                )
            })
            .unwrap_or_default();
        groups[nearest].push(index);
    }
    groups
}

/// The stations of the stops that match `query` (a part of the name, ignoring case
/// and repeated spaces; every character is an ordinary one), the most visited
/// first, then the most recently visited; at most `limit`.
#[must_use]
pub fn stations(stops: Vec<StationStop>, query: &str, limit: usize) -> Vec<Station> {
    let wanted = name_key(query);
    let mut by_name = std::collections::BTreeMap::<String, Vec<StationStop>>::new();
    for stop in stops {
        by_name.entry(name_key(&stop.name)).or_default().push(stop);
    }
    let mut found: Vec<(OffsetDateTime, Station)> = Vec::new();
    for (key, mut stops) in by_name {
        if !key.contains(&wanted) {
            continue;
        }
        stops.sort_by_key(|stop| (stop.occurred_at, stop.id));
        for group in places(&stops) {
            let Some(newest) = group.iter().max().map(|index| &stops[*index]) else {
                continue;
            };
            let position = group
                .iter()
                .rev()
                .find_map(|index| Some((stops[*index].lat?, stops[*index].lon?)));
            found.push((
                newest.occurred_at,
                Station {
                    name: newest.name.clone(),
                    position,
                    visits: group.len(),
                    last_visit: newest.local_date,
                },
            ));
        }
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
        assert!(near((0, 0), (0, 7_500)).is_none());
        assert!(near((70_000_000, 0), (70_000_000, 7_500)).is_some());
        assert!(near((0, 179_999_000), (0, -179_999_500)).is_some());
        assert!(near((0, 179_000_000), (0, -179_000_000)).is_none());
        assert!(near((89_999_999, 0), (89_999_999, 180_000_000)).is_some());
    }

    #[test]
    fn the_limit_is_five_hundred_metres() {
        // 0.0044 degrees of latitude are 489 m, 0.0046 are 511 m.
        assert!(near((47_000_000, 0), (47_004_400, 0)).is_some());
        assert!(near((47_000_000, 0), (47_004_600, 0)).is_none());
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
}
