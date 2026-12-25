//! Fetching the map of a country: its tiles are cut out of a map file of the whole world with
//! requests for parts of that file, and written to a small file of the same format.
//!
//! The source is `MAP_SOURCE`, by default the daily builds of Protomaps. They are kept for
//! about a week, so an address with `{date}` is tried with today's date and those before. The
//! requests tell the source this server's address and which country it wants, nothing of a user.

use std::{
    io,
    path::Path,
    sync::atomic::{AtomicU64, Ordering},
    time::Duration,
};

use futures_util::{StreamExt, stream};
use openidconnect::reqwest::{Client, Response, StatusCode, header, redirect::Policy};
use serde::Serialize;
use time::OffsetDateTime;
use tokio::{fs::File, io::AsyncWriteExt};
use utoipa::ToSchema;

use crate::pmtiles::{
    Damaged, Entry, HEAD_BYTES, HEADER_BYTES, Header, PART_MAX, first_id, read_directory,
    write_directories,
};

/// The deepest zoom that is fetched; the app enlarges it for the zooms below.
pub const MAX_ZOOM: u8 = 13;
/// The outlines and measured sizes, made by `scripts/map-countries.py`.
const COUNTRIES: &str = include_str!("map-countries.tsv");
/// The zoom of the ranges in it.
const COUNTRIES_ZOOM: u8 = 12;
/// How many days back a build is looked for.
const DAYS_BACK: i64 = 8;
/// Parts of the source that lie this close are fetched together.
const GAP: u64 = 64 << 10;
/// One request for tiles, and how many run at once: together that much is held in memory.
const REQUEST: u64 = 4 << 20;
const REQUESTS: usize = 4;
const TRIES: u32 = 4;
/// Free space that must be left, for the database and everything else on the disk.
const SPARE: u64 = 500 << 20;
/// More than a country can need; a source that says otherwise is no map.
const ENTRIES_MAX: usize = 1_000_000;

/// Why a download ended without a map.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(as = MapDownloadError)]
pub enum Failure {
    /// No answer, or no build within the last days.
    #[error("source_unavailable")]
    SourceUnavailable,
    /// The answers are not those of a map file.
    #[error("source_unusable")]
    SourceUnusable,
    #[error("not_enough_space")]
    NotEnoughSpace,
    /// The folder cannot be written.
    #[error("cannot_write")]
    CannotWrite,
}

impl From<Damaged> for Failure {
    fn from(error: Damaged) -> Self {
        tracing::warn!(%error, "the source of the map is not usable");
        Self::SourceUnusable
    }
}

impl From<io::Error> for Failure {
    fn from(error: io::Error) -> Self {
        tracing::warn!(error = %error.kind(), "the map cannot be written");
        match error.kind() {
            io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded => Self::NotEnoughSpace,
            _ => Self::CannotWrite,
        }
    }
}

/// A country whose map can be fetched.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Country {
    /// ISO 3166, in capitals.
    pub code: &'static str,
    /// About, as measured once.
    pub megabytes: u64,
    ranges: &'static str,
}

/// All of them, by code.
pub fn countries() -> impl Iterator<Item = Country> {
    COUNTRIES.lines().filter_map(|line| {
        let mut columns = line.split('\t');
        Some(Country {
            code: columns.next().filter(|code| !code.starts_with('#'))?,
            megabytes: columns.next()?.parse().ok()?,
            ranges: columns.next()?,
        })
    })
}

/// Only what is in the list gets any further: the code becomes part of a file name.
#[must_use]
pub fn country(code: &str) -> Option<Country> {
    countries().find(|country| country.code == code)
}

