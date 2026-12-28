//! `stop_after_gap`: when deleting a stop distorts the consumption, and which stop gets the
//! mark (concept/architecture.md, section 5, "Deleting a stop", table D). `stops_after_gaps` and
//! `flags_after_restore`: the same for several stops at once ("Deleting several stops", table M).

use std::collections::BTreeSet;

use gefuel_calc::{
    ConsumptionStop, Deletion, FullAtPurchase, Segment, flags_after_restore, segments,
    settle_deletions, stop_after_gap, stops_after_gaps,
};
use rust_decimal::Decimal;
use time::{Duration, OffsetDateTime};

type Stop = ConsumptionStop<usize>;

/// One stop per word, a day apart, with its position as ID: `F` full, `P` partial, `U` full
/// with an unknown odometer; `!`: flagged `missed_previous`; `=`: the odometer of the stop
/// before (otherwise 500 km more).
fn stops(line: &str) -> Vec<Stop> {
    let mut km = 10_000;
    let first = OffsetDateTime::from_unix_timestamp(1_767_600_000).unwrap(); // 2026-01-05
    line.split_whitespace()
        .enumerate()
        .map(|(id, word)| {
            let at = first + Duration::days(id.try_into().unwrap());
            if !word.contains('=') {
                km += 500;
            }
            ConsumptionStop {
                id,
                occurred_at: at,
                local_date: at.date(),
                odometer_km: (!word.starts_with('U')).then(|| Decimal::from(km)),
                is_full: !word.starts_with('P'),
                missed_previous: word.contains('!'),
                volume_l: Decimal::from(30 + id),
                paid_total_vehicle: Decimal::from(60 + id),
            }
        })
        .collect()
}

#[test]
fn table_d() {
    for (case, line, deleted, expected) in [
        ("D1 partial fill", "F P F F", 1, Some(2)),
        ("D1 unknown odometer", "F U F F", 1, Some(2)),
        ("D1 the next one is a partial fill", "F P P F", 1, Some(2)),
        ("D2 full stop in the middle", "F F F", 1, Some(2)),
        ("D2 twins, the first one", "F F F= F", 1, Some(2)),
        ("D2 twins, the second one", "F F F= F", 2, Some(3)),
        ("D3 first anchor", "F F F", 0, None),
        ("D3 before the first anchor", "P U F F", 1, None),
        ("D4 newest, full", "F F F", 2, None),
        ("D4 newest, partial", "F F P", 2, None),
        ("D5 open segment, partial", "F P P", 1, Some(2)),
        ("D5 open segment, full", "F F U", 1, Some(2)),
        ("D6 break after it", "F P F! F", 1, None),
        ("D6 break before it", "F P! P F", 2, None),
        ("D6 break before a full stop", "F P! F F", 2, None),
        ("D6 break in the open segment", "F P P!", 1, None),
        ("D6 break in another segment", "F F! P F", 2, Some(3)),
        ("D7 itself the only break", "F P! F", 1, Some(2)),
        ("D7 a flagged full stop", "F F! F", 1, Some(2)),
        ("D8 no distance", "F P= F=", 1, None),
        ("no such stop", "F P F", 9, None),
    ] {
        let mut stops = stops(line);
        assert_eq!(stop_after_gap(&stops, &deleted, None), expected, "{case}");
        stops.reverse();
        assert_eq!(
            stop_after_gap(&stops, &deleted, None),
            expected,
            "{case}, reversed"
        );
    }
}

/// Segments that count, once a full stop has closed the last one.
fn counting(stops: &[Stop]) -> Vec<Segment<usize>> {
    let mut all = segments(stops, None);
    all.retain(|segment| !segment.void);
    all
}

