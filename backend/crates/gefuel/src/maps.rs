//! The maps of single countries on this server: a folder (`MAP_DIR`) with one file per
//! country, e.g. `CH.pmtiles`, and the downloads that fill it.
//!
//! - A country is there when its file has its name. A download writes beside it
//!   (`CH.pmtiles.part`) and renames at the end, so a half file is never used; what a stop of
//!   the app leaves behind is deleted at the next start. One process uses a folder.
//! - The countries overlap at the borders and all hold the whole world at low zooms. Every tile is a
//!   whole one, so the first file that has it answers.
//! - Downloads run one after the other. Their progress is only in memory.

use std::{
    collections::BTreeMap,
    io,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard, PoisonError, atomic::Ordering},
};

use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use tokio::{sync::Semaphore, task::AbortHandle};
use utoipa::ToSchema;

use crate::{
    db,
    map_download::{self, Country, Failure, Progress, country},
    pmtiles::{Archive, Damaged, Place},
};

const ENDING: &str = ".pmtiles";
const PART_ENDING: &str = ".pmtiles.part";
/// Tiles read at once: each takes a thread and the memory for one tile and one directory.
const READS: usize = 16;

/// The picture behind the stations on the map (`instance_settings.map_picture`, or fixed by
/// `MAP_PICTURE`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum MapPicture {
    /// A list only.
    #[default]
    None,
    /// From the maps on this server.
    Own,
    /// Live from `OpenStreetMap`: every user's browser asks its server, which learns their
    /// address and the area they look at.
    Osm,
}

impl MapPicture {
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "none" => Some(Self::None),
            "own" => Some(Self::Own),
            "osm" => Some(Self::Osm),
            _ => None,
        }
    }

    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Own => "own",
            Self::Osm => "osm",
        }
    }
}

/// The picture as last read, for what is decided too often to ask the database: the tiles
/// and the security headers.
#[derive(Debug, Default)]
pub struct ChosenPicture {
    fixed: Option<MapPicture>,
    last: Mutex<MapPicture>,
}

impl ChosenPicture {
    #[must_use]
    pub fn new(fixed: Option<MapPicture>) -> Self {
        Self {
            fixed,
            last: Mutex::new(fixed.unwrap_or_default()),
        }
    }

    /// The one from the environment, which an admin cannot change.
    #[must_use]
    pub fn fixed(&self) -> Option<MapPicture> {
        self.fixed
    }

    #[must_use]
    pub fn get(&self) -> MapPicture {
        *self.last.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Takes over the stored one, unless another is fixed; returns the one that counts.
    pub fn set(&self, stored: &str) -> MapPicture {
        let picture = self.fixed.or(MapPicture::parse(stored)).unwrap_or_default();
        *self.last.lock().unwrap_or_else(PoisonError::into_inner) = picture;
        picture
    }

    /// Reads it from the database.
    pub async fn refresh(&self, pool: &PgPool) -> Result<MapPicture, sqlx::Error> {
        Ok(self.set(&db::instance::map_picture(pool).await?))
    }
}

/// What can be done with the folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(as = MapFolder)]
pub enum Folder {
    /// `MAP_DIR` is not set, or there is no such folder: the volume is missing.
    Missing,
    /// Maps in it are used, but none can be fetched or removed.
    ReadOnly,
    Ready,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DownloadState {
    /// Another one runs first.
    Waiting,
    Running,
    Failed(Failure),
}

struct Download {
    state: DownloadState,
    progress: Arc<Progress>,
    task: AbortHandle,
    /// Tells it from a later one of the same country.
    number: u64,
}

/// A country's map and what happens to it, for the administration.
pub struct CountryStatus {
    pub code: String,
    /// `None`: not in the list, the file was put there by hand.
    pub country: Option<Country>,
    pub map: Option<Result<Arc<Archive>, Damaged>>,
    pub download: Option<(DownloadState, u64, u64)>,
}

#[derive(Default)]
struct Inside {
    maps: BTreeMap<String, Result<Arc<Archive>, Damaged>>,
    downloads: BTreeMap<String, Download>,
    started: u64,
}

pub struct Maps {
    folder: Option<PathBuf>,
    source: String,
    inside: Mutex<Inside>,
    /// Whose turn it is to download, in the order of asking.
    turn: tokio::sync::Mutex<()>,
    reads: Semaphore,
}

/// Deletes the unfinished file, also when the download is broken off.
struct Part(PathBuf);

impl Drop for Part {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// The code in a file name like `CH.pmtiles`.
fn code_of(name: &str) -> Option<&str> {
    let code = name.strip_suffix(ENDING)?;
    (code.len() == 2 && code.bytes().all(|byte| byte.is_ascii_uppercase())).then_some(code)
}

fn read_folder(folder: &Path) -> BTreeMap<String, Result<Arc<Archive>, Damaged>> {
    let entries = std::fs::read_dir(folder).into_iter().flatten().flatten();
    entries
        .filter_map(|entry| {
            let name = entry.file_name();
            let code = code_of(name.to_str()?)?.to_owned();
            let map = Archive::open(&entry.path()).map(Arc::new);
            if let Err(error) = &map {
                tracing::warn!(country = code, %error, "a map is not used");
            }
            Some((code, map))
        })
        .collect()
}

impl Maps {
    /// Looks through the folder; whatever is wrong with it, the app starts.
    #[must_use]
    pub fn new(folder: Option<PathBuf>, source: String) -> Self {
        let folder = folder.filter(|folder| folder.is_dir());
        if let Some(folder) = &folder {
            for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
                if entry.file_name().to_string_lossy().ends_with(PART_ENDING) {
                    let _ = std::fs::remove_file(entry.path());
                }
            }
        }
        let maps = folder.as_deref().map_or_default(read_folder);
        Self {
            folder,
            source,
            inside: Mutex::new(Inside {
                maps,
                ..Inside::default()
            }),
            turn: tokio::sync::Mutex::new(()),
            reads: Semaphore::new(READS),
        }
    }