impl Country {
    /// The numbers of its tiles for all zooms down to `max_zoom`: ascending ranges, the
    /// ends not included.
    fn tiles(&self, max_zoom: u8) -> Vec<(u64, u64)> {
        let mut last = 0;
        let ranges: Vec<(u64, u64)> = self
            .ranges
            .split(' ')
            .map(|text| {
                let (gap, more) = text.split_once('.').unwrap_or((text, "0"));
                let number = |text| u64::from_str_radix(text, 36).unwrap_or_default();
                let start = last + number(gap);
                last = start + number(more);
                (start, last)
            })
            .collect();
        let mut tiles: Vec<(u64, u64)> = Vec::new();
        for zoom in 0..=max_zoom {
            for (start, last) in &ranges {
                // On the curve the four tiles below tile n are 4n to 4n+3.
                let (start, end) = if zoom <= COUNTRIES_ZOOM {
                    let up = 2 * (COUNTRIES_ZOOM - zoom);
                    (start >> up, (last >> up) + 1)
                } else {
                    let down = 2 * (zoom - COUNTRIES_ZOOM);
                    (start << down, (last + 1) << down)
                };
                let (start, end) = (first_id(zoom) + start, first_id(zoom) + end);
                match tiles.last_mut() {
                    Some(before) if start <= before.1 => before.1 = before.1.max(end),
                    _ => tiles.push((start, end)),
                }
            }
        }
        tiles
    }
}

/// The parts of `start..end` that are wanted.
fn clip(wanted: &[(u64, u64)], start: u64, end: u64) -> impl Iterator<Item = (u64, u64)> {
    let first = wanted.partition_point(|range| range.1 <= start);
    wanted[first..]
        .iter()
        .take_while(move |range| range.0 < end)
        .map(move |range| (range.0.max(start), range.1.min(end)))
}

/// The file of the whole world.
struct Source {
    client: Client,
    url: String,
    /// It must stay the same file until the end.
    etag: Option<header::HeaderValue>,
}

impl Source {
    /// Finds the newest build and returns it with its first bytes.
    async fn open(address: &str) -> Result<(Self, Vec<u8>), Failure> {
        let client = Client::builder()
            .user_agent("gefuel-map-download")
            .redirect(Policy::none())
            .connect_timeout(Duration::from_secs(15))
            .read_timeout(Duration::from_secs(30))
            .build()
            .map_err(|_| Failure::SourceUnavailable)?;
        let today = OffsetDateTime::now_utc().date();
        for back in 0..DAYS_BACK {
            let day = today.saturating_sub(time::Duration::days(back));
            let date = format!(
                "{:04}{:02}{:02}",
                day.year(),
                u8::from(day.month()),
                day.day()
            );
            let url = address.replace("{date}", &date);
            let fixed = url == address;
            let mut source = Self {
                client: client.clone(),
                url,
                etag: None,
            };
            let mut last = Failure::SourceUnavailable;
            for attempt in 0..TRIES {
                pause(attempt).await;
                match source.request(0, HEAD_BYTES as u64).await {
                    Ok(answer) if answer.status() == StatusCode::PARTIAL_CONTENT => {
                        source.etag = answer.headers().get(header::ETAG).cloned();
                        if let Ok(head) = answer.bytes().await {
                            return Ok((source, head.into()));
                        }
                    }
                    Ok(answer) if answer.status() == StatusCode::NOT_FOUND => break,
                    Ok(answer) => {
                        tracing::warn!(status = answer.status().as_u16(), "no map from the source");
                        last = Failure::SourceUnusable;
                    }
                    Err(_) => last = Failure::SourceUnavailable,
                }
                if attempt + 1 == TRIES {
                    return Err(last);
                }
            }
            if fixed {
                break;
            }
        }
        Err(Failure::SourceUnavailable)
    }

    async fn request(
        &self,
        offset: u64,
        length: u64,
    ) -> Result<Response, openidconnect::reqwest::Error> {
        let range = format!("bytes={offset}-{}", offset + length - 1);
        self.client
            .get(&self.url)
            .header(header::RANGE, range)
            .send()
            .await
    }

    /// A part of the file, with a few tries.
    async fn part(&self, offset: u64, length: u64) -> Result<Vec<u8>, Failure> {
        if length == 0 || length > REQUEST + PART_MAX {
            return Err(Failure::SourceUnusable);
        }
        for attempt in 0..TRIES {
            pause(attempt).await;
            let Ok(mut answer) = self.request(offset, length).await else {
                continue;
            };
            if answer.status().is_server_error() || answer.status() == StatusCode::TOO_MANY_REQUESTS
            {
                continue;
            }
            // Another build under the same address would give a map of two halves.
            if answer.status() != StatusCode::PARTIAL_CONTENT
                || answer.headers().get(header::ETAG) != self.etag.as_ref()
            {
                return Err(Failure::SourceUnusable);
            }
            let wanted = usize::try_from(length).unwrap_or_default();
            let mut bytes = Vec::with_capacity(wanted);
            while let Ok(Some(chunk)) = answer.chunk().await {
                if bytes.len() + chunk.len() > wanted {
                    return Err(Failure::SourceUnusable);
                }
                bytes.extend_from_slice(&chunk);
            }
            if bytes.len() == wanted {
                return Ok(bytes);
            }
        }
        Err(Failure::SourceUnavailable)
    }
}

