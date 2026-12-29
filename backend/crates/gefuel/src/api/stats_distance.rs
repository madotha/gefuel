//! `/vehicles/{vehicle_id}/stats/distance`: how far the vehicle was driven (rules: `concept/statistics.md`,
//! "Kilometres"). Periods, dates and errors are those of [`super::stats`].

use axum::{
    Json,
    extract::{Query, State, rejection::QueryRejection},
};
use gefuel_calc::{DistanceStats, DrivenBucket, distance_stats, plans::YearEstimate};
use serde::Serialize;
use time::OffsetDateTime;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::{
    access::vehicle::{Read, VehicleAccess},
    api::{
        stats::{
            StatBucketState, StatPeriod, StatQuery, StatSpan, begin, bucket_key, clock, parse_query,
        },
        vehicles::{date_text, decimal_text},
    },
    db,
    error::{ApiError, ProblemDoc},
    plans,
    web::AppState,
};

/// The kilometres of a period, from reading to reading: its number and what that is made of.
#[derive(Debug, Serialize, ToSchema)]
pub struct StatDistance {
    pub driven_km: String,
    /// How many ways from one reading to the next end in the period.
    pub way_count: usize,
    /// The date of the reading the first of them starts from, often before the period. `null`: the vehicle was
    /// bought with a full tank, on a day nobody entered.
    #[schema(format = Date)]
    pub from: Option<String>,
    /// The date of the reading the last one ends with.
    #[schema(format = Date)]
    pub to: String,
    /// `driven_km` by the days between these two readings, 1 decimal; `null` below 14 days.
    pub km_per_day: Option<String>,
}

/// A quarter or a year of the period.
#[derive(Debug, Serialize, ToSchema)]
pub struct StatDistanceBucket {
    /// `YYYY-Q1` to `YYYY-Q4`, or `YYYY`, as `period.grain` says.
    #[schema(example = "2026-Q4")]
    pub key: String,
    /// The dates of it that lie in the period: the first and the last quarter of the last 12 months are cut.
    #[schema(format = Date)]
    pub from: String,
    #[schema(format = Date)]
    pub to: String,
    pub state: StatBucketState,
    /// `null`: no reading to end a way with, so nobody knows: a gap, not zero. The kilometres are in the next bucket that
    /// has one.
    pub driven_km: Option<String>,
    pub way_count: usize,
}

impl StatDistanceBucket {
    fn new(found: &DrivenBucket) -> Self {
        Self {
            key: bucket_key(found.bucket.key),
            from: date_text(found.bucket.from),
            to: date_text(found.bucket.to),
            state: found.bucket.state.into(),
            driven_km: found.driven.km.map(decimal_text),
            way_count: found.driven.way_count,
        }
    }
}

/// The way from one reading to the next.
#[derive(Debug, Serialize, ToSchema)]
pub struct StatWay {
    /// The stop that ends it.
    pub stop_id: Uuid,
    /// The stop it starts from; `null`: the purchase with a full tank.
    pub start_stop_id: Option<Uuid>,
    /// The date of the stop that ends it.
    #[schema(format = Date)]
    pub local_date: String,
    pub driven_km: String,
}

/// How far the vehicle goes in a year at today's pace: that from the newest reading back to the latest one that is at least 90
/// days older. The readings of costs count, too, as for the dates and contracts that are due by the odometer.
#[derive(Debug, Serialize, ToSchema)]
pub struct StatYearEstimate {
    /// In 365 days, whole kilometres.
    pub driven_km: String,
    /// The two readings it is taken from, 90 to 400 days apart.
    pub from_readings: StatSpan,
}

impl From<YearEstimate> for StatYearEstimate {
    fn from(found: YearEstimate) -> Self {
        Self {
            driven_km: decimal_text(found.km),
            from_readings: found.readings.into(),
        }
    }
}

