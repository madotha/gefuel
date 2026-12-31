//! `/imports`: many fuel stops at once, from a spreadsheet the browser has read.
//!
//! - The server sees no file. The browser sends stops like typed ones, and they are checked by
//!   the same code (`Typed::check`, `Draft::finish`). What is new here is only what many stops need:
//!   the order of the readings over the merged list, and stops that are there already.
//! - `check` stores nothing. `store` stores everything or nothing, in one transaction.
//! - The import's ID comes from the client: the same ID again gives the stored result, also when
//!   two requests arrive at the same time.
//! - Rights are those of a typed stop, for every vehicle: checked at once, and again under the
//!   vehicle's lock. Vehicles are locked in the order of their IDs, so two imports never wait for
//!   each other.
//! - Audit entries hold IDs and counts. No text of the file reaches the database outside the
//!   stops themselves, and none reaches the log.

use std::{
    collections::{BTreeSet, HashMap, HashSet, hash_map::Entry},
    sync::{Arc, Mutex, PoisonError},
    time::Duration,
};

use axum::{
    Json,
    extract::{FromRequest, Request, State},
    http::StatusCode,
};
use gefuel_calc::{EurRate, OdometerStop, odometer_conflicts, stops_after_gaps};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::{PgConnection, Postgres, Transaction};
use time::{Date, OffsetDateTime};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::{
    access::{
        CurrentUser,
        vehicle::{Own, VEHICLE_ARCHIVED, VehicleAccess, VehicleRole, Write},
    },
    api::{
        extract::{ApiJson, ApiPath},
        fuel_stops::{
            CreateFuelStop, Draft, Typed, as_entered, is_client_id, lock_for_write,
            parse_occurred_at,
        },
        vehicles::{CreateVehicle, decimal_text, delete_locked, store_new},
    },
    currency,
    db::{
        self,
        audit::Action,
        fuel_stops::{Origin, StopFields},
        imports::{KnownStop, Part},
        limits::{self, Adding, EntryKind},
        vehicles::{Imported, VehicleFields},
    },
    error::{ApiError, FieldError, ProblemDoc},
    web::AppState,
};

/// Most stops of one import, all vehicles together.
const STOPS_MAX: usize = 5000;
/// Most vehicles of one import.
const VEHICLES_MAX: usize = 20;
/// How long an import waits for exchange rates in all; what is missing then is reported per row.
const RATES_WAIT: Duration = Duration::from_secs(20);
/// The largest one at 47 KB a second. The app waits two minutes for the whole answer.
const ARRIVES_WITHIN: Duration = Duration::from_secs(90);
/// When to ask again while another import of the same user is running.
const RETRY_AFTER_SECS: u64 = 5;
/// Requests with the same import ID at the same time: the first, and its repeat.
const SAME_IMPORT: usize = 2;

/// The imports at work: at most one per user, whatever it does (also a check).
#[derive(Debug, Default)]
pub struct RunningImports(Mutex<HashMap<Uuid, (Uuid, usize)>>);

/// Gives the place back, also when the request is given up.
#[derive(Debug)]
struct Running {
    all: Arc<RunningImports>,
    user: Uuid,
}