/// Nothing before the first try, then 1, 4 and 9 seconds.
async fn pause(attempt: u32) {
    tokio::time::sleep(Duration::from_secs(u64::from(attempt * attempt))).await;
}

/// What a download will write.
struct Plan {
    source: Source,
    /// The world's file: where its tiles begin.
    tiles_at: u64,
    /// Header, directories and description of the new file.
    head: Vec<u8>,
    /// The contents to copy, (offset, length) in the source, ascending, each once.
    contents: Vec<(u64, u32)>,
}

impl Plan {
    fn bytes(&self) -> u64 {
        let contents: u64 = self
            .contents
            .iter()
            .map(|(_, length)| u64::from(*length))
            .sum();
        self.head.len() as u64 + contents
    }
}

/// The entries of the wanted tiles, with their places in the source.
async fn wanted_entries(
    source: &Source,
    header: &Header,
    root: Vec<Entry>,
    wanted: &[(u64, u64)],
) -> Result<Vec<Entry>, Failure> {
    let mut found = Vec::new();
    // Directories still to look through, the next one last; a leaf may hold leaves.
    let mut open: Vec<(Entry, u64, u8)> = Vec::new();
    let mut directory = root;
    let (mut end, mut depth) = (u64::MAX, 0);
    loop {
        let mut leaves = Vec::new();
        for (index, entry) in directory.iter().enumerate() {
            let until = directory.get(index + 1).map_or(end, |next| next.id);
            if entry.run == 0 {
                if clip(wanted, entry.id, until).next().is_some() {
                    leaves.push((*entry, until, depth + 1));
                }
                continue;
            }
            let last = entry.id.saturating_add(entry.run.into()).min(until);
            for (start, stop) in clip(wanted, entry.id, last) {
                found.push(Entry {
                    id: start,
                    run: u32::try_from(stop - start).unwrap_or(u32::MAX),
                    ..*entry
                });
            }
        }
        if found.len() + open.len() + leaves.len() > ENTRIES_MAX || depth > 3 {
            return Err(Failure::SourceUnusable);
        }
        open.extend(leaves.into_iter().rev());
        let Some((leaf, until, level)) = open.pop() else {
            return Ok(found);
        };
        let offset = leaf.offset.checked_add(leaf.length.into());
        if offset.is_none_or(|last| last > header.leaves.1) {
            return Err(Failure::SourceUnusable);
        }
        let packed = source
            .part(header.leaves.0 + leaf.offset, leaf.length.into())
            .await?;
        directory = read_directory(&packed)?;
        (end, depth) = (until, level);
    }
}