    fn inside(&self) -> MutexGuard<'_, Inside> {
        self.inside.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Whether the folder is there and can be written, and its free space.
    #[must_use]
    pub fn folder(&self) -> (Folder, Option<u64>) {
        let Some(folder) = self.folder.as_deref().filter(|folder| folder.is_dir()) else {
            return (Folder::Missing, None);
        };
        let trial = Part(folder.join(format!("trial{PART_ENDING}")));
        let state = match std::fs::write(&trial.0, b"") {
            Ok(()) => Folder::Ready,
            Err(_) => Folder::ReadOnly,
        };
        (state, map_download::free_bytes(folder).ok())
    }

    /// The host of the source, for the administration.
    #[must_use]
    pub fn source_host(&self) -> String {
        openidconnect::url::Url::parse(&self.source)
            .ok()
            .and_then(|url| url.host_str().map(str::to_owned))
            .unwrap_or_default()
    }

    /// Every country in the list, and files of others that were put into the folder by hand.
    /// Reads the folder again, so such a file is found without a restart. Blocks.
    #[must_use]
    pub fn status(&self) -> Vec<CountryStatus> {
        let mut inside = self.inside();
        if let Some(folder) = &self.folder {
            inside.maps = read_folder(folder);
        }
        let mut found: BTreeMap<String, Option<Country>> = inside
            .maps
            .keys()
            .map(|code| (code.clone(), None))
            .collect();
        found.extend(map_download::countries().map(|one| (one.code.to_owned(), Some(one))));
        found
            .into_iter()
            .map(|(code, country)| CountryStatus {
                country,
                map: inside.maps.get(&code).cloned(),
                download: inside.downloads.get(&code).map(|download| {
                    (
                        download.state,
                        download.progress.done.load(Ordering::Relaxed),
                        download.progress.total.load(Ordering::Relaxed),
                    )
                }),
                code,
            })
            .collect()
    }

    /// The usable maps, by country.
    #[must_use]
    pub fn usable(&self) -> Vec<(String, Arc<Archive>)> {
        let inside = self.inside();
        let usable = inside.maps.iter();
        usable
            .filter_map(|(code, map)| Some((code.clone(), map.as_ref().ok()?.clone())))
            .collect()
    }

