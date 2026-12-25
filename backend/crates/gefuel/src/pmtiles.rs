//! Map files in the format `PMTiles`, version 3 (<https://github.com/protomaps/PMTiles>): one file
//! with many small vector tiles, found through directories. Reading them, and what
//! writing a smaller one needs ([`crate::map_download`]).
//!
//! Files are read with ordinary reads, never mapped into memory: the app has little of it,
//! and a file can be far larger. Every number in a file is checked before it is used.

use std::{
    fs::File,
    io::{self, Read, Write},
    os::unix::fs::FileExt,
    path::Path,
};

use flate2::{Compression, read::GzDecoder, write::GzEncoder};

pub const HEADER_BYTES: usize = 127;
/// Header and root directory lie within the first 16 KiB.
pub const HEAD_BYTES: usize = 16 << 10;
/// The largest leaf directory (compressed), metadata and tile that are read; real ones
/// are far smaller.
pub const PART_MAX: u64 = 8 << 20;
/// Entries of a leaf directory that is written.
const LEAF_ENTRIES: usize = 4096;
/// The largest directory, unpacked.
const DIRECTORY_MAX: u64 = 4 << 20;
/// The deepest zoom the format's numbers are used for here.
pub const ZOOM_MAX: u8 = 15;

/// The file is none that can be used.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("not a usable map file: {0}")]
pub struct Damaged(pub &'static str);

/// The number of a tile: those of the zooms above it first, then along the Hilbert curve.
#[must_use]
pub fn tile_id(z: u8, x: u32, y: u32) -> Option<u64> {
    if z > ZOOM_MAX || x >> z != 0 || y >> z != 0 {
        return None;
    }
    let (mut x, mut y) = (u64::from(x), u64::from(y));
    let mut id = first_id(z);
    let mut side = (1_u64 << z) >> 1;
    while side > 0 {
        let (right, low) = (x & side != 0, y & side != 0);
        id += side * side * ((3 * u64::from(right)) ^ u64::from(low));
        x &= side - 1;
        y &= side - 1;
        if !low {
            if right {
                x = side - 1 - x;
                y = side - 1 - y;
            }
            std::mem::swap(&mut x, &mut y);
        }
        side >>= 1;
    }
    Some(id)
}

/// The number of the first tile of a zoom.
#[must_use]
pub fn first_id(z: u8) -> u64 {
    ((1_u64 << (2 * z)) - 1) / 3
}

/// What is read of the header, and written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Header {
    /// Where the parts are: (offset, length).
    pub root: (u64, u64),
    pub metadata: (u64, u64),
    pub leaves: (u64, u64),
    pub tiles: (u64, u64),
    /// Tiles, entries of the directories, distinct contents.
    pub counts: [u64; 3],
    pub min_zoom: u8,
    pub max_zoom: u8,
    /// Bounds and centre as they stand in the file; the app does not use them.
    pub place: [u8; 25],
}

impl Header {
    /// Only what this app can use: vector tiles, everything packed with gzip, and the tiles
    /// in the order of their numbers.
    pub fn parse(bytes: &[u8]) -> Result<Self, Damaged> {
        if bytes.len() < HEADER_BYTES || &bytes[..7] != b"PMTiles" || bytes[7] != 3 {
            return Err(Damaged("another format"));
        }
        if bytes[96..100] != [1, 2, 2, 1] {
            return Err(Damaged("no gzip vector tiles in order"));
        }
        let number = |at: usize| {
            let mut eight = [0; 8];
            eight.copy_from_slice(&bytes[at..at + 8]);
            u64::from_le_bytes(eight)
        };
        let part = |at| (number(at), number(at + 8));
        let mut place = [0; 25];
        place.copy_from_slice(&bytes[102..127]);
        let header = Self {
            root: part(8),
            metadata: part(24),
            leaves: part(40),
            tiles: part(56),
            counts: [number(72), number(80), number(88)],
            min_zoom: bytes[100],
            max_zoom: bytes[101],
            place,
        };
        let ends = [header.root, header.metadata, header.leaves, header.tiles]
            .map(|(offset, length)| offset.checked_add(length));
        if ends.contains(&None)
            || ends[0] > Some(HEAD_BYTES as u64)
            || header.metadata.1 > PART_MAX
            || header.max_zoom > ZOOM_MAX
        {
            return Err(Damaged("impossible numbers in the header"));
        }
        Ok(header)
    }