async fn plan(address: &str, country: Country) -> Result<Plan, Failure> {
    let (source, head) = Source::open(address).await?;
    let header = Header::parse(&head)?;
    let max_zoom = header.max_zoom.min(MAX_ZOOM);
    let root = usize::try_from(header.root.0)
        .ok()
        .zip(usize::try_from(header.root.0 + header.root.1).ok())
        .and_then(|(start, end)| head.get(start..end))
        .ok_or(Failure::SourceUnusable)?;
    let root = read_directory(root)?;
    let metadata = source.part(header.metadata.0, header.metadata.1).await?;

    let wanted = country.tiles(max_zoom);
    let mut entries = wanted_entries(&source, &header, root, &wanted).await?;
    let mut contents: Vec<(u64, u32)> = entries
        .iter()
        .map(|entry| (entry.offset, entry.length))
        .collect();
    contents.sort_unstable();
    contents.dedup();
    let mut offsets = Vec::with_capacity(contents.len());
    let mut size = 0_u64;
    for (offset, length) in &contents {
        if offset
            .checked_add(u64::from(*length))
            .is_none_or(|end| end > header.tiles.1)
        {
            return Err(Failure::SourceUnusable);
        }
        offsets.push(size);
        size += u64::from(*length);
    }
    if entries.is_empty() {
        return Err(Failure::SourceUnusable);
    }
    for entry in &mut entries {
        let at = contents
            .binary_search(&(entry.offset, entry.length))
            .map_err(|_| Failure::SourceUnusable)?;
        entry.offset = offsets[at];
    }
    let (root, leaves) = write_directories(&entries)?;
    let mut at = HEADER_BYTES as u64;
    let mut next = |length: usize| {
        let part = (at, length as u64);
        at += length as u64;
        part
    };
    let new = Header {
        root: next(root.len()),
        metadata: next(metadata.len()),
        leaves: next(leaves.len()),
        tiles: (at, size),
        counts: [
            entries.iter().map(|entry| u64::from(entry.run)).sum(),
            entries.len() as u64,
            contents.len() as u64,
        ],
        min_zoom: header.min_zoom,
        max_zoom,
        place: header.place,
    };
    Ok(Plan {
        source,
        tiles_at: header.tiles.0,
        head: [new.bytes(), root, metadata, leaves].concat(),
        contents,
    })
}

/// How far a download is, in bytes of the file; `total` is 0 until it is known.
#[derive(Debug, Default)]
pub struct Progress {
    pub done: AtomicU64,
    pub total: AtomicU64,
}

/// Free space in the folder, for a user without privileges.
pub fn free_bytes(folder: &Path) -> io::Result<u64> {
    let about = rustix::fs::statvfs(folder)?;
    Ok(about.f_bavail.saturating_mul(about.f_frsize))
}

fn fits(needed: u64, free: u64) -> bool {
    free.checked_sub(needed).is_some_and(|left| left >= SPARE)
}

/// Fetches the map of a country into a new file at `path`. The caller deletes it when this
/// fails or is broken off, and gives it its name when it is whole.
pub async fn download(
    address: &str,
    country: Country,
    path: &Path,
    progress: &Progress,
) -> Result<(), Failure> {
    let plan = plan(address, country).await?;
    let folder = path.parent().unwrap_or(path);
    if !fits(plan.bytes(), free_bytes(folder)?) {
        return Err(Failure::NotEnoughSpace);
    }
    progress.total.store(plan.bytes(), Ordering::Relaxed);
    let mut file = File::create(path).await?;
    copy(&plan, &mut file, progress).await
}

/// Splits the contents into parts for one request each: as many as lie close together, but
/// not too much at once.
fn together(contents: &[(u64, u32)]) -> impl Iterator<Item = &[(u64, u32)]> {
    let mut first = None;
    contents.chunk_by(move |(offset, length), (next, next_length)| {
        let start = *first.get_or_insert(*offset);
        let close = *next <= offset + u64::from(*length) + GAP
            && next + u64::from(*next_length) - start <= REQUEST;
        if !close {
            first = Some(*next);
        }
        close
    })
}

/// Fetches contents that lie close together, without what lies between them.
async fn tiles(plan: &Plan, contents: Vec<(u64, u32)>) -> Result<Vec<u8>, Failure> {
    let ends = contents
        .iter()
        .map(|(offset, length)| offset + u64::from(*length));
    let (Some((start, _)), Some(end)) = (contents.first(), ends.max()) else {
        return Ok(Vec::new());
    };
    let bytes = plan.source.part(plan.tiles_at + start, end - start).await?;
    let mut kept = Vec::with_capacity(bytes.len());
    for (offset, length) in &contents {
        let from = usize::try_from(offset - start).unwrap_or(usize::MAX);
        let part = bytes
            .get(from..)
            .and_then(|bytes| bytes.get(..usize::try_from(*length).ok()?))
            .ok_or(Failure::SourceUnusable)?;
        kept.extend_from_slice(part);
    }
    Ok(kept)
}

