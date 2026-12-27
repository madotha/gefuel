//! The picture of the map (`GET /map`, the tiles) and its administration (`/admin/map`): who may
//! do what, a download from a small server of its own, and everything that can be wrong with
//! the folder and its files. The format of the files has unit tests in `src/pmtiles.rs`.

use crate::common;

use std::{
    io::Write,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicU8, Ordering},
    },
    time::Duration,
};

use axum::{
    Router,
    extract::State,
    http::{HeaderMap, Method, StatusCode, header},
    response::{IntoResponse, Response},
    routing,
};
use flate2::{Compression, write::GzEncoder};
use gefuel::pmtiles::{Entry, HEADER_BYTES, Header, first_id, tile_id, write_directories};
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

use common::{NewUser, Reply, app_with, call, config_with, create_user, get_as, login};

const PASSWORD: &str = "correct horse battery";
/// A tile in the middle of Liechtenstein, and one of the same zoom far away.
const VADUZ: (u8, u32, u32) = (13, 4312, 2876);
const FAR: (u8, u32, u32) = (13, 100, 100);

fn gzip(bytes: &[u8]) -> Vec<u8> {
    let mut encoder = GzEncoder::new(Vec::new(), Compression::fast());
    encoder.write_all(bytes).unwrap();
    encoder.finish().unwrap()
}

/// What a tile holds in the small world below.
fn content(id: u64) -> Vec<u8> {
    gzip(format!("tile {id}").as_bytes())
}

/// A map of the world down to zoom 14: one content for all of it, and 2,000 tiles of their
/// own around Vaduz at zoom 13. `day` is the date of its data.
fn world(day: &str) -> Vec<u8> {
    let sea = content(0);
    let middle = tile_id(VADUZ.0, VADUZ.1, VADUZ.2).unwrap();
    let mut entries = Vec::new();
    let mut tiles = sea.clone();
    let at_sea = |entries: &mut Vec<Entry>, start: u64, end: u64| {
        let run = u32::try_from(end - start).unwrap();
        entries.push(Entry {
            id: start,
            run,
            offset: 0,
            length: u32::try_from(sea.len()).unwrap(),
        });
    };
    at_sea(&mut entries, 0, middle - 1000);
    for id in middle - 1000..middle + 1000 {
        let own = content(id);
        entries.push(Entry {
            id,
            run: 1,
            offset: tiles.len() as u64,
            length: u32::try_from(own.len()).unwrap(),
        });
        tiles.extend(own);
        // A gap that nobody wants.
        tiles.extend([0; 40]);
    }
    at_sea(&mut entries, middle + 1000, first_id(15));
    let (root, leaves) = write_directories(&entries).unwrap();
    let time = json!({ "planetiler:osm:osmosisreplicationtime": format!("{day}T00:00:00Z") });
    let metadata = gzip(time.to_string().as_bytes());
    let mut at = HEADER_BYTES as u64;
    let mut next = |length: usize| {
        let part = (at, length as u64);
        at += length as u64;
        part
    };
    let header = Header {
        root: next(root.len()),
        metadata: next(metadata.len()),
        leaves: next(leaves.len()),
        tiles: next(tiles.len()),
        counts: [1, 1, 1],
        min_zoom: 0,
        max_zoom: 14,
        place: [0; 25],
    };
    [header.bytes(), root, metadata, leaves, tiles].concat()
}

/// How the source behaves.
const GOOD: u8 = 0;
/// Answers only the first request; the others wait for ever.
const STUCK: u8 = 1;
/// Another file from the second request on.
const CHANGED: u8 = 2;
const NOT_FOUND: u8 = 3;

struct Source {
    file: Vec<u8>,
    mode: AtomicU8,
}

async fn part(State(source): State<Arc<Source>>, headers: HeaderMap) -> Response {
    let mode = source.mode.load(Ordering::SeqCst);
    let range = headers[header::RANGE].to_str().unwrap();
    let (start, end) = range
        .strip_prefix("bytes=")
        .unwrap()
        .split_once('-')
        .unwrap();
    let start: usize = start.parse().unwrap();
    let end = (end.parse::<usize>().unwrap() + 1).min(source.file.len());
    // Nothing that tells who is asking.
    assert_eq!(headers[header::USER_AGENT], "gefuel-map-download");
    let first = start == 0;
    match mode {
        NOT_FOUND => return StatusCode::NOT_FOUND.into_response(),
        STUCK if !first => std::future::pending::<()>().await,
        _ => {}
    }
    let etag = if mode == CHANGED && !first {
        "\"b\""
    } else {
        "\"a\""
    };
    (
        StatusCode::PARTIAL_CONTENT,
        [(header::ETAG, etag)],
        source.file[start..end].to_vec(),
    )
        .into_response()
}