    #[must_use]
    pub fn bytes(&self) -> Vec<u8> {
        let mut bytes = b"PMTiles\x03".to_vec();
        for (offset, length) in [self.root, self.metadata, self.leaves, self.tiles] {
            bytes.extend(offset.to_le_bytes());
            bytes.extend(length.to_le_bytes());
        }
        for count in self.counts {
            bytes.extend(count.to_le_bytes());
        }
        bytes.extend([1, 2, 2, 1, self.min_zoom, self.max_zoom]);
        bytes.extend(self.place);
        bytes
    }
}

/// One line of a directory: `run` tiles from `id` on that share one content, or, with a
/// run of 0, the leaf directory with the tiles from `id` on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Entry {
    pub id: u64,
    pub run: u32,
    pub offset: u64,
    pub length: u32,
}

/// Unpacks gzip, at most `max` bytes.
pub fn unzip(bytes: &[u8], max: u64) -> Result<Vec<u8>, Damaged> {
    let mut plain = Vec::new();
    GzDecoder::new(bytes)
        .take(max + 1)
        .read_to_end(&mut plain)
        .map_err(|_| Damaged("a part that cannot be unpacked"))?;
    if plain.len() as u64 > max {
        return Err(Damaged("a part that is too large"));
    }
    Ok(plain)
}

fn zip(plain: &[u8]) -> Vec<u8> {
    let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
    // Writing to memory does not fail.
    let _ = encoder.write_all(plain);
    encoder.finish().unwrap_or_default()
}

fn take_varint(bytes: &mut &[u8]) -> Option<u64> {
    let mut value = 0_u64;
    for shift in (0..64).step_by(7) {
        let (byte, rest) = bytes.split_first()?;
        *bytes = rest;
        value |= u64::from(byte & 0x7f) << shift;
        if byte & 0x80 == 0 {
            return Some(value);
        }
    }
    None
}

fn push_varint(bytes: &mut Vec<u8>, mut value: u64) {
    while value >= 0x80 {
        bytes.push(value.to_le_bytes()[0] | 0x80);
        value >>= 7;
    }
    bytes.push(value.to_le_bytes()[0]);
}

/// Reads a packed directory: entries in ascending order.
pub fn read_directory(packed: &[u8]) -> Result<Vec<Entry>, Damaged> {
    let plain = unzip(packed, DIRECTORY_MAX)?;
    parse_directory(&plain).ok_or(Damaged("a directory that makes no sense"))
}

fn parse_directory(plain: &[u8]) -> Option<Vec<Entry>> {
    let rest = &mut &*plain;
    let count = usize::try_from(take_varint(rest)?).ok()?;
    // Four numbers of at least one byte each.
    if count > rest.len() / 4 {
        return None;
    }
    let mut entries = Vec::with_capacity(count);
    let mut id = 0_u64;
    for index in 0..count {
        let step = take_varint(rest)?;
        if index > 0 && step == 0 {
            return None;
        }
        id = id.checked_add(step)?;
        entries.push(Entry {
            id,
            run: 0,
            offset: 0,
            length: 0,
        });
    }
    for entry in &mut entries {
        entry.run = take_varint(rest)?.try_into().ok()?;
    }
    for entry in &mut entries {
        entry.length = take_varint(rest)?.try_into().ok()?;
        if entry.length == 0 || u64::from(entry.length) > PART_MAX {
            return None;
        }
    }
    let mut next = 0_u64;
    for (index, entry) in entries.iter_mut().enumerate() {
        entry.offset = match take_varint(rest)? {
            0 if index > 0 => next,
            0 => return None,
            offset => offset - 1,
        };
        next = entry.offset.checked_add(entry.length.into())?;
    }
    Some(entries)
}

fn write_directory(entries: &[Entry]) -> Vec<u8> {
    let mut plain = Vec::new();
    push_varint(&mut plain, entries.len() as u64);
    let mut last = 0;
    for entry in entries {
        push_varint(&mut plain, entry.id - last);
        last = entry.id;
    }
    for entry in entries {
        push_varint(&mut plain, entry.run.into());
    }
    for entry in entries {
        push_varint(&mut plain, entry.length.into());
    }
    let mut next = None;
    for entry in entries {
        let follows = next == Some(entry.offset);
        push_varint(&mut plain, if follows { 0 } else { entry.offset + 1 });
        next = Some(entry.offset + u64::from(entry.length));
    }
    zip(&plain)
}