/// Every line of up to 5 stops, every deletion: a note exactly when a segment would count that
/// did not exist before, and with the mark every segment that counts is one from before.
#[test]
fn the_mark_removes_exactly_the_distorted_segment() {
    let words = ["F", "P", "U", "F!", "P!", "U!"];
    let (mut notes, mut quiet) = (0, 0);
    for count in 1..=5_u32 {
        for number in 0..words.len().pow(count) {
            let line: Vec<&str> = (0..count)
                .map(|at| words[number / words.len().pow(at) % words.len()])
                .collect();
            let line = line.join(" ");
            let before = stops(&line);
            // A later full stop closes the open segment.
            let closing = stops(&format!("{line} F")).pop().unwrap();
            let closed = |stops: &[Stop]| [stops, std::slice::from_ref(&closing)].concat();
            let true_ones = counting(&closed(&before));
            for deleted in 0..before.len() {
                let label = format!("{line}, without {deleted}");
                let mut after = before.clone();
                after.remove(deleted);
                let left = counting(&closed(&after));
                let wrong: Vec<_> = left.iter().filter(|s| !true_ones.contains(s)).collect();
                let Some(next) = stop_after_gap(&before, &deleted, None) else {
                    quiet += 1;
                    // Deleting the newest stop is the known exception: nothing to mark yet.
                    assert!(wrong.is_empty() || deleted + 1 == before.len(), "{label}");
                    continue;
                };
                notes += 1;
                assert_eq!(next, deleted + 1, "{label}");
                assert_eq!(wrong.len(), 1, "{label}");
                let wrong = wrong[0].clone();
                after[deleted].missed_previous = true;
                let mut expected = left;
                expected.retain(|segment| *segment != wrong);
                assert_eq!(counting(&closed(&after)), expected, "{label}");
            }
        }
    }
    assert!(notes > 1000 && quiet > 1000, "{notes} notes, {quiet} quiet");
}

#[test]
fn table_m() {
    for (case, line, deleted, expected) in [
        (
            "M1 neighbours are one place",
            "F P P F",
            &[1, 2][..],
            &[3][..],
        ),
        ("M1 neighbours across an anchor", "F P F F", &[1, 2], &[3]),
        (
            "M2 two places in one segment",
            "F P P P F",
            &[1, 3],
            &[2, 4],
        ),
        ("M2 two segments", "F P F P F", &[1, 3], &[2, 4]),
        (
            "M3 one of two segments is void",
            "F P F! P F",
            &[1, 3],
            &[4],
        ),
        ("M4 the only break goes too", "F P! P F", &[1, 2], &[3]),
        ("M5 the first anchor goes too", "F P F F", &[0, 1], &[]),
        ("M5 all anchors before go", "F F P F", &[0, 1, 2], &[]),
        ("M6 the newest go too", "F P F F", &[1, 3], &[2]),
        ("M6 only the newest", "F F P F", &[2, 3], &[]),
        ("everything", "F P F", &[0, 1, 2], &[]),
        ("nothing", "F P F", &[], &[]),
        ("unknown and repeated IDs", "F P F", &[1, 9, 1], &[2]),
    ] {
        let mut stops = stops(line);
        assert_eq!(stops_after_gaps(&stops, deleted, None), expected, "{case}");
        stops.reverse();
        assert_eq!(
            stops_after_gaps(&stops, deleted, None),
            expected,
            "{case}, reversed"
        );
    }
}

/// Every line of up to `longest` of these words.
fn lines(words: &[&str], longest: u32) -> Vec<String> {
    let mut lines = Vec::new();
    for count in 1..=longest {
        for number in 0..words.len().pow(count) {
            let line: Vec<&str> = (0..count)
                .map(|at| words[number / words.len().pow(at) % words.len()])
                .collect();
            lines.push(line.join(" "));
        }
    }
    lines
}

/// The stops with a bit in `set`, and the others.
fn split(stops: &[Stop], set: u32) -> (Vec<Stop>, Vec<Stop>) {
    stops.iter().cloned().partition(|s| set & (1 << s.id) != 0)
}

fn ids(stops: &[Stop]) -> Vec<usize> {
    stops.iter().map(|stop| stop.id).collect()
}

fn flag(stops: &mut [Stop], ids: &[usize], value: bool) {
    for stop in stops.iter_mut().filter(|stop| ids.contains(&stop.id)) {
        stop.missed_previous = value;
    }
}

