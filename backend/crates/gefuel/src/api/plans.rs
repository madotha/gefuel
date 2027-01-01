//! `/vehicles/{vehicle_id}/plans`: what comes due (services, inspections, repeating payments, contracts),
//! and `/vehicles/{vehicle_id}/reminders`, the user's own switch for them.
//!
//! - The same rules as for costs (see [`super::costs`]): who may do what, the client's ID that makes a
//!   create repeatable, the version of an edit, the vehicle's lock before every write, audit entries
//!   without contents, the instance's switch that only stops new ones.
//! - A plan for the owner only does not exist for anybody else: every answer is the one for an ID that was
//!   never given (`404 not_found`). Only the owner sets that mark. Contracts of the owner have it unless
//!   they say otherwise.
//! - A plan is completed by a cost (`completes` of `POST /costs`), also by one without an amount. Deleting
//!   that cost moves the plan back.
//! - "Today" is the day in the user's time zone (`PATCH /me`), the same one the reminders use.

use std::{cmp::Reverse, collections::HashMap};

use axum::{Json, extract::State, http::StatusCode};
use gefuel_calc::plans::{Standing, due_standing, notice_standing};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::PgConnection;
use time::{Date, Duration, OffsetDateTime};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::{
    access::vehicle::{Read, Requirement, VehicleAccess, VehicleRole, Write},
    api::{
        costs::{CostCategory, parse_amount, parse_day},
        extract::{ApiJson, ApiPath},
        fuel_stops::{
            Errors, hash_of, is_client_id, lock_for_write, money, parse_name, parse_odometer,
        },
        vehicles::{date_text, decimal_text},
    },
    currency,
    db::{
        self,
        audit::Action,
        inbox::Viewer,
        plans::{Moved, Plan, PlanFields},
    },
    error::{ApiError, ProblemDoc},
    plans::{self, Odometers},
    web::AppState,
};

/// Most plans of one vehicle, deleted ones that can still come back included.
pub const PLANS_MAX: i64 = 500;
/// The last year a date of a plan may lie in.
const LAST_YEAR: i32 = 2199;
/// Payments the app enters by itself start at most this long ago. *Why: it enters all of them at once.*
const AUTOMATIC_FROM: Duration = Duration::days(366);
const MONTHS_MAX: i64 = 240;
const NOTICE_MONTHS_MAX: i64 = 60;
const LEAD_DAYS_MAX: i64 = 366;
/// The longest "remind me later".
const SNOOZE_MAX: Duration = Duration::days(366);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum PlanKind {
    /// A service, an inspection, a tax, seasonal work ...
    Task,
    /// Runs for a term and may have a notice deadline.
    Contract,
}

impl PlanKind {
    fn as_str(self) -> &'static str {
        match self {
            Self::Task => "task",
            Self::Contract => "contract",
        }
    }
}

/// Where the interval to the next due date starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum RepeatFromKind {
    /// When it was done (services, inspections).
    Done,
    /// At the last due date (payments, seasonal work).
    Schedule,
}

impl RepeatFromKind {
    fn as_str(self) -> &'static str {
        match self {
            Self::Done => "done",
            Self::Schedule => "schedule",
        }
    }
}

/// How something stands today for this user.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum PlanState {
    /// Not yet, or nothing is due.
    Later,
    /// Inside the lead.
    Soon,
    /// Today, or the estimated odometer has reached it.
    Due,
    /// The date has passed, or a real reading is above it.
    Overdue,
    /// Done and not repeating, or a contract whose term is over.
    Ended,
}

impl From<Standing> for PlanState {
    fn from(standing: Standing) -> Self {
        match standing {
            Standing::Later => Self::Later,
            Standing::Soon => Self::Soon,
            Standing::Due => Self::Due,
            Standing::Overdue => Self::Overdue,
        }
    }
}

/// What would be due after the plan is done.
#[derive(Debug, Serialize, ToSchema)]
pub struct NextDue {
    #[schema(format = Date)]
    pub due_date: Option<String>,
    pub due_km: Option<String>,
    /// It does not repeat: the plan ends.
    pub ends: bool,
}

/// A plan. Decimals are strings; money with its currency's decimals.
#[derive(Debug, Serialize, ToSchema)]
pub struct PlanResponse {
    pub id: Uuid,
    pub kind: PlanKind,
    /// That of the cost which completes it.
    pub category: CostCategory,
    pub title: Option<String>,
    /// The more urgent of `due_state` and `notice_state`.
    pub state: PlanState,
    /// Of `due_date` and `due_km`. With `auto_log` it is `later` until the app has failed to enter the
    /// payment for two days.
    pub due_state: PlanState,
    /// Of `notice_deadline`; `null` without one and once it has passed.
    pub notice_state: Option<PlanState>,
    /// With `due_km`: whichever comes first. A contract: its next payment.
    #[schema(format = Date)]
    pub due_date: Option<String>,
    pub due_km: Option<String>,
    /// When the odometer reaches `due_km` by the estimate; `null` without one and once it is reached.
    #[schema(format = Date)]
    pub estimated_due_date: Option<String>,
    /// `null` with `repeat_km`: it happens once.
    pub repeat_months: Option<i32>,
    pub repeat_km: Option<String>,
    pub repeat_from: RepeatFromKind,
    /// `null`: the user's default. For a contract: before the notice deadline (`null`: 60).
    pub lead_days: Option<i32>,
    pub lead_km: Option<String>,
    /// What it is expected to cost, in `currency`.
    pub amount: Option<String>,
    pub currency: Option<String>,
    /// The app enters the cost on the due date and moves the plan on.
    pub auto_log: bool,
    pub provider: Option<String>,
    pub contract_number: Option<String>,
    #[schema(format = Date)]
    pub term_start: Option<String>,
    /// The last day of the term.
    #[schema(format = Date)]
    pub term_end: Option<String>,
    pub notice_months: Option<i32>,
    /// `null`: the contract ends with its term.
    pub renew_months: Option<i32>,
    /// `term_end` minus `notice_months`: the last day to give notice.
    #[schema(format = Date)]
    pub notice_deadline: Option<String>,
    /// Only the owner knows of the plan.
    pub owner_only: bool,
    #[schema(format = Date)]
    pub last_done_date: Option<String>,
    /// As typed with the cost that completed it.
    pub last_done_km: Option<String>,
    /// The cost that completed it last, if it is still there.
    pub last_cost_id: Option<Uuid>,
    /// What comes next if it is done today; `null` when nothing is due.
    pub next_if_done_today: Option<NextDue>,
    /// This user has put it off until then.
    #[schema(format = Date)]
    pub snoozed_until: Option<String>,
    #[serde(with = "time::serde::rfc3339::option")]
    pub ended_at: Option<OffsetDateTime>,
    /// Send it back with an edit, and with the cost that completes the plan.
    pub version: i32,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    pub updated_at: OffsetDateTime,
}

