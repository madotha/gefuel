//! The export formats, as plain functions over stored rows (no I/O): the two CSV files
//! of one vehicle (fuel stops, costs) and the JSON backup of one user. The endpoints are in
//! `api::export`, the queries in `db::export`.
//!
//! - Numbers are exact decimals written as text, never floats. Values are what is
//!   stored; only trailing zeros beyond a currency's decimals are dropped.
//! - Text that other people can write (station, fuel name, title, vendor, tags, note) is
//!   neutralised in the CSV so a spreadsheet does not run it as a formula
//!   ([`neutralise`]); the JSON backup keeps every text exactly.
//! - The formats are documented in `concept/data-model.md`; the JSON has a schema,
//!   `backend/schema/gefuel-backup.v1.schema.json`.

use std::borrow::Cow;

use rust_decimal::Decimal;
use serde::Serialize;
use time::{OffsetDateTime, UtcOffset, format_description::well_known::Rfc3339};
use uuid::Uuid;

use crate::{
    currency,
    db::{
        costs::Cost,
        export::ExportStop,
        plans::Plan,
        vehicles::{Plate, Vehicle},
    },
};

/// The `format` value of the JSON backup.
pub const BACKUP_FORMAT: &str = "gefuel-backup";
/// Version of the JSON backup's structure. A change that breaks a reader adds one.
pub const BACKUP_FORMAT_VERSION: u32 = 1;

/// The columns of the CSV, in this order. Part of the contract: a column is
/// never moved or renamed; a new one is added at the end.
pub const CSV_COLUMNS: [&str; 27] = [
    "stop_id",
    "occurred_at",
    "odometer_km",
    "volume_l",
    "full_tank",
    "missed_previous_stop",
    "currency",
    "pump_total",
    "pump_price_per_l",
    "coupon_per_l",
    "paid_total",
    "price_entry",
    "paid_entry",
    "fx_rate_to_vehicle_currency",
    "fx_source",
    "fx_rate_date",
    "vehicle_currency",
    "paid_total_in_vehicle_currency",
    "fuel_type",
    "fuel_type_name",
    "station_name",
    "station_lat",
    "station_lon",
    "tags",
    "note",
    "trip_a_km",
    "trip_b_km",
];

/// The columns of the CSV of the costs, under the same contract.
pub const COST_CSV_COLUMNS: [&str; 19] = [
    "cost_id",
    "occurred_at",
    "category",
    "title",
    "vendor",
    "currency",
    "amount",
    "fx_rate_to_vehicle_currency",
    "fx_source",
    "fx_rate_date",
    "vehicle_currency",
    "amount_in_vehicle_currency",
    "odometer_km",
    "period_from",
    "period_until",
    "warranty_until",
    "warranty_km",
    "tags",
    "note",
];

/// The UTF-8 byte order mark at the start of the CSV, so that spreadsheets
/// read umlauts and emoji right.
pub const BOM: &str = "\u{feff}";

/// `YYYY-MM-DD`.
fn date_text(date: time::Date) -> String {
    format!(
        "{:04}-{:02}-{:02}",
        date.year(),
        u8::from(date.month()),
        date.day()
    )
}

/// The value without trailing zeros; at least `min_scale` decimals.
fn exact(value: Decimal, min_scale: u32) -> String {
    let mut value = value.normalize();
    if value.scale() < min_scale {
        value.rescale(min_scale);
    }
    value.to_string()
}

/// Money with the decimals of its currency (more only when stored).
fn money(value: Decimal, code: &str) -> String {
    exact(
        value,
        currency::decimals(code).unwrap_or(gefuel_calc::pricing::MAX_CURRENCY_DECIMALS),
    )
}

fn plain(value: Decimal) -> String {
    exact(value, 0)
}

/// The instant with the offset it was entered in, ISO 8601.
fn as_entered(at: OffsetDateTime, utc_offset_minutes: i16) -> OffsetDateTime {
    UtcOffset::from_whole_seconds(i32::from(utc_offset_minutes) * 60)
        .map_or(at, |offset| at.to_offset(offset))
}

fn iso(at: OffsetDateTime) -> String {
    at.format(&Rfc3339).unwrap_or_default()
}