/// Every small line, every set of deleted stops, against brute force: a stop gets a flag exactly
/// when it lies right after a deleted one and its flag alone takes a wrong segment away. With
/// the flags nothing wrong counts and nothing right is lost; undoing everything
/// gives back the stops as they were.
#[test]
fn several_deletions_against_brute_force() {
    let mut all = lines(&["F", "P", "U", "F!", "P!", "U!"], 4);
    all.extend(lines(&["F", "P", "F!", "F="], 5));
    let mut several = 0;
    for line in all {
        let before = stops(&line);
        let closing = stops(&format!("{line} F")).pop().unwrap();
        let count = |stops: &[Stop]| counting(&[stops, std::slice::from_ref(&closing)].concat());
        let right = count(&before);
        for set in 1..1_u32 << before.len() {
            let label = format!("{line}, without {set:b}");
            let (gone, mut left) = split(&before, set);
            let flags = stops_after_gaps(&before, &ids(&gone), None);
            several += usize::from(flags.len() > 1);

            let counted = count(&left);
            let wrong = |found: &[Segment<usize>]| found.iter().any(|s| !right.contains(s));
            let expected: Vec<usize> = (0..left.len())
                .filter(|at| {
                    let id = left[*at].id;
                    let mut flagged = left.clone();
                    flagged[*at].missed_previous = true;
                    let without = count(&flagged);
                    id > 0
                        && set & (1 << (id - 1)) != 0
                        && counted
                            .iter()
                            .any(|s| !right.contains(s) && !without.contains(s))
                })
                .map(|at| left[at].id)
                .collect();
            assert_eq!(flags, expected, "{label}");

            flag(&mut left, &flags, true);
            let newest_kept = set & (1 << (before.len() - 1)) == 0;
            let with_flags = count(&left);
            assert!(!wrong(&with_flags) || !newest_kept, "{label}");
            assert!(
                counted
                    .iter()
                    .filter(|s| right.contains(s))
                    .all(|s| with_flags.contains(s)),
                "{label}: a right one is lost"
            );

            let everything = [left.clone(), gone.clone()].concat();
            let undone = flags_after_restore(&everything, &[], &flags, &ids(&gone), None);
            assert_eq!(undone.set, [], "{label}");
            assert_eq!(
                undone.take_back.iter().collect::<BTreeSet<_>>(),
                flags.iter().collect(),
                "{label}"
            );
        }
    }
    assert!(several > 100, "{several}");
}

/// Only a part of a deletion is undone: still nothing wrong counts. Lines without flags of their
/// own whose first and newest stops stay, because elsewhere nobody was asked.
#[test]
fn a_part_restored_leaves_nothing_wrong() {
    let (mut moved, mut kept) = (0, 0);
    for middle in lines(&["F", "P", "U"], 5) {
        let line = format!("F {middle} F");
        let before = stops(&line);
        let right = counting(&before);
        let inner = (1..1_u32 << (before.len() - 1)).filter(|set| set & 1 == 0);
        for set in inner {
            let (gone, mut left) = split(&before, set);
            let flags = stops_after_gaps(&before, &ids(&gone), None);
            flag(&mut left, &flags, true);
            for back in (1..=set).filter(|back| back & !set == 0) {
                let label = format!("{line}, without {set:b}, back {back:b}");
                let (restored, missing) = split(&gone, back);
                let mut now = [left.clone(), restored.clone()].concat();
                let changes = flags_after_restore(&now, &missing, &flags, &ids(&restored), None);
                moved += changes.set.len();
                kept += flags.len() - changes.take_back.len();
                flag(&mut now, &changes.take_back, false);
                flag(&mut now, &changes.set, true);
                let counted = counting(&now);
                assert!(counted.iter().all(|s| right.contains(s)), "{label}");
                // What is complete again counts again.
                let whole = right.iter().filter(|s| {
                    let start = s.start_id.unwrap();
                    let inside = |m: &Stop| m.id > start && m.id <= s.end_id;
                    let there = |id| now.iter().any(|stop| stop.id == id);
                    there(start) && there(s.end_id) && !missing.iter().any(inside)
                });
                for segment in whole {
                    assert!(counted.contains(segment), "{label}");
                }
            }
        }
    }
    assert!(moved > 100 && kept > 100, "{moved} moved, {kept} kept");
}