/// The odometer of the vehicle as the plans see it.
#[derive(Debug, Serialize, ToSchema)]
pub struct OdometerEstimate {
    /// The last reading of a fuel stop or a cost.
    pub last_km: String,
    #[schema(format = Date)]
    pub last_date: String,
    /// Today, in whole kilometres; the last reading while there is no estimate.
    pub today_km: String,
    /// `false`: too few readings for an estimate (two that are 14 days apart).
    pub estimated: bool,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PlansResponse {
    /// The open ones first, by the day they come due (by date, estimate or notice deadline); then those
    /// that ended, the latest first.
    pub plans: Vec<PlanResponse>,
    /// `null`: no reading yet.
    pub odometer: Option<OdometerEstimate>,
}

/// What an answer needs besides the plans.
struct Context {
    viewer: Viewer,
    odometers: Odometers,
    snoozes: HashMap<Uuid, Date>,
    last_costs: HashMap<Uuid, Uuid>,
}

impl Context {
    async fn load<R: Requirement>(
        conn: &mut PgConnection,
        access: &VehicleAccess<R>,
        plans: &[Plan],
    ) -> Result<Self, ApiError> {
        let ids: Vec<Uuid> = plans.iter().map(|plan| plan.id).collect();
        let snoozes = db::plans::snoozes(&mut *conn, access.vehicle_id()).await?;
        let user = access.user_id();
        Ok(Self {
            viewer: db::inbox::viewer(&mut *conn, user).await?,
            odometers: Odometers::new(db::plans::readings(&mut *conn, access.vehicle_id()).await?),
            snoozes: snoozes
                .into_iter()
                .filter(|(_, person, _)| *person == user)
                .map(|(plan, _, until)| (plan, until))
                .collect(),
            last_costs: db::plans::last_costs(conn, &ids)
                .await?
                .into_iter()
                .collect(),
        })
    }

    /// The answer, and the day the plan comes due.
    fn answer(&mut self, plan: Plan) -> (Option<Date>, PlanResponse) {
        let today = self.viewer.today;
        let odometer = self.odometers.on(today);
        let due = plan.due();
        let ended = plan.ended_at.is_some();
        let payable = !due.date.is_some_and(|date| plan.is_after_term(date));
        let estimated = due.km.and_then(|km| odometer.estimated(km));
        let deadline = plan.notice_deadline();
        let (due_state, notice_state) = if ended {
            (PlanState::Ended, None)
        } else {
            let lead = plan.lead(self.viewer.lead_days, self.viewer.lead_km);
            let standing = if payable {
                due_standing(&due, &lead, odometer, plan.auto_log, today)
            } else {
                Standing::Later
            };
            let notice = deadline.and_then(|day| notice_standing(day, plan.notice_lead(), today));
            (standing.into(), notice.map(PlanState::from))
        };
        let next = (!ended && !due.is_none()).then(|| {
            let (next, ends) = plan.after(today, odometer.on(today));
            NextDue {
                due_date: next.date.map(date_text),
                due_km: next.km.map(decimal_text),
                ends,
            }
        });
        let ahead = deadline.filter(|day| *day >= today);
        let place = [due.date.filter(|_| payable), estimated, ahead];
        let place = place.into_iter().flatten().min();
        let code = plan.currency.clone().unwrap_or_default();
        let answer = PlanResponse {
            id: plan.id,
            kind: if plan.is_contract() {
                PlanKind::Contract
            } else {
                PlanKind::Task
            },
            category: CostCategory::stored(&plan.category),
            state: more_urgent(due_state, notice_state),
            due_state,
            notice_state,
            due_date: due.date.map(date_text),
            due_km: due.km.map(decimal_text),
            estimated_due_date: estimated.map(date_text),
            repeat_months: plan.repeat_months,
            repeat_km: plan.repeat_km.map(decimal_text),
            repeat_from: if plan.repeat_from == "schedule" {
                RepeatFromKind::Schedule
            } else {
                RepeatFromKind::Done
            },
            lead_days: plan.lead_days,
            lead_km: plan.lead_km.map(decimal_text),
            amount: plan.amount.map(|amount| money(amount, &code)),
            auto_log: plan.auto_log,
            term_start: plan.term_start.map(date_text),
            term_end: plan.term_end.map(date_text),
            notice_months: plan.notice_months,
            renew_months: plan.renew_months,
            notice_deadline: deadline.map(date_text),
            owner_only: plan.owner_only,
            last_done_date: plan.last_done_date.map(date_text),
            last_done_km: plan.last_done_km.map(decimal_text),
            last_cost_id: self.last_costs.get(&plan.id).copied(),
            next_if_done_today: next,
            snoozed_until: self
                .snoozes
                .get(&plan.id)
                .filter(|until| **until > today)
                .map(|until| date_text(*until)),
            ended_at: plan.ended_at,
            version: plan.version,
            created_at: plan.created_at,
            updated_at: plan.updated_at,
            title: plan.title,
            currency: plan.currency,
            provider: plan.provider,
            contract_number: plan.contract_number,
        };
        (place, answer)
    }