async fn copy(plan: &Plan, file: &mut File, progress: &Progress) -> Result<(), Failure> {
    let written = |bytes: usize| progress.done.fetch_add(bytes as u64, Ordering::Relaxed);
    file.write_all(&plan.head).await?;
    written(plan.head.len());
    // In the order of the file, whichever answer comes first.
    let mut parts = stream::iter(together(&plan.contents).map(<[_]>::to_vec))
        .map(|contents| tiles(plan, contents))
        .buffered(REQUESTS);
    while let Some(part) = parts.next().await {
        let part = part?;
        file.write_all(&part).await?;
        written(part.len());
    }
    // The last write tells only here whether it worked.
    file.flush().await?;
    file.sync_all().await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pmtiles::tile_id;

    #[test]
    fn every_country_has_its_tiles() {
        assert!(countries().count() > 50);
        for one in countries() {
            let tiles = one.tiles(MAX_ZOOM);
            assert!(tiles.is_sorted_by(|a, b| a.1 < b.0), "{}", one.code);
            assert_eq!(tiles[0].0, 0, "{}: the world is in it", one.code);
            assert!(tiles[tiles.len() - 1].1 <= first_id(MAX_ZOOM + 1));
            assert_eq!(country(one.code), Some(one));
        }
        for code in ["", "ch", "XX", "../CH", "#", "CH "] {
            assert_eq!(country(code), None, "{code}");
        }
        // Bern, and Milan.
        let has = |code, z, x, y| {
            let id = tile_id(z, x, y).unwrap();
            let tiles = country(code).unwrap().tiles(MAX_ZOOM);
            clip(&tiles, id, id + 1).next().is_some()
        };
        for (code, bern, milan) in [
            ("CH", true, false),
            ("IT", false, true),
            ("LI", false, false),
        ] {
            assert_eq!(has(code, 13, 4265, 2883), bern, "{code}");
            assert_eq!(has(code, 13, 4305, 2931), milan, "{code}");
        }
    }

    #[test]
    fn ranges_are_clipped() {
        let wanted = [(2, 4), (6, 7), (10, 20)];
        let clipped = |start, end| clip(&wanted, start, end).collect::<Vec<_>>();
        assert_eq!(clipped(0, 100), wanted);
        assert_eq!(clipped(3, 12), [(3, 4), (6, 7), (10, 12)]);
        assert_eq!(clipped(4, 6), []);
        assert_eq!(clipped(20, 21), []);
    }

    #[test]
    fn close_contents_are_fetched_together() {
        let sizes =
            |contents: &[(u64, u32)]| together(contents).map(<[_]>::len).collect::<Vec<_>>();
        assert_eq!(
            sizes(&[(0, 10), (10, 10), (20 + GAP, 10), (31 + 2 * GAP, 5)]),
            [3, 1]
        );
        // Forty of a quarter of a megabyte: never more than one request takes.
        let many: Vec<(u64, u32)> = (0..40).map(|n| (7 + n * (1 << 18), 1 << 18)).collect();
        assert_eq!(sizes(&many), [16, 16, 8]);
        assert_eq!(sizes(&[(0, 8 << 20), (8 << 20, 1)]), [1, 1]);
    }

    #[test]
    fn some_space_always_stays_free() {
        assert!(fits(100, SPARE + 100));
        assert!(!fits(100, SPARE + 99));
        assert!(!fits(100, 50));
    }

    /// `/dev/full` answers every write as a full disk does.
    #[tokio::test]
    async fn a_full_disk_is_told_as_such() {
        let plan = Plan {
            source: Source {
                client: Client::new(),
                url: String::new(),
                etag: None,
            },
            tiles_at: 0,
            head: vec![0; 100],
            contents: Vec::new(),
        };
        let mut file = File::options().write(true).open("/dev/full").await.unwrap();
        let result = copy(&plan, &mut file, &Progress::default()).await;
        assert_eq!(result, Err(Failure::NotEnoughSpace));
    }

    /// Prints the second column of `map-countries.tsv`: asks the real source, but reads only
    /// its directories. `./dev cargo test -p gefuel --lib how_large -- --ignored --nocapture`
    #[tokio::test]
    #[ignore = "a measurement that needs the internet"]
    async fn how_large_the_maps_are() {
        for one in countries() {
            let plan = plan(crate::config::DEFAULT_MAP_SOURCE, one).await.unwrap();
            println!("{}\t{}", one.code, plan.bytes().div_ceil(1_000_000));
        }
    }
}
