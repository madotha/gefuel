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

use std::collections::{BTreeMap, BTreeSet, HashSet};

use gefuel_calc::Span;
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
    pub volume_l: Decimal,
    /// The amount paid, in the vehicle's currency.
    pub paid_total_vehicle: Decimal,
}

/// One station of the vehicle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Station {
    /// As written on the newest stop.
    pub name: String,
    /// The newest stop, whatever period is asked for: it stands for the station, which has no ID of its own.
    pub last_stop_id: Uuid,
    /// Of the newest stop that has some.
    pub position: Option<(Decimal, Decimal)>,
    pub visits: usize,
    /// The date as entered on the newest stop.
    pub last_visit: Date,
    /// When its stops were taken over from the map.
    pub osm_id: Option<String>,
    /// `None`: the fuel was free every time.
    pub last_price: Option<LastPrice>,
    pub volume_l: Decimal,
    /// The amount paid, in the vehicle's currency.
    pub paid_vehicle: Decimal,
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
    // The gaps are measured to the stops that have a group by themselves: by time, with the place of their group in `same`.
    let mut own: Vec<(OffsetDateTime, usize)> = same
        .iter()
        .enumerate()
        .flat_map(|(order, group)| {
            let times = groups[*group].members.iter();
            times.map(move |member| (stops[*member].occurred_at, order))
        })
        .collect();
    own.sort_unstable();
    let sizes: Vec<usize> = same
        .iter()
        .map(|group| groups[*group].members.len())
        .collect();
    for index in loose {
        if let Some(order) = nearest_in_time(&own, &sizes, stops[index].occurred_at) {
            groups[same[order]].members.push(index);
        }
    }
}

/// The group with the stop nearest to `time`; a tie goes to the larger, then to the first group. `own`: times
/// and groups in order; `sizes`: how many stops each group has.
fn nearest_in_time(
    own: &[(OffsetDateTime, usize)],
    sizes: &[usize],
    time: OffsetDateTime,
) -> Option<usize> {
    let (before, after) = own.split_at(own.partition_point(|(at, _)| *at < time));
    let gap = [before.last(), after.first()]
        .into_iter()
        .flatten()
        .map(|(at, _)| (*at - time).abs())
        .min()?;
    let near = |(at, _): &&(OffsetDateTime, usize)| (*at - time).abs() == gap;
    before
        .iter()
        .rev()
        .take_while(near)
        .chain(after.iter().take_while(near))
        .map(|(_, order)| *order)
        .min_by_key(|order| (usize::MAX - sizes[*order], *order))
}

/// The stops of each station. `stops` by time, `keys` their [`name_key`]s.
fn grouped(stops: &[StationStop], keys: &[String]) -> Vec<Group> {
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
    // The groups with an ID that have a name on one of their stops.
    let mut named_groups = BTreeMap::<&str, BTreeSet<usize>>::new();
    for (group, Group { members, .. }) in groups.iter().enumerate() {
        for index in members {
            named_groups.entry(&keys[*index]).or_default().insert(group);
        }
    }
    for (key, named) in by_name {
        let same = named_groups
            .get(key)
            .map_or_default(|groups| groups.iter().copied().collect());
        add_by_name(stops, &named, same, &mut groups);
    }
    for group in &mut groups {
        group.members.sort_unstable();
    }
    groups
}

/// The station of `members` (by time), as `visits` (some of them, by time, at least one) saw it: name, place and ID
/// are those of the station, the numbers those of the visits. With the instant of the last one.
fn station(
    stops: &[StationStop],
    members: &[usize],
    visits: &[usize],
) -> Option<(OffsetDateTime, Station)> {
    let newest = &stops[*members.last()?];
    let last = &stops[*visits.last()?];
    let visited = || visits.iter().map(|index| &stops[*index]);
    let station = Station {
        name: newest.name.clone(),
        last_stop_id: newest.id,
        position: members
            .iter()
            .rev()
            .find_map(|index| Some((stops[*index].lat?, stops[*index].lon?))),
        visits: visits.len(),
        last_visit: last.local_date,
        osm_id: members
            .iter()
            .find_map(|index| stops[*index].osm_id.clone()),
        last_price: visited()
            .rev()
            .find(|stop| !stop.pump_price_per_l.is_zero())
            .map(|stop| LastPrice {
                per_l: stop.pump_price_per_l,
                currency: stop.currency.clone(),
                date: stop.local_date,
                fuel: stop.fuel_type.clone(),
                fuel_other: stop.fuel_type_other.clone(),
            }),
        volume_l: visited().map(|stop| stop.volume_l).sum(),
        paid_vehicle: visited().map(|stop| stop.paid_total_vehicle).sum(),
    };
    Some((last.occurred_at, station))
}

/// The most visited first, then the most recently visited, then by name and place.
fn ordered(mut found: Vec<(OffsetDateTime, Station)>) -> impl Iterator<Item = Station> {
    found.sort_by(|(at_a, a), (at_b, b)| {
        b.visits
            .cmp(&a.visits)
            .then(at_b.cmp(at_a))
            .then_with(|| a.name.cmp(&b.name))
            .then_with(|| a.position.cmp(&b.position))
    });
    found.into_iter().map(|(_, station)| station)
}

fn by_time(mut stops: Vec<StationStop>) -> (Vec<StationStop>, Vec<String>) {
    stops.sort_by_key(|stop| (stop.occurred_at, stop.id));
    let keys = stops.iter().map(|stop| name_key(&stop.name)).collect();
    (stops, keys)
}

