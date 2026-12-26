//! Exports: the CSV of the fuel stops of one vehicle (`GET /vehicles/{vehicle_id}/export.csv`, of
//! some of them with `POST`), the same for its costs (`export-costs.csv`) and the JSON backup of the signed-in user (`GET /me/export.json`).
//!
//! - Formats and field rules: [`crate::export`]; queries: [`crate::db::export`].
//! - One export is one `REPEATABLE READ` read-only transaction, so the file is
//!   a consistent snapshot even while others log stops.
//! - The file is written while the rows are read: a task holds the transaction,
//!   reads the stops one by one and hands the text on in chunks of about 32 KiB
//!   through a channel with room for two. Memory stays small however many stops
//!   there are, and a slow client slows the reading down instead of filling memory.
//!   A client that stops reading for a minute, or an export that takes more than ten
//!   minutes, is dropped (the transaction ends with it). At most four exports run
//!   at the same time; another waits up to five seconds, then gets `429`.
//! - What can fail before the first byte (no access, no such vehicle) is answered
//!   with the usual JSON error. A failure later aborts the response, so the client
//!   sees a broken download, never a file that looks complete but is cut off.

use std::{
    collections::HashMap,
    io,
    pin::Pin,
    task::{Context, Poll, ready},
    time::Duration,
};

use axum::{
    body::{Body, Bytes},
    extract::State,
    http::{HeaderValue, Response, StatusCode, header},
};
use serde::Deserialize;
use serde_json::json;
use time::OffsetDateTime;
use tokio::sync::{Semaphore, SemaphorePermit, mpsc};
use tokio_stream::{Stream, StreamExt};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::{
    access::{
        CurrentUser,
        vehicle::{Read, VehicleAccess},
    },
    api::extract::ApiJson,
    db::{self, audit::Action},
    error::{ApiError, ProblemDoc},
    export,
    web::AppState,
};

/// Text collected before it is sent on.
const CHUNK_BYTES: usize = 32 * 1024;
/// How long the client may take for one chunk.
const SEND_TIMEOUT: Duration = Duration::from_secs(60);
/// How long a whole export may take.
const EXPORT_TIMEOUT: Duration = Duration::from_secs(600);
/// How long a request waits for its turn.
const QUEUE_TIMEOUT: Duration = Duration::from_secs(5);
/// Exports running at the same time (each holds a database connection).
const MAX_RUNNING: usize = 4;

static RUNNING: Semaphore = Semaphore::const_new(MAX_RUNNING);

/// Why a writer stopped.
#[derive(Debug)]
enum Stopped {
    /// The client went away or stopped reading.
    ClientGone,
    Database(sqlx::Error),
    Encoding(serde_json::Error),
}

impl From<sqlx::Error> for Stopped {
    fn from(error: sqlx::Error) -> Self {
        Self::Database(error)
    }
}

impl From<serde_json::Error> for Stopped {
    fn from(error: serde_json::Error) -> Self {
        Self::Encoding(error)
    }
}

/// From the writer to the body: a piece of the file, or `None` once it is complete.
type Piece = Option<Bytes>;

/// The body: ends well only after the writer has said that the file is complete. When the
/// writer stops for any other reason (also one that crashes) the response is broken off, so
/// a file that was cut short never looks like a whole one.
struct Pieces {
    receiver: mpsc::Receiver<Piece>,
    ended: bool,
}

impl Stream for Pieces {
    type Item = Result<Bytes, io::Error>;

    fn poll_next(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        if self.ended {
            return Poll::Ready(None);
        }
        let piece = ready!(self.receiver.poll_recv(cx));
        Poll::Ready(match piece {
            Some(Some(bytes)) => Some(Ok(bytes)),
            Some(None) => {
                self.ended = true;
                None
            }
            None => {
                self.ended = true;
                Some(Err(io::Error::other("the export was not completed")))
            }
        })
    }
}

/// Collects text and sends it on in chunks.
struct Out {
    sender: mpsc::Sender<Piece>,
    buffer: String,
}

impl Out {
    async fn push(&mut self, text: &str) -> Result<(), Stopped> {
        self.buffer.push_str(text);
        if self.buffer.len() >= CHUNK_BYTES {
            self.flush().await?;
        }
        Ok(())
    }