    fn odometer(&mut self) -> Option<OdometerEstimate> {
        let today = self.viewer.today;
        let odometer = self.odometers.on(today);
        let last = odometer.last()?;
        Some(OdometerEstimate {
            last_km: decimal_text(last.km),
            last_date: date_text(last.date),
            today_km: decimal_text(odometer.on(today)?),
            estimated: odometer.km_per_day().is_some(),
        })
    }
}

fn more_urgent(due: PlanState, notice: Option<PlanState>) -> PlanState {
    let rank = |state: PlanState| match state {
        PlanState::Later => 0,
        PlanState::Soon => 1,
        PlanState::Due => 2,
        PlanState::Overdue => 3,
        PlanState::Ended => 4,
    };
    notice
        .filter(|notice| rank(*notice) > rank(due))
        .unwrap_or(due)
}

/// The plan as it is now.
async fn load<R: Requirement>(
    conn: &mut PgConnection,
    access: &VehicleAccess<R>,
    plan_id: Uuid,
) -> Result<PlanResponse, ApiError> {
    let plan = db::plans::get(&mut *conn, access, plan_id)
        .await?
        .ok_or(ApiError::NotFound)?;
    let mut context = Context::load(conn, access, std::slice::from_ref(&plan)).await?;
    Ok(context.answer(plan).1)
}

/// A new plan, as typed. Numbers with decimals are strings with a point.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CreatePlan {
    /// A `UUIDv7` made by the client, so a repeated request creates the plan once. Left out: made by the
    /// server.
    #[serde(default)]
    pub id: Option<Uuid>,
    pub kind: PlanKind,
    /// That of the cost which completes it.
    pub category: CostCategory,
    /// Up to 100 characters; empty means none (the app then shows the category).
    #[serde(default)]
    pub title: Option<String>,
    /// `YYYY-MM-DD`, up to 2199. A task needs this or `due_km`; with both, whichever comes first. A
    /// contract: its next payment.
    #[serde(default)]
    #[schema(format = Date)]
    pub due_date: Option<String>,
    /// The reading of the odometer at which it is due, up to 1 decimal. Not for a contract.
    #[serde(default)]
    pub due_km: Option<String>,
    /// 1 to 240; only with `due_date`. Left out with `repeat_km`: it happens once.
    #[serde(default)]
    pub repeat_months: Option<i64>,
    /// More than 0; only with `due_km`.
    #[serde(default)]
    pub repeat_km: Option<String>,
    /// Left out: `done`; for a contract and with `auto_log` `schedule`, the only one they can have.
    #[serde(default)]
    pub repeat_from: Option<RepeatFromKind>,
    /// How many days before to remind, 0 to 366. For a contract: before the notice deadline.
    #[serde(default)]
    pub lead_days: Option<i64>,
    /// How many kilometres before to remind. Not for a contract.
    #[serde(default)]
    pub lead_km: Option<String>,
    /// What it is expected to cost: 0 or more, up to the currency's decimals.
    #[serde(default)]
    pub amount: Option<String>,
    /// ISO 4217 code in capitals, kept only with an amount. Left out: the vehicle's currency.
    #[serde(default)]
    pub currency: Option<String>,
    /// The app enters the cost on each due date. Needs `amount` and a `due_date` not more than a year
    /// ago; every payment since then is entered. Not with `due_km`.
    #[serde(default)]
    pub auto_log: bool,
    /// Contracts only, like everything below but `owner_only`. Up to 100 characters.
    #[serde(default)]
    pub provider: Option<String>,
    /// Up to 100 characters.
    #[serde(default)]
    pub contract_number: Option<String>,
    /// `YYYY-MM-DD`.
    #[serde(default)]
    #[schema(format = Date)]
    pub term_start: Option<String>,
    /// `YYYY-MM-DD`: the last day of the term, not before `term_start`.
    #[serde(default)]
    #[schema(format = Date)]
    pub term_end: Option<String>,
    /// 0 to 60; only with `term_end`. 0: remind of the end itself.
    #[serde(default)]
    pub notice_months: Option<i64>,
    /// 1 to 240; only with `term_end`: the contract renews itself by this. Left out: it ends.
    #[serde(default)]
    pub renew_months: Option<i64>,
    /// Nobody but the owner knows of the plan; only the owner may set it. Left out: `true` for a
    /// contract the owner makes, else `false`.
    #[serde(default)]
    pub owner_only: Option<bool>,
}

/// All fields of a plan, and the version they replace; its `kind` stays. Same rules as at creation; an
/// optional field left out is emptied, except `owner_only`. Another due date, odometer or term opens an
/// ended plan again.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdatePlan {
    /// The `version` of the plan as read.
    pub version: i32,
    pub category: CostCategory,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    #[schema(format = Date)]
    pub due_date: Option<String>,
    #[serde(default)]
    pub due_km: Option<String>,
    #[serde(default)]
    pub repeat_months: Option<i64>,
    #[serde(default)]
    pub repeat_km: Option<String>,
    #[serde(default)]
    pub repeat_from: Option<RepeatFromKind>,
    #[serde(default)]
    pub lead_days: Option<i64>,
    #[serde(default)]
    pub lead_km: Option<String>,
    #[serde(default)]
    pub amount: Option<String>,
    #[serde(default)]
    pub currency: Option<String>,
    #[serde(default)]
    pub auto_log: bool,
    #[serde(default)]
    pub provider: Option<String>,
    #[serde(default)]
    pub contract_number: Option<String>,
    #[serde(default)]
    #[schema(format = Date)]
    pub term_start: Option<String>,
    #[serde(default)]
    #[schema(format = Date)]
    pub term_end: Option<String>,
    #[serde(default)]
    pub notice_months: Option<i64>,
    #[serde(default)]
    pub renew_months: Option<i64>,
    /// Left out: stays.
    #[serde(default)]
    pub owner_only: Option<bool>,
}

/// The fields of a create or an edit as typed, before they are checked.
struct Typed {
    category: CostCategory,
    title: Option<String>,
    due_date: Option<String>,
    due_km: Option<String>,
    repeat_months: Option<i64>,
    repeat_km: Option<String>,
    repeat_from: Option<RepeatFromKind>,
    lead_days: Option<i64>,
    lead_km: Option<String>,
    amount: Option<String>,
    currency: Option<String>,
    auto_log: bool,
    provider: Option<String>,
    contract_number: Option<String>,
    term_start: Option<String>,
    term_end: Option<String>,
    notice_months: Option<i64>,
    renew_months: Option<i64>,
    owner_only: Option<bool>,
}

macro_rules! typed_from {
    ($body:ty) => {
        impl From<$body> for Typed {
            fn from(body: $body) -> Self {
                Self {
                    category: body.category,
                    title: body.title,
                    due_date: body.due_date,
                    due_km: body.due_km,
                    repeat_months: body.repeat_months,
                    repeat_km: body.repeat_km,
                    repeat_from: body.repeat_from,
                    lead_days: body.lead_days,
                    lead_km: body.lead_km,
                    amount: body.amount,
                    currency: body.currency,
                    auto_log: body.auto_log,
                    provider: body.provider,
                    contract_number: body.contract_number,
                    term_start: body.term_start,
                    term_end: body.term_end,
                    notice_months: body.notice_months,
                    renew_months: body.renew_months,
                    owner_only: body.owner_only,
                }
            }
        }
    };
}
typed_from!(CreatePlan);
typed_from!(UpdatePlan);