/// Starts the source on a free port and returns its address.
async fn serve(day: &str) -> (Arc<Source>, String) {
    let source = Arc::new(Source {
        file: world(day),
        mode: AtomicU8::new(GOOD),
    });
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let router = Router::new()
        .route("/{file}", routing::get(part))
        .with_state(Arc::clone(&source));
    tokio::spawn(async move { axum::serve(listener, router).await });
    (source, format!("http://{address}/{{date}}.pmtiles"))
}

/// A folder of its own that goes at the end of the test.
struct Folder(PathBuf);

impl Folder {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!("gefuel-maps-{}", Uuid::now_v7()));
        std::fs::create_dir(&path).unwrap();
        Self(path)
    }

    fn files(&self) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(&self.0)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

struct Setup {
    app: Router,
    admin: String,
    user: String,
}

async fn setup(pool: PgPool, env: &[(&str, &str)]) -> Setup {
    let admin = NewUser {
        admin: true,
        ..NewUser::default()
    };
    create_user(&pool, "admin", PASSWORD, admin).await;
    create_user(&pool, "user", PASSWORD, NewUser::default()).await;
    let app = app_with(config_with(env), pool);
    Setup {
        admin: login(&app, "admin", PASSWORD).await,
        user: login(&app, "user", PASSWORD).await,
        app,
    }
}

async fn setup_in(pool: PgPool, folder: &Path, source: &str) -> Setup {
    setup(
        pool,
        &[
            ("MAP_DIR", folder.to_str().unwrap()),
            ("MAP_SOURCE", source),
        ],
    )
    .await
}

impl Setup {
    async fn send(&self, method: Method, path: &str) -> Reply {
        call(method, path).token(&self.admin).send(&self.app).await
    }

    async fn choose(&self, picture: &str) -> Reply {
        call(Method::PUT, "/api/v1/admin/instance")
            .token(&self.admin)
            .json(
                &json!({ "instance_name": "Gefuel", "default_language": "en",
                           "default_currency": "CHF", "map_picture": picture }),
            )
            .send(&self.app)
            .await
    }

    async fn country(&self, code: &str) -> Value {
        let reply = self.send(Method::GET, "/api/v1/admin/map").await;
        reply.assert(StatusCode::OK);
        find(&reply.json, code)
    }

    /// Starts a download and waits until it is no longer under way.
    async fn fetched(&self, code: &str) -> Value {
        let path = format!("/api/v1/admin/map/countries/{code}/download");
        self.send(Method::POST, &path).await.assert(StatusCode::OK);
        self.wait(code, |country| {
            let state = &country["download"]["state"];
            state.is_null() || state == "failed"
        })
        .await
    }

