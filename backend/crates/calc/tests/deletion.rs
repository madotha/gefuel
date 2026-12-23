//! `stop_after_gap`: when deleting a stop distorts the consumption, and which stop gets the
//! mark (concept/architecture.md, section 5, "Deleting a stop", table D).

use gefuel_calc::{ConsumptionStop, Segment, segments, stop_after_gap};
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
        assert_eq!(stop_after_gap(&stops, &deleted), expected, "{case}");
        stops.reverse();
        assert_eq!(
            stop_after_gap(&stops, &deleted),
            expected,
            "{case}, reversed"
        );
    }
}

/// Segments that count, once a full stop has closed the last one.
fn counting(stops: &[Stop]) -> Vec<Segment<usize>> {
    let mut all = segments(stops);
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
                let Some(next) = stop_after_gap(&before, &deleted) else {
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