/// A text cell that no spreadsheet runs as a formula: a text that starts with
/// `=`, `+`, `-`, `@`, a tab or a carriage return gets a `'` in front (the
/// spreadsheet then shows the text as typed, without the apostrophe).
#[must_use]
pub fn neutralise(text: &str) -> Cow<'_, str> {
    if text.starts_with(['=', '+', '-', '@', '\t', '\r']) {
        Cow::Owned(format!("'{text}"))
    } else {
        Cow::Borrowed(text)
    }
}

/// One CSV field as RFC 4180 has it: quoted when it holds a comma, a quote or a
/// line break, quotes doubled.
pub fn push_field(row: &mut String, field: &str) {
    if field.contains([',', '"', '\r', '\n']) {
        row.push('"');
        for ch in field.chars() {
            if ch == '"' {
                row.push('"');
            }
            row.push(ch);
        }
        row.push('"');
    } else {
        row.push_str(field);
    }
}

/// The tags in one cell: separated by `;`, a `;` or `\` inside a tag is
/// written `\;` or `\\`.
fn tags_cell(tags: &[String]) -> String {
    tags.iter()
        .map(|tag| tag.replace('\\', "\\\\").replace(';', "\\;"))
        .collect::<Vec<_>>()
        .join(";")
}

/// The header line with these columns, with the byte order mark.
fn header(columns: &[&str]) -> String {
    format!("{BOM}{}\r\n", columns.join(","))
}

/// The header line of the fuel stops.
#[must_use]
pub fn csv_header() -> String {
    header(&CSV_COLUMNS)
}

/// The header line of the costs.
#[must_use]
pub fn cost_csv_header() -> String {
    header(&COST_CSV_COLUMNS)
}

/// The tags as a text cell, neutralised.
fn tags_text(tags: &[String]) -> Cow<'static, str> {
    Cow::Owned(neutralise(&tags_cell(tags)).into_owned())
}

/// The cells as a line that ends with CRLF.
fn line(cells: &[Cow<'_, str>]) -> String {
    let mut line = String::new();
    for (index, cell) in cells.iter().enumerate() {
        if index > 0 {
            line.push(',');
        }
        push_field(&mut line, cell);
    }
    line.push_str("\r\n");
    line
}

/// One stop as a CSV line (ends with CRLF).
#[must_use]
pub fn csv_row(stop: &ExportStop) -> String {
    let cells: [Cow<'_, str>; 27] = [
        Cow::Owned(stop.id.to_string()),
        Cow::Owned(iso(as_entered(stop.occurred_at, stop.utc_offset_minutes))),
        opt(stop.odometer_km.map(plain)),
        Cow::Owned(plain(stop.volume_l)),
        Cow::Borrowed(yes_no(stop.is_full)),
        Cow::Borrowed(yes_no(stop.missed_previous)),
        Cow::Borrowed(&stop.currency),
        Cow::Owned(money(stop.pump_total, &stop.currency)),
        Cow::Owned(exact(stop.pump_price_per_l, 3)),
        opt(stop.coupon_per_l.map(plain)),
        Cow::Owned(money(stop.paid_total, &stop.currency)),
        Cow::Borrowed(&stop.price_entry),
        Cow::Borrowed(&stop.paid_entry),
        Cow::Owned(plain(stop.fx_rate)),
        Cow::Borrowed(&stop.fx_source),
        opt(stop.fx_rate_date.map(date_text)),
        Cow::Borrowed(&stop.vehicle_currency),
        Cow::Owned(money(stop.paid_total_vehicle, &stop.vehicle_currency)),
        opt(stop.fuel_type.clone()),
        text(stop.fuel_type_other.as_deref()),
        text(stop.station_name.as_deref()),
        opt(stop.station_lat.map(plain)),
        opt(stop.station_lon.map(plain)),
        tags_text(&stop.tags),
        text(stop.note.as_deref()),
        opt(stop.trip_a_km.map(plain)),
        opt(stop.trip_b_km.map(plain)),
    ];
    line(&cells)
}

/// The amount in its currency; none without an amount.
fn cost_money(value: Option<Decimal>, code: Option<&str>) -> Option<String> {
    Some(money(value?, code?))
}

/// One cost as a CSV line (ends with CRLF).
#[must_use]
pub fn cost_csv_row(cost: &Cost) -> String {
    let vehicle_currency = Some(cost.vehicle_currency.as_str());
    let cells: [Cow<'_, str>; 19] = [
        Cow::Owned(cost.id.to_string()),
        Cow::Owned(iso(as_entered(cost.occurred_at, cost.utc_offset_minutes))),
        Cow::Borrowed(&cost.category),
        text(cost.title.as_deref()),
        text(cost.vendor.as_deref()),
        opt(cost.currency.clone()),
        opt(cost_money(cost.amount, cost.currency.as_deref())),
        opt(cost.fx_rate.map(plain)),
        opt(cost.fx_source.clone()),
        opt(cost.fx_rate_date.map(date_text)),
        Cow::Borrowed(&cost.vehicle_currency),
        opt(cost_money(cost.amount_vehicle, vehicle_currency)),
        opt(cost.odometer_km.map(plain)),
        opt(cost.period_from.map(date_text)),
        opt(cost.period_until.map(date_text)),
        opt(cost.warranty_until.map(date_text)),
        opt(cost.warranty_km.map(plain)),
        tags_text(&cost.tags),
        text(cost.note.as_deref()),
    ];
    line(&cells)
}

/// A text cell, neutralised; empty for none.
fn text(value: Option<&str>) -> Cow<'_, str> {
    value.map_or(Cow::Borrowed(""), neutralise)
}