/// The packed root directory and leaf directories for the entries.
pub fn write_directories(entries: &[Entry]) -> Result<(Vec<u8>, Vec<u8>), Damaged> {
    let root = write_directory(entries);
    if root.len() <= HEAD_BYTES - HEADER_BYTES {
        return Ok((root, Vec::new()));
    }
    let mut leaves = Vec::new();
    let mut pointers = Vec::new();
    for chunk in entries.chunks(LEAF_ENTRIES) {
        let leaf = write_directory(chunk);
        pointers.push(Entry {
            id: chunk[0].id,
            run: 0,
            offset: leaves.len() as u64,
            length: leaf
                .len()
                .try_into()
                .map_err(|_| Damaged("too many tiles"))?,
        });
        leaves.extend(leaf);
    }
    let root = write_directory(&pointers);
    if root.len() > HEAD_BYTES - HEADER_BYTES {
        return Err(Damaged("too many tiles"));
    }
    Ok((root, leaves))
}

/// The entry that holds a tile, or the leaf directory it would be in.
fn find(entries: &[Entry], id: u64) -> Option<Entry> {
    let after = entries.partition_point(|entry| entry.id <= id);
    let entry = *entries.get(after.checked_sub(1)?)?;
    (entry.run == 0 || id < entry.id + u64::from(entry.run)).then_some(entry)
}

/// Where a tile lies in its file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Place {
    offset: u64,
    length: u32,
}

/// An open map file. It stays readable when another one takes its name, or it is deleted.
pub struct Archive {
    file: File,
    header: Header,
    root: Vec<Entry>,
    metadata: serde_json::Value,
    bytes: u64,
}

