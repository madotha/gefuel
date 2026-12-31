//! `/vehicles/{vehicle_id}/history`: fuel stops and costs in one list, and its months.
//!
//! The endpoints of the fuel stops alone stay as they are. Here every entry has one place among all
//! ([`Item::order`]), whichever kinds are asked for, so pages neither repeat nor lose one.

use std::{
    cmp::Ordering,
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
};

use axum::{
    Json,
    extract::{Query, State, rejection::QueryRejection},
};
use gefuel_calc::{CostPeriod, StopConsumption, stop_order};
use serde::{Deserialize, Serialize};
use sqlx::PgConnection;
use time::{Date, OffsetDateTime};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::{
    access::vehicle::{Read, VehicleAccess},
    api::{
        costs::{CostCategory, CostResponse, dated},
        fuel_stops::{
            Errors, Filter, FuelStopResponse, PAGE_MAX, PAGE_SIZE, consumptions, money,
            whole_number,
        },
        vehicles::decimal_text,
    },
    db::{self, costs::CostEntry, fuel_stops::TimelineStop},
    error::{ApiError, ProblemDoc},
    stations::station_of,
    web::AppState,
};

/// Which entries the history shows.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, ToSchema)]
#[schema(rename_all = "snake_case")]
pub enum HistoryKind {
    /// Fuel stops and costs.
    #[default]
    All,
    /// Only fuel stops.
    Fuel,
    /// Only costs.
    Costs,
    /// Only parts: costs of the categories `part` and `tyres`, and others with a warranty.
    Parts,
}

impl HistoryKind {
    fn parse(typed: &str) -> Result<Self, &'static str> {
        match typed {
            "all" => Ok(Self::All),
            "fuel" => Ok(Self::Fuel),
            "costs" => Ok(Self::Costs),
            "parts" => Ok(Self::Parts),
            _ => Err("invalid"),
        }
    }

    fn has_stops(self) -> bool {
        matches!(self, Self::All | Self::Fuel)
    }

    fn has(self, cost: &CostEntry) -> bool {
        match self {
            Self::Fuel => false,
            Self::All | Self::Costs => true,
            Self::Parts => cost.is_part,
        }
    }
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
#[serde(deny_unknown_fields)]
pub struct HistoryQuery {
    /// Default `all`.
    #[param(value_type = Option<HistoryKind>, inline)]
    pub kind: Option<String>,
    /// Cursor: the `next_cursor` of the previous page.
    pub before: Option<String>,
    /// Entries per page, 1 to 200, default 50.
    #[param(value_type = Option<u32>, minimum = 1, maximum = 200)]
    pub limit: Option<String>,
    /// Only the entries of this year (dates as entered).
    #[param(value_type = Option<u32>, minimum = 1886, maximum = 9999)]
    pub year: Option<String>,
    /// Only fuel stops with this text in the station name, the note or a tag, and costs with it in
    /// the title, the vendor, the note or a tag. Compared as in the list of fuel stops. Up to 100
    /// characters; empty: every entry.
    pub q: Option<String>,
    /// Only the fuel stops at the station of this stop (`last_stop_id` of a station), and no costs. What is one station is
    /// decided as for `/stations`. The stop may be deleted since; one that is unknown or names no station leaves nothing.
    #[param(value_type = Option<Uuid>)]
    pub station: Option<String>,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
#[serde(deny_unknown_fields)]
pub struct HistoryMonthsQuery {
    /// As for the history.
    #[param(value_type = Option<HistoryKind>, inline)]
    pub kind: Option<String>,
    /// As for the history.
    #[param(value_type = Option<u32>, minimum = 1886, maximum = 9999)]
    pub year: Option<String>,
    /// As for the history.
    pub q: Option<String>,
    /// As for the history.
    #[param(value_type = Option<Uuid>)]
    pub station: Option<String>,
}

/// One entry of the history: `kind` says which, and the field of that name holds it.
#[derive(Debug, Serialize, ToSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum HistoryEntry {
    FuelStop { fuel_stop: Box<FuelStopResponse> },
    Cost { cost: Box<CostResponse> },
}