/// What the check of the typed fields depends on.
struct Asked<'a> {
    kind: PlanKind,
    vehicle_currency: &'a str,
    today: Date,
    is_owner: bool,
    /// The plan as it is; `None`: a new one.
    before: Option<&'a Plan>,
}

fn whole(typed: i64, least: i64, most: i64) -> Result<i32, &'static str> {
    if (least..=most).contains(&typed) {
        i32::try_from(typed).map_err(|_| "out_of_range")
    } else {
        Err("out_of_range")
    }
}

fn plan_day(typed: &str) -> Result<Date, &'static str> {
    parse_day(typed).and_then(|day| {
        if day.year() > LAST_YEAR {
            Err("out_of_range")
        } else {
            Ok(day)
        }
    })
}

fn distance(typed: &str) -> Result<Decimal, &'static str> {
    parse_odometer(typed).and_then(|km| {
        if km.is_zero() {
            Err("out_of_range")
        } else {
            Ok(km)
        }
    })
}

impl Typed {
    /// Fields that the kind does not have, that are missing, or that need another one.
    fn check_presence(&self, errors: &mut Errors, contract: bool, was_idle: bool) {
        // Fields the kind does not have.
        for (field, typed) in if contract {
            vec![
                ("due_km", self.due_km.is_some()),
                ("repeat_km", self.repeat_km.is_some()),
                ("lead_km", self.lead_km.is_some()),
            ]
        } else {
            vec![
                ("provider", self.provider.is_some()),
                ("contract_number", self.contract_number.is_some()),
                ("term_start", self.term_start.is_some()),
                ("term_end", self.term_end.is_some()),
                ("notice_months", self.notice_months.is_some()),
                ("renew_months", self.renew_months.is_some()),
            ]
        } {
            if typed {
                errors.push(field, "not_allowed");
            }
        }
        if !contract && !was_idle && self.due_date.is_none() && self.due_km.is_none() {
            errors.push("due_date", "required");
        }
        for (field, typed, needs) in [
            (
                "repeat_months",
                self.repeat_months.is_some(),
                self.due_date.is_some(),
            ),
            (
                "repeat_km",
                self.repeat_km.is_some() && !contract,
                self.due_km.is_some(),
            ),
            (
                "notice_months",
                self.notice_months.is_some() && contract,
                self.term_end.is_some(),
            ),
            (
                "renew_months",
                self.renew_months.is_some() && contract,
                self.term_end.is_some(),
            ),
        ] {
            if typed && !needs && !(was_idle && field.starts_with("repeat")) {
                errors.push(field, "not_allowed");
            }
        }
        if self.auto_log {
            if self.amount.is_none() {
                errors.push("amount", "required");
            }
            if self.due_km.is_some() || (self.due_date.is_none() && !was_idle) {
                errors.push("auto_log", "not_allowed");
            }
        }
    }

    /// Checks everything that does not depend on other rows; every rejected field is reported at once.
    fn check(self, asked: &Asked<'_>) -> Result<PlanFields, ApiError> {
        let mut errors = Errors::default();
        let contract = asked.kind == PlanKind::Contract;
        // Done for good, or nothing left to pay: nothing is due, and an edit need not change that.
        let was_idle = asked.before.is_some_and(|plan| plan.due().is_none());

        self.check_presence(&mut errors, contract, was_idle);
        let title = errors.take("title", parse_name(self.title.as_deref()));
        let provider = errors.take("provider", parse_name(self.provider.as_deref()));
        let number = errors.take(
            "contract_number",
            parse_name(self.contract_number.as_deref()),
        );
        let mut day = |field: &str, typed: Option<&str>| {
            typed.and_then(|typed| errors.take(field, plan_day(typed)))
        };
        let due_date = day("due_date", self.due_date.as_deref());
        let term_start = day("term_start", self.term_start.as_deref());
        let term_end = day("term_end", self.term_end.as_deref());
        let first = asked.today.saturating_sub(AUTOMATIC_FROM);
        if self.auto_log && due_date.is_some_and(|date| date < first) {
            errors.push("due_date", "out_of_range");
        }
        if let (Some(start), Some(end)) = (term_start, term_end)
            && end < start
        {
            errors.push("term_end", "out_of_range");
        }
        let mut km = |field: &str, typed: Option<&str>, parse: fn(&str) -> _| {
            typed.and_then(|typed| errors.take(field, parse(typed)))
        };
        let due_km = km("due_km", self.due_km.as_deref(), parse_odometer);
        let repeat_km = km("repeat_km", self.repeat_km.as_deref(), distance);
        let lead_km = km("lead_km", self.lead_km.as_deref(), parse_odometer);
        let mut count = |field: &str, typed: Option<i64>, least, most| {
            typed.and_then(|typed| errors.take(field, whole(typed, least, most)))
        };
        let repeat_months = count("repeat_months", self.repeat_months, 1, MONTHS_MAX);
        let lead_days = count("lead_days", self.lead_days, 0, LEAD_DAYS_MAX);
        let notice_months = count("notice_months", self.notice_months, 0, NOTICE_MONTHS_MAX);
        let renew_months = count("renew_months", self.renew_months, 1, MONTHS_MAX);

        let on_schedule = contract || self.auto_log;
        let repeat_from = self.repeat_from.unwrap_or(if on_schedule {
            RepeatFromKind::Schedule
        } else {
            RepeatFromKind::Done
        });
        if on_schedule && repeat_from == RepeatFromKind::Done {
            errors.push("repeat_from", "not_allowed");
        }

        let code = self.currency.as_deref().unwrap_or(asked.vehicle_currency);
        let decimals = currency::decimals(code);
        if decimals.is_none() {
            errors.push("currency", "unknown_currency");
        }
        let decimals = decimals.unwrap_or(gefuel_calc::pricing::MAX_CURRENCY_DECIMALS);
        let typed = self.amount.as_deref();
        let amount = typed.and_then(|typed| errors.take("amount", parse_amount(typed, decimals)));
        // Whoever is not the owner sees only plans without the mark and cannot set it.
        if self.owner_only == Some(true) && !asked.is_owner {
            errors.push("owner_only", "not_allowed");
        }
        let owner_only = self.owner_only.unwrap_or_else(|| {
            asked
                .before
                .map_or(contract && asked.is_owner, |plan| plan.owner_only)
        });
        // Nothing here is used when a field was rejected.
        errors.finish(PlanFields {
            category: self.category.as_str(),
            title: title.flatten(),
            due_date,
            due_km,
            repeat_months,
            repeat_km,
            repeat_from: repeat_from.as_str(),
            lead_days,
            lead_km,
            currency: amount.map(|_| code.to_owned()),
            amount,
            auto_log: self.auto_log,
            provider: provider.flatten(),
            contract_number: number.flatten(),
            term_start,
            term_end,
            notice_months,
            renew_months,
            owner_only,
        })
    }
}