fn opt<'a>(value: Option<String>) -> Cow<'a, str> {
    value.map_or(Cow::Borrowed(""), Cow::Owned)
}

fn yes_no(value: bool) -> &'static str {
    if value { "true" } else { "false" }
}

/// A file name that is safe everywhere: ASCII letters, digits, `-` and `.`
/// only, whatever the vehicle is called.
#[must_use]
pub fn csv_file_name(vehicle_name: &str, date: time::Date) -> String {
    format!("gefuel-{}-{}.csv", file_slug(vehicle_name), date_text(date))
}

/// The same for the CSV of the costs.
#[must_use]
pub fn cost_csv_file_name(vehicle_name: &str, date: time::Date) -> String {
    let slug = file_slug(vehicle_name);
    format!("gefuel-{slug}-costs-{}.csv", date_text(date))
}

#[must_use]
pub fn backup_file_name(date: time::Date) -> String {
    format!("gefuel-backup-{}.json", date_text(date))
}

/// Letters and digits of the name as ASCII (umlauts as `ae`, `oe`, `ue`), the
/// rest as single hyphens; at most 40 characters; `vehicle` when nothing is left.
fn file_slug(name: &str) -> String {
    let mut slug = String::new();
    let mut pending_hyphen = false;
    for ch in name.chars() {
        let piece: &str = match ch {
            'ä' | 'Ä' => "ae",
            'ö' | 'Ö' => "oe",
            'ü' | 'Ü' => "ue",
            'ß' => "ss",
            _ if ch.is_ascii_alphanumeric() => "",
            _ => {
                pending_hyphen = true;
                continue;
            }
        };
        if pending_hyphen && !slug.is_empty() {
            slug.push('-');
        }
        pending_hyphen = false;
        if piece.is_empty() {
            slug.push(ch.to_ascii_lowercase());
        } else {
            slug.push_str(piece);
        }
        if slug.len() >= 40 {
            break;
        }
    }
    if slug.is_empty() {
        "vehicle".to_owned()
    } else {
        slug
    }
}

// ---------------------------------------------------------------------------
// The JSON backup

/// Units of the backup, written into the file so it explains itself.
#[derive(Debug, Serialize)]
struct Units {
    distance: &'static str,
    volume: &'static str,
    consumption: &'static str,
    coordinates: &'static str,
    time: &'static str,
    numbers: &'static str,
}

/// The start of the file: everything before the vehicles.
#[derive(Debug, Serialize)]
struct Head<'a> {
    format: &'static str,
    format_version: u32,
    #[serde(with = "time::serde::rfc3339")]
    exported_at: OffsetDateTime,
    app_version: &'static str,
    units: Units,
    user: BackupUser<'a>,
}

/// The signed-in user: enough to recognise the backup, nothing that signs in.
#[derive(Debug, Serialize)]
struct BackupUser<'a> {
    username: &'a str,
    display_name: &'a str,
}

#[derive(Debug, Serialize)]
struct BackupPlate<'a> {
    plate: &'a str,
    note: Option<&'a str>,
}

/// Who owns a vehicle the user does not own: the name the app shows.
#[derive(Debug, Serialize)]
struct BackupOwner<'a> {
    display_name: &'a str,
}

/// What was typed when a vehicle was archived. `sale_price` is in the vehicle's currency.
#[derive(Debug, Serialize)]
struct BackupArchive<'a> {
    reason: &'a str,
    date: String,
    odometer_km: Option<String>,
    sale_price: Option<String>,
}

