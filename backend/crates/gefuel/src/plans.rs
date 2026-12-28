//! Plans between the database and the calculations: what a stored plan means for the due logic
//! (`gefuel_calc::plans`), and what a cost does to the plan it completes.
//!
//! A cost completes a plan: the plan moves on, and `plan_completions` keeps what was due before. Deleting
//! the cost moves the plan back, restoring it moves the plan on again. Both only while the plan still
//! stands where the cost put it: a later completion or an edit by hand wins. So that this ends well in any
//! order, [`settle`] looks at all completions of the plan each time.

use std::collections::HashMap;

use gefuel_calc::plans::{self, Due, Lead, Odometer, Reached, Reading, Repeat, RepeatFrom, Stage};
use rust_decimal::Decimal;
use sqlx::PgConnection;
use time::Date;
use uuid::Uuid;

use crate::db::{
    self,
    plans::{Completion, OdometerRow, Plan, Position},
};

/// How early to remind when neither the plan nor the person says it.
pub const LEAD_DAYS: u32 = 30;
pub const LEAD_KM: Decimal = Decimal::ONE_THOUSAND;
/// The same before the notice deadline of a contract.
pub const NOTICE_LEAD_DAYS: u32 = 60;

fn unsigned(value: Option<i32>) -> Option<u32> {
    value.and_then(|value| u32::try_from(value).ok())
}

impl Plan {
    #[must_use]
    pub fn is_contract(&self) -> bool {
        self.kind == "contract"
    }

    #[must_use]
    pub fn due(&self) -> Due {
        Due {
            date: self.due_date,
            day: self.due_day.and_then(|day| u8::try_from(day).ok()),
            km: self.due_km,
        }
    }

    #[must_use]
    pub fn repeat(&self) -> Repeat {
        Repeat {
            months: unsigned(self.repeat_months),
            km: self.repeat_km,
            from: if self.repeat_from == "schedule" {
                RepeatFrom::Schedule
            } else {
                RepeatFrom::Done
            },
        }
    }

    /// The last day to give notice; only a contract with a term and a period of notice has one.
    #[must_use]
    pub fn notice_deadline(&self) -> Option<Date> {
        plans::notice_deadline(self.term_end?, unsigned(self.notice_months)?)
    }

    /// How long before the notice deadline to remind.
    #[must_use]
    pub fn notice_lead(&self) -> u32 {
        unsigned(self.lead_days).unwrap_or(NOTICE_LEAD_DAYS)
    }

    /// How early to remind a person of what is due. A contract's own lead is for its notice deadline.
    #[must_use]
    pub fn lead(&self, days: Option<i32>, km: Option<Decimal>) -> Lead {
        let default = Lead {
            days: unsigned(days).unwrap_or(LEAD_DAYS),
            km: km.unwrap_or(LEAD_KM),
        }
        .for_repeat(&self.repeat());
        let own_days = unsigned(self.lead_days).filter(|_| !self.is_contract());
        Lead {
            days: own_days.unwrap_or(default.days),
            km: self.lead_km.unwrap_or(default.km),
        }
    }

    /// A payment after the end of a contract that does not renew itself is none.
    #[must_use]
    pub fn is_after_term(&self, payment: Date) -> bool {
        self.renew_months.is_none() && self.term_end.is_some_and(|end| payment > end)
    }

    /// Where the plan would stand after being done on `date`, at `km` as read or estimated.
    #[must_use]
    pub fn after(&self, date: Date, km: Option<Decimal>) -> (Due, bool) {
        let next = plans::next_due(&self.due(), &self.repeat(), date, km);
        (next, !self.is_contract() && next.is_none())
    }

    fn stands_at(&self, date: Option<Date>, km: Option<Decimal>, ended: bool) -> bool {
        self.due_date == date && self.due_km == km && self.ended_at.is_some() == ended
    }
}

/// The odometer of a vehicle up to `today`. A cost that a fuel stop of another day contradicts does not
/// count (the same rule as `odometer_fits` of a cost). `rows`: oldest first.
#[must_use]
pub fn odometer(rows: &[OdometerRow], today: Date) -> Odometer {
    let stops: Vec<&OdometerRow> = rows.iter().filter(|row| !row.is_cost).collect();
    let fits = |cost: &OdometerRow| {
        let other_day = |stop: &&&OdometerRow| stop.local_date != cost.local_date;
        let before = stops.partition_point(|stop| stop.occurred_at < cost.occurred_at);
        let after = stops.partition_point(|stop| stop.occurred_at <= cost.occurred_at);
        let previous = stops[..before].iter().rev().find(other_day);
        let next = stops[after..].iter().find(other_day);
        previous.is_none_or(|stop| stop.odometer_km <= cost.odometer_km)
            && next.is_none_or(|stop| stop.odometer_km >= cost.odometer_km)
    };
    let readings = rows
        .iter()
        .filter(|row| !row.is_cost || fits(row))
        .map(|row| Reading {
            date: row.local_date,
            km: row.odometer_km,
        });
    Odometer::new(readings.collect(), today)
}