/// For recognising a repeated create, as for a cost: without empty fields. Do not rename or reorder what
/// is here.
fn hash(kind: PlanKind, fields: &PlanFields) -> [u8; 32] {
    let number = |value: Option<i32>| value.map(|value| value.to_string());
    let parts = [
        ("kind", Some(kind.as_str().to_owned())),
        ("category", Some(fields.category.to_owned())),
        ("title", fields.title.clone()),
        ("due_date", fields.due_date.map(date_text)),
        ("due_km", fields.due_km.map(decimal_text)),
        ("repeat_months", number(fields.repeat_months)),
        ("repeat_km", fields.repeat_km.map(decimal_text)),
        ("repeat_from", Some(fields.repeat_from.to_owned())),
        ("lead_days", number(fields.lead_days)),
        ("lead_km", fields.lead_km.map(decimal_text)),
        ("amount", fields.amount.map(decimal_text)),
        ("currency", fields.currency.clone()),
        ("auto_log", fields.auto_log.then(|| "true".to_owned())),
        ("provider", fields.provider.clone()),
        ("contract_number", fields.contract_number.clone()),
        ("term_start", fields.term_start.map(date_text)),
        ("term_end", fields.term_end.map(date_text)),
        ("notice_months", number(fields.notice_months)),
        ("renew_months", number(fields.renew_months)),
        ("owner_only", fields.owner_only.then(|| "true".to_owned())),
    ];
    let parts: Vec<(&str, String)> = parts
        .into_iter()
        .filter_map(|(name, value)| Some((name, value?)))
        .collect();
    hash_of(&parts)
}

/// The names of the fields that differ (for the audit log; never values).
fn changed_fields(before: &Plan, after: &PlanFields) -> Vec<&'static str> {
    [
        ("category", before.category != after.category),
        ("title", before.title != after.title),
        ("due_date", before.due_date != after.due_date),
        ("due_km", before.due_km != after.due_km),
        (
            "repeat",
            before.repeat_months != after.repeat_months
                || before.repeat_km != after.repeat_km
                || before.repeat_from != after.repeat_from,
        ),
        ("lead_days", before.lead_days != after.lead_days),
        ("lead_km", before.lead_km != after.lead_km),
        (
            "amount",
            before.amount != after.amount || before.currency != after.currency,
        ),
        ("auto_log", before.auto_log != after.auto_log),
        ("provider", before.provider != after.provider),
        (
            "contract_number",
            before.contract_number != after.contract_number,
        ),
        ("term_start", before.term_start != after.term_start),
        ("term_end", before.term_end != after.term_end),
        ("notice_months", before.notice_months != after.notice_months),
        ("renew_months", before.renew_months != after.renew_months),
        ("owner_only", before.owner_only != after.owner_only),
    ]
    .into_iter()
    .filter_map(|(name, differs)| differs.then_some(name))
    .collect()
}

async fn audit(
    conn: &mut PgConnection,
    access: &VehicleAccess<Write>,
    action: Action,
    plan_id: Uuid,
    fields: Option<&[&str]>,
) -> Result<(), ApiError> {
    let mut detail = json!({ "vehicle_id": access.vehicle_id() });
    if let Some(fields) = fields {
        detail["fields"] = json!(fields);
    }
    let target = Some(("plan", plan_id));
    db::audit::record(conn, Some(access.user_id()), action, target, detail).await?;
    Ok(())
}