/// Everything that matches `kind`, `year`, `q` and `station`, on all pages together. Money in the vehicle's
/// currency.
#[derive(Debug, Serialize, ToSchema)]
pub struct HistoryMatching {
    pub stop_count: usize,
    pub cost_count: usize,
    /// Litres.
    pub volume_l: String,
    /// Paid for fuel.
    pub fuel_total: String,
    /// The costs besides fuel.
    pub other_total: String,
    /// Both together.
    pub total: String,
    /// ISO 4217 code of the vehicle.
    pub currency: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct HistoryPage {
    /// Newest first.
    pub entries: Vec<HistoryEntry>,
    /// Pass as `before` for the next page (with the same `kind`, `year`, `q` and `station`); `null` on the last
    /// page.
    pub next_cursor: Option<String>,
    pub matching: HistoryMatching,
    /// Every year in which the vehicle has entries of this `kind`, newest first, whatever `year` and
    /// `q` say (dates as entered).
    pub years: Vec<i32>,
    /// The vehicle has a cost, whatever the request asks for: without one there is nothing to
    /// choose between.
    pub has_costs: bool,
    /// The name of the station asked for; `null`: none was, or there is none.
    pub station: Option<String>,
}

/// The entries of one calendar month (dates as entered). Money in the vehicle's currency.
#[derive(Debug, Serialize, ToSchema)]
pub struct HistoryMonth {
    /// `YYYY-MM`.
    #[schema(example = "2026-12")]
    pub month: String,
    pub stop_count: usize,
    /// Costs, those without an amount included.
    pub cost_count: usize,
    /// Paid for fuel.
    pub fuel_total: String,
    /// The costs besides fuel.
    pub other_total: String,
    /// Both together.
    pub total: String,
}

/// An entry at its place in the list.
#[derive(Debug, Clone, Copy)]
enum Item<'a> {
    Stop(&'a TimelineStop),
    Cost(&'a CostEntry),
}

impl Item<'_> {
    fn occurred_at(&self) -> OffsetDateTime {
        match self {
            Self::Stop(stop) => stop.occurred_at,
            Self::Cost(cost) => cost.occurred_at,
        }
    }

    fn local_date(&self) -> Date {
        match self {
            Self::Stop(stop) => stop.local_date,
            Self::Cost(cost) => cost.local_date,
        }
    }

    /// Oldest first; no two entries are equal. At the same instant stops come before costs; stops
    /// keep the order they have alone.
    fn order(&self, other: &Self) -> Ordering {
        self.occurred_at()
            .cmp(&other.occurred_at())
            .then_with(|| match (self, other) {
                (Self::Stop(a), Self::Stop(b)) => stop_order(a, b),
                (Self::Stop(_), Self::Cost(_)) => Ordering::Less,
                (Self::Cost(_), Self::Stop(_)) => Ordering::Greater,
                (Self::Cost(a), Self::Cost(b)) => a.id.cmp(&b.id),
            })
    }

    /// Names the entry's kind too: a client may choose the same ID for a stop and a cost.
    fn cursor(&self) -> String {
        match self {
            Self::Stop(stop) => format!("fuel_stop.{}", stop.id),
            Self::Cost(cost) => format!("cost.{}", cost.id),
        }
    }
}

/// A cursor as sent, before its entry is looked up.
#[derive(Debug, Clone, Copy)]
enum Cursor {
    Stop(Uuid),
    Cost(Uuid),
}

fn parse_cursor(typed: &str) -> Result<Cursor, &'static str> {
    let (kind, id) = typed.split_once('.').ok_or("invalid")?;
    let id = Uuid::try_parse(id).map_err(|_| "invalid")?;
    match kind {
        "fuel_stop" => Ok(Cursor::Stop(id)),
        "cost" => Ok(Cursor::Cost(id)),
        _ => Err("invalid"),
    }
}

/// The station asked for: its name and its stops, nothing when there is no such station.
#[derive(Default)]
struct AskedStation {
    name: Option<String>,
    stops: HashSet<Uuid>,
}