/// One thing of a plan that has reached a stage.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Telling {
    /// `due` or `notice`.
    pub subject: &'static str,
    pub due_date: Option<Date>,
    pub due_km: Option<Decimal>,
    pub reached: Reached,
}

/// What an open plan has to say today: about what is due, and about the notice deadline.
#[must_use]
pub fn tellings(plan: &Plan, lead: &Lead, odometer: &Odometer, today: Date) -> Vec<Telling> {
    let mut found = Vec::new();
    let due = plan.due();
    if !due.date.is_some_and(|date| plan.is_after_term(date))
        && let Some(reached) = plans::due_stage(&due, lead, odometer, plan.auto_log, today)
    {
        found.push(Telling {
            subject: "due",
            due_date: due.date,
            due_km: due.km,
            reached,
        });
    }
    if let Some(deadline) = plan.notice_deadline()
        && let Some(reached) = plans::notice_stage(deadline, plan.notice_lead(), today)
    {
        found.push(Telling {
            subject: "notice",
            due_date: Some(deadline),
            due_km: None,
            reached,
        });
    }
    found
}

/// As stored.
#[must_use]
pub fn stage_number(stage: Stage) -> i16 {
    match stage {
        Stage::Early => 1,
        Stage::Due => 2,
        Stage::Overdue => 3,
    }
}

/// The cost that completes a plan.
#[derive(Debug, Clone, Copy)]
pub struct Done {
    pub cost_id: Uuid,
    pub date: Date,
    /// As typed with the cost.
    pub km: Option<Decimal>,
    /// Who did it; `None`: the app wrote the payment.
    pub by: Option<Uuid>,
}

/// Moves a plan on because a cost completed it: what is due next, who had put it off, and the entries of
/// the inbox. The cost is stored, the vehicle locked.
pub async fn complete(conn: &mut PgConnection, plan: &Plan, done: Done) -> Result<(), sqlx::Error> {
    let km = match done.km {
        None if plan.due_km.is_some() => {
            let rows = db::plans::readings(&mut *conn, plan.vehicle_id).await?;
            odometer(&rows, done.date).on(done.date)
        }
        typed => typed,
    };
    let (due, ended) = plan.after(done.date, km);
    let automatic = done.by.is_none();
    db::plans::record_completion(&mut *conn, plan, done.cost_id, automatic, &due, ended).await?;
    let to = Position {
        due,
        last_done_date: Some(done.date),
        last_done_km: done.km,
        ended,
    };
    db::plans::move_to(&mut *conn, plan.id, &to, done.by).await?;
    db::plans::clear_snoozes(&mut *conn, plan.id, None).await?;
    db::inbox::resolve(&mut *conn, plan.id, plan.due_date, plan.due_km, true).await
}

/// Moves a plan back to where it stood before this completion.
async fn take_back(
    conn: &mut PgConnection,
    completion: &Completion,
    by: Uuid,
) -> Result<(), sqlx::Error> {
    let to = Position {
        due: Due {
            date: completion.due_date,
            day: completion.due_day.and_then(|day| u8::try_from(day).ok()),
            km: completion.due_km,
        },
        last_done_date: completion.last_done_date,
        last_done_km: completion.last_done_km,
        ended: false,
    };
    db::plans::unapply(&mut *conn, completion.cost_id).await?;
    db::plans::move_to(&mut *conn, completion.plan_id, &to, Some(by)).await?;
    let (date, km) = (completion.due_date, completion.due_km);
    db::inbox::resolve(conn, completion.plan_id, date, km, false).await
}

/// After a cost was deleted or restored: moves the plan it completed back or on until it stands where the
/// costs that are there put it. Payments the app wrote are left out: it would write them again. Returns
/// the plan if it moved.
pub async fn settle(
    conn: &mut PgConnection,
    vehicle_id: Uuid,
    cost_id: Uuid,
    by: Uuid,
) -> Result<Option<Uuid>, sqlx::Error> {
    let mut moved = None;
    // Each round moves one completion to where its cost says it belongs, so this ends.
    loop {
        let all = db::plans::completions_beside(&mut *conn, vehicle_id, cost_id).await?;
        let Some(plan_id) = all.first().map(|one| one.plan_id) else {
            return Ok(moved);
        };
        let asked = all.iter().find(|one| one.cost_id == cost_id);
        if asked.is_some_and(|one| one.automatic) {
            return Ok(moved);
        }
        let found = db::plans::stored(&mut *conn, vehicle_id, Some(plan_id)).await?;
        let Some(plan) = found.into_iter().next() else {
            return Ok(moved);
        };
        let by_hand = || all.iter().filter(|one| !one.automatic);
        let back = by_hand().find(|one| {
            one.cost_deleted && one.applied && plan.stands_at(one.next_date, one.next_km, one.ended)
        });
        let on = by_hand().find(|one| {
            !one.cost_deleted && !one.applied && plan.stands_at(one.due_date, one.due_km, false)
        });
        if let Some(completion) = back {
            take_back(&mut *conn, completion, by).await?;
        } else if let Some(completion) = on {
            complete(&mut *conn, &plan, done_by(completion, by)).await?;
        } else {
            return Ok(moved);
        }
        moved = Some(plan_id);
    }
}

