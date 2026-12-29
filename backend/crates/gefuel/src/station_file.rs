//! The file with OpenStreetMap's fuel stations and place names (made by
//! `scripts/station-file.py`, which describes it), and loading it into the database.
//!
//! It comes with the image. When it is newer than what is loaded, a job takes it over in one
//! transaction while the app runs; without a file, or with a broken one, everything stays.

use std::{
    fs::File,
    io::{BufRead, BufReader},
    path::Path,
};

use flate2::read::GzDecoder;
use sqlx::{ConnectOptions, Connection, PgPool};
use time::Date;
use tokio::sync::mpsc;
use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};

use crate::db::{self, JobLock, map_stations::Table};

/// How much is handed to the database at once.
const CHUNK: usize = 64 << 10;

/// The words of a text to search by: without accents, in small letters, one space between them.
#[must_use]
pub fn search_words(text: &str) -> String {
    let mut words = String::with_capacity(text.len());
    for c in text.nfkd().filter(|c| !is_combining_mark(*c)) {
        for c in c.to_lowercase() {
            match c {
                'ß' => words.push_str("ss"),
                'æ' => words.push_str("ae"),
                'œ' => words.push_str("oe"),
                'ø' => words.push('o'),
                'ł' => words.push('l'),
                'đ' => words.push('d'),
                'ı' => words.push('i'),
                c if c.is_alphanumeric() => words.push(c),
                c if is_combining_mark(c) => {}
                // An apostrophe parts no words worth searching for: "L'Aquila" is found by "aquila".
                _ if !words.ends_with(' ') && !words.is_empty() => words.push(' '),
                _ => {}
            }
        }
    }
    words.truncate(words.trim_end().len());
    words
}

/// Why a file was not loaded. Safe to log.
#[derive(Debug, thiserror::Error)]
pub enum LoadError {
    #[error("the station file cannot be read: {0}")]
    Read(std::io::ErrorKind),
    #[error("not a station file: {problem} (line {line})")]
    Format { problem: &'static str, line: usize },
    #[error("{}", db::error_for_log(.0))]
    Database(#[from] sqlx::Error),
}

impl From<std::io::Error> for LoadError {
    fn from(error: std::io::Error) -> Self {
        Self::Read(error.kind())
    }
}

/// The first line of the file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Head {
    pub version: Date,
    /// The stations say whether they lie on a motorway (format 2, since 0.19.0).
    pub motorway: bool,
    pub stations: usize,
    pub places: usize,
}

fn parse_head(line: &str) -> Option<Head> {
    let mut columns = line.trim_end().split('\t');
    if columns.next()? != "gefuel-stations" {
        return None;
    }
    let motorway = match columns.next()? {
        "1" => false,
        "2" => true,
        _ => return None,
    };
    let format = time::macros::format_description!("[year]-[month]-[day]");
    Some(Head {
        version: Date::parse(columns.next()?, format).ok()?,
        motorway,
        stations: columns.next()?.parse().ok()?,
        places: columns.next()?.parse().ok()?,
    })
}

/// Reads the first line, and leaves the reader at the second.
fn open(path: &Path) -> Result<(Head, impl BufRead + use<>), LoadError> {
    let mut reader = BufReader::new(GzDecoder::new(File::open(path)?));
    let mut line = String::new();
    reader.read_line(&mut line)?;
    let head = parse_head(&line).ok_or(LoadError::Format {
        problem: "another first line",
        line: 1,
    })?;
    Ok((head, reader))
}

/// Adds a row in `COPY`'s text format; an empty column is `NULL`.
fn push_row(rows: &mut Vec<u8>, columns: &[&str]) {
    for (index, column) in columns.iter().enumerate() {
        if index > 0 {
            rows.push(b'\t');
        }
        if column.is_empty() {
            rows.extend_from_slice(b"\\N");
        }
        for byte in column.bytes() {
            if byte == b'\\' {
                rows.push(b'\\');
            }
            rows.push(byte);
        }
    }
    rows.push(b'\n');
}

/// Whether the text is a coordinate in millionths of a degree.
fn is_micro(text: &str, degrees: i32) -> bool {
    text.parse::<i32>()
        .is_ok_and(|micro| micro.abs() <= degrees * 1_000_000)
}

/// Turns a line into a row of its table. `motorway`: a station has one more column.
fn convert(line: &str, motorway: bool) -> Result<(Table, Vec<u8>), &'static str> {
    let mut row = Vec::with_capacity(line.len() * 2);
    let mut columns: Vec<&str> = line.split('\t').collect();
    let mark = if motorway && columns[0] == "S" {
        columns.pop()
    } else {
        None
    };
    match columns[..] {
        [
            "S",
            id,
            name,
            brand,
            street,
            postcode,
            town,
            nearby,
            country,
            lat,
            lon,
        ] => {
            if id.is_empty() || country.is_empty() || !is_micro(lat, 90) || !is_micro(lon, 180) {
                return Err("a station without its ID, country or place");
            }
            // Unknown is NULL; an old file knows nothing about any station.
            let mark: &[u8] = match mark {
                Some("on") => b"t",
                Some("off") => b"f",
                Some("") | None => b"\\N",
                _ => return Err("a station with an unknown mark"),
            };
            let search = search_words(&[name, brand, street, postcode, town, nearby].join(" "));
            push_row(&mut row, &columns[1..]);
            // Never NULL, also for a station of which nothing is known.
            row.truncate(row.len() - 1);
            row.push(b'\t');
            row.extend_from_slice(search.as_bytes());
            row.push(b'\t');
            row.extend_from_slice(mark);
            row.push(b'\n');
            Ok((Table::Stations, row))
        }
        ["P", id, kind, name, others, country, lat, lon, population] => {
            if id.is_empty()
                || !matches!(kind, "1" | "2" | "3")
                || country.is_empty()
                || !is_micro(lat, 90)
                || !is_micro(lon, 180)
            {
                return Err("a place without its ID, kind, country or place");
            }
            let search = search_words(&format!("{name} {others}"));
            if search.is_empty() {
                return Err("a place without a name");
            }
            push_row(
                &mut row,
                &[id, kind, name, country, lat, lon, population, &search],
            );
            Ok((Table::Places, row))
        }
        _ => Err("an unknown line"),
    }
}