/// Two deletions one after the other, then the first is undone, then the second: nothing wrong
/// counts in between, and without a moved flag everything is as it was in the end.
#[test]
fn the_first_of_two_deletions_restored_leaves_nothing_wrong() {
    let (mut joined, mut exact) = (0, 0);
    for middle in lines(&["F", "P", "U"], 4) {
        let line = format!("F {middle} F");
        let before = stops(&line);
        let right = counting(&before);
        let inner = || (1..1_u32 << (before.len() - 1)).filter(|set| set & 1 == 0);
        for (first, second) in inner().flat_map(|a| inner().map(move |b| (a, b))) {
            if first & second != 0 {
                continue;
            }
            let label = format!("{line}, without {first:b}, then {second:b}");
            let chosen = |set: u32| -> Vec<usize> {
                (0..before.len())
                    .filter(|id| set & (1 << id) != 0)
                    .collect()
            };
            let (first, second) = (chosen(first), chosen(second));
            let part = |of: &[Stop], ids: &[usize]| -> (Vec<Stop>, Vec<Stop>) {
                of.iter().cloned().partition(|stop| ids.contains(&stop.id))
            };
            let flags = stops_after_gaps(&before, &first, None);
            let (gone, mut left) = part(&before, &first);
            flag(&mut left, &flags, true);
            let more = stops_after_gaps(&left, &second, None);
            let (later, mut left) = part(&left, &second);
            flag(&mut left, &more, true);
            // A flagged stop that was deleted too: its flag is part of what was deleted.
            let flagged: Vec<usize> = flags
                .into_iter()
                .filter(|id| !second.contains(id))
                .collect();
            let mut deletions = [
                Deletion {
                    missing: Vec::new(),
                    flagged,
                },
                Deletion {
                    missing: later.clone(),
                    flagged: more,
                },
            ];

            let mut now = [left, gone].concat();
            let settled = settle_deletions(&now, &first, &deletions, None);
            joined += settled.joined.len();
            flag(&mut now, &settled.take_back, false);
            flag(&mut now, &settled.set, true);
            assert!(counting(&now).iter().all(|s| right.contains(s)), "{label}");

            for (id, to) in &settled.joined {
                assert_eq!(*to, 0, "{label}: {id}");
            }
            for deletion in &mut deletions {
                deletion.missing.clear();
                deletion
                    .flagged
                    .retain(|id| !settled.take_back.contains(id));
            }
            // Only the deletions of which a stop comes back now.
            let own = settled.joined.len() < later.len();
            let from = usize::from(settled.joined.is_empty());
            let some = &deletions[from..if own { 2 } else { 1 }.max(from)];
            now.extend(later.clone());
            let last = settle_deletions(&now, &second, some, None);
            flag(&mut now, &last.take_back, false);
            flag(&mut now, &last.set, true);
            let counted = counting(&now);
            assert!(
                counted.iter().all(|s| right.contains(s)),
                "{label}, all back"
            );
            if settled.set.is_empty() && later.iter().all(|stop| !stop.missed_previous) {
                assert_eq!(counted, right, "{label}, all back");
                exact += 1;
            }
        }
    }
    assert!(
        joined > 100 && exact > 100,
        "{joined} joined, {exact} exact"
    );
}

/// "Just delete" was the answer, or the flags were changed since: a restore flags nothing.
#[test]
fn without_flags_of_the_deletion_a_restore_flags_nothing() {
    let all = stops("F P F F");
    let (missing, now) = split(&all, 0b10);
    let changes = flags_after_restore(&now, &missing, &[], &[2], None);
    assert!(changes.set.is_empty() && changes.take_back.is_empty());
}

/// The tank was full at purchase: the stretch before the first full stop counts too, so the stops
/// in it are asked about, unless a stop that stays contradicts the purchase.
#[test]
fn a_purchase_with_a_full_tank_is_a_measuring_point() {
    let purchase = |km| {
        Some(FullAtPurchase {
            date: None,
            odometer_km: Decimal::from(km),
        })
    };
    // The stops of a line have 10 500 km and more.
    for (case, line, deleted, km, expected) in [
        ("the first full stop", "F F", &[0][..], 10_000, &[1][..]),
        ("a partial fill before it", "P F F", &[0], 10_000, &[1]),
        (
            "everything before the last one",
            "F P F F",
            &[0, 1, 2],
            10_000,
            &[3],
        ),
        ("nothing is left", "F F", &[0, 1], 10_000, &[]),
        ("one is missing anyway", "P F! F", &[0], 10_000, &[]),
        ("a lower reading stays", "P F F", &[1], 10_600, &[]),
        ("the lower reading goes", "P P F", &[0], 10_600, &[1]),
    ] {
        let mut all = stops(line);
        assert_eq!(
            stops_after_gaps(&all, deleted, purchase(km)),
            expected,
            "{case}"
        );
        let (gone, _) = split(&all, deleted.iter().map(|id| 1 << id).sum());
        flag(&mut all, expected, true);
        let undone = flags_after_restore(&all, &[], expected, &ids(&gone), purchase(km));
        assert_eq!(undone.set, [], "{case}");
        assert!(
            undone.take_back == expected || km == 10_600,
            "{case}: the marks go again"
        );
    }
}
