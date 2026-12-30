//! The hourly job of the plans (architecture section 4, "Reminders and inbox"): writes the payments that
//! are due by themselves, renews and ends contracts, and tells people what has come due.
//!
//! - One transaction per vehicle, with the vehicle locked like for every write: the payment and the plan
//!   that moves on, or the mark and the entry in the inbox, are stored together or not at all. After a
//!   crash the next run goes on where this one ended.
//! - It looks at everything due up to now, so a missed hour or day is caught up. Running twice, or two
//!   instances at once, changes nothing: the vehicle's lock, the mark per occurrence
//!   (`reminders_sent`) and the key of the payment (`plan_completions`) each prevent it.
//! - The plans of an archived vehicle rest: it is left out, also when it is archived while the job runs.
//!   Afterwards people are told once what came due meanwhile, and payments of that time are left out ([`reactivate`]).
//! - The clock comes from the caller.
//! - Nothing of a plan is logged, only counts.

use std::{collections::HashMap, sync::Arc};

use gefuel_calc::{convert_to_vehicle, resolve_fx};
use serde_json::json;
use sqlx::{PgConnection, PgPool};
use time::{Date, Duration, OffsetDateTime, UtcOffset};
use uuid::Uuid;

use crate::{
    currency,
    db::{
        self, JobLock,
        audit::Action,
        costs::{CostFields, Paid},
        inbox::{JobVehicle, Person, Reminder},
        limits::{self, Adding, EntryKind},
        plans::Plan,
    },
    plans::{self, Done, Odometers},
    rates::Rates,
};

/// The hours of a person's day in which they are told something (09:00 to 20:00).
const HOURS: std::ops::Range<i32> = 9..20;
/// A stage that had passed by more than this when the plan was typed or changed is not told. *Why: typing
/// in old services must not start a burst.*
const LATE_AT_ENTRY: Duration = Duration::days(2);
/// Payments of one plan in one run; the next run goes on.
const PAYMENTS_MAX: usize = 60;

/// What a run did.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Reminded {
    /// Entries in inboxes about something due.
    pub reminders: u64,
    /// Payments written.
    pub payments: u64,
    /// Contracts renewed or ended.
    pub contracts: u64,
    /// Vehicles that could not be worked on; the next run tries again.
    pub failed: u64,
}

/// One run at `now`. `None`: another instance is at it. Nothing happens while costs are switched off for the
/// instance; what came due meanwhile is caught up afterwards.
pub async fn run(
    pool: &PgPool,
    rates: &Arc<Rates>,
    now: OffsetDateTime,
) -> Result<Option<Reminded>, sqlx::Error> {
    // Holds nothing but the job's lock, for as long as the run takes.
    let mut lock = pool.begin().await?;
    if !db::try_job_lock(&mut lock, JobLock::Reminders).await? {
        return Ok(None);
    }
    let mut done = Reminded::default();
    if !db::instance::costs_enabled(&mut *lock).await? {
        // Only dropped, the lock would go a moment later, and turn a run right after this one away.
        lock.commit().await?;
        return Ok(Some(done));
    }
    let vehicles = db::inbox::vehicles_with_plans(&mut *lock).await?;
    // Before a vehicle is locked: it can take seconds. Somewhere it is tomorrow already.
    let until = now.date().saturating_add(Duration::DAY);
    for day in db::inbox::foreign_payment_days(&mut *lock, until).await? {
        rates.ensure(pool, day).await?;
    }
    for vehicle_id in vehicles {
        // One vehicle in trouble does not hold up the others.
        match vehicle(pool, rates, vehicle_id, now).await {
            Ok(one) => {
                done.reminders += one.reminders;
                done.payments += one.payments;
                done.contracts += one.contracts;
            }
            Err(error) => {
                tracing::warn!(
                    error = db::error_for_log(&error),
                    "reminders of a vehicle failed"
                );
                done.failed += 1;
            }
        }
    }
    lock.commit().await?;
    Ok(Some(done))
}