/// A vehicle without its stops (those follow as `"stops": [...]`).
#[derive(Debug, Serialize)]
struct BackupVehicle<'a> {
    id: Uuid,
    /// `owner`, `member` or `read_only`: the user's role for it.
    role: &'a str,
    /// Only for vehicles of someone else.
    #[serde(skip_serializing_if = "Option::is_none")]
    owner: Option<BackupOwner<'a>>,
    name: &'a str,
    vehicle_kind: &'a str,
    fuel_type: &'a str,
    fuel_type_other: Option<&'a str>,
    tank_capacity_l: Option<String>,
    currency: &'a str,
    purchase_date: Option<String>,
    purchase_odometer_km: Option<String>,
    purchase_full_tank: bool,
    /// The backup holds no pictures.
    has_photo: bool,
    /// `null`: in use.
    archived: Option<BackupArchive<'a>>,
    plates: Vec<BackupPlate<'a>>,
    #[serde(with = "time::serde::rfc3339")]
    created_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    updated_at: OffsetDateTime,
}

/// A stop of the backup. Every stored field, derived ones included, so an
/// import can check its own arithmetic against them.
#[derive(Debug, Serialize)]
struct BackupStop<'a> {
    id: Uuid,
    occurred_at: String,
    local_date: String,
    utc_offset_minutes: i16,
    odometer_km: Option<String>,
    is_full: bool,
    missed_previous: bool,
    volume_l: String,
    price_entry: &'a str,
    currency: &'a str,
    pump_total: String,
    pump_price_per_l: String,
    coupon_per_l: Option<String>,
    paid_entry: &'a str,
    paid_total: String,
    fx_rate: String,
    fx_source: &'a str,
    fx_rate_date: Option<String>,
    paid_total_vehicle: String,
    fuel_type: Option<&'a str>,
    fuel_type_other: Option<&'a str>,
    station_name: Option<&'a str>,
    station_lat: Option<String>,
    station_lon: Option<String>,
    station_osm_id: Option<&'a str>,
    tags: &'a [String],
    note: Option<&'a str>,
    trip_a_km: Option<String>,
    trip_b_km: Option<String>,
    #[serde(with = "time::serde::rfc3339")]
    created_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    updated_at: OffsetDateTime,
}

/// A cost of the backup, with every stored field like a stop.
#[derive(Debug, Serialize)]
struct BackupCost<'a> {
    id: Uuid,
    occurred_at: String,
    local_date: String,
    utc_offset_minutes: i16,
    category: &'a str,
    title: Option<&'a str>,
    vendor: Option<&'a str>,
    currency: Option<&'a str>,
    amount: Option<String>,
    fx_rate: Option<String>,
    fx_source: Option<&'a str>,
    fx_rate_date: Option<String>,
    amount_vehicle: Option<String>,
    odometer_km: Option<String>,
    period_from: Option<String>,
    period_until: Option<String>,
    warranty_until: Option<String>,
    warranty_km: Option<String>,
    tags: &'a [String],
    note: Option<&'a str>,
    /// The plan it completed, only if that is in the backup, too.
    #[serde(skip_serializing_if = "Option::is_none")]
    plan_id: Option<Uuid>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    automatic: bool,
    #[serde(with = "time::serde::rfc3339")]
    created_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    updated_at: OffsetDateTime,
}

/// A plan of the backup, with every stored field. Not in it, like for all of the inbox: who has put it off
/// and who was told.
#[derive(Debug, Serialize)]
struct BackupPlan<'a> {
    id: Uuid,
    kind: &'a str,
    category: &'a str,
    title: Option<&'a str>,
    due_date: Option<String>,
    due_day: Option<i16>,
    due_km: Option<String>,
    repeat_months: Option<i32>,
    repeat_km: Option<String>,
    repeat_from: &'a str,
    lead_days: Option<i32>,
    lead_km: Option<String>,
    amount: Option<String>,
    currency: Option<&'a str>,
    auto_log: bool,
    provider: Option<&'a str>,
    contract_number: Option<&'a str>,
    term_start: Option<String>,
    term_end: Option<String>,
    term_day: Option<i16>,
    notice_months: Option<i32>,
    renew_months: Option<i32>,
    owner_only: bool,
    last_done_date: Option<String>,
    last_done_km: Option<String>,
    #[serde(with = "time::serde::rfc3339::option")]
    ended_at: Option<OffsetDateTime>,
    #[serde(with = "time::serde::rfc3339")]
    created_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    updated_at: OffsetDateTime,
}