fn read(file: &File, (offset, length): (u64, u64)) -> io::Result<Vec<u8>> {
    if length > PART_MAX {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut bytes = vec![0; usize::try_from(length).unwrap_or_default()];
    file.read_exact_at(&mut bytes, offset)?;
    Ok(bytes)
}

impl Archive {
    /// Opens a file and checks that it is whole, as far as that can be seen without reading all of it.
    pub fn open(path: &Path) -> Result<Self, Damaged> {
        let unreadable = |_| Damaged("it cannot be read");
        let file = File::open(path).map_err(unreadable)?;
        let about = file.metadata().map_err(unreadable)?;
        let head = read(&file, (0, about.len().min(HEAD_BYTES as u64))).map_err(unreadable)?;
        let header = Header::parse(&head)?;
        for (offset, length) in [header.root, header.metadata, header.leaves, header.tiles] {
            if offset + length > about.len() {
                return Err(Damaged("a part of it is missing"));
            }
        }
        let root = read(&file, header.root).map_err(unreadable)?;
        let packed = read(&file, header.metadata).map_err(unreadable)?;
        let metadata = serde_json::from_slice(&unzip(&packed, PART_MAX)?)
            .map_err(|_| Damaged("its description cannot be read"))?;
        Ok(Self {
            root: read_directory(&root)?,
            file,
            header,
            metadata,
            bytes: about.len(),
        })
    }

    #[must_use]
    pub fn bytes(&self) -> u64 {
        self.bytes
    }

    #[must_use]
    pub fn max_zoom(&self) -> u8 {
        self.header.max_zoom
    }

    /// The date of the `OpenStreetMap` data, as Protomaps' files tell it.
    #[must_use]
    pub fn data_date(&self) -> Option<&str> {
        let time = self.metadata["planetiler:osm:osmosisreplicationtime"].as_str()?;
        time.get(..10)
    }

    /// Finds a tile. `None`: this file has none there.
    pub fn find(&self, id: u64) -> io::Result<Option<Place>> {
        let mut leaf;
        let mut entries = &self.root;
        // The root, and leaves below leaves if need be.
        for _ in 0..4 {
            let Some(entry) = find(entries, id) else {
                return Ok(None);
            };
            if entry.run > 0 {
                return Ok(Some(Place {
                    offset: entry.offset,
                    length: entry.length,
                }));
            }
            let part = self.within(self.header.leaves, entry.offset, entry.length)?;
            leaf = read_directory(&part).map_err(io::Error::other)?;
            entries = &leaf;
        }
        Err(io::ErrorKind::InvalidData.into())
    }

    /// The tile as it lies in the file: a vector tile packed with gzip.
    pub fn tile(&self, place: Place) -> io::Result<Vec<u8>> {
        self.within(self.header.tiles, place.offset, place.length)
    }

    fn within(&self, part: (u64, u64), offset: u64, length: u32) -> io::Result<Vec<u8>> {
        let length = u64::from(length);
        if offset.checked_add(length).is_none_or(|end| end > part.1) {
            return Err(io::ErrorKind::InvalidData.into());
        }
        read(&self.file, (part.0 + offset, length))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tiles_are_numbered_along_the_curve() {
        // The examples of the specification.
        for ((z, x, y), id) in [
            ((0, 0, 0), 0),
            ((1, 0, 0), 1),
            ((1, 0, 1), 2),
            ((1, 1, 1), 3),
            ((1, 1, 0), 4),
            ((2, 0, 0), 5),
            ((12, 3423, 1763), 19_078_479),
        ] {
            assert_eq!(tile_id(z, x, y), Some(id), "{z}/{x}/{y}");
        }
        for (z, x, y) in [
            (0, 1, 0),
            (3, 0, 8),
            (13, u32::MAX, 0),
            (16, 0, 0),
            (255, 0, 0),
        ] {
            assert_eq!(tile_id(z, x, y), None, "{z}/{x}/{y}");
        }
        // The four below a tile follow each other: the countries' ranges rely on it.
        let on_curve = |z, x, y| tile_id(z, x, y).unwrap() - first_id(z);
        for (x, y) in [(0, 0), (5, 9), (31, 2)] {
            let parent = on_curve(5, x, y);
            for (right, low) in [(0, 0), (0, 1), (1, 0), (1, 1)] {
                assert_eq!(on_curve(6, 2 * x + right, 2 * y + low) / 4, parent);
            }
        }
    }

    fn entry(id: u64, run: u32, offset: u64, length: u32) -> Entry {
        Entry {
            id,
            run,
            offset,
            length,
        }
    }

    #[test]
    fn directories_come_back_as_they_were_written() {
        // Contents that follow each other, a repeated one and a gap.
        let entries = [
            entry(0, 1, 0, 300),
            entry(1, 3, 300, 20),
            entry(9, 1, 0, 300),
            entry(1 << 40, 70_000, 5_000_000_000, 1),
        ];
        assert_eq!(read_directory(&write_directory(&entries)).unwrap(), entries);
        assert_eq!(find(&entries, 3), Some(entries[1]));
        assert_eq!(find(&entries, 4), None);
        assert_eq!(find(&entries, (1 << 40) + 69_999), Some(entries[3]));

        let many: Vec<Entry> = (0..200_000)
            .map(|n| {
                entry(
                    n * 3,
                    1,
                    n * 7919 % 100_000_000,
                    u32::try_from(n % 90_000 + 1).unwrap(),
                )
            })
            .collect();
        let (root, leaves) = write_directories(&many).unwrap();
        assert!(root.len() <= HEAD_BYTES - HEADER_BYTES);
        let mut back = Vec::new();
        for leaf in read_directory(&root).unwrap() {
            assert_eq!(leaf.run, 0);
            let start = usize::try_from(leaf.offset).unwrap();
            let end = start + usize::try_from(leaf.length).unwrap();
            back.extend(read_directory(&leaves[start..end]).unwrap());
        }
        assert_eq!(back, many);
    }

    #[test]
    fn nonsense_is_refused() {
        assert!(read_directory(b"").is_err());
        assert!(read_directory(b"no gzip").is_err());
        for plain in [
            // Nothing, a huge count, a number without an end, an empty tile, a first
            // offset that follows nothing.
            &[][..],
            &[0xff, 0xff, 0xff, 0xff, 0x0f, 1, 1, 1],
            &[1, 0x80, 0x80, 0x80],
            &[1, 0, 1, 0, 1],
            &[1, 0, 1, 1, 0],
        ] {
            assert!(read_directory(&zip(plain)).is_err(), "{plain:?}");
        }
        let header = Header {
            root: (127, 100),
            metadata: (300, 10),
            leaves: (310, 0),
            tiles: (310, 1000),
            counts: [1, 1, 1],
            min_zoom: 0,
            max_zoom: 13,
            place: [7; 25],
        };
        assert_eq!(Header::parse(&header.bytes()).unwrap(), header);
        assert_eq!(header.bytes().len(), HEADER_BYTES);
        for wrong in [
            Header {
                root: (127, 20_000),
                ..header
            },
            Header {
                tiles: (u64::MAX, 2),
                ..header
            },
            Header {
                metadata: (300, 1 << 30),
                ..header
            },
            Header {
                max_zoom: 16,
                ..header
            },
        ] {
            assert!(Header::parse(&wrong.bytes()).is_err(), "{wrong:?}");
        }
        let mut raster = header.bytes();
        raster[99] = 2;
        assert!(Header::parse(&raster).is_err());
    }
}