impl RunningImports {
    /// `None`: another import of this user is running. A repeat of the running one may come in: it
    /// waits in the database and gets the same answer.
    fn enter(self: &Arc<Self>, user: Uuid, import: Uuid) -> Option<Running> {
        let mut all = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let (running, requests) = all.entry(user).or_insert((import, 0));
        if *running != import || *requests >= SAME_IMPORT {
            return None;
        }
        *requests += 1;
        Some(Running {
            all: Arc::clone(self),
            user,
        })
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        let mut all = self.all.0.lock().unwrap_or_else(PoisonError::into_inner);
        if let Entry::Occupied(mut entry) = all.entry(self.user) {
            entry.get_mut().1 -= 1;
            if entry.get().1 == 0 {
                entry.remove();
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ImportMode {
    /// Says what is wrong and stores nothing.
    Check,
    /// Stores everything, or nothing.
    Store,
}

/// The kind of file the stops come from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum FileKind {
    Csv,
    Xlsx,
    Ods,
}

impl FileKind {
    fn as_str(self) -> &'static str {
        match self {
            Self::Csv => "csv",
            Self::Xlsx => "xlsx",
            Self::Ods => "ods",
        }
    }

    fn stored(value: &str) -> Self {
        [Self::Csv, Self::Ods]
            .into_iter()
            .find(|kind| kind.as_str() == value)
            .unwrap_or(Self::Xlsx)
    }
}

/// Fuel stops from a spreadsheet for one or more vehicles.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ImportRequest {
    /// A `UUIDv7` made by the client. `store` with the ID of a stored import stores nothing again.
    pub id: Uuid,
    pub mode: ImportMode,
    pub file_kind: FileKind,
    /// 1 to 20, each vehicle once; at most 5000 stops in all.
    #[schema(min_items = 1, max_items = 20)]
    pub vehicles: Vec<ImportVehicle>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ImportVehicle {
    /// A vehicle the user may log stops for; with `new` the ID (`UUIDv7`) the new vehicle gets.
    pub vehicle_id: Uuid,
    /// The import creates the vehicle, for the user.
    #[serde(default)]
    pub new: Option<CreateVehicle>,
    /// At least one.
    #[schema(min_items = 1)]
    pub fuel_stops: Vec<ImportRow>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ImportRow {
    /// The row in the sheet, as the client counts: the answer names it.
    pub row: u32,
    /// As for one typed stop, but the `id` is needed.
    pub stop: CreateFuelStop,
    /// Store it although the vehicle has the same stop already (`duplicate_of`).
    #[serde(default)]
    pub allow_duplicate: bool,
}

/// A stop beside a row whose reading does not fit.
#[derive(Debug, Clone, Serialize, PartialEq, Eq, ToSchema)]
pub struct ImportNeighbour {
    /// Another row of the import; `null`: a stop that is on the vehicle already.
    pub row: Option<u32>,
    /// The ID of a stop that is on the vehicle already.
    pub stop_id: Option<Uuid>,
    /// With the offset it was entered in.
    #[serde(with = "time::serde::rfc3339")]
    pub occurred_at: OffsetDateTime,
    /// Kilometres, decimal string.
    pub odometer_km: String,
}

/// The nearest earlier and later reading; `null` when there is none on that side.
#[derive(Debug, Clone, Serialize, PartialEq, Eq, ToSchema)]
pub struct ImportNeighbours {
    pub previous: Option<ImportNeighbour>,
    pub next: Option<ImportNeighbour>,
}

/// Why a row cannot be stored as it is.
#[derive(Debug, Clone, Serialize, PartialEq, Eq, ToSchema)]
pub struct ImportRowFindings {
    pub row: u32,
    /// As for one typed stop. Also `id`: `required`, `duplicate` (twice in the request), `id_taken`;
    /// `odometer_km`: `odometer_out_of_order` (then with `neighbours`).
    pub errors: Vec<FieldError>,
    /// The vehicle has this stop already: the same day and litres, and the same reading or amount.
    /// `allow_duplicate` stores it all the same.
    pub duplicate_of: Option<Uuid>,
    pub neighbours: Option<ImportNeighbours>,
}

/// What is wrong with the import on one vehicle.
#[derive(Debug, Clone, Serialize, PartialEq, Eq, ToSchema)]
pub struct ImportFindings {
    pub vehicle_id: Uuid,
    /// Of a new vehicle: as when it is created alone; `vehicle_id`: `invalid`, `id_taken`. Its rows are
    /// not checked before these are right.
    pub errors: Vec<FieldError>,
    /// Only the rows with something to settle; the others are fine.
    pub rows: Vec<ImportRowFindings>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ImportAnswer {
    /// Only for `check`: the vehicles with something to settle. Empty: everything can be stored.
    pub vehicles: Vec<ImportFindings>,
    /// Only for `store`: the stored import.
    pub import: Option<ImportResponse>,
}

/// An import's part on one vehicle.
#[derive(Debug, Serialize, ToSchema)]
pub struct ImportedVehicle {
    pub vehicle_id: Uuid,
    /// `null`: the user cannot see the vehicle any more, or it is deleted.
    pub vehicle_name: Option<String>,
    /// The import created the vehicle.
    pub is_new: bool,
    /// How many stops were stored.
    pub fuel_stops: i32,
    /// How many of them are still there; `null` like the name.
    pub remaining: Option<i64>,
    /// How many of the remaining ones were changed since; `null` like the name.
    pub changed: Option<i64>,
    #[serde(with = "time::serde::rfc3339::option")]
    pub undone_at: Option<OffsetDateTime>,
    /// The user may undo this part, and it is not undone yet.
    pub can_undo: bool,
    /// The undo deletes the vehicle too: the import created it, the user owns it, and nothing else
    /// is on it.
    pub removes_vehicle: bool,
}

/// A stored import. Whoever only owns one of its vehicles sees that part alone.
#[derive(Debug, Serialize, ToSchema)]
pub struct ImportResponse {
    pub id: Uuid,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    pub file_kind: FileKind,
    /// `false`: someone else imported into a vehicle the user owns.
    pub own: bool,
    /// In the order of the request.
    pub vehicles: Vec<ImportedVehicle>,
}

impl Part {
    /// The user who imported needs the right to change stops, as for a typed stop. Anyone else has
    /// to own the vehicle. Nothing is undone on an archived one.
    fn can_undo(&self) -> bool {
        let needed = if self.own {
            VehicleRole::Member
        } else {
            VehicleRole::Owner
        };
        self.undone_at.is_none() && !self.archived && self.role().is_some_and(|role| role >= needed)
    }

    fn removes_vehicle(&self) -> bool {
        self.can_undo() && self.is_new && !self.has_more && self.role() == Some(VehicleRole::Owner)
    }

    fn role(&self) -> Option<VehicleRole> {
        self.role.as_deref().and_then(VehicleRole::parse)
    }
}

/// The parts as imports; those of one import stand together.
fn imports_of(parts: Vec<Part>) -> Vec<ImportResponse> {
    let mut imports: Vec<ImportResponse> = Vec::new();
    for part in parts {
        let vehicle = ImportedVehicle {
            can_undo: part.can_undo(),
            removes_vehicle: part.removes_vehicle(),
            vehicle_id: part.vehicle_id,
            vehicle_name: part.vehicle_name,
            is_new: part.is_new,
            fuel_stops: part.fuel_stops,
            remaining: part.remaining,
            changed: part.changed,
            undone_at: part.undone_at,
        };
        match imports.last_mut() {
            Some(import) if import.id == part.import_id => import.vehicles.push(vehicle),
            _ => imports.push(ImportResponse {
                id: part.import_id,
                created_at: part.created_at,
                file_kind: FileKind::stored(&part.file_kind),
                own: part.own,
                vehicles: vec![vehicle],
            }),
        }
    }
    imports
}

async fn load(state: &AppState, user: &CurrentUser, id: Uuid) -> Result<ImportResponse, ApiError> {
    let parts = db::imports::parts(&state.pool, user.id(), Some(id)).await?;
    imports_of(parts).pop().ok_or(ApiError::NotFound)
}

impl ImportRequest {
    /// What is wrong with the request as a whole.
    fn check(&self) -> Result<(), ApiError> {
        let mut errors = Vec::new();
        let mut refuse = |field, code| errors.push(FieldError::new(field, code));
        if !is_client_id(self.id) {
            refuse("id", "invalid");
        }
        let distinct: HashSet<Uuid> = self.vehicles.iter().map(|v| v.vehicle_id).collect();
        if self.vehicles.is_empty() {
            refuse("vehicles", "required");
        } else if self.vehicles.len() > VEHICLES_MAX {
            refuse("vehicles", "too_many");
        } else if distinct.len() < self.vehicles.len() {
            refuse("vehicles", "duplicate");
        }
        if self.vehicles.iter().any(|v| v.fuel_stops.is_empty()) {
            refuse("fuel_stops", "required");
        }
        if self
            .vehicles
            .iter()
            .map(|v| v.fuel_stops.len())
            .sum::<usize>()
            > STOPS_MAX
        {
            refuse("fuel_stops", "too_many");
        }
        if errors.is_empty() {
            Ok(())
        } else {
            Err(ApiError::Validation(errors))
        }
    }
}

/// Where the stops of one entry go.
enum Place {
    Existing(VehicleAccess<Write>),
    /// With the fields the user typed, or what is wrong with them.
    New(Result<Box<VehicleFields>, Vec<FieldError>>),
}

/// One entry of the request at work.
struct Target {
    vehicle_id: Uuid,
    place: Place,
    /// The vehicle's.
    currency: String,
    rows: Vec<ImportRow>,
}

/// The fields a check has refused; any other error goes on.
fn refused_fields(error: ApiError) -> Result<Vec<FieldError>, ApiError> {
    match error {
        ApiError::Validation(errors) => Ok(errors),
        other => Err(other),
    }
}

/// Finds the vehicles. No role gives 404 and a role that is too low 403 for the whole request, as for
/// a typed stop.
async fn targets(
    state: &AppState,
    user: &CurrentUser,
    vehicles: Vec<ImportVehicle>,
) -> Result<Vec<Target>, ApiError> {
    let mut targets = Vec::with_capacity(vehicles.len());
    for vehicle in vehicles {
        let vehicle_id = vehicle.vehicle_id;
        let (place, currency) = if let Some(new) = vehicle.new {
            new_vehicle(state, user, vehicle_id, &new).await?
        } else {
            let access = VehicleAccess::<Write>::load(&state.pool, vehicle_id, user).await?;
            let currency = db::fuel_stops::vehicle_currency(&state.pool, &access)
                .await?
                .ok_or(ApiError::NotFound)?;
            (Place::Existing(access), currency)
        };
        targets.push(Target {
            vehicle_id,
            place,
            currency,
            rows: vehicle.fuel_stops,
        });
    }
    Ok(targets)
}

async fn new_vehicle(
    state: &AppState,
    user: &CurrentUser,
    id: Uuid,
    new: &CreateVehicle,
) -> Result<(Place, String), ApiError> {
    let (mut fields, currency) = match new.check() {
        Ok(checked) => checked,
        Err(error) => return Ok((Place::New(Err(refused_fields(error)?)), String::new())),
    };
    if !is_client_id(id) {
        let error = FieldError::new("vehicle_id", "invalid");
        return Ok((Place::New(Err(vec![error])), String::new()));
    }
    fields.currency = match currency {
        Some(code) => code,
        None => db::vehicles::default_currency(&state.pool, user.id()).await?,
    };
    let currency = fields.currency.clone();
    Ok((Place::New(Ok(Box::new(fields))), currency))
}

/// Has the ECB rates for the stops in other currencies fetched if they are missing: before
/// anything is locked and without holding a connection, because it can take seconds.
async fn ensure_rates(state: &AppState, targets: &[Target]) -> Result<(), ApiError> {
    let now = OffsetDateTime::now_utc();
    let days: BTreeSet<Date> = targets
        .iter()
        .filter(|target| !matches!(target.place, Place::New(Err(_))))
        .flat_map(|target| target.rows.iter().map(move |row| (target, &row.stop)))
        .filter(|(target, stop)| {
            let foreign = stop.currency.as_deref().filter(|c| *c != target.currency);
            stop.fx_rate.is_none() && foreign.is_some_and(currency::is_known)
        })
        .filter_map(|(_, stop)| parse_occurred_at(&stop.occurred_at, now).ok())
        .map(OffsetDateTime::date)
        .collect();
    // The oldest day first: its file covers the later ones, for which there is then only a look.
    let all = async {
        for day in days {
            state.rates.ensure(&state.pool, day).await?;
        }
        Ok::<_, sqlx::Error>(())
    };
    tokio::time::timeout(RATES_WAIT, all)
        .await
        .unwrap_or(Ok(()))?;
    Ok(())
}

/// Stored exchange rates, read once per currency and day.
#[derive(Default)]
struct RatesRead(HashMap<(String, Date), Vec<EurRate>>);

impl RatesRead {
    async fn finish(
        &mut self,
        state: &AppState,
        conn: &mut PgConnection,
        draft: Draft,
        vehicle_currency: &str,
    ) -> Result<StopFields, ApiError> {
        let day = draft.local_date();
        let rates = match self.0.entry((draft.currency().to_owned(), day)) {
            Entry::Occupied(known) => known.into_mut(),
            Entry::Vacant(new) => {
                let currencies = [draft.currency(), vehicle_currency];
                let read = if draft.currency() == vehicle_currency {
                    Vec::new()
                } else {
                    state.rates.stored(conn, currencies, day).await?
                };
                new.insert(read)
            }
        };
        draft.finish(vehicle_currency, None, rates)
    }
}

/// A stop in the merged list of the order check: one that is there, or a row.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Listed {
    Known(usize),
    Row(usize),
}

/// A checked row: what is stored, and what is wrong with it.
struct Checked {
    id: Option<Uuid>,
    /// `None`: a field was refused.
    fields: Option<StopFields>,
    findings: ImportRowFindings,
}

impl Checked {
    fn is_fine(&self) -> bool {
        self.findings.errors.is_empty() && self.findings.duplicate_of.is_none()
    }
}

/// The same day and litres, and the same reading or amount: the rule of the browser's check
/// (`frontend/src/lib/import/doubts.ts`). That both were free is no sign of its own when both have a reading.
fn is_same(known: &KnownStop, row: &StopFields) -> bool {
    let readings = known.odometer_km.is_some() && row.odometer_km.is_some();
    let says_little = known.paid_total.is_zero() && readings;
    known.local_date == row.local_date
        && known.volume_l == row.volume_l
        && ((known.odometer_km.is_some() && known.odometer_km == row.odometer_km)
            || (!says_little
                && known.currency == row.currency
                && known.paid_total == row.paid_total))
}

/// Reports every row whose reading does not fit between its neighbours, stored or imported. Rows that
/// were refused already are not in the list.
fn check_order(known: &[KnownStop], rows: &mut [Checked]) {
    let list = |id, occurred_at, odometer_km| OdometerStop {
        id,
        occurred_at,
        odometer_km,
    };
    let mut merged: Vec<OdometerStop<Listed>> = known
        .iter()
        .enumerate()
        .map(|(at, stop)| list(Listed::Known(at), stop.occurred_at, stop.odometer_km))
        .collect();
    merged.extend(rows.iter().enumerate().filter_map(|(at, row)| {
        let fields = row.fields.as_ref()?;
        let taken = row.findings.duplicate_of.is_none();
        taken.then(|| list(Listed::Row(at), fields.occurred_at, fields.odometer_km))
    }));
    let neighbour = |rows: &[Checked], stop: Option<OdometerStop<Listed>>| {
        let stop = stop?;
        let odometer_km = decimal_text(stop.odometer_km?);
        Some(match stop.id {
            Listed::Known(at) => ImportNeighbour {
                row: None,
                stop_id: Some(known[at].id),
                occurred_at: as_entered(stop.occurred_at, known[at].utc_offset_minutes),
                odometer_km,
            },
            Listed::Row(at) => ImportNeighbour {
                row: Some(rows[at].findings.row),
                stop_id: None,
                occurred_at: stop.occurred_at,
                odometer_km,
            },
        })
    };
    for (id, conflict) in odometer_conflicts(&merged) {
        let Listed::Row(at) = id else { continue };
        let neighbours = ImportNeighbours {
            previous: neighbour(rows, conflict.previous),
            next: neighbour(rows, conflict.next),
        };
        let findings = &mut rows[at].findings;
        let error = FieldError::new("odometer_km", "odometer_out_of_order");
        findings.errors.push(error);
        findings.neighbours = Some(neighbours);
    }
}

/// The IDs of the request that cannot be used.
struct Ids {
    /// Of a stop or vehicle that exists, also of somebody else: the answer says that much, and
    /// nothing else about it. A client's ID is random, so nobody finds one by trying.
    taken: HashSet<Uuid>,
    /// Seen so far in this request.
    seen: HashSet<Uuid>,
}

impl Ids {
    async fn read(conn: &mut PgConnection, targets: &[Target]) -> Result<Self, ApiError> {
        let stops: Vec<Uuid> = targets
            .iter()
            .flat_map(|target| target.rows.iter().filter_map(|row| row.stop.id))
            .collect();
        let new: Vec<Uuid> = targets
            .iter()
            .filter(|target| matches!(target.place, Place::New(_)))
            .map(|target| target.vehicle_id)
            .collect();
        let mut taken = db::imports::taken_stop_ids(&mut *conn, &stops).await?;
        taken.extend(db::imports::taken_vehicle_ids(conn, &new).await?);
        Ok(Self {
            taken: taken.into_iter().collect(),
            seen: HashSet::new(),
        })
    }

    fn check(&mut self, id: Option<Uuid>) -> Option<FieldError> {
        let code = match id {
            None => "required",
            Some(id) if !is_client_id(id) => "invalid",
            Some(id) if !self.seen.insert(id) => "duplicate",
            Some(id) if self.taken.contains(&id) => "id_taken",
            Some(_) => return None,
        };
        Some(FieldError::new("id", code))
    }
}

/// What the checks leave of one entry.
struct Examined {
    vehicle_id: Uuid,
    place: Place,
    findings: ImportFindings,
    /// The rows that can be stored.
    stops: Vec<(Uuid, StopFields)>,
    /// Their rows in the sheet, in the same order.
    rows: Vec<u32>,
}

/// Checks the rows of one entry like typed stops, against the vehicle as `conn` sees it.
async fn examine(
    state: &AppState,
    conn: &mut PgConnection,
    target: Target,
    ids: &mut Ids,
) -> Result<Examined, ApiError> {
    let mut examined = Examined {
        vehicle_id: target.vehicle_id,
        findings: ImportFindings {
            vehicle_id: target.vehicle_id,
            errors: Vec::new(),
            rows: Vec::new(),
        },
        place: target.place,
        stops: Vec::new(),
        rows: Vec::new(),
    };
    let known = match &examined.place {
        Place::Existing(access) => db::imports::known_stops(&mut *conn, access).await?,
        Place::New(Err(errors)) => {
            examined.findings.errors.clone_from(errors);
            return Ok(examined);
        }
        Place::New(Ok(_)) if ids.taken.contains(&target.vehicle_id) => {
            let error = FieldError::new("vehicle_id", "id_taken");
            examined.findings.errors.push(error);
            return Ok(examined);
        }
        Place::New(Ok(_)) => Vec::new(),
    };
    let mut by_day: HashMap<Date, Vec<&KnownStop>> = HashMap::new();
    for stop in &known {
        by_day.entry(stop.local_date).or_default().push(stop);
    }
    let now = OffsetDateTime::now_utc();
    let mut rates = RatesRead::default();
    let mut rows = Vec::with_capacity(target.rows.len());
    for ImportRow {
        row,
        stop,
        allow_duplicate,
    } in target.rows
    {
        let id = stop.id;
        let mut errors: Vec<FieldError> = ids.check(id).into_iter().collect();
        let fields = match Typed::from(stop).check(&target.currency, now) {
            Ok(draft) => rates.finish(state, conn, draft, &target.currency).await,
            Err(error) => Err(error),
        };
        let fields = match fields {
            Ok(fields) => Some(fields),
            Err(error) => {
                errors.extend(refused_fields(error)?);
                None
            }
        };
        let duplicate_of = fields
            .as_ref()
            .filter(|_| !allow_duplicate)
            .and_then(|new| {
                let same_day = by_day.get(&new.local_date)?;
                Some(same_day.iter().find(|stop| is_same(stop, new))?.id)
            });
        rows.push(Checked {
            id,
            fields,
            findings: ImportRowFindings {
                row,
                errors,
                duplicate_of,
                neighbours: None,
            },
        });
    }
    check_order(&known, &mut rows);
    for row in rows {
        if !row.is_fine() {
            examined.findings.rows.push(row.findings);
        } else if let (Some(id), Some(fields)) = (row.id, row.fields) {
            examined.rows.push(row.findings.row);
            examined.stops.push((id, fields));
        }
    }
    Ok(examined)
}

async fn examine_all(
    state: &AppState,
    conn: &mut PgConnection,
    targets: Vec<Target>,
) -> Result<Vec<Examined>, ApiError> {
    let mut ids = Ids::read(conn, &targets).await?;
    let mut all = Vec::with_capacity(targets.len());
    for target in targets {
        all.push(examine(state, conn, target, &mut ids).await?);
    }
    Ok(all)
}

/// Refuses more vehicles or stops than an account can have. With `lock` for the store itself; without it for the
/// check, which says so beforehand.
async fn check_room(
    conn: &mut PgConnection,
    user: &CurrentUser,
    targets: &[Target],
    lock: bool,
) -> Result<(), ApiError> {
    let adding: Vec<Adding> = targets
        .iter()
        .map(|target| Adding {
            vehicle_id: target.vehicle_id,
            new_of: matches!(target.place, Place::New(_)).then(|| user.id()),
            entries: target.rows.len(),
        })
        .collect();
    let new = adding.iter().filter(|add| add.new_of.is_some()).count();
    if !limits::vehicles_fit(&mut *conn, user.id(), new, lock).await? {
        return Err(ApiError::Conflict("too_many_vehicles"));
    }
    if !limits::entries_fit(conn, EntryKind::FuelStop, &adding, lock).await? {
        return Err(ApiError::Conflict("too_many_fuel_stops"));
    }
    Ok(())
}

/// The vehicles with something to settle.
fn findings_of(examined: &[Examined]) -> Vec<ImportFindings> {
    examined
        .iter()
        .map(|vehicle| &vehicle.findings)
        .filter(|findings| !findings.errors.is_empty() || !findings.rows.is_empty())
        .cloned()
        .collect()
}

/// Locks the vehicles that are there already, in the order of their IDs, and checks the role again
/// under each lock. The currency is the one that counts now.
async fn lock_all(conn: &mut PgConnection, targets: &mut [Target]) -> Result<(), ApiError> {
    let mut existing: Vec<(VehicleAccess<Write>, &mut String)> = targets
        .iter_mut()
        .filter_map(|target| match &target.place {
            Place::Existing(access) => Some((*access, &mut target.currency)),
            Place::New(_) => None,
        })
        .collect();
    existing.sort_by_key(|(access, _)| access.vehicle_id());
    for (access, currency) in existing {
        *currency = lock_for_write(&mut *conn, &access).await?;
    }
    Ok(())
}

/// A clash that only the insert itself could see: somebody took the ID a moment ago.
fn taken_meanwhile(vehicle_id: Uuid, row: Option<u32>) -> ApiError {
    let error = |field| vec![FieldError::new(field, "id_taken")];
    ApiError::ImportRefused(vec![ImportFindings {
        vehicle_id,
        errors: row.map_or_else(|| error("vehicle_id"), |_| Vec::new()),
        rows: row
            .map(|row| ImportRowFindings {
                row,
                errors: error("id"),
                duplicate_of: None,
                neighbours: None,
            })
            .into_iter()
            .collect(),
    }])
}

/// Writes one entry. The caller has checked all of them.
async fn write(
    conn: &mut PgConnection,
    user: &CurrentUser,
    import_id: Uuid,
    position: usize,
    vehicle: &Examined,
) -> Result<(), ApiError> {
    let access = match &vehicle.place {
        Place::Existing(access) => *access,
        Place::New(Err(errors)) => return Err(ApiError::Validation(errors.clone())),
        Place::New(Ok(fields)) => {
            let imported = Imported {
                id: vehicle.vehicle_id,
                import_id,
            };
            store_new(&mut *conn, user.id(), fields, Some(imported))
                .await?
                .ok_or_else(|| taken_meanwhile(vehicle.vehicle_id, None))?;
            VehicleAccess::<Write>::load(&mut *conn, vehicle.vehicle_id, user).await?
        }
    };
    for ((id, fields), row) in vehicle.stops.iter().zip(&vehicle.rows) {
        let origin = Origin::Import(import_id);
        if !db::fuel_stops::create(&mut *conn, &access, *id, origin, fields).await? {
            return Err(taken_meanwhile(vehicle.vehicle_id, Some(*row)));
        }
    }
    let position = i16::try_from(position).map_err(ApiError::internal)?;
    let count = i32::try_from(vehicle.stops.len()).map_err(ApiError::internal)?;
    db::imports::add_vehicle(conn, &access, import_id, position, count).await?;
    Ok(())
}

/// The answer to a repeat: the import as it is now, whatever the request says. `None`: there is no
/// import with this ID.
async fn stored_before(
    state: &AppState,
    user: &CurrentUser,
    id: Uuid,
) -> Result<Option<ImportAnswer>, ApiError> {
    match db::imports::is_own(&state.pool, id, user.id()).await? {
        None => Ok(None),
        Some(false) => Err(ApiError::Conflict("id_taken")),
        Some(true) => match load(state, user, id).await {
            Ok(import) => Ok(Some(ImportAnswer {
                vehicles: Vec::new(),
                import: Some(import),
            })),
            // No part is left. The purge takes such an import with its last vehicle.
            Err(ApiError::NotFound) => Err(ApiError::Conflict("id_taken")),
            Err(error) => Err(error),
        },
    }
}

/// Stores the import; everything or nothing. False: a request with the same ID was faster.
async fn store(
    state: &AppState,
    user: &CurrentUser,
    id: Uuid,
    file_kind: FileKind,
    mut targets: Vec<Target>,
) -> Result<bool, ApiError> {
    // Every way out before the commit rolls back.
    let mut tx: Transaction<'_, Postgres> = state.pool.begin().await?;
    if !db::imports::create(&mut *tx, id, user.id(), file_kind.as_str()).await? {
        return Ok(false);
    }
    lock_all(&mut tx, &mut targets).await?;
    check_room(&mut tx, user, &targets, true).await?;
    let examined = examine_all(state, &mut tx, targets).await?;
    let findings = findings_of(&examined);
    if !findings.is_empty() {
        return Err(ApiError::ImportRefused(findings));
    }
    for (position, vehicle) in examined.iter().enumerate() {
        write(&mut tx, user, id, position, vehicle).await?;
    }
    let counts: Vec<_> = examined
        .iter()
        .map(|v| {
            json!({
                "vehicle_id": v.vehicle_id, "new": matches!(v.place, Place::New(_)),
                "fuel_stops": v.stops.len()
            })
        })
        .collect();
    db::audit::record(
        &mut *tx,
        Some(user.id()),
        Action::ImportStored,
        Some(("import", id)),
        json!({ "vehicles": counts }),
    )
    .await?;
    tx.commit().await?;
    Ok(true)
}

/// Checks or stores the fuel stops of a spreadsheet, for vehicles that are there and new ones.
///
/// `check` answers 200 with what has to be settled and stores nothing. `store` stores everything or
/// nothing; if anything is wrong it answers `422 import_refused` with the same list in `vehicles`. The
/// same `id` again answers 200 with the import as it is now, whatever else the request says, also
/// when it was undone since: another import needs another ID, and its stops too.
#[utoipa::path(
    post,
    path = "/imports",
    operation_id = "import_fuel_stops",
    tag = "imports",
    request_body = ImportRequest,
    responses(
        (status = 200, description = "`check`: what has to be settled; `store`: a repeat, the import is stored already", body = ImportAnswer),
        (status = 201, description = "Stored", body = ImportAnswer),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 403, description = "`forbidden`: read-only for one of the vehicles", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 404, description = "`not_found`: one of the vehicles does not exist, is deleted, or not shared with the user", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 409, description = "`id_taken`: the ID belongs to another import; `vehicle_archived`: one of the vehicles is archived; `too_many_vehicles`: the user would own more than 100; `too_many_fuel_stops`: more than 20 000 on one of the vehicles, or 100 000 on all vehicles of its owner (deleted ones count for 30 days); the last two also for `check`", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 413, description = "`payload_too_large`: more than 4 MiB", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 422, description = "`import_refused`: nothing is stored, `vehicles` says why. `validation`: `id`: `invalid`; `vehicles`: `required`, `too_many`, `duplicate`; `fuel_stops`: `required` (a vehicle without any), `too_many`; `body`: `invalid`", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 429, description = "`too_many_requests`: another import of the user is running, or more than 30 a minute, checks included", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 503, description = "`busy`: others are sending large files; try again", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn create(
    State(state): State<AppState>,
    user: CurrentUser,
    request: Request,
) -> Result<(StatusCode, Json<ImportAnswer>), ApiError> {
    // Before anything of the file is read: what is held in memory is limited, too.
    state.auth.limiters.check_import(user.id())?;
    let read = ApiJson::<ImportRequest>::from_request(request, &());
    let ApiJson(body) = state
        .arriving
        .receive(user.id(), ARRIVES_WITHIN, read)
        .await?;
    body.check()?;
    let ImportRequest {
        id,
        mode,
        file_kind,
        vehicles,
    } = body;
    let _running = state
        .imports
        .enter(user.id(), id)
        .ok_or(ApiError::TooManyRequests {
            retry_after_secs: RETRY_AFTER_SECS,
        })?;
    // Before the rules that depend on anything else: a repeat gets its answer, whatever changed.
    if mode == ImportMode::Store
        && let Some(answer) = stored_before(&state, &user, id).await?
    {
        return Ok((StatusCode::OK, Json(answer)));
    }
    let targets = targets(&state, &user, vehicles).await?;
    ensure_rates(&state, &targets).await?;
    if mode == ImportMode::Check {
        let mut tx = state
            .pool
            .begin_with("BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY")
            .await?;
        check_room(&mut tx, &user, &targets, false).await?;
        let examined = examine_all(&state, &mut tx, targets).await?;
        let answer = ImportAnswer {
            vehicles: findings_of(&examined),
            import: None,
        };
        return Ok((StatusCode::OK, Json(answer)));
    }
    let status = if store(&state, &user, id, file_kind, targets).await? {
        StatusCode::CREATED
    } else {
        StatusCode::OK
    };
    let answer = stored_before(&state, &user, id)
        .await?
        .ok_or_else(|| ApiError::Internal("a stored import is gone".into()))?;
    Ok((status, Json(answer)))
}

/// The user's imports and those of others into vehicles the user owns, newest first, at most 100.
#[utoipa::path(
    get,
    path = "/imports",
    operation_id = "list_imports",
    tag = "imports",
    responses(
        (status = 200, description = "The imports", body = Vec<ImportResponse>),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn list(
    State(state): State<AppState>,
    user: CurrentUser,
) -> Result<Json<Vec<ImportResponse>>, ApiError> {
    let parts = db::imports::parts(&state.pool, user.id(), None).await?;
    Ok(Json(imports_of(parts)))
}

#[utoipa::path(
    get,
    path = "/imports/{import_id}",
    operation_id = "show_import",
    tag = "imports",
    params(("import_id" = Uuid, Path, description = "The import")),
    responses(
        (status = 200, description = "The import as it is now", body = ImportResponse),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 404, description = "`not_found`: no such import, or neither made by the user nor into a vehicle they own", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn show(
    State(state): State<AppState>,
    user: CurrentUser,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<ImportResponse>, ApiError> {
    Ok(Json(load(&state, &user, id).await?))
}

/// Undoes one part under the vehicle's lock; what the audit entry says about it.
async fn undo_part(
    conn: &mut PgConnection,
    access: &VehicleAccess<Write>,
    part: &Part,
) -> Result<serde_json::Value, ApiError> {
    let stops = db::imports::stop_ids(&mut *conn, access, part.import_id).await?;
    let timeline = db::fuel_stops::timeline(&mut *conn, access).await?;
    let purchase = db::vehicles::full_at_purchase(&mut *conn, access).await?;
    let marked = stops_after_gaps(&timeline, &stops, purchase);
    db::imports::undo(conn, access, part.import_id, &stops, &marked).await?;
    Ok(json!({
        "vehicle_id": part.vehicle_id, "fuel_stops": stops.len(), "marked": marked.len(),
        "vehicle_deleted": part.removes_vehicle()
    }))
}

/// Takes an import back: its stops are deleted like any others (also those changed since) and
/// purged after 30 days. Where the consumption would otherwise look too low, the following stop gets
/// the mark "a stop before this one is missing". A vehicle the import created goes too if nothing
/// else is on it.
///
/// Whoever imported undoes the parts on vehicles they may still change; the owner of a vehicle that
/// part alone. Parts on archived vehicles stay as they are. A repeat changes nothing.
#[utoipa::path(
    post,
    path = "/imports/{import_id}/undo",
    operation_id = "undo_import",
    tag = "imports",
    params(("import_id" = Uuid, Path, description = "The import")),
    responses(
        (status = 200, description = "The import as it is now", body = ImportResponse),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 403, description = "`forbidden`: the user may not change any of the vehicles (any more)", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 404, description = "`not_found`: as for reading it", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 409, description = "`vehicle_archived`: only parts on archived vehicles are left", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn undo(
    State(state): State<AppState>,
    user: CurrentUser,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<ImportResponse>, ApiError> {
    let parts = db::imports::parts(&state.pool, user.id(), Some(id)).await?;
    let mut vehicles: Vec<Uuid> = parts
        .iter()
        .filter(|part| part.can_undo())
        .map(|part| part.vehicle_id)
        .collect();
    if vehicles.is_empty() {
        let mut open = parts.iter().filter(|part| part.undone_at.is_none());
        return if open.clone().any(|part| part.archived) {
            Err(VEHICLE_ARCHIVED)
        } else if open.next().is_some() {
            Err(ApiError::Forbidden)
        } else {
            // Undone already, or no such import.
            load(&state, &user, id).await.map(Json)
        };
    }
    vehicles.sort_unstable();

    let mut tx = state.pool.begin().await?;
    let mut locked = HashMap::new();
    for vehicle_id in vehicles {
        let access = VehicleAccess::<Write>::load(&mut *tx, vehicle_id, &user).await?;
        lock_for_write(&mut tx, &access).await?;
        locked.insert(vehicle_id, access);
    }
    // Read again: only now nothing on these vehicles changes any more.
    let parts = db::imports::parts(&mut *tx, user.id(), Some(id)).await?;
    let mut undone = Vec::new();
    for part in parts.iter().filter(|part| part.can_undo()) {
        if let Some(access) = locked.get(&part.vehicle_id) {
            undone.push(undo_part(&mut tx, access, part).await?);
        }
    }
    // After every vehicle is locked, because this locks the people who see them.
    for part in parts.iter().filter(|part| part.removes_vehicle()) {
        if locked.contains_key(&part.vehicle_id) {
            let access = VehicleAccess::<Own>::load(&mut *tx, part.vehicle_id, &user).await?;
            delete_locked(&mut tx, &access).await?;
        }
    }
    if !undone.is_empty() {
        db::audit::record(
            &mut *tx,
            Some(user.id()),
            Action::ImportUndone,
            Some(("import", id)),
            json!({ "vehicles": undone }),
        )
        .await?;
    }
    tx.commit().await?;
    load(&state, &user, id).await.map(Json)
}