    /// Starts fetching a country's map, a newer one also when it is there. False: it is
    /// already being fetched.
    pub fn start(self: &Arc<Self>, country: Country) -> bool {
        let Some(folder) = self.folder.clone() else {
            return false;
        };
        let mut inside = self.inside();
        let before = inside.downloads.get(country.code);
        if before.is_some_and(|download| !matches!(download.state, DownloadState::Failed(_))) {
            return false;
        }
        inside.started += 1;
        let number = inside.started;
        let progress = Arc::new(Progress::default());
        let (maps, shown) = (Arc::clone(self), Arc::clone(&progress));
        // It cannot get to the list before it is in there: the list is locked.
        let task = tokio::spawn(async move {
            let _turn = maps.turn.lock().await;
            maps.set_state(country.code, number, DownloadState::Running);
            let result = maps.fetch(&folder, country, &shown).await;
            maps.finish(country.code, number, result);
        });
        inside.downloads.insert(
            country.code.to_owned(),
            Download {
                state: DownloadState::Waiting,
                progress,
                task: task.abort_handle(),
                number,
            },
        );
        true
    }

    async fn fetch(
        &self,
        folder: &Path,
        country: Country,
        progress: &Progress,
    ) -> Result<Arc<Archive>, Failure> {
        let part = Part(folder.join(format!("{}{PART_ENDING}", country.code)));
        tracing::info!(country = country.code, "fetching a map");
        map_download::download(&self.source, country, &part.0, progress).await?;
        // What was written must be usable before it replaces anything.
        let map = Archive::open(&part.0)?;
        std::fs::rename(&part.0, folder.join(format!("{}{ENDING}", country.code)))?;
        Ok(Arc::new(map))
    }

    fn set_state(&self, code: &str, number: u64, state: DownloadState) {
        let mut inside = self.inside();
        if let Some(download) = inside.downloads.get_mut(code)
            && download.number == number
        {
            download.state = state;
        }
    }

    fn finish(&self, code: &str, number: u64, result: Result<Arc<Archive>, Failure>) {
        match result {
            Ok(map) => {
                tracing::info!(country = code, bytes = map.bytes(), "a map is there");
                let mut inside = self.inside();
                inside.maps.insert(code.to_owned(), Ok(map));
                if inside
                    .downloads
                    .get(code)
                    .is_some_and(|one| one.number == number)
                {
                    inside.downloads.remove(code);
                }
            }
            Err(failure) => {
                tracing::warn!(country = code, reason = %failure, "a map was not fetched");
                self.set_state(code, number, DownloadState::Failed(failure));
            }
        }
    }

    /// Breaks a download off, or forgets that it failed. The map from before stays.
    pub fn cancel(&self, code: &str) {
        let download = self.inside().downloads.remove(code);
        if let Some(download) = download {
            download.task.abort();
        }
    }

    /// Breaks a download off and deletes the map.
    pub fn remove(&self, code: &str) -> io::Result<()> {
        self.cancel(code);
        let mut inside = self.inside();
        // The code comes from a list or a file name that was checked; anything else is no file.
        let name = format!("{code}{ENDING}");
        if let (Some(folder), Some(_)) = (&self.folder, code_of(&name)) {
            match std::fs::remove_file(folder.join(name)) {
                Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
                _ => {}
            }
        }
        inside.maps.remove(code);
        Ok(())
    }

    /// The code of a country in the list, or of a file that lies in the folder.
    #[must_use]
    pub fn knows(&self, code: &str) -> bool {
        country(code).is_some() || self.inside().maps.contains_key(code)
    }

    /// Finds a tile in the maps: the first that has it.
    pub async fn find(&self, id: u64) -> Option<(Arc<Archive>, Place)> {
        let maps = self.usable();
        self.read(move || {
            for (code, map) in maps {
                match map.find(id) {
                    Ok(None) => {}
                    Ok(Some(place)) => return Ok(Some((map, place))),
                    Err(error) => {
                        tracing::warn!(country = code, error = %error.kind(), "a map is damaged");
                    }
                }
            }
            Ok(None)
        })
        .await
        .flatten()
    }

    /// Reads it; `None` when that fails.
    pub async fn tile(&self, map: Arc<Archive>, place: Place) -> Option<Vec<u8>> {
        self.read(move || map.tile(place)).await
    }

    async fn read<T: Send + 'static>(
        &self,
        read: impl FnOnce() -> io::Result<T> + Send + 'static,
    ) -> Option<T> {
        let _permit = self.reads.acquire().await.ok()?;
        tokio::task::spawn_blocking(read)
            .await
            .map_err(io::Error::other)
            .flatten()
            .inspect_err(|error| tracing::warn!(error = %error.kind(), "a tile was not read"))
            .ok()
    }
}