/// The start of the backup, up to and including the opening of the vehicle list.
pub fn backup_head(
    now: OffsetDateTime,
    username: &str,
    display_name: &str,
) -> Result<String, serde_json::Error> {
    let head = Head {
        format: BACKUP_FORMAT,
        format_version: BACKUP_FORMAT_VERSION,
        exported_at: now,
        app_version: env!("CARGO_PKG_VERSION"),
        units: Units {
            distance: "km",
            volume: "l",
            consumption: "l per 100 km",
            coordinates: "degrees (WGS 84), decimal",
            time: "ISO 8601 with the offset the stop or cost was entered in; created_at and updated_at in UTC",
            numbers: "decimal numbers as text with a decimal point; money in the currency of its stop or \
                      cost, paid_total_vehicle and amount_vehicle in the currency of the vehicle",
        },
        user: BackupUser {
            username,
            display_name,
        },
    };
    let mut text = serde_json::to_string(&head)?;
    // Reopen the object: the vehicles follow.
    text.pop();
    text.push_str(",\n\"vehicles\": [");
    Ok(text)
}

/// The opening of one vehicle up to `"stops": [` (followed by [`backup_stop`]
/// lines separated by commas, [`backup_costs_start`], [`backup_cost`] in the same way,
/// [`backup_plans_start`], [`backup_plan`], then [`backup_vehicle_end`]). `first` is false
/// for every vehicle after the first.
pub fn backup_vehicle_start(
    first: bool,
    vehicle: &Vehicle,
    plates: &[Plate],
) -> Result<String, serde_json::Error> {
    let entry = BackupVehicle {
        id: vehicle.id,
        role: &vehicle.role,
        owner: (vehicle.role != "owner").then_some(BackupOwner {
            display_name: &vehicle.owner_display_name,
        }),
        name: &vehicle.name,
        vehicle_kind: &vehicle.vehicle_kind,
        fuel_type: &vehicle.fuel_type,
        fuel_type_other: vehicle.fuel_type_other.as_deref(),
        tank_capacity_l: vehicle.tank_capacity_l.map(plain),
        currency: &vehicle.currency,
        purchase_date: vehicle.purchase_date.map(date_text),
        purchase_odometer_km: vehicle.purchase_odometer_km.map(plain),
        purchase_full_tank: vehicle.purchase_full_tank,
        has_photo: vehicle.photo_version.is_some(),
        archived: vehicle
            .archived_on
            .zip(vehicle.archive_reason.as_deref())
            .map(|(date, reason)| BackupArchive {
                reason,
                date: date_text(date),
                odometer_km: vehicle.archive_odometer_km.map(plain),
                sale_price: vehicle
                    .sale_price
                    .map(|price| money(price, &vehicle.currency)),
            }),
        plates: plates
            .iter()
            .map(|plate| BackupPlate {
                plate: &plate.plate,
                note: plate.note.as_deref(),
            })
            .collect(),
        created_at: vehicle.created_at,
        updated_at: vehicle.updated_at,
    };
    let mut text = String::from(if first { "\n" } else { ",\n" });
    text.push_str(&serde_json::to_string(&entry)?);
    // Reopen the object: the stops follow.
    text.pop();
    text.push_str(",\n\"stops\": [");
    Ok(text)
}