/// Every plan of the vehicle that the user may know of, ended ones included (there are at most 500).
#[utoipa::path(
    get,
    path = "/vehicles/{vehicle_id}/plans",
    operation_id = "list_plans",
    tag = "plans",
    params(("vehicle_id" = Uuid, Path, description = "The vehicle")),
    responses(
        (status = 200, description = "The plans", body = PlansResponse),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 404, description = "`not_found`: no such vehicle, deleted, or not shared with the user", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn list(
    State(state): State<AppState>,
    access: VehicleAccess<Read>,
) -> Result<Json<PlansResponse>, ApiError> {
    let mut tx = state
        .pool
        .begin_with("BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY")
        .await?;
    let found = db::plans::list(&mut *tx, &access, None).await?;
    let mut context = Context::load(&mut tx, &access, &found).await?;
    tx.commit().await?;
    let mut answers: Vec<_> = found.into_iter().map(|plan| context.answer(plan)).collect();
    answers.sort_by_key(|(day, plan)| {
        (
            plan.ended_at.is_some(),
            Reverse(plan.ended_at),
            day.is_none(),
            *day,
            plan.created_at,
        )
    });
    Ok(Json(PlansResponse {
        plans: answers.into_iter().map(|(_, plan)| plan).collect(),
        odometer: context.odometer(),
    }))
}

/// What is due next, for a dashboard.
pub(super) struct Next {
    pub title: Option<String>,
    pub category: CostCategory,
    pub day: Date,
}

/// The open plan with the earliest day, also an estimated one. Not what only the owner sees: others may look at
/// a dashboard. Nothing while the vehicle is archived: its plans rest.
pub(super) async fn next_due(
    state: &AppState,
    access: &VehicleAccess<Read>,
) -> Result<Option<Next>, ApiError> {
    let mut tx = state
        .pool
        .begin_with("BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY")
        .await?;
    let archived = db::vehicles::standing(&mut *tx, access.vehicle_id(), access.user_id())
        .await?
        .is_none_or(|(_, archived)| archived);
    if archived {
        return Ok(None);
    }
    let found = db::plans::list(&mut *tx, access, None).await?;
    let mut context = Context::load(&mut tx, access, &found).await?;
    tx.commit().await?;
    Ok(found
        .into_iter()
        .filter(|plan| plan.ended_at.is_none() && !plan.owner_only)
        .map(|plan| context.answer(plan))
        .filter_map(|(day, plan)| Some((day?, plan)))
        .min_by_key(|(day, plan)| (*day, plan.created_at))
        .map(|(day, plan)| Next {
            title: plan.title,
            category: plan.category,
            day,
        }))
}

/// Makes a plan (members and the owner). Repeatable with a client-made `id`, as a cost is: the same
/// request again answers 200 with the plan as it is now; the same ID otherwise 409 `plan_exists`,
/// `plan_deleted` or `id_taken`.
#[utoipa::path(
    post,
    path = "/vehicles/{vehicle_id}/plans",
    operation_id = "create_plan",
    tag = "plans",
    params(("vehicle_id" = Uuid, Path, description = "The vehicle")),
    request_body = CreatePlan,
    responses(
        (status = 200, description = "A repeat: the plan exists already", body = PlanResponse),
        (status = 201, description = "Created", body = PlanResponse),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 403, description = "`forbidden`: read-only members make no plans; `costs_off`: an admin has switched costs off", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 404, description = "`not_found`: no such vehicle, deleted, or not shared with the user", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 409, description = "`plan_exists`, `plan_deleted`, `id_taken`: see above; `too_many_plans`: the vehicle has 500 (deleted ones count for 30 days)", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 422, description = "`id`: `invalid`; `due_date`: `required` (a task without `due_km`), `invalid`, `out_of_range` (also more than a year ago with `auto_log`); other dates: `invalid`, `out_of_range`; numbers: `invalid`, `out_of_range`, `too_many_decimals`; `amount`: `required` (with `auto_log`), `too_large`; `currency`: `unknown_currency`; `not_allowed`: a field that the kind does not have, or that needs another one which is missing, `repeat_from` `done` for a contract or with `auto_log`, `owner_only` from anybody but the owner; texts: `too_long`, `invalid`; `body`: `invalid`", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn create(
    State(state): State<AppState>,
    access: VehicleAccess<Write>,
    ApiJson(body): ApiJson<CreatePlan>,
) -> Result<(StatusCode, Json<PlanResponse>), ApiError> {
    let plan_id = match body.id {
        None => Uuid::now_v7(),
        Some(id) if is_client_id(id) => id,
        Some(_) => return Err(ApiError::field("id", "invalid")),
    };
    let kind = body.kind;
    let mut tx = state.pool.begin().await?;
    let vehicle_currency = lock_for_write(&mut tx, &access).await?;
    let fields = Typed::from(body).check(&Asked {
        kind,
        vehicle_currency: &vehicle_currency,
        today: db::inbox::viewer(&mut *tx, access.user_id()).await?.today,
        is_owner: is_owner(&mut tx, &access).await?,
        before: None,
    })?;
    let hash = hash(kind, &fields);
    if let Some(existing) = db::plans::existing(&mut *tx, &access, plan_id).await? {
        if !existing.own {
            return Err(ApiError::Conflict("id_taken"));
        }
        if existing.deleted {
            return Err(ApiError::Conflict("plan_deleted"));
        }
        if existing.create_hash.as_deref() != Some(&hash[..]) {
            return Err(ApiError::Conflict("plan_exists"));
        }
        let plan = load(&mut tx, &access, plan_id).await?;
        return Ok((StatusCode::OK, Json(plan)));
    }
    if !db::instance::costs_enabled(&mut *tx).await? {
        return Err(ApiError::CostsOff);
    }
    if db::plans::count(&mut *tx, &access).await? >= PLANS_MAX {
        return Err(ApiError::Conflict("too_many_plans"));
    }
    if !db::plans::create(&mut *tx, &access, plan_id, &hash, kind.as_str(), &fields).await? {
        // Taken in the meantime, by a plan of another vehicle: this one is locked.
        return Err(ApiError::Conflict("id_taken"));
    }
    audit(&mut tx, &access, Action::PlanCreated, plan_id, None).await?;
    let plan = load(&mut tx, &access, plan_id).await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(plan)))
}

/// Read under the vehicle's lock: the owner may have changed since the request began.
async fn is_owner(
    conn: &mut PgConnection,
    access: &VehicleAccess<Write>,
) -> Result<bool, ApiError> {
    let role = db::vehicles::role(conn, access.vehicle_id(), access.user_id()).await?;
    Ok(role == Some(VehicleRole::Owner))
}