/// Sends the rows in chunks; ends early when nobody listens any more.
fn read_rows(
    head: Head,
    mut reader: impl BufRead,
    rows: &mpsc::Sender<(Table, Vec<u8>)>,
) -> Result<(), LoadError> {
    let mut line = String::new();
    let mut number = 1;
    let mut counts = [0, 0];
    let mut table = Table::Stations;
    let mut chunk = Vec::with_capacity(CHUNK * 2);
    let error = |problem, line| LoadError::Format { problem, line };
    loop {
        line.clear();
        number += 1;
        if reader.read_line(&mut line)? == 0 {
            break;
        }
        let (to, row) = convert(line.trim_end_matches('\n'), head.motorway)
            .map_err(|problem| error(problem, number))?;
        if (to != table || chunk.len() > CHUNK)
            && rows
                .blocking_send((table, std::mem::take(&mut chunk)))
                .is_err()
        {
            return Ok(());
        }
        if table == Table::Places && to == Table::Stations {
            return Err(error("a station after the places", number));
        }
        table = to;
        counts[to as usize] += 1;
        chunk.extend_from_slice(&row);
    }
    if counts != [head.stations, head.places] {
        return Err(error("the numbers in the first line are others", number));
    }
    let _ = rows.blocking_send((table, chunk));
    Ok(())
}