/// Taken back within this time it was a mistake: nobody is to notice.
const SOON: Duration = Duration::DAY;

/// Takes a vehicle out of the archive at `now`, with its plans ([`plans::wake`]). The caller holds the vehicle's lock
/// and has checked that `by` may do it. Returns whether that was soon after it was archived. Nothing happens to one
/// in use.
pub async fn reactivate(
    conn: &mut PgConnection,
    vehicle_id: Uuid,
    by: Uuid,
    now: OffsetDateTime,
) -> Result<bool, sqlx::Error> {
    let Some(rest) = db::inbox::rest(&mut *conn, vehicle_id, now).await? else {
        return Ok(true);
    };
    let changed = plans::wake(&mut *conn, vehicle_id, rest.from, rest.today).await?;
    for (plan_id, field) in changed {
        db::audit::record(
            &mut *conn,
            Some(by),
            Action::PlanUpdated,
            Some(("plan", plan_id)),
            json!({ "vehicle_id": vehicle_id, "fields": [field] }),
        )
        .await?;
    }
    db::vehicles::unarchive(conn, vehicle_id).await?;
    Ok(now - rest.archived_at < SOON)
}

async fn vehicle(
    pool: &PgPool,
    rates: &Rates,
    vehicle_id: Uuid,
    now: OffsetDateTime,
) -> Result<Reminded, sqlx::Error> {
    let mut done = Reminded::default();
    let mut tx = pool.begin().await?;
    db::purge::limit_waiting(&mut tx).await?;
    let Some(vehicle) = db::inbox::lock_vehicle(&mut *tx, vehicle_id, now).await? else {
        return Ok(done);
    };
    // After the lock: a role taken away or a plan done before it is seen.
    let people = db::inbox::people(&mut *tx, vehicle_id, now).await?;
    for plan in db::plans::stored(&mut *tx, vehicle_id, None).await? {
        done.payments += payments(&mut tx, rates, &vehicle, &people, &plan, now).await?;
        done.contracts += u64::from(term(&mut tx, &vehicle, &plan).await?);
    }
    done.reminders = remind(&mut tx, vehicle_id, &people, now).await?;
    tx.commit().await?;
    Ok(done)
}

/// Writes every payment of the plan that is due where the owner is.
async fn payments(
    conn: &mut PgConnection,
    rates: &Rates,
    vehicle: &JobVehicle,
    people: &[Person],
    plan: &Plan,
    now: OffsetDateTime,
) -> Result<u64, sqlx::Error> {
    let mut written = 0;
    let mut plan = plan.clone();
    for _ in 0..PAYMENTS_MAX {
        let Some(date) = plan.due_date.filter(|date| *date <= vehicle.today) else {
            break;
        };
        if !plan.auto_log || plan.ended_at.is_some() || plan.is_after_term(date) {
            break;
        }
        if let Some(field) = plans::skip_rest(&mut *conn, &plan).await? {
            // The payment before it waited until the vehicle was back.
            db::audit::record(
                &mut *conn,
                None,
                Action::PlanUpdated,
                Some(("plan", plan.id)),
                json!({ "vehicle_id": plan.vehicle_id, "fields": [field] }),
            )
            .await?;
        } else if db::plans::is_logged(&mut *conn, plan.id, date).await? {
            // Someone moved the plan back to a day the app has entered already: it only moves on.
            let (due, ended) = plan.after(date, None);
            let to = db::plans::Position {
                due,
                last_done_date: plan.last_done_date,
                last_done_km: plan.last_done_km,
                ended,
            };
            db::plans::move_to(&mut *conn, plan.id, &to, None).await?;
        } else {
            let Some(fields) = payment(conn, rates, vehicle, &plan, date, now).await? else {
                // No exchange rate or no room: it stays due, and people are told once it is late.
                break;
            };
            let cost_id = Uuid::now_v7();
            db::costs::create_automatic(&mut *conn, plan.vehicle_id, cost_id, &fields).await?;
            let by_the_app = Done {
                cost_id,
                date,
                km: None,
                by: None,
            };
            plans::complete(&mut *conn, &plan, by_the_app).await?;
            db::audit::record(
                &mut *conn,
                None,
                Action::CostCreated,
                Some(("cost", cost_id)),
                json!({ "vehicle_id": plan.vehicle_id }),
            )
            .await?;
            let told: Vec<Uuid> = people
                .iter()
                .filter(|person| may_know(person, &plan) && !is_old(&plan, date))
                .map(|person| person.user_id)
                .collect();
            let (vehicle_id, plan_id) = (plan.vehicle_id, plan.id);
            db::inbox::tell_logged(&mut *conn, &told, vehicle_id, plan_id, cost_id, date, now)
                .await?;
            written += 1;
        }
        let stored = db::plans::stored(&mut *conn, plan.vehicle_id, Some(plan.id)).await?;
        let Some(next) = stored.into_iter().next() else {
            break;
        };
        plan = next;
    }
    Ok(written)
}