fn done_by(completion: &Completion, by: Uuid) -> Done {
    Done {
        cost_id: completion.cost_id,
        date: completion.cost_date,
        km: completion.cost_km,
        by: Some(by),
    }
}

/// The date or the odometer of a cost was corrected: what comes after it is worked out again, if the plan
/// still stands there. Returns the plan if it moved.
pub async fn redo(
    conn: &mut PgConnection,
    vehicle_id: Uuid,
    cost_id: Uuid,
    by: Uuid,
) -> Result<Option<Uuid>, sqlx::Error> {
    let all = db::plans::completions_beside(&mut *conn, vehicle_id, cost_id).await?;
    let Some(completion) = all
        .iter()
        .find(|one| one.cost_id == cost_id && one.applied && !one.automatic)
    else {
        return Ok(None);
    };
    let plan_id = Some(completion.plan_id);
    let stored = db::plans::stored(&mut *conn, vehicle_id, plan_id).await?;
    let (date, km) = (completion.next_date, completion.next_km);
    if !stored
        .iter()
        .any(|plan| plan.stands_at(date, km, completion.ended))
    {
        return Ok(None);
    }
    take_back(&mut *conn, completion, by).await?;
    for plan in db::plans::stored(&mut *conn, vehicle_id, plan_id).await? {
        complete(&mut *conn, &plan, done_by(completion, by)).await?;
    }
    Ok(plan_id)
}

/// The vehicle comes back from the archive, where it was put on the day `from`. The vehicle is locked. Returns the
/// plans that changed, each with the name of the field.
///
/// - What a person has to do and came due meanwhile stays due: the job tells it once, as after any missed time.
/// - What the app enters by itself is not caught up: the dates after `from` and before `today` are left out. One that
///   was due before and is not entered yet still is, and then goes on after the rest ([`skip_rest`]).
pub async fn wake(
    conn: &mut PgConnection,
    vehicle_id: Uuid,
    from: Date,
    today: Date,
) -> Result<Vec<(Uuid, &'static str)>, sqlx::Error> {
    let mut changed = Vec::new();
    if from.next_day().is_none_or(|day| day >= today) {
        // No day in between.
        return Ok(changed);
    }
    db::plans::set_rest(&mut *conn, vehicle_id, from, today).await?;
    for plan in db::plans::stored(&mut *conn, vehicle_id, None).await? {
        if let Some(field) = skip_rest(&mut *conn, &plan).await? {
            changed.push((plan.id, field));
        }
    }
    Ok(changed)
}

/// Moves a plan the app enters by itself past the days in the archive, if it is due on one of them, to its first
/// date after them. One that does not repeat stays due and is a person's from now on. Returns the field that
/// changed. The vehicle is locked.
pub async fn skip_rest(
    conn: &mut PgConnection,
    plan: &Plan,
) -> Result<Option<&'static str>, sqlx::Error> {
    let (Some(due), Some(from), Some(until)) = (plan.due_date, plan.rest_from, plan.rest_until)
    else {
        return Ok(None);
    };
    if !plan.auto_log || due <= from || due >= until {
        return Ok(None);
    }
    let last = until.previous_day().unwrap_or(until);
    let next = plans::next_due(&plan.due(), &plan.repeat(), last, None);
    if next.date.is_none() {
        db::plans::stop_auto_log(&mut *conn, plan.id).await?;
        return Ok(Some("auto_log"));
    }
    let to = Position {
        due: next,
        last_done_date: plan.last_done_date,
        last_done_km: plan.last_done_km,
        ended: false,
    };
    db::plans::move_to(&mut *conn, plan.id, &to, None).await?;
    db::plans::clear_snoozes(&mut *conn, plan.id, None).await?;
    db::inbox::forget_moved(conn, plan.id, "due", next.date, next.km).await?;
    Ok(Some("due_date"))
}

/// The odometer for each day it is asked for (people live in different time zones), worked out once.
#[derive(Debug)]
pub struct Odometers {
    rows: Vec<OdometerRow>,
    known: HashMap<Date, Odometer>,
}

impl Odometers {
    #[must_use]
    pub fn new(rows: Vec<OdometerRow>) -> Self {
        Self {
            rows,
            known: HashMap::new(),
        }
    }

    pub fn on(&mut self, today: Date) -> &Odometer {
        self.known
            .entry(today)
            .or_insert_with(|| odometer(&self.rows, today))
    }
}