impl AskedStation {
    /// `None`: no station was asked for.
    async fn read(
        conn: &mut PgConnection,
        access: &VehicleAccess<Read>,
        of: Option<Uuid>,
    ) -> Result<Option<Self>, ApiError> {
        let Some(of) = of else { return Ok(None) };
        // The stop may be the one somebody has just deleted from this very list.
        let stops = db::fuel_stops::station_stops(&mut *conn, access, Some(of)).await?;
        Ok(Some(station_of(stops, of).map_or_default(
            |(name, stops)| Self {
                name: Some(name),
                stops,
            },
        )))
    }
}

/// All entries of the vehicle that are not deleted.
struct Everything {
    stops: Vec<TimelineStop>,
    costs: Vec<CostEntry>,
}

impl Everything {
    async fn read(conn: &mut PgConnection, access: &VehicleAccess<Read>) -> Result<Self, ApiError> {
        Ok(Self {
            stops: db::fuel_stops::timeline(&mut *conn, access).await?,
            costs: db::costs::entries(&mut *conn, access).await?,
        })
    }

    fn of(&self, kind: HistoryKind) -> impl Iterator<Item = Item<'_>> {
        let stops = kind.has_stops().then_some(&self.stops);
        let costs = self.costs.iter().filter(move |cost| kind.has(cost));
        let stops = stops.into_iter().flatten().map(Item::Stop);
        stops.chain(costs.map(Item::Cost))
    }

    /// The entries that match, in no particular order.
    async fn matching(
        &self,
        conn: &mut PgConnection,
        access: &VehicleAccess<Read>,
        kind: HistoryKind,
        filter: &Filter,
        station: Option<&AskedStation>,
    ) -> Result<Vec<Item<'_>>, ApiError> {
        let mut items: Vec<Item<'_>> = Vec::new();
        if kind.has_stops() {
            let stops = filter.apply(&mut *conn, access, &self.stops).await?;
            let there =
                |stop: &&TimelineStop| station.is_none_or(|asked| asked.stops.contains(&stop.id));
            items.extend(stops.into_iter().filter(there).map(Item::Stop));
        }
        if kind != HistoryKind::Fuel && station.is_none() {
            let found: Option<HashSet<Uuid>> = match &filter.text {
                None => None,
                Some(text) => {
                    let ids = db::costs::matching_ids(&mut *conn, access, text).await?;
                    Some(ids.into_iter().collect())
                }
            };
            let costs = self
                .costs
                .iter()
                .filter(|cost| kind.has(cost))
                .filter(|cost| {
                    filter
                        .year
                        .is_none_or(|year| cost.local_date.year() == year)
                })
                .filter(|cost| found.as_ref().is_none_or(|ids| ids.contains(&cost.id)));
            items.extend(costs.map(Item::Cost));
        }
        Ok(items)
    }
}

/// Adds an entry to the sums: the rule of the years.
fn add(period: &mut CostPeriod<CostCategory>, item: &Item<'_>) {
    match item {
        Item::Stop(stop) => period.add_stop(stop),
        Item::Cost(cost) => period.add_cost(&dated(cost)),
    }
}