    async fn wait(&self, code: &str, until: impl Fn(&Value) -> bool) -> Value {
        for _ in 0..500 {
            let country = self.country(code).await;
            if until(&country) {
                return country;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        panic!("nothing happened: {}", self.country(code).await);
    }

    async fn tile(&self, (z, x, y): (u8, u32, u32)) -> Reply {
        get_as(&format!("/api/v1/map/{z}/{x}/{y}"), &self.user)
            .send(&self.app)
            .await
    }

    async fn info(&self) -> Value {
        let reply = get_as("/api/v1/map", &self.user).send(&self.app).await;
        reply.assert(StatusCode::OK);
        reply.json
    }
}

fn find(all: &Value, code: &str) -> Value {
    let countries = all["countries"].as_array().unwrap();
    let found = countries.iter().find(|country| country["code"] == code);
    found.cloned().unwrap_or(Value::Null)
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_country_is_fetched_used_and_removed(pool: PgPool) {
    let folder = Folder::new();
    let (_source, address) = serve("2026-12-20").await;
    let s = setup_in(pool.clone(), &folder.0, &address).await;
    let id = tile_id(VADUZ.0, VADUZ.1, VADUZ.2).unwrap();
    s.choose("own").await.assert(StatusCode::OK);
    assert_eq!(s.info().await["tiles"], Value::Null, "nothing is there yet");
    assert_eq!(s.tile(VADUZ).await.status, StatusCode::NO_CONTENT);

    let country = s.fetched("LI").await;
    assert_eq!(country["map"]["data_date"], "2026-12-20", "{country}");
    assert_eq!(country["map"]["max_zoom"], 13);
    assert_eq!(folder.files(), ["LI.pmtiles"]);
    let size = std::fs::metadata(folder.0.join("LI.pmtiles"))
        .unwrap()
        .len();
    assert_eq!(country["map"]["bytes"], size);
    assert_eq!(
        s.info().await["tiles"],
        json!({ "kind": "vector", "url": "/api/v1/map/{z}/{x}/{y}", "max_zoom": 13, "countries": ["LI"] })
    );

    let tile = s.tile(VADUZ).await;
    tile.assert(StatusCode::OK);
    assert_eq!(tile.body, content(id));
    assert_eq!(tile.headers[header::CONTENT_ENCODING], "gzip");
    // Nothing of it stays in a browser that somebody signs out of.
    assert_eq!(tile.headers[header::CACHE_CONTROL], "no-store");
    // The world from above is in every country's file, but no detail of elsewhere.
    assert_eq!(s.tile((0, 0, 0)).await.body, content(0));
    assert_eq!(s.tile(FAR).await.status, StatusCode::NO_CONTENT);
    for path in ["13/8192/0", "99/0/0", "-1/0/0", "x/0/0", "13/1.5/0"] {
        let reply = get_as(&format!("/api/v1/map/{path}"), &s.user)
            .send(&s.app)
            .await;
        assert_eq!(reply.status, StatusCode::NOT_FOUND, "{path}");
    }

    // Found again after a restart, also next to what a broken-off download left.
    std::fs::write(folder.0.join("CH.pmtiles.part"), b"half").unwrap();
    let after = Setup {
        app: app_with(
            config_with(&[
                ("MAP_DIR", folder.0.to_str().unwrap()),
                ("MAP_PICTURE", "own"),
            ]),
            pool.clone(),
        ),
        admin: s.admin.clone(),
        user: s.user.clone(),
    };
    assert_eq!(folder.files(), ["LI.pmtiles"]);
    assert_eq!(after.tile(VADUZ).await.body, content(id));

    let gone = s
        .send(Method::DELETE, "/api/v1/admin/map/countries/LI")
        .await;
    gone.assert(StatusCode::OK);
    assert_eq!(find(&gone.json, "LI")["map"], Value::Null);
    assert_eq!(folder.files(), [""; 0]);
    assert_eq!(s.tile(VADUZ).await.status, StatusCode::NO_CONTENT);
    let actions = common::audit_actions(&pool).await;
    for action in [
        "instance_settings_changed",
        "map_download_started",
        "map_removed",
    ] {
        assert!(actions.contains(&action.to_owned()), "{action}");
    }
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_cancelled_download_leaves_everything_as_it_was(pool: PgPool) {
    let folder = Folder::new();
    let (source, address) = serve("2026-12-20").await;
    let s = setup_in(pool, &folder.0, &address).await;
    s.fetched("LI").await;
    let before = std::fs::read(folder.0.join("LI.pmtiles")).unwrap();

    source.mode.store(STUCK, Ordering::SeqCst);
    let start = |code| format!("/api/v1/admin/map/countries/{code}/download");
    for code in ["LI", "CH"] {
        s.send(Method::POST, &start(code))
            .await
            .assert(StatusCode::OK);
    }
    s.wait("LI", |country| country["download"]["state"] == "running")
        .await;
    assert_eq!(s.country("CH").await["download"]["state"], "waiting");
    // Asked twice, it goes on as it was.
    let twice = s.send(Method::POST, &start("LI")).await;
    assert_eq!(find(&twice.json, "LI")["download"]["state"], "running");

    let cancelled = s.send(Method::DELETE, &start("LI")).await;
    cancelled.assert(StatusCode::OK);
    let country = find(&cancelled.json, "LI");
    assert_eq!(country["download"], Value::Null);
    assert_eq!(
        country["map"]["damaged"], false,
        "the map from before stays"
    );
    // The next one gets its turn.
    s.wait("CH", |country| country["download"]["state"] == "running")
        .await;
    s.send(Method::DELETE, &start("CH"))
        .await
        .assert(StatusCode::OK);
    assert_eq!(std::fs::read(folder.0.join("LI.pmtiles")).unwrap(), before);

    // And it can be started again.
    source.mode.store(GOOD, Ordering::SeqCst);
    assert_eq!(s.fetched("LI").await["download"], Value::Null);
    assert_eq!(folder.files(), ["LI.pmtiles"]);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_source_that_is_no_good_is_told(pool: PgPool) {
    let folder = Folder::new();
    let (source, address) = serve("2026-12-20").await;
    let s = setup_in(pool, &folder.0, &address).await;
    for (mode, error) in [
        (NOT_FOUND, "source_unavailable"),
        (CHANGED, "source_unusable"),
    ] {
        source.mode.store(mode, Ordering::SeqCst);
        let country = s.fetched("LI").await;
        assert_eq!(country["download"]["error"], error);
        assert_eq!(country["map"], Value::Null);
        assert_eq!(folder.files(), [""; 0], "{error}");
    }
    // Clearing the message away.
    let path = "/api/v1/admin/map/countries/LI/download";
    let reply = s.send(Method::DELETE, path).await;
    assert_eq!(find(&reply.json, "LI")["download"], Value::Null);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_damaged_file_counts_as_none(pool: PgPool) {
    let folder = Folder::new();
    let whole = world("2026-12-20");
    let mut wrong_directory = whole.clone();
    wrong_directory[HEADER_BYTES..HEADER_BYTES + 20].fill(0);
    for (code, bytes) in [
        ("AT", &whole[..whole.len() - 1]),
        ("BE", b"no map at all".as_slice()),
        ("CZ", b"".as_slice()),
        ("DE", wrong_directory.as_slice()),
    ] {
        std::fs::write(folder.0.join(format!("{code}.pmtiles")), bytes).unwrap();
    }
    std::fs::create_dir(folder.0.join("DK.pmtiles")).unwrap();
    std::fs::write(folder.0.join("notes.txt"), b"mine").unwrap();
    let s = setup_in(pool, &folder.0, "http://127.0.0.1:1/x.pmtiles").await;
    s.choose("own").await.assert(StatusCode::OK);
    for code in ["AT", "BE", "CZ", "DE", "DK"] {
        assert_eq!(s.country(code).await["map"]["damaged"], true, "{code}");
    }
    assert_eq!(s.info().await["tiles"], Value::Null);
    assert_eq!(s.tile(VADUZ).await.status, StatusCode::NO_CONTENT);

    // A file from elsewhere, put there by hand, is found without a restart.
    std::fs::write(folder.0.join("US.pmtiles"), &whole).unwrap();
    let country = s.country("US").await;
    assert_eq!(country["estimated_bytes"], Value::Null);
    assert_eq!(country["map"]["max_zoom"], 14);
    s.tile(VADUZ).await.assert(StatusCode::OK);
    // A tile that cannot be read is none, too.
    let file = std::fs::File::options()
        .write(true)
        .open(folder.0.join("US.pmtiles"))
        .unwrap();
    file.set_len(whole.len() as u64 / 2).unwrap();
    assert_eq!(s.tile(VADUZ).await.status, StatusCode::NO_CONTENT);
    s.send(Method::DELETE, "/api/v1/admin/map/countries/AT")
        .await
        .assert(StatusCode::OK);
    assert!(!folder.files().contains(&"AT.pmtiles".to_owned()));
    assert!(folder.files().contains(&"notes.txt".to_owned()));
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn without_a_folder_the_app_works_and_says_so(pool: PgPool) {
    use std::os::unix::fs::PermissionsExt;

    let missing = setup(pool.clone(), &[("MAP_DIR", "/nowhere/maps")]).await;
    let all = missing.send(Method::GET, "/api/v1/admin/map").await;
    assert_eq!(all.json["folder"], "missing");
    assert_eq!(all.json["source"], "build.protomaps.com");
    assert_eq!(find(&all.json, "LI")["estimated_bytes"], 8_000_000);
    for (method, path) in [
        (Method::POST, "/api/v1/admin/map/countries/LI/download"),
        (Method::DELETE, "/api/v1/admin/map/countries/LI"),
    ] {
        let reply = missing.send(method, path).await;
        reply.assert(StatusCode::CONFLICT);
        assert_eq!(reply.code(), "map_folder_missing");
    }

    let folder = Folder::new();
    std::fs::set_permissions(&folder.0, std::fs::Permissions::from_mode(0o500)).unwrap();
    let read_only = Setup {
        app: app_with(
            config_with(&[("MAP_DIR", folder.0.to_str().unwrap())]),
            pool,
        ),
        ..missing
    };
    let all = read_only.send(Method::GET, "/api/v1/admin/map").await;
    assert_eq!(all.json["folder"], "read_only");
    let reply = read_only
        .send(Method::POST, "/api/v1/admin/map/countries/LI/download")
        .await;
    assert_eq!(reply.code(), "map_folder_read_only");
}

/// Codes that are in no list never get near the folder.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn only_countries_of_the_list_are_taken(pool: PgPool) {
    let folder = Folder::new();
    let s = setup_in(pool, &folder.0, "http://127.0.0.1:1/x.pmtiles").await;
    let outside = folder.0.join("..").join("outside.pmtiles");
    for code in ["XX", "li", "..%2Foutside", "%2E%2E", "LI.pmtiles", "LI%00"] {
        for (method, path) in [
            (
                Method::POST,
                format!("/api/v1/admin/map/countries/{code}/download"),
            ),
            (
                Method::DELETE,
                format!("/api/v1/admin/map/countries/{code}/download"),
            ),
            (
                Method::DELETE,
                format!("/api/v1/admin/map/countries/{code}"),
            ),
        ] {
            let reply = s.send(method, &path).await;
            assert_eq!(reply.status, StatusCode::NOT_FOUND, "{path}");
        }
    }
    assert!(!outside.exists());
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn the_picture_is_chosen_by_an_admin_or_fixed(pool: PgPool) {
    let s = setup(pool.clone(), &[]).await;
    let settings = s.send(Method::GET, "/api/v1/admin/instance").await.json;
    assert_eq!(
        (&settings["map_picture"], &settings["map_picture_fixed"]),
        (&json!("none"), &json!(false))
    );
    assert_eq!(
        s.info().await,
        json!({ "picture": "none", "tiles": null, "stations": null })
    );
    assert_eq!(s.tile(VADUZ).await.status, StatusCode::NOT_FOUND);

    let reply = s.choose("osm").await;
    assert_eq!(reply.json["map_picture"], "osm");
    let info = s.info().await;
    assert_eq!(
        info["tiles"]["url"],
        "https://tile.openstreetmap.org/{z}/{x}/{y}.png"
    );
    assert_eq!(info["tiles"]["kind"], "raster");
    assert_eq!(
        s.tile(VADUZ).await.status,
        StatusCode::NOT_FOUND,
        "no proxy"
    );
    // Left out: stays.
    let reply = call(Method::PUT, "/api/v1/admin/instance")
        .token(&s.admin)
        .json(&json!({ "instance_name": "G", "default_language": "en", "default_currency": "CHF" }))
        .send(&s.app)
        .await;
    assert_eq!(reply.json["map_picture"], "osm");
    s.choose("satellite")
        .await
        .assert(StatusCode::UNPROCESSABLE_ENTITY);

    let fixed = Setup {
        app: app_with(config_with(&[("MAP_PICTURE", "none")]), pool),
        ..s
    };
    assert_eq!(fixed.info().await["picture"], "none");
    let settings = fixed.send(Method::GET, "/api/v1/admin/instance").await.json;
    assert_eq!(settings["map_picture_fixed"], true);
    let refused = fixed.choose("own").await;
    refused.assert(StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        refused.json["errors"][0],
        json!({ "field": "map_picture", "code": "fixed" })
    );
    // Sent along unchanged it does not keep the other settings from being saved.
    fixed.choose("none").await.assert(StatusCode::OK);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn tiles_do_not_use_up_the_limit_of_everything_else(pool: PgPool) {
    let s = setup(pool, &[]).await;
    let calls = (0..1201)
        .map(|_| get_as("/api/v1/map/0/0/0", &s.user))
        .collect();
    let replies = common::burst(&s.app, calls).await;
    assert_eq!(common::count(&replies, StatusCode::TOO_MANY_REQUESTS), 1);
    get_as("/api/v1/me", &s.user)
        .send(&s.app)
        .await
        .assert(StatusCode::OK);
}