/// One stop; `first` is false for every stop after the first of its vehicle.
pub fn backup_stop(first: bool, stop: &ExportStop) -> Result<String, serde_json::Error> {
    let entry = BackupStop {
        id: stop.id,
        occurred_at: iso(as_entered(stop.occurred_at, stop.utc_offset_minutes)),
        local_date: date_text(stop.local_date),
        utc_offset_minutes: stop.utc_offset_minutes,
        odometer_km: stop.odometer_km.map(plain),
        is_full: stop.is_full,
        missed_previous: stop.missed_previous,
        volume_l: plain(stop.volume_l),
        price_entry: &stop.price_entry,
        currency: &stop.currency,
        pump_total: money(stop.pump_total, &stop.currency),
        pump_price_per_l: exact(stop.pump_price_per_l, 3),
        coupon_per_l: stop.coupon_per_l.map(plain),
        paid_entry: &stop.paid_entry,
        paid_total: money(stop.paid_total, &stop.currency),
        fx_rate: plain(stop.fx_rate),
        fx_source: &stop.fx_source,
        fx_rate_date: stop.fx_rate_date.map(date_text),
        paid_total_vehicle: money(stop.paid_total_vehicle, &stop.vehicle_currency),
        fuel_type: stop.fuel_type.as_deref(),
        fuel_type_other: stop.fuel_type_other.as_deref(),
        station_name: stop.station_name.as_deref(),
        station_lat: stop.station_lat.map(plain),
        station_lon: stop.station_lon.map(plain),
        station_osm_id: stop.station_osm_id.as_deref(),
        tags: &stop.tags,
        note: stop.note.as_deref(),
        trip_a_km: stop.trip_a_km.map(plain),
        trip_b_km: stop.trip_b_km.map(plain),
        created_at: stop.created_at,
        updated_at: stop.updated_at,
    };
    let mut text = String::from(if first { "\n" } else { ",\n" });
    text.push_str(&serde_json::to_string(&entry)?);
    Ok(text)
}

/// From the stops of a vehicle to its costs.
#[must_use]
pub fn backup_costs_start(has_stops: bool) -> &'static str {
    if has_stops {
        "\n],\n\"costs\": ["
    } else {
        "],\n\"costs\": ["
    }
}

/// One cost; `first` is false for every cost after the first of its vehicle.
pub fn backup_cost(first: bool, cost: &Cost) -> Result<String, serde_json::Error> {
    let entry = BackupCost {
        id: cost.id,
        occurred_at: iso(as_entered(cost.occurred_at, cost.utc_offset_minutes)),
        local_date: date_text(cost.local_date),
        utc_offset_minutes: cost.utc_offset_minutes,
        category: &cost.category,
        title: cost.title.as_deref(),
        vendor: cost.vendor.as_deref(),
        currency: cost.currency.as_deref(),
        amount: cost_money(cost.amount, cost.currency.as_deref()),
        fx_rate: cost.fx_rate.map(plain),
        fx_source: cost.fx_source.as_deref(),
        fx_rate_date: cost.fx_rate_date.map(date_text),
        amount_vehicle: cost_money(cost.amount_vehicle, Some(&cost.vehicle_currency)),
        odometer_km: cost.odometer_km.map(plain),
        period_from: cost.period_from.map(date_text),
        period_until: cost.period_until.map(date_text),
        warranty_until: cost.warranty_until.map(date_text),
        warranty_km: cost.warranty_km.map(plain),
        tags: &cost.tags,
        note: cost.note.as_deref(),
        plan_id: cost.plan_id,
        automatic: cost.automatic,
        created_at: cost.created_at,
        updated_at: cost.updated_at,
    };
    let mut text = String::from(if first { "\n" } else { ",\n" });
    text.push_str(&serde_json::to_string(&entry)?);
    Ok(text)
}

/// From the costs of a vehicle to its plans.
#[must_use]
pub fn backup_plans_start(has_costs: bool) -> &'static str {
    if has_costs {
        "\n],\n\"plans\": ["
    } else {
        "],\n\"plans\": ["
    }
}

/// One plan; `first` is false for every plan after the first of its vehicle.
pub fn backup_plan(first: bool, plan: &Plan) -> Result<String, serde_json::Error> {
    let entry = BackupPlan {
        id: plan.id,
        kind: &plan.kind,
        category: &plan.category,
        title: plan.title.as_deref(),
        due_date: plan.due_date.map(date_text),
        due_day: plan.due_day,
        due_km: plan.due_km.map(plain),
        repeat_months: plan.repeat_months,
        repeat_km: plan.repeat_km.map(plain),
        repeat_from: &plan.repeat_from,
        lead_days: plan.lead_days,
        lead_km: plan.lead_km.map(plain),
        amount: cost_money(plan.amount, plan.currency.as_deref()),
        currency: plan.currency.as_deref(),
        auto_log: plan.auto_log,
        provider: plan.provider.as_deref(),
        contract_number: plan.contract_number.as_deref(),
        term_start: plan.term_start.map(date_text),
        term_end: plan.term_end.map(date_text),
        term_day: plan.term_day,
        notice_months: plan.notice_months,
        renew_months: plan.renew_months,
        owner_only: plan.owner_only,
        last_done_date: plan.last_done_date.map(date_text),
        last_done_km: plan.last_done_km.map(plain),
        ended_at: plan.ended_at,
        created_at: plan.created_at,
        updated_at: plan.updated_at,
    };
    let mut text = String::from(if first { "\n" } else { ",\n" });
    text.push_str(&serde_json::to_string(&entry)?);
    Ok(text)
}