/// The rows of these entries, in their order.
async fn rows(
    conn: &mut PgConnection,
    access: &VehicleAccess<Read>,
    timeline: &[TimelineStop],
    items: &[Item<'_>],
) -> Result<Vec<HistoryEntry>, ApiError> {
    let mut stop_ids = Vec::new();
    let mut cost_ids = Vec::new();
    for item in items {
        match item {
            Item::Stop(stop) => stop_ids.push(stop.id),
            Item::Cost(cost) => cost_ids.push(cost.id),
        }
    }
    let mut stops: HashMap<Uuid, _> = db::fuel_stops::by_ids(&mut *conn, access, &stop_ids)
        .await?
        .into_iter()
        .map(|row| (row.id, row))
        .collect();
    let mut costs: HashMap<Uuid, _> = db::costs::by_ids(&mut *conn, access, &cost_ids)
        .await?
        .into_iter()
        .map(|row| (row.id, row))
        .collect();
    let purchase = db::vehicles::full_at_purchase(&mut *conn, access).await?;
    let consumptions = consumptions(timeline, purchase);
    Ok(items
        .iter()
        .filter_map(|item| match item {
            Item::Stop(stop) => {
                let consumption = consumptions.get(&stop.id).copied();
                let consumption = consumption.unwrap_or(StopConsumption::None);
                let row = stops.remove(&stop.id)?;
                Some(HistoryEntry::FuelStop {
                    fuel_stop: Box::new(FuelStopResponse::new(row, consumption)),
                })
            }
            Item::Cost(cost) => Some(HistoryEntry::Cost {
                cost: Box::new(CostResponse::new(costs.remove(&cost.id)?, timeline)),
            }),
        })
        .collect())
}

fn parse_kind(errors: &mut Errors, typed: Option<&str>) -> HistoryKind {
    typed
        .and_then(|typed| errors.take("kind", HistoryKind::parse(typed)))
        .unwrap_or_default()
}

fn parse_station(errors: &mut Errors, typed: Option<&str>) -> Option<Uuid> {
    typed.and_then(|typed| errors.take("station", Uuid::try_parse(typed).map_err(|_| "invalid")))
}

/// The vehicle's fuel stops and costs in one list, newest first (by `occurred_at`; at the same
/// instant the cost comes first). `kind`, `year`, `q` and `station` choose the entries; the consumption of a
/// stop is always calculated from all stops of the vehicle.
#[utoipa::path(
    get,
    path = "/vehicles/{vehicle_id}/history",
    operation_id = "list_history",
    tag = "costs",
    params(("vehicle_id" = Uuid, Path, description = "The vehicle"), HistoryQuery),
    responses(
        (status = 200, description = "One page of entries", body = HistoryPage),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 404, description = "`not_found`: no such vehicle, deleted, or not shared with the user", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 422, description = "`before`: `invalid` (also for an unknown parameter); `kind`: `invalid`; `limit`, `year`: `invalid`, `out_of_range`; `q`: `too_long`, `invalid`; `station`: `invalid`", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn list(
    State(state): State<AppState>,
    access: VehicleAccess<Read>,
    query: Result<Query<HistoryQuery>, QueryRejection>,
) -> Result<Json<HistoryPage>, ApiError> {
    let Query(query) = query.map_err(|_| ApiError::field("before", "invalid"))?;
    let mut errors = Errors::default();
    let kind = parse_kind(&mut errors, query.kind.as_deref());
    let before = query.before.as_deref();
    let before = before.and_then(|typed| errors.take("before", parse_cursor(typed)));
    let limit = query.limit.as_deref();
    let limit = limit
        .and_then(|typed| errors.take("limit", whole_number(typed, 1..=PAGE_MAX)))
        .unwrap_or(PAGE_SIZE);
    let filter = Filter::check(&mut errors, query.year.as_deref(), query.q.as_deref());
    let station = parse_station(&mut errors, query.station.as_deref());
    let filter = errors.finish(filter)?;

    // One snapshot for all queries, so the page and the totals belong together.
    let mut tx = state
        .pool
        .begin_with("BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY")
        .await?;
    let currency = db::fuel_stops::vehicle_currency(&mut *tx, &access)
        .await?
        .ok_or(ApiError::NotFound)?;
    // The entry a page ended with keeps its place, also when it was deleted since.
    let (mut stop, mut cost) = (None, None);
    match before {
        None => {}
        Some(Cursor::Stop(id)) => {
            stop = db::fuel_stops::cursor(&mut *tx, &access, id).await?;
        }
        Some(Cursor::Cost(id)) => cost = db::costs::cursor(&mut *tx, &access, id).await?,
    }
    let after = stop
        .as_ref()
        .map(Item::Stop)
        .or(cost.as_ref().map(Item::Cost));
    if before.is_some() && after.is_none() {
        return Err(ApiError::field("before", "invalid"));
    }

    let all = Everything::read(&mut tx, &access).await?;
    let station = AskedStation::read(&mut tx, &access, station).await?;
    let mut items = all
        .matching(&mut tx, &access, kind, &filter, station.as_ref())
        .await?;
    let mut sums = CostPeriod::default();
    for item in &items {
        add(&mut sums, item);
    }
    let matching = HistoryMatching {
        stop_count: sums.stop_count,
        cost_count: sums.cost_count,
        volume_l: decimal_text(sums.volume_l),
        fuel_total: money(sums.fuel, &currency),
        other_total: money(sums.other, &currency),
        total: money(sums.total(), &currency),
        currency,
    };
    if let Some(after) = &after {
        items.retain(|item| item.order(after) == Ordering::Less);
    }
    items.sort_by(|a, b| b.order(a));
    let more = items.len() > limit;
    items.truncate(limit);
    let entries = rows(&mut tx, &access, &all.stops, &items).await?;
    tx.commit().await?;
    let years: BTreeSet<i32> = all.of(kind).map(|item| item.local_date().year()).collect();
    Ok(Json(HistoryPage {
        entries,
        next_cursor: items.last().filter(|_| more).map(Item::cursor),
        matching,
        years: years.into_iter().rev().collect(),
        has_costs: !all.costs.is_empty(),
        station: station.and_then(|asked| asked.name),
    }))
}

/// Counts and sums of every month with an entry, newest first, fuel apart from the costs. With
/// `kind`, `year`, `q` and `station` only the entries that the history then shows count, so a month never says
/// more than the rows below it.
#[utoipa::path(
    get,
    path = "/vehicles/{vehicle_id}/history/months",
    operation_id = "list_history_months",
    tag = "costs",
    params(("vehicle_id" = Uuid, Path, description = "The vehicle"), HistoryMonthsQuery),
    responses(
        (status = 200, description = "The months", body = Vec<HistoryMonth>),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 404, description = "`not_found`: no such vehicle, deleted, or not shared with the user", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 422, description = "`kind`: `invalid`; `year`: `invalid`, `out_of_range`; `q`: `too_long`, `invalid` (also for an unknown parameter); `station`: `invalid`", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn months(
    State(state): State<AppState>,
    access: VehicleAccess<Read>,
    query: Result<Query<HistoryMonthsQuery>, QueryRejection>,
) -> Result<Json<Vec<HistoryMonth>>, ApiError> {
    let Query(query) = query.map_err(|_| ApiError::field("q", "invalid"))?;
    let mut errors = Errors::default();
    let kind = parse_kind(&mut errors, query.kind.as_deref());
    let filter = Filter::check(&mut errors, query.year.as_deref(), query.q.as_deref());
    let station = parse_station(&mut errors, query.station.as_deref());
    let filter = errors.finish(filter)?;
    let mut tx = state
        .pool
        .begin_with("BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY")
        .await?;
    let currency = db::fuel_stops::vehicle_currency(&mut *tx, &access)
        .await?
        .ok_or(ApiError::NotFound)?;
    let all = Everything::read(&mut tx, &access).await?;
    let station = AskedStation::read(&mut tx, &access, station).await?;
    let items = all
        .matching(&mut tx, &access, kind, &filter, station.as_ref())
        .await?;
    tx.commit().await?;
    let mut months: BTreeMap<(i32, u8), CostPeriod<CostCategory>> = BTreeMap::new();
    for item in &items {
        let date = item.local_date();
        let month = months.entry((date.year(), date.month().into()));
        add(month.or_default(), item);
    }
    Ok(Json(
        months
            .into_iter()
            .rev()
            .map(|((year, month), sums)| HistoryMonth {
                month: format!("{year:04}-{month:02}"),
                stop_count: sums.stop_count,
                cost_count: sums.cost_count,
                fuel_total: money(sums.fuel, &currency),
                other_total: money(sums.other, &currency),
                total: money(sums.total(), &currency),
            })
            .collect(),
    ))
}