#[utoipa::path(
    get,
    path = "/vehicles/{vehicle_id}/plans/{plan_id}",
    operation_id = "show_plan",
    tag = "plans",
    params(
        ("vehicle_id" = Uuid, Path, description = "The vehicle"),
        ("plan_id" = Uuid, Path, description = "The plan"),
    ),
    responses(
        (status = 200, description = "The plan", body = PlanResponse),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 404, description = "`not_found`: no such plan on this vehicle, deleted, or for the owner only", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn show(
    State(state): State<AppState>,
    access: VehicleAccess<Read>,
    ApiPath((_, plan_id)): ApiPath<(Uuid, Uuid)>,
) -> Result<Json<PlanResponse>, ApiError> {
    let mut connection = state.pool.acquire().await?;
    Ok(Json(load(&mut connection, &access, plan_id).await?))
}

/// Replaces the plan's fields (members and the owner). The `version` must be the current one, else
/// `409 version_conflict` with the current plan in `current`. When what is due changes, everybody's
/// "remind me later" ends and the inbox forgets the old date; a stage that has passed by more than two days
/// is not told about.
#[utoipa::path(
    put,
    path = "/vehicles/{vehicle_id}/plans/{plan_id}",
    operation_id = "update_plan",
    tag = "plans",
    params(
        ("vehicle_id" = Uuid, Path, description = "The vehicle"),
        ("plan_id" = Uuid, Path, description = "The plan"),
    ),
    request_body = UpdatePlan,
    responses(
        (status = 200, description = "The plan as it is now (new `version` if anything changed)", body = PlanResponse),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 403, description = "`forbidden`: read-only members edit no plans", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 404, description = "`not_found`: no such plan on this vehicle, deleted, or for the owner only", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 409, description = "`version_conflict`: changed in the meantime, also by the app or by a cost that completed it (`current` holds the plan as it is now)", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 422, description = "As at creation", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn update(
    State(state): State<AppState>,
    access: VehicleAccess<Write>,
    ApiPath((_, plan_id)): ApiPath<(Uuid, Uuid)>,
    ApiJson(body): ApiJson<UpdatePlan>,
) -> Result<Json<PlanResponse>, ApiError> {
    let version = body.version;
    let mut tx = state.pool.begin().await?;
    let vehicle_currency = lock_for_write(&mut tx, &access).await?;
    let before = db::plans::get(&mut *tx, &access, plan_id)
        .await?
        .ok_or(ApiError::NotFound)?;
    if before.version != version {
        let current = load(&mut tx, &access, plan_id).await?;
        let current = serde_json::to_value(current).map_err(ApiError::internal)?;
        return Err(ApiError::VersionConflict(Box::new(current)));
    }
    let fields = Typed::from(body).check(&Asked {
        kind: if before.is_contract() {
            PlanKind::Contract
        } else {
            PlanKind::Task
        },
        vehicle_currency: &vehicle_currency,
        today: db::inbox::viewer(&mut *tx, access.user_id()).await?.today,
        is_owner: is_owner(&mut tx, &access).await?,
        before: Some(&before),
    })?;
    let changed = changed_fields(&before, &fields);
    if !changed.is_empty() {
        let any = |names: &[&str]| names.iter().any(|name| changed.contains(name));
        let due = any(&["due_date", "due_km"]);
        let reopen = before.ended_at.is_some() && (due || any(&["term_end", "renew_months"]));
        let moved = Moved {
            dates: due
                || reopen
                || any(&[
                    "lead_days",
                    "lead_km",
                    "auto_log",
                    "term_end",
                    "notice_months",
                ]),
            reopen,
        };
        db::plans::update(&mut *tx, &access, plan_id, &fields, moved).await?;
        if due {
            db::plans::clear_snoozes(&mut *tx, plan_id, None).await?;
            let (date, km) = (fields.due_date, fields.due_km);
            db::inbox::forget_moved(&mut tx, plan_id, "due", date, km).await?;
        }
        if any(&["term_end", "notice_months"]) {
            let now = db::plans::get(&mut *tx, &access, plan_id).await?;
            let deadline = now.and_then(|plan| plan.notice_deadline());
            db::inbox::forget_moved(&mut tx, plan_id, "notice", deadline, None).await?;
        }
        if fields.owner_only && !before.owner_only {
            db::inbox::forget_hidden_plans(&mut tx, access.vehicle_id(), Some(plan_id)).await?;
        }
        let action = Action::PlanUpdated;
        audit(&mut tx, &access, action, plan_id, Some(&changed)).await?;
    }
    let plan = load(&mut tx, &access, plan_id).await?;
    tx.commit().await?;
    Ok(Json(plan))
}

/// Deletes the plan (members and the owner). The costs that completed it stay. It can be restored until it
/// is purged after 30 days.
#[utoipa::path(
    delete,
    path = "/vehicles/{vehicle_id}/plans/{plan_id}",
    operation_id = "remove_plan",
    tag = "plans",
    params(
        ("vehicle_id" = Uuid, Path, description = "The vehicle"),
        ("plan_id" = Uuid, Path, description = "The plan"),
    ),
    responses(
        (status = 204, description = "Deleted"),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 403, description = "`forbidden`: read-only members delete no plans", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 404, description = "`not_found`: no such plan on this vehicle, deleted already, or for the owner only", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn remove(
    State(state): State<AppState>,
    access: VehicleAccess<Write>,
    ApiPath((_, plan_id)): ApiPath<(Uuid, Uuid)>,
) -> Result<StatusCode, ApiError> {
    let mut tx = state.pool.begin().await?;
    lock_for_write(&mut tx, &access).await?;
    if !db::plans::set_deleted(&mut *tx, &access, plan_id, true).await? {
        return Err(ApiError::NotFound);
    }
    db::inbox::read_plan(&mut *tx, plan_id).await?;
    audit(&mut tx, &access, Action::PlanDeleted, plan_id, None).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Brings a deleted plan back (undo; members and the owner). A plan that is not deleted is answered as it
/// is, so a repeat is safe.
#[utoipa::path(
    post,
    path = "/vehicles/{vehicle_id}/plans/{plan_id}/restore",
    operation_id = "restore_plan",
    tag = "plans",
    params(
        ("vehicle_id" = Uuid, Path, description = "The vehicle"),
        ("plan_id" = Uuid, Path, description = "The plan"),
    ),
    responses(
        (status = 200, description = "The plan, not deleted any more", body = PlanResponse),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 403, description = "`forbidden`: read-only members restore no plans", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 404, description = "`not_found`: no such plan on this vehicle, purged, or for the owner only", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn restore(
    State(state): State<AppState>,
    access: VehicleAccess<Write>,
    ApiPath((_, plan_id)): ApiPath<(Uuid, Uuid)>,
) -> Result<Json<PlanResponse>, ApiError> {
    let mut tx = state.pool.begin().await?;
    lock_for_write(&mut tx, &access).await?;
    if db::plans::set_deleted(&mut *tx, &access, plan_id, false).await? {
        audit(&mut tx, &access, Action::PlanRestored, plan_id, None).await?;
    }
    let plan = load(&mut tx, &access, plan_id).await?;
    tx.commit().await?;
    Ok(Json(plan))
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct SnoozePlan {
    /// `YYYY-MM-DD`, after today and at most a year away: no reminder of this plan before that day.
    #[schema(format = Date)]
    pub until: String,
}

/// "Remind me later": holds the reminders of this plan back for the signed-in user (every role). On that day
/// the user is told once how it stands by then. Completing the plan ends it for everybody.
#[utoipa::path(
    put,
    path = "/vehicles/{vehicle_id}/plans/{plan_id}/snooze",
    operation_id = "snooze_plan",
    tag = "plans",
    params(
        ("vehicle_id" = Uuid, Path, description = "The vehicle"),
        ("plan_id" = Uuid, Path, description = "The plan"),
    ),
    request_body = SnoozePlan,
    responses(
        (status = 200, description = "The plan, with `snoozed_until`", body = PlanResponse),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 404, description = "`not_found`: no such plan on this vehicle, deleted, or for the owner only", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 422, description = "`until`: `invalid`, `out_of_range`", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn snooze(
    State(state): State<AppState>,
    access: VehicleAccess<Read>,
    ApiPath((_, plan_id)): ApiPath<(Uuid, Uuid)>,
    ApiJson(body): ApiJson<SnoozePlan>,
) -> Result<Json<PlanResponse>, ApiError> {
    let until = parse_day(&body.until).map_err(|code| ApiError::field("until", code))?;
    let mut tx = state.pool.begin().await?;
    find_locked(&mut tx, &access, plan_id).await?;
    let today = db::inbox::viewer(&mut *tx, access.user_id()).await?.today;
    if until <= today || until > today.saturating_add(SNOOZE_MAX) {
        return Err(ApiError::field("until", "out_of_range"));
    }
    db::plans::snooze(&mut tx, &access, plan_id, until).await?;
    let plan = load(&mut tx, &access, plan_id).await?;
    tx.commit().await?;
    Ok(Json(plan))
}

/// Ends "remind me later" for the signed-in user. A repeat is harmless.
#[utoipa::path(
    delete,
    path = "/vehicles/{vehicle_id}/plans/{plan_id}/snooze",
    operation_id = "unsnooze_plan",
    tag = "plans",
    params(
        ("vehicle_id" = Uuid, Path, description = "The vehicle"),
        ("plan_id" = Uuid, Path, description = "The plan"),
    ),
    responses(
        (status = 200, description = "The plan", body = PlanResponse),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 404, description = "`not_found`: no such plan on this vehicle, deleted, or for the owner only", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn unsnooze(
    State(state): State<AppState>,
    access: VehicleAccess<Read>,
    ApiPath((_, plan_id)): ApiPath<(Uuid, Uuid)>,
) -> Result<Json<PlanResponse>, ApiError> {
    let mut tx = state.pool.begin().await?;
    find_locked(&mut tx, &access, plan_id).await?;
    db::plans::clear_snoozes(&mut *tx, plan_id, Some(access.user_id())).await?;
    let plan = load(&mut tx, &access, plan_id).await?;
    tx.commit().await?;
    Ok(Json(plan))
}

/// Locks the vehicle, so the hourly job does not run in between, and looks whether the user may know of the
/// plan.
async fn find_locked(
    conn: &mut PgConnection,
    access: &VehicleAccess<Read>,
    plan_id: Uuid,
) -> Result<(), ApiError> {
    if !db::members::lock_vehicle(&mut *conn, access).await? {
        return Err(ApiError::NotFound);
    }
    let found = db::plans::get(conn, access, plan_id).await?;
    found.map(|_| ()).ok_or(ApiError::NotFound)
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct VehicleReminders {
    /// Without a choice: on for the owner, off for everybody else.
    pub enabled: bool,
}

/// The signed-in user's switch for the reminders of this vehicle (every role): plans that come due and
/// payments the app enters. The vehicle tells how it stands (`reminders`).
#[utoipa::path(
    put,
    path = "/vehicles/{vehicle_id}/reminders",
    operation_id = "set_vehicle_reminders",
    tag = "plans",
    params(("vehicle_id" = Uuid, Path, description = "The vehicle")),
    request_body = VehicleReminders,
    responses(
        (status = 200, description = "As it is now", body = VehicleReminders),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 404, description = "`not_found`: no such vehicle, deleted, or not shared with the user", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 422, description = "`body`: `invalid`", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn set_reminders(
    State(state): State<AppState>,
    access: VehicleAccess<Read>,
    ApiJson(body): ApiJson<VehicleReminders>,
) -> Result<Json<VehicleReminders>, ApiError> {
    let mut tx = state.pool.begin().await?;
    let locked = db::members::lock_vehicle(&mut *tx, &access).await?;
    let (vehicle, user) = (access.vehicle_id(), access.user_id());
    if !locked || db::vehicles::role(&mut *tx, vehicle, user).await?.is_none() {
        return Err(ApiError::NotFound);
    }
    db::inbox::set_reminders(&mut *tx, vehicle, user, body.enabled).await?;
    tx.commit().await?;
    Ok(Json(body))
}

/// The plan a new cost completes, as the client saw it.
#[derive(Debug, Clone, Copy, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CompletesPlan {
    pub plan_id: Uuid,
    /// The `version` of the plan as read: two people who do the same thing at once move it on once.
    pub version: i32,
}

/// Looks for the plan a new cost completes. The vehicle is locked.
pub(super) async fn completable(
    conn: &mut PgConnection,
    access: &VehicleAccess<Write>,
    completes: CompletesPlan,
) -> Result<Plan, ApiError> {
    // One answer for every plan the user may not know of, whether it exists or not.
    let plan = db::plans::get(conn, access, completes.plan_id)
        .await?
        .ok_or(ApiError::field("completes", "unknown"))?;
    if plan.version != completes.version {
        return Err(ApiError::Conflict("plan_changed"));
    }
    if plan.ended_at.is_some() || plan.due().is_none() {
        return Err(ApiError::Conflict("nothing_due"));
    }
    Ok(plan)
}

/// Moves the plan on, now that its cost is stored.
pub(super) async fn complete(
    conn: &mut PgConnection,
    access: &VehicleAccess<Write>,
    plan: &Plan,
    cost_id: Uuid,
    date: Date,
    km: Option<Decimal>,
) -> Result<(), ApiError> {
    let done = plans::Done {
        cost_id,
        date,
        km,
        by: Some(access.user_id()),
    };
    plans::complete(&mut *conn, plan, done).await?;
    let detail = json!({ "vehicle_id": access.vehicle_id(), "cost_id": cost_id });
    let target = Some(("plan", plan.id));
    let user = Some(access.user_id());
    db::audit::record(conn, user, Action::PlanDone, target, detail).await?;
    Ok(())
}

/// A cost was deleted or restored, or (`corrected`) got another date or odometer: moves its plan.
pub(super) async fn follow_cost(
    conn: &mut PgConnection,
    access: &VehicleAccess<Write>,
    cost_id: Uuid,
    corrected: bool,
) -> Result<(), ApiError> {
    let (vehicle, user) = (access.vehicle_id(), access.user_id());
    let moved = if corrected {
        plans::redo(&mut *conn, vehicle, cost_id, user).await?
    } else {
        plans::settle(&mut *conn, vehicle, cost_id, user).await?
    };
    if let Some(plan_id) = moved {
        let action = Action::PlanUpdated;
        audit(conn, access, action, plan_id, Some(&["completion"])).await?;
    }
    Ok(())
}