    async fn flush(&mut self) -> Result<(), Stopped> {
        if self.buffer.is_empty() {
            return Ok(());
        }
        let chunk = Bytes::from(std::mem::take(&mut self.buffer));
        self.send(Some(chunk)).await
    }

    /// The last piece: from here on the file is complete.
    async fn finish(mut self) -> Result<(), Stopped> {
        self.flush().await?;
        self.send(None).await
    }

    async fn send(&self, piece: Piece) -> Result<(), Stopped> {
        match tokio::time::timeout(SEND_TIMEOUT, self.sender.send(piece)).await {
            Ok(Ok(())) => Ok(()),
            _ => Err(Stopped::ClientGone),
        }
    }
}

/// Waits for a place among the running exports.
async fn take_place() -> Result<SemaphorePermit<'static>, ApiError> {
    match tokio::time::timeout(QUEUE_TIMEOUT, RUNNING.acquire()).await {
        Ok(Ok(permit)) => Ok(permit),
        _ => Err(ApiError::TooManyRequests {
            retry_after_secs: 10,
        }),
    }
}

/// Runs the writer in its own task and answers with its output as the body.
/// A failure of the writer aborts the response.
fn respond<F, Fut>(
    content_type: &'static str,
    file_name: &str,
    permit: SemaphorePermit<'static>,
    writer: F,
) -> Response<Body>
where
    F: FnOnce(Out) -> Fut + Send + 'static,
    Fut: std::future::Future<Output = Result<(), Stopped>> + Send,
{
    // Room for two chunks: the writer runs ahead of the client by at most that.
    let (sender, receiver) = mpsc::channel::<Piece>(2);
    tokio::spawn(async move {
        // The place is given back when the export ends, whichever way.
        let _place = permit;
        let out = Out {
            sender,
            buffer: String::new(),
        };
        // The sender goes with the writer: without the last piece the body breaks off.
        match tokio::time::timeout(EXPORT_TIMEOUT, writer(out)).await {
            Ok(Ok(())) => {}
            Ok(Err(Stopped::ClientGone)) => {
                tracing::info!("an export was dropped: the client stopped reading");
            }
            Ok(Err(Stopped::Database(error))) => {
                let error = db::error_for_log(&error);
                tracing::error!(%error, "an export failed");
            }
            Ok(Err(Stopped::Encoding(error))) => tracing::error!(%error, "an export failed"),
            Err(_) => tracing::error!("an export took too long and was stopped"),
        }
    });
    let body = Body::from_stream(Pieces {
        receiver,
        ended: false,
    });
    let mut response = Response::new(body);
    *response.status_mut() = StatusCode::OK;
    let headers = response.headers_mut();
    headers.insert(header::CONTENT_TYPE, HeaderValue::from_static(content_type));
    headers.insert(
        header::CONTENT_DISPOSITION,
        // The name is ASCII letters, digits, `-` and `.`: nothing to escape.
        HeaderValue::from_str(&format!("attachment; filename=\"{file_name}\""))
            .unwrap_or_else(|_| HeaderValue::from_static("attachment")),
    );
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response
}

/// The stops of one vehicle as CSV: UTF-8 with a byte order mark, `,`, a decimal
/// point, ISO 8601 times with their offset, units in the column names and an ISO 4217
/// currency per row; one line per stop that is not deleted, oldest first. Text from
/// other people that starts like a formula gets a leading `'`.
#[utoipa::path(
    get,
    path = "/vehicles/{vehicle_id}/export.csv",
    tag = "export",
    params(("vehicle_id" = Uuid, Path, description = "The vehicle")),
    responses(
        (status = 200, description = "The CSV file (attachment, `no-store`); the columns are listed in the data model", content_type = "text/csv", body = String),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 404, description = "`not_found`: no such vehicle, deleted, or not shared with the user", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 429, description = "`too_many_requests`: other exports are running", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn vehicle_csv(
    State(state): State<AppState>,
    access: VehicleAccess<Read>,
) -> Result<Response<Body>, ApiError> {
    csv(&state, &access, Rows::Stops, None).await
}

/// Most stops one selection may have.
const MAX_SELECTED: usize = 5000;
/// Tells how many stops the file of a selection holds: the rows come only after the
/// headers, and the app must be able to say that some have vanished.
const STOPS_HEADER: &str = "x-exported-stops";
/// The same for costs.
const COSTS_HEADER: &str = "x-exported-costs";

/// The stops to export.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ExportSelection {
    /// 1 to 5000 fuel stops of the vehicle; an ID sent twice counts once.
    #[schema(min_items = 1, max_items = 5000)]
    pub ids: Vec<Uuid>,
}