/// Loads the file if it is newer than what is loaded, or as new and only it knows the motorways. True when it was.
pub async fn load(pool: &PgPool, path: &Path) -> Result<bool, LoadError> {
    let opened = path.to_owned();
    let blocking = |error: tokio::task::JoinError| std::io::Error::other(error);
    let (head, reader) = tokio::task::spawn_blocking(move || open(&opened))
        .await
        .map_err(blocking)??;
    let loaded = db::map_stations::loaded(pool).await?;
    if loaded
        .is_some_and(|loaded| (loaded.version, loaded.motorway) >= (head.version, head.motorway))
    {
        return Ok(false);
    }
    let started = std::time::Instant::now();
    // A connection of its own: a statement that takes long is expected here and no reason for a warning.
    let options = (*pool.connect_options())
        .clone()
        .disable_statement_logging();
    let mut connection = options.connect().await?;
    let mut tx = connection.begin().await?;
    if !db::try_job_lock(&mut tx, JobLock::Stations).await? {
        return Ok(false);
    }
    let (sender, mut rows) = mpsc::channel(4);
    let reading = tokio::task::spawn_blocking(move || read_rows(head, reader, &sender));
    db::map_stations::receive(&mut tx, &mut rows).await?;
    // Whatever is wrong with the file, nothing of it is kept.
    reading.await.map_err(blocking)??;
    db::map_stations::take_over(&mut tx, head).await?;
    tx.commit().await?;
    connection.close().await?;
    tracing::info!(
        version = %head.version,
        stations = head.stations,
        places = head.places,
        motorway = head.motorway,
        seconds = started.elapsed().as_secs(),
        "stations loaded"
    );
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_are_folded() {
        for (text, words) in [
            ("Zürich", "zurich"),
            ("  L'Aquila (AQ) ", "l aquila aq"),
            (
                "Coop-Pronto, Rte de Genève 12b",
                "coop pronto rte de geneve 12b",
            ),
            ("Łódź Straße Ærø İzmir", "lodz strasse aero izmir"),
            ("Αθήνα Київ", "αθηνα киів"),
            ("!?", ""),
        ] {
            assert_eq!(search_words(text), words, "{text}");
        }
    }

    #[test]
    fn rows_are_escaped_and_checked() {
        let (table, row) = convert(
            "S\tnode/1\tA\\B\t\tMain 1\t\t\tTown\tCH\t47000000\t-8000000",
            false,
        )
        .unwrap();
        assert_eq!(table, Table::Stations);
        assert_eq!(
            String::from_utf8(row).unwrap(),
            "node/1\tA\\\\B\t\\N\tMain 1\t\\N\t\\N\tTown\tCH\t47000000\t-8000000\ta b main 1 town\t\\N\n"
        );
        let (_, row) = convert("S\tway/2\t\t\t\t\t\t\tCH\t1\t1", false).unwrap();
        assert!(row.ends_with(b"CH\t1\t1\t\t\\N\n"));
        for (mark, stored) in [("on", "t"), ("off", "f"), ("", "\\N")] {
            let line = format!("S\tway/2\t\t\t\t\t\t\tCH\t1\t1\t{mark}");
            let (_, row) = convert(&line, true).unwrap();
            assert!(
                String::from_utf8(row)
                    .unwrap()
                    .ends_with(&format!("\t\t{stored}\n")),
                "{mark}"
            );
            // With a column more or less than its first line promises.
            assert!(convert(&line, false).is_err(), "{mark}");
        }
        for line in [
            "S\tway/2\t\t\t\t\t\t\tCH\t1\t1",
            "S\tway/2\t\t\t\t\t\t\tCH\t1\t1\tyes",
        ] {
            assert!(convert(line, true).is_err(), "{line:?}");
        }
        let (table, row) = convert(
            "P\tnode/3\t1\tGenève\tGenf|Geneva\tCH\t46000000\t6000000\t",
            true,
        )
        .unwrap();
        assert_eq!(table, Table::Places);
        assert!(
            String::from_utf8(row)
                .unwrap()
                .ends_with("\t\\N\tgeneve genf geneva\n")
        );
        for line in [
            "",
            "S\tnode/1",
            "S\t\tName\t\t\t\t\t\tCH\t1\t1",
            "S\tnode/1\tName\t\t\t\t\t\tCH\t91000000\t1",
            "S\tnode/1\tName\t\t\t\t\t\tCH\t1.5\t1",
            "P\tnode/3\t4\tName\t\tCH\t1\t1\t",
            "P\tnode/3\t1\t!\t\tCH\t1\t1\t",
        ] {
            assert!(convert(line, false).is_err(), "{line:?}");
        }
    }

    #[test]
    fn the_first_line() {
        let head = parse_head("gefuel-stations\t1\t2026-12-23\t2\t3\tODbL\n").unwrap();
        assert_eq!((head.stations, head.places, head.motorway), (2, 3, false));
        let head = parse_head("gefuel-stations\t2\t2026-12-23\t2\t3\tODbL\n").unwrap();
        assert!(head.motorway);
        for line in [
            "",
            "gefuel-stations\t3\t2026-12-23\t2\t3",
            "gefuel-stations\t1\tnew\t2\t3",
        ] {
            assert_eq!(parse_head(line), None);
        }
    }
}