/// The cost of a payment; `None` when it cannot be written now.
async fn payment(
    conn: &mut PgConnection,
    rates: &Rates,
    vehicle: &JobVehicle,
    plan: &Plan,
    date: Date,
    now: OffsetDateTime,
) -> Result<Option<CostFields>, sqlx::Error> {
    let (Some(amount), Some(code)) = (plan.amount, plan.currency.as_deref()) else {
        return Ok(None);
    };
    let adding = Adding {
        vehicle_id: plan.vehicle_id,
        new_of: None,
        entries: 1,
    };
    if !limits::entries_fit(&mut *conn, EntryKind::Cost, &[adding], true).await? {
        return Ok(None);
    }
    let known = rates
        .stored(&mut *conn, [code, &vehicle.currency], date)
        .await?;
    let Ok(fx) = resolve_fx(code, &vehicle.currency, date, None, &known) else {
        return Ok(None);
    };
    let Some(decimals) = currency::decimals(&vehicle.currency) else {
        return Ok(None);
    };
    let amount_vehicle = convert_to_vehicle(amount, fx.rate, decimals);
    if amount_vehicle >= rust_decimal::Decimal::from(1_000_000_000)
        || (amount_vehicle.is_zero() && !amount.is_zero())
    {
        return Ok(None);
    }
    // Noon of the day where the owner is; today not later than now.
    // Rounded: the database has microseconds, the clock here nanoseconds.
    let offset = ((vehicle.local.assume_utc() - now).whole_seconds() + 30).div_euclid(60);
    let offset = i32::try_from(offset)
        .ok()
        .and_then(|minutes| UtcOffset::from_whole_seconds(minutes * 60).ok())
        .unwrap_or(UtcOffset::UTC);
    let noon = (date.midnight() + Duration::hours(12)).assume_offset(offset);
    let occurred_at = if noon > now && date == vehicle.today {
        now.to_offset(offset)
    } else {
        noon
    };
    Ok(Some(CostFields {
        occurred_at,
        local_date: date,
        utc_offset_minutes: offset.whole_minutes(),
        category: plan.category.clone(),
        // The cost is seen by everyone: of a plan for the owner only it tells nothing.
        title: plan.title.clone().filter(|_| !plan.owner_only),
        vendor: plan.provider.clone().filter(|_| !plan.owner_only),
        paid: Some(Paid {
            amount,
            currency: code.to_owned(),
            fx,
            amount_vehicle,
        }),
        odometer_km: None,
        period_from: None,
        period_until: None,
        warranty_until: None,
        warranty_km: None,
        tags: Vec::new(),
        note: None,
    }))
}