/// The end of one vehicle.
#[must_use]
pub fn backup_vehicle_end(has_plans: bool) -> &'static str {
    if has_plans { "\n]}" } else { "]}" }
}

/// The end of the file.
#[must_use]
pub fn backup_end(has_vehicles: bool) -> &'static str {
    if has_vehicles { "\n]}\n" } else { "]}\n" }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formula_starts_get_an_apostrophe() {
        for text in [
            "=1+1",
            "+49 123",
            "-5",
            "@SUM(A1)",
            "\tx",
            "\rx",
            "=HYPERLINK(\"http://x\")",
        ] {
            assert_eq!(neutralise(text), format!("'{text}"), "{text:?}");
        }
        for text in [
            "Shell",
            " =not at the start",
            "a=b",
            "'=already",
            "Müller",
            "",
            "😀",
        ] {
            assert_eq!(neutralise(text), text, "{text:?}");
        }
    }

    #[test]
    fn fields_are_quoted_as_rfc_4180_says() {
        let field = |text: &str| {
            let mut row = String::new();
            push_field(&mut row, text);
            row
        };
        assert_eq!(field("plain"), "plain");
        assert_eq!(field("a,b"), "\"a,b\"");
        assert_eq!(field("say \"hi\""), "\"say \"\"hi\"\"\"");
        assert_eq!(field("two\nlines"), "\"two\nlines\"");
        assert_eq!(field("cr\rhere"), "\"cr\rhere\"");
        assert_eq!(field("😀 Müller"), "😀 Müller");
    }

    #[test]
    fn tags_are_escaped_not_guessed() {
        let tags =
            |list: &[&str]| tags_cell(&list.iter().map(|t| (*t).to_owned()).collect::<Vec<_>>());
        assert_eq!(tags(&["a", "b c"]), "a;b c");
        assert_eq!(tags(&["a;b", "c\\d"]), "a\\;b;c\\\\d");
        assert_eq!(tags(&[]), "");
    }

    #[test]
    fn decimals_keep_their_value_and_the_decimals_of_money() {
        let d = |text: &str| text.parse::<Decimal>().unwrap();
        assert_eq!(plain(d("45.500")), "45.5");
        assert_eq!(plain(d("10000.0")), "10000");
        assert_eq!(money(d("85.000"), "CHF"), "85.00");
        assert_eq!(money(d("85.050"), "CHF"), "85.05");
        assert_eq!(money(d("8500"), "JPY"), "8500");
        assert_eq!(money(d("85.125"), "CHF"), "85.125");
        assert_eq!(exact(d("1.8990"), 3), "1.899");
        assert_eq!(exact(d("2"), 3), "2.000");
    }

    #[test]
    fn file_names_are_plain_ascii() {
        let day = time::Date::from_calendar_date(2026, time::Month::December, 22).unwrap();
        for (name, expected) in [
            ("My Car", "gefuel-my-car-2026-12-22.csv"),
            ("Müller's Bus", "gefuel-mueller-s-bus-2026-12-22.csv"),
            ("../../etc/passwd", "gefuel-etc-passwd-2026-12-22.csv"),
            ("\"quoted\"\r\nName", "gefuel-quoted-name-2026-12-22.csv"),
            ("😀😀", "gefuel-vehicle-2026-12-22.csv"),
            ("", "gefuel-vehicle-2026-12-22.csv"),
            ("日本語", "gefuel-vehicle-2026-12-22.csv"),
        ] {
            assert_eq!(csv_file_name(name, day), expected, "{name:?}");
        }
        let long = csv_file_name(&"x".repeat(100), day);
        assert!(long.len() < 70, "{long}");
        assert!(
            long.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'.')
        );
        assert_eq!(backup_file_name(day), "gefuel-backup-2026-12-22.json");
    }

    #[test]
    fn the_header_has_the_bom_and_every_column() {
        let header = csv_header();
        assert!(header.starts_with(BOM));
        assert!(header.ends_with("\r\n"));
        assert_eq!(
            header.trim_start_matches(BOM).trim_end().split(',').count(),
            CSV_COLUMNS.len()
        );
    }
}