/// How far the vehicle was driven. Decimals are strings.
#[derive(Debug, Serialize, ToSchema)]
pub struct DistanceStatResponse {
    /// `grain` is `quarters` where the other statistics have months.
    pub period: StatPeriod,
    /// `driven_km` is the number of the page. `null`: no two readings of which the later one is in the period.
    pub totals: Option<StatDistance>,
    /// The kilometres of `period.compared`. `null` also when the first reading is after its first day: they would miss
    /// some. No verdict.
    pub compared_km: Option<String>,
    /// Oldest first; empty when the period is shown by entries.
    pub buckets: Vec<StatDistanceBucket>,
    /// The ways, oldest first, when the period is shown by entries; empty otherwise.
    pub entries: Vec<StatWay>,
    /// Stops of the period without a reading: their kilometres are in the next way.
    pub stops_without_reading: usize,
    /// The date of the first reading: nothing is known before it. `null` also when the kilometres begin with a purchase whose
    /// day nobody entered.
    #[schema(format = Date)]
    pub first_reading: Option<String>,
    /// From today on, whatever the period. `null`: the newest reading has none before it that is 90
    /// to 400 days older, it is more than 90 days old,
    /// nothing was driven, or the vehicle is archived.
    pub year_estimate: Option<StatYearEstimate>,
    /// The kilometres from the last reading of a stop to the one typed when the vehicle was archived: in no other number here.
    /// `null` without the two.
    pub archive_km: Option<String>,
}

/// How far the vehicle was driven in a period, by the odometer.
#[utoipa::path(
    get,
    path = "/vehicles/{vehicle_id}/stats/distance",
    operation_id = "distance_stats",
    tag = "stats",
    params(("vehicle_id" = Uuid, Path, description = "The vehicle"), StatQuery),
    responses(
        (status = 200, description = "The statistic", body = DistanceStatResponse),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 404, description = "`not_found`: no such vehicle, deleted, or not shared with the user", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 422, description = "As for `stats/consumption`", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn distance(
    State(state): State<AppState>,
    access: VehicleAccess<Read>,
    query: Result<Query<StatQuery>, QueryRejection>,
) -> Result<Json<DistanceStatResponse>, ApiError> {
    let (today, period) = parse_query(query, OffsetDateTime::now_utc())?;
    let (mut tx, vehicle) = begin(&state, &access).await?;
    let stops = db::fuel_stops::timeline(&mut *tx, &access).await?;
    let purchase = db::vehicles::full_at_purchase(&mut *tx, &access).await?;
    let readings = db::plans::readings(&mut *tx, access.vehicle_id()).await?;
    tx.commit().await?;

    let found: DistanceStats<Uuid> =
        distance_stats(&stops, purchase, period, clock(today, &vehicle));
    let last_km = stops.iter().filter_map(|stop| stop.odometer_km).max();
    Ok(Json(DistanceStatResponse {
        period: StatPeriod::new(&found.range, stops.iter().map(|stop| stop.local_date)),
        totals: found.driven.km.zip(found.to).map(|(km, to)| StatDistance {
            driven_km: decimal_text(km),
            way_count: found.driven.way_count,
            from: found.from.map(date_text),
            to: date_text(to),
            km_per_day: found.km_per_day.map(|value| value.to_string()),
        }),
        compared_km: found
            .compared
            .and_then(|compared| compared.km)
            .map(decimal_text),
        buckets: found.buckets.iter().map(StatDistanceBucket::new).collect(),
        entries: found
            .entries
            .iter()
            .map(|way| StatWay {
                stop_id: way.end_id,
                start_stop_id: way.start_id,
                local_date: date_text(way.end_local_date),
                driven_km: decimal_text(way.distance_km),
            })
            .collect(),
        stops_without_reading: found.without_reading,
        first_reading: found.first_reading.map(date_text),
        year_estimate: if vehicle.archived_on.is_some() {
            None
        } else {
            plans::odometer(&readings, today)
                .year(today)
                .map(StatYearEstimate::from)
        },
        archive_km: vehicle
            .archive_odometer_km
            .zip(last_km)
            .filter(|(end, last)| end >= last)
            .map(|(end, last)| decimal_text(end - last)),
    }))
}