/// Renews a contract whose term is over, or ends it. Payments up to then are written before; one that is
/// still open (nobody has ticked it off, or it waits for an exchange rate) keeps the contract open.
async fn term(
    conn: &mut PgConnection,
    vehicle: &JobVehicle,
    plan: &Plan,
) -> Result<bool, sqlx::Error> {
    let Some(end) = plan.term_end.filter(|end| *end < vehicle.today) else {
        return Ok(false);
    };
    // The deadline of this term is past.
    db::inbox::resolve_notice(&mut *conn, plan.id).await?;
    let day = plan.term_day.and_then(|day| u8::try_from(day).ok());
    let renewed = plan
        .renew_months
        .and_then(|months| u32::try_from(months).ok())
        .and_then(|months| {
            let day = day.unwrap_or(end.day());
            gefuel_calc::plans::renewed_until(end, day, months, vehicle.today)
        });
    if renewed.is_none() {
        // As it is now: its payments have moved on.
        let now = db::plans::stored(&mut *conn, plan.vehicle_id, Some(plan.id)).await?;
        if now
            .iter()
            .any(|plan| plan.due_date.is_some_and(|due| due <= end))
        {
            return Ok(false);
        }
    }
    db::plans::set_term(&mut *conn, plan.id, renewed).await?;
    db::audit::record(
        &mut *conn,
        None,
        Action::PlanUpdated,
        Some(("plan", plan.id)),
        json!({ "vehicle_id": plan.vehicle_id, "fields": ["term_end"] }),
    )
    .await?;
    Ok(true)
}

fn may_know(person: &Person, plan: &Plan) -> bool {
    !plan.owner_only || person.role == "owner"
}

/// Whether a day had passed for long when a person last set the dates of the plan.
fn is_old(plan: &Plan, since: Date) -> bool {
    since < plan.dates_set_at.date().saturating_sub(LATE_AT_ENTRY)
}

/// Tells everyone whose day it is the highest stage of each plan, once.
async fn remind(
    conn: &mut PgConnection,
    vehicle_id: Uuid,
    people: &[Person],
    now: OffsetDateTime,
) -> Result<u64, sqlx::Error> {
    let awake: Vec<&Person> = people
        .iter()
        .filter(|person| HOURS.contains(&person.hour))
        .collect();
    if awake.is_empty() {
        return Ok(0);
    }
    // Again: payments and terms have moved some.
    let open = db::plans::stored(&mut *conn, vehicle_id, None).await?;
    let mut odometers = Odometers::new(db::plans::readings(&mut *conn, vehicle_id).await?);
    let put_off: HashMap<(Uuid, Uuid), Date> = db::plans::snoozes(&mut *conn, vehicle_id)
        .await?
        .into_iter()
        .map(|(plan, person, until)| ((plan, person), until))
        .collect();
    let mut reminders = Vec::new();
    for person in awake {
        for plan in open.iter().filter(|plan| may_know(person, plan)) {
            let snoozed = put_off.get(&(plan.id, person.user_id));
            let held = snoozed.filter(|until| **until > person.today);
            let lead = plan.lead(person.lead_days, person.lead_km);
            let odometer = odometers.on(person.today);
            for telling in plans::tellings(plan, &lead, odometer, person.today) {
                // Not a notice deadline that would be over by then: missed, it costs another term.
                let too_late = |until: &Date| {
                    telling.subject == "notice" && telling.due_date.is_some_and(|day| day < *until)
                };
                if held.is_some_and(|until| !too_late(until)) {
                    continue;
                }
                // Whoever asked to be told later is told, however old it is.
                if snoozed.is_none() && is_old(plan, telling.reached.since) {
                    continue;
                }
                reminders.push(Reminder {
                    user_id: person.user_id,
                    plan_id: plan.id,
                    subject: telling.subject,
                    due_date: telling.due_date,
                    due_km: telling.due_km,
                    stage: plans::stage_number(telling.reached.stage),
                });
            }
        }
    }
    if reminders.is_empty() {
        return Ok(0);
    }
    db::inbox::tell(&mut *conn, vehicle_id, &reminders, now).await
}