/// The stations of the stops that match `query` (a part of the name, ignoring case
/// and repeated spaces; every character is an ordinary one), the most visited
/// first, then the most recently visited; at most `limit`.
#[must_use]
pub fn stations(stops: Vec<StationStop>, query: &str, limit: usize) -> Vec<Station> {
    let wanted = name_key(query);
    let (stops, keys) = by_time(stops);
    let found = grouped(&stops, &keys)
        .iter()
        .filter(|group| {
            let newest = group.members.last();
            newest.is_some_and(|newest| keys[*newest].contains(&wanted))
        })
        .filter_map(|group| station(&stops, &group.members, &group.members))
        .collect();
    ordered(found).take(limit).collect()
}

/// The stations visited in `span`, in the same order. `stops` are all of the vehicle: *what is one station must not
/// depend on the dates somebody looks at.*
#[must_use]
pub fn stations_in(stops: Vec<StationStop>, span: Span) -> Vec<Station> {
    let (stops, keys) = by_time(stops);
    let found = grouped(&stops, &keys)
        .iter()
        .filter_map(|group| {
            let visits: Vec<usize> = group
                .members
                .iter()
                .copied()
                .filter(|index| span.contains(stops[*index].local_date))
                .collect();
            station(&stops, &group.members, &visits)
        })
        .collect();
    ordered(found).collect()
}

/// The station of the stop `of`: its name, and every stop there. `None`: `of` is none of the `stops`.
#[must_use]
pub fn station_of(stops: Vec<StationStop>, of: Uuid) -> Option<(String, HashSet<Uuid>)> {
    let (stops, keys) = by_time(stops);
    let group = grouped(&stops, &keys)
        .into_iter()
        .find(|group| group.members.iter().any(|index| stops[*index].id == of))?;
    let name = stops[*group.members.last()?].name.clone();
    let ids = group.members.iter().map(|index| stops[*index].id);
    Some((name, ids.collect()))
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
    use time::{Duration, Month, macros::datetime};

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
            volume_l: Decimal::from(40),
            paid_total_vehicle: Decimal::from(70),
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

    /// What is one station does not depend on the dates somebody looks at; the numbers do.
    #[test]
    fn the_stations_of_some_dates() {
        let stops = vec![
            StationStop {
                volume_l: Decimal::from(10),
                paid_total_vehicle: Decimal::from(20),
                ..stop(1, "Alpha", 1, Some(A))
            },
            // Without a place: of the station visited on day 1, not of the one on day 9.
            stop(2, "ALPHA", 4, None),
            stop(3, "Alpha", 9, Some(FAR_A)),
            from_map("node/1", stop(4, "Old name", 5, Some(A))),
            StationStop {
                pump_price_per_l: Decimal::ZERO,
                ..from_map("node/1", stop(5, "Old name", 6, Some(A)))
            },
            from_map("node/1", stop(6, "New name", 20, None)),
        ];
        let within = |from: u8, to: u8| {
            let on = |day| Date::from_calendar_date(2026, Month::March, day).unwrap();
            let span = Span {
                from: on(from),
                to: on(to),
            };
            stations_in(stops.clone(), span)
        };
        let all = within(1, 31);
        assert_eq!(all, stations(stops.clone(), "", 100));
        assert_eq!(names(&all), [("New name", 3), ("ALPHA", 2), ("Alpha", 1)]);
        assert_eq!(all[1].volume_l, Decimal::from(50));
        assert_eq!(all[1].paid_vehicle, Decimal::from(90));

        // Both days are included. The names are those of the stations today, the last price that of these days.
        let some = within(4, 9);
        assert_eq!(names(&some), [("New name", 2), ("Alpha", 1), ("ALPHA", 1)]);
        assert_eq!(some[0].last_visit.day(), 6);
        let price = some[0].last_price.as_ref().unwrap();
        assert_eq!(
            (price.date.day(), price.per_l.to_string()),
            (5, "1.705".to_owned())
        );
        // The place is known from day 1.
        assert_eq!(some[2].position.unwrap().0.to_string(), "47.000000");
        assert_eq!(within(10, 19), []);
    }

    /// The nearest in time by looking at every stop, against the search.
    #[test]
    fn the_search_for_the_nearest_in_time_finds_the_same() {
        let start = datetime!(2026-03-01 08:00 UTC);
        let mut dice = 7_u64;
        let mut roll = |sides: u64| {
            dice = dice.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            i64::try_from((dice >> 33) % sides).unwrap()
        };
        for round in 0..200 {
            // Few hours, so many ties.
            let mut own: Vec<(OffsetDateTime, usize)> = (0..round % 13)
                .map(|_| {
                    let group = usize::try_from(roll(4)).unwrap();
                    (start + Duration::hours(roll(12)), group)
                })
                .collect();
            let sizes: Vec<usize> = (0..4)
                .map(|group| own.iter().filter(|(_, own)| *own == group).count())
                .collect();
            own.sort_unstable();
            for hour in 0..12 {
                let time = start + Duration::hours(hour);
                let expected = own
                    .iter()
                    .min_by_key(|(at, order)| {
                        ((*at - time).abs(), usize::MAX - sizes[*order], *order)
                    })
                    .map(|(_, order)| *order);
                assert_eq!(
                    nearest_in_time(&own, &sizes, time),
                    expected,
                    "{own:?} at {hour}"
                );
            }
        }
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