/// The CSV of some stops of one vehicle: the same file as `GET`, with only these
/// stops. A stop that is deleted by now (or was never on this vehicle) is left out;
/// the header `X-Exported-Stops` tells how many the file holds.
#[utoipa::path(
    post,
    path = "/vehicles/{vehicle_id}/export.csv",
    operation_id = "export_selected_fuel_stops",
    tag = "export",
    params(("vehicle_id" = Uuid, Path, description = "The vehicle")),
    request_body = ExportSelection,
    responses(
        (status = 200, description = "The CSV file (attachment, `no-store`)", content_type = "text/csv", body = String,
            headers(("X-Exported-Stops" = i64, description = "How many stops the file holds"))),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 404, description = "`not_found`: no such vehicle, deleted, or not shared with the user", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 413, description = "`payload_too_large`: more than 256 KiB", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 422, description = "`ids`: `required`, `too_many`; `body`: `invalid`", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 429, description = "`too_many_requests`: other exports are running", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn selection_csv(
    State(state): State<AppState>,
    access: VehicleAccess<Read>,
    ApiJson(body): ApiJson<ExportSelection>,
) -> Result<Response<Body>, ApiError> {
    let ids = checked(body.ids)?;
    csv(&state, &access, Rows::Stops, Some(ids)).await
}

fn checked(ids: Vec<Uuid>) -> Result<Vec<Uuid>, ApiError> {
    if ids.is_empty() {
        return Err(ApiError::field("ids", "required"));
    }
    if ids.len() > MAX_SELECTED {
        return Err(ApiError::field("ids", "too_many"));
    }
    Ok(ids)
}

/// The costs of one vehicle as CSV, with the rules of the CSV of its stops: one line per cost that is
/// not deleted, oldest first.
#[utoipa::path(
    get,
    path = "/vehicles/{vehicle_id}/export-costs.csv",
    operation_id = "export_costs",
    tag = "export",
    params(("vehicle_id" = Uuid, Path, description = "The vehicle")),
    responses(
        (status = 200, description = "The CSV file (attachment, `no-store`); the columns are listed in the data model", content_type = "text/csv", body = String),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 404, description = "`not_found`: no such vehicle, deleted, or not shared with the user", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 429, description = "`too_many_requests`: other exports are running", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn costs_csv(
    State(state): State<AppState>,
    access: VehicleAccess<Read>,
) -> Result<Response<Body>, ApiError> {
    csv(&state, &access, Rows::Costs, None).await
}

/// The costs to export.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CostExportSelection {
    /// 1 to 5000 costs of the vehicle; an ID sent twice counts once.
    #[schema(min_items = 1, max_items = 5000)]
    pub ids: Vec<Uuid>,
}

/// The CSV of some costs of one vehicle: the same file as `GET`, with only these. A cost that is
/// deleted by now (or was never on this vehicle) is left out; the header `X-Exported-Costs` tells
/// how many the file holds.
#[utoipa::path(
    post,
    path = "/vehicles/{vehicle_id}/export-costs.csv",
    operation_id = "export_selected_costs",
    tag = "export",
    params(("vehicle_id" = Uuid, Path, description = "The vehicle")),
    request_body = CostExportSelection,
    responses(
        (status = 200, description = "The CSV file (attachment, `no-store`)", content_type = "text/csv", body = String,
            headers(("X-Exported-Costs" = i64, description = "How many costs the file holds"))),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 404, description = "`not_found`: no such vehicle, deleted, or not shared with the user", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 413, description = "`payload_too_large`: more than 256 KiB", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 422, description = "`ids`: `required`, `too_many`; `body`: `invalid`", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 429, description = "`too_many_requests`: other exports are running", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn selected_costs_csv(
    State(state): State<AppState>,
    access: VehicleAccess<Read>,
    ApiJson(body): ApiJson<CostExportSelection>,
) -> Result<Response<Body>, ApiError> {
    let ids = checked(body.ids)?;
    csv(&state, &access, Rows::Costs, Some(ids)).await
}

/// What a CSV holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Rows {
    Stops,
    Costs,
}

/// The CSV of all stops or costs, or of `selected` ones.
async fn csv(
    state: &AppState,
    access: &VehicleAccess<Read>,
    rows: Rows,
    selected: Option<Vec<Uuid>>,
) -> Result<Response<Body>, ApiError> {
    let permit = take_place().await?;
    let mut tx = state
        .pool
        .begin_with("BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY")
        .await?;
    let vehicle = db::vehicles::get(&mut *tx, access)
        .await?
        .ok_or(ApiError::NotFound)?;
    let (user_id, vehicle_id) = (access.user_id(), access.vehicle_id());
    // The same snapshot as the rows, so the number is right.
    let count = match (&selected, rows) {
        (Some(ids), Rows::Stops) => {
            Some(db::export::count(&mut tx, user_id, vehicle_id, ids).await?)
        }
        (Some(ids), Rows::Costs) => {
            Some(db::export::count_costs(&mut tx, user_id, vehicle_id, ids).await?)
        }
        (None, _) => None,
    };
    let mut detail = json!({ "format": "csv" });
    if rows == Rows::Costs {
        detail["content"] = json!("costs");
    }
    let (selected_key, count_header) = match rows {
        Rows::Stops => ("selected_stops", STOPS_HEADER),
        Rows::Costs => ("selected_costs", COSTS_HEADER),
    };
    if let Some(count) = count {
        detail[selected_key] = json!(count);
    }
    db::audit::record(
        &state.pool,
        Some(user_id),
        Action::VehicleExported,
        Some(("vehicle", vehicle_id)),
        detail,
    )
    .await?;
    let today = OffsetDateTime::now_utc().date();
    let file_name = match rows {
        Rows::Stops => export::csv_file_name(&vehicle.name, today),
        Rows::Costs => export::cost_csv_file_name(&vehicle.name, today),
    };
    let mut response = respond(
        "text/csv; charset=utf-8",
        &file_name,
        permit,
        move |mut out| async move {
            let ids = selected.as_deref();
            match rows {
                Rows::Stops => {
                    out.push(&export::csv_header()).await?;
                    let mut stops = db::export::stops(&mut tx, user_id, vehicle_id, ids);
                    while let Some(stop) = stops.next().await {
                        out.push(&export::csv_row(&stop?)).await?;
                    }
                }
                Rows::Costs => {
                    out.push(&export::cost_csv_header()).await?;
                    let mut costs = db::export::costs(&mut tx, user_id, vehicle_id, ids);
                    while let Some(cost) = costs.next().await {
                        out.push(&export::cost_csv_row(&cost?)).await?;
                    }
                }
            }
            out.finish().await
        },
    );
    if let Some(count) = count {
        response
            .headers_mut()
            .insert(count_header, HeaderValue::from(count));
    }
    Ok(response)
}

/// The backup of everything the signed-in user has in Gefuel, as JSON: the
/// vehicles they own and those shared with them (with their role), plates and all
/// stops, costs and plans that are not deleted (a plan for the owner only is in the owner's backup alone).
/// No password, second factor, session, token, sign-in
/// provider or invitation; of other people only the owner's display name on a
/// shared vehicle. Described by `backup.schema.json` (`format_version` 1).
#[utoipa::path(
    get,
    path = "/me/export.json",
    tag = "export",
    responses(
        (status = 200, description = "The JSON backup (attachment, `no-store`)", content_type = "application/json", body = String),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 429, description = "`too_many_requests`: other exports are running", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn backup(
    State(state): State<AppState>,
    user: CurrentUser,
) -> Result<Response<Body>, ApiError> {
    let permit = take_place().await?;
    let mut tx = state
        .pool
        .begin_with("BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY")
        .await?;
    let user_id = user.id();
    let profile = db::export::user(&mut tx, user_id)
        .await?
        .ok_or(ApiError::Unauthorized)?;
    let vehicles = db::vehicles::list_visible(&mut *tx, user_id).await?;
    let mut plates: HashMap<Uuid, Vec<db::vehicles::Plate>> = HashMap::new();
    for plate in db::vehicles::plates_of_visible(&mut *tx, user_id).await? {
        plates.entry(plate.vehicle_id).or_default().push(plate);
    }
    db::audit::record(
        &state.pool,
        Some(user_id),
        Action::BackupExported,
        None,
        json!({ "vehicles": vehicles.len() }),
    )
    .await?;
    let now = OffsetDateTime::now_utc();
    let file_name = export::backup_file_name(now.date());
    Ok(respond(
        "application/json",
        &file_name,
        permit,
        move |mut out| async move {
            out.push(&export::backup_head(
                now,
                &profile.username,
                &profile.display_name,
            )?)
            .await?;
            for (index, vehicle) in vehicles.iter().enumerate() {
                let own_plates = plates.get(&vehicle.id).map_or(&[][..], Vec::as_slice);
                out.push(&export::backup_vehicle_start(
                    index == 0,
                    vehicle,
                    own_plates,
                )?)
                .await?;
                let mut stops = db::export::stops(&mut tx, user_id, vehicle.id, None);
                let mut first = true;
                while let Some(stop) = stops.next().await {
                    out.push(&export::backup_stop(first, &stop?)?).await?;
                    first = false;
                }
                drop(stops);
                out.push(export::backup_costs_start(!first)).await?;
                let mut costs = db::export::costs(&mut tx, user_id, vehicle.id, None);
                let mut first = true;
                while let Some(cost) = costs.next().await {
                    out.push(&export::backup_cost(first, &cost?)?).await?;
                    first = false;
                }
                drop(costs);
                out.push(export::backup_plans_start(!first)).await?;
                let mut plans = db::plans::export(&mut tx, user_id, vehicle.id);
                let mut first = true;
                while let Some(plan) = plans.next().await {
                    out.push(&export::backup_plan(first, &plan?)?).await?;
                    first = false;
                }
                drop(plans);
                out.push(export::backup_vehicle_end(!first)).await?;
            }
            out.push(export::backup_end(!vehicles.is_empty())).await?;
            out.finish().await
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn body_of<F, Fut>(writer: F) -> (Vec<u8>, bool)
    where
        F: FnOnce(Out) -> Fut + Send + 'static,
        Fut: std::future::Future<Output = Result<(), Stopped>> + Send,
    {
        static ONE: Semaphore = Semaphore::const_new(8);
        let permit = ONE.acquire().await.unwrap();
        let mut stream = respond("text/csv", "x.csv", permit, writer)
            .into_body()
            .into_data_stream();
        let mut read = Vec::new();
        while let Some(piece) = stream.next().await {
            match piece {
                Ok(bytes) => read.extend_from_slice(&bytes),
                Err(_) => return (read, false),
            }
        }
        (read, true)
    }

    #[tokio::test]
    async fn only_a_complete_file_ends_well() {
        let whole = body_of(|mut out| async move {
            out.push("a,b\r\n").await?;
            out.finish().await
        });
        assert_eq!(whole.await, (b"a,b\r\n".to_vec(), true));

        // The client stalled, the database failed, or the writer forgot to say that it is done.
        let gone = body_of(|mut out| async move {
            out.push("a,b\r\n").await?;
            out.flush().await?;
            Err(Stopped::ClientGone)
        });
        assert_eq!(gone.await, (b"a,b\r\n".to_vec(), false));
        let failed = body_of(|_| async { Err(Stopped::Database(sqlx::Error::PoolClosed)) });
        assert_eq!(failed.await, (Vec::new(), false));
        let silent = body_of(|mut out| async move { out.flush().await });
        assert!(!silent.await.1);
        let crashed = body_of(|_| async { panic!("on purpose") });
        assert!(!crashed.await.1);
    }

    #[tokio::test(start_paused = true)]
    async fn a_client_that_stops_reading_gets_no_whole_file() {
        let permit = RUNNING.acquire().await.unwrap();
        let response = respond("text/csv", "x.csv", permit, |mut out| async move {
            for _ in 0..10 {
                out.push(&"x".repeat(CHUNK_BYTES)).await?;
            }
            out.finish().await
        });
        tokio::time::sleep(SEND_TIMEOUT * 2).await;
        assert_eq!(
            RUNNING.available_permits(),
            MAX_RUNNING,
            "the place is free"
        );
        let mut stream = response.into_body().into_data_stream();
        let mut last = None;
        while let Some(piece) = stream.next().await {
            last = Some(piece.is_ok());
        }
        assert_eq!(last, Some(false));
    }
}
