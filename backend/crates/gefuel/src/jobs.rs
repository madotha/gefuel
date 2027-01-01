//! Background jobs: Tokio tasks inside the app. Each job locks itself in the database
//! for as long as it runs, so two instances never do the same work at once.
//!
//! A job that fails or panics is logged (without anything of a row) and runs again
//! later; it never takes the app down. At shutdown a running job is broken off: all it
//! does is in one transaction, which the database then rolls back.

use std::{
    fmt::Display,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use serde_json::json;
use sqlx::PgPool;
use time::OffsetDateTime;
use tokio::{sync::watch, task::JoinSet, time::sleep};

use crate::{
    channels::{self, ChannelKind, Channels},
    db::{self, JobLock, audit::Action},
    push::{self, Push, Pushed},
    rates::Rates,
    reminders::{self, Reminded},
    station_file,
    web::AppState,
};

/// The first final deletion comes this long after a start. *Why: someone who sees after an
/// update or a restored backup that something is wrong can still stop the app.*
const PURGE_AFTER_START: Duration = Duration::from_mins(15);
const PURGE_EVERY: Duration = Duration::from_hours(1);
/// Only looks whether rates are missing; the ECB is asked when they are.
const RATES_EVERY: Duration = Duration::from_hours(3);
/// Only looks whether the station file is newer than what is loaded.
const STATIONS_EVERY: Duration = Duration::from_hours(24);
/// What has come due. Soon after a start, for what a stopped app missed.
const REMINDERS_AFTER_START: Duration = Duration::from_mins(1);
const REMINDERS_EVERY: Duration = Duration::from_hours(1);
/// Looks whether a push message waits; after the first run of the reminders.
const PUSH_AFTER_START: Duration = Duration::from_secs(90);
const PUSH_EVERY: Duration = Duration::from_mins(1);
/// Looks whether a reminder waits for a mail, Telegram or Discord.
const CHANNELS_AFTER_START: Duration = Duration::from_secs(95);
/// Looks whether someone is linking a Telegram chat, and then listens until it is done.
const TELEGRAM_EVERY: Duration = Duration::from_secs(3);
/// After a failure.
const TRY_AGAIN: Duration = Duration::from_mins(30);
/// How long the shutdown waits for the jobs to end.
const STOP_WAIT: Duration = Duration::from_secs(5);

/// The running jobs. Dropping it breaks them off.
pub struct Jobs {
    stop: watch::Sender<bool>,
    tasks: JoinSet<()>,
}

/// Tells the jobs to stop, from anywhere.
#[derive(Clone)]
pub struct Stopper(watch::Sender<bool>);

impl Stopper {
    pub fn stop(&self) {
        self.0.send_replace(true);
    }
}

/// Until the jobs are told to stop, or nobody is left who could tell them.
async fn stopped(stop: &mut watch::Receiver<bool>) {
    let _ = stop.wait_for(|stop| *stop).await;
}

impl Default for Jobs {
    fn default() -> Self {
        Self::new()
    }
}

impl Jobs {
    /// No jobs yet.
    #[must_use]
    pub fn new() -> Self {
        Self {
            stop: watch::Sender::new(false),
            tasks: JoinSet::new(),
        }
    }

    /// The jobs of the app.
    #[must_use]
    pub fn start(state: &AppState) -> Self {
        let mut jobs = Self::new();
        let pool = state.pool.clone();
        let reported = Arc::new(AtomicBool::new(false));
        jobs.add("purge", PURGE_AFTER_START, PURGE_EVERY, move || {
            let (pool, reported) = (pool.clone(), Arc::clone(&reported));
            async move {
                let done = purge(&pool)
                    .await
                    .map_err(|error| db::error_for_log(&error))?;
                // Another instance at it: nothing to tell, the next run may be the first.
                if let Some(purged) = done {
                    purged.log(!reported.swap(true, Ordering::Relaxed));
                }
                Ok::<(), String>(())
            }
        });
        let (pool, rates) = (state.pool.clone(), state.rates.clone());
        let first = REMINDERS_AFTER_START;
        jobs.add("reminders", first, REMINDERS_EVERY, move || {
            let (pool, rates) = (pool.clone(), rates.clone());
            async move { remind(&pool, &rates).await }
        });
        let (pool, push) = (state.pool.clone(), state.push.clone());
        jobs.add("push", PUSH_AFTER_START, PUSH_EVERY, move || {
            let (pool, push) = (pool.clone(), push.clone());
            async move { send_waiting(&pool, &push).await }
        });
        let (pool, channels) = (state.pool.clone(), state.channels.clone());
        jobs.add("channels", CHANNELS_AFTER_START, PUSH_EVERY, move || {
            let (pool, channels) = (pool.clone(), channels.clone());
            async move { tell_channels(&pool, &channels).await }
        });
        if state.channels.is_configured(ChannelKind::Telegram) {
            let (pool, channels) = (state.pool.clone(), state.channels.clone());
            let push = state.push.clone();
            jobs.add("telegram", TELEGRAM_EVERY, TELEGRAM_EVERY, move || {
                let (pool, channels, push) = (pool.clone(), channels.clone(), push.clone());
                async move {
                    let done = channels::telegram::listen(&pool, &channels, &push).await;
                    done.map(|_| ()).map_err(|error| db::error_for_log(&error))
                }
            });
        }
        if state.rates.is_on() {
            let (pool, rates) = (state.pool.clone(), state.rates.clone());
            jobs.add("exchange_rates", Duration::ZERO, RATES_EVERY, move || {
                let (pool, rates) = (pool.clone(), rates.clone());
                async move { rates.refresh(&pool).await }
            });
        }
        if let Some(file) = state.config.stations_file.clone() {
            let pool = state.pool.clone();
            jobs.add("stations", Duration::ZERO, STATIONS_EVERY, move || {
                let (pool, file) = (pool.clone(), file.clone());
                async move { station_file::load(&pool, &file).await.map(|_| ()) }
            });
        }
        jobs
    }

    /// Runs `run` after `first`, then `every` so often after it ended, sooner after a
    /// failure. The error is logged: it must not hold user data.
    pub fn add<F, R, E>(&mut self, name: &'static str, first: Duration, every: Duration, run: F)
    where
        F: Fn() -> R + Send + 'static,
        R: Future<Output = Result<(), E>> + Send + 'static,
        E: Display + Send + 'static,
    {
        let mut stop = self.stop.subscribe();
        self.tasks.spawn(async move {
            let mut wait = first;
            loop {
                tokio::select! {
                    () = stopped(&mut stop) => return,
                    () = sleep(wait) => {}
                }
                // A task of its own, so a panic ends this run and not the job. The set
                // breaks it off when it is dropped.
                let mut running = JoinSet::new();
                running.spawn(run());
                let done = tokio::select! {
                    () = stopped(&mut stop) => {
                        running.shutdown().await;
                        return;
                    }
                    done = running.join_next() => done,
                };
                wait = match done {
                    Some(Ok(Ok(()))) => every,
                    Some(Ok(Err(error))) => {
                        tracing::warn!(job = name, %error, "job failed, it runs again later");
                        every.min(TRY_AGAIN)
                    }
                    _ => {
                        tracing::error!(job = name, "job crashed, it runs again later");
                        every.min(TRY_AGAIN)
                    }
                };
            }
        });
    }

    #[must_use]
    pub fn stopper(&self) -> Stopper {
        Stopper(self.stop.clone())
    }

    /// Stops all jobs and waits until they have ended.
    pub async fn stop(mut self) {
        self.stopper().stop();
        let ended = async { while self.tasks.join_next().await.is_some() {} };
        if tokio::time::timeout(STOP_WAIT, ended).await.is_err() {
            tracing::warn!("a job did not stop in time and is broken off");
        }
    }
}

/// How much a purge deleted for good.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Purged {
    pub vehicles: u64,
    /// Including the stops that went with their vehicle.
    pub fuel_stops: u64,
    /// Including the costs that went with their vehicle.
    pub costs: u64,
    /// Including the plans that went with their vehicle.
    pub plans: u64,
}

impl Purged {
    /// Whether the run is worth a line at the usual log level: when something was deleted,
    /// and the first run after a start in any case. *Why: a job that never says anything
    /// looks the same as one that does not run.*
    fn is_news(self, first: bool) -> bool {
        first || self != Self::default()
    }

    fn log(self, first: bool) {
        let Self {
            vehicles,
            fuel_stops,
            costs,
            plans,
        } = self;
        let message = "purge done: deleted for good what was deleted more than 30 days ago";
        if self.is_news(first) {
            tracing::info!(vehicles, fuel_stops, costs, plans, "{message}");
        } else {
            tracing::debug!(vehicles, fuel_stops, costs, plans, "{message}");
        }
    }
}

/// Sends the push messages that wait.
async fn send_waiting(pool: &PgPool, push: &Push) -> Result<(), String> {
    let done = push::run(pool, push, OffsetDateTime::now_utc())
        .await
        .map_err(|error| db::error_for_log(&error))?;
    if done != Pushed::default() {
        let Pushed {
            sent,
            failed,
            stopped,
        } = done;
        tracing::info!(sent, failed, stopped, "push messages done");
    }
    Ok(())
}

/// Sends the reminders that wait for a mail, Telegram or Discord.
async fn tell_channels(pool: &PgPool, channels: &Channels) -> Result<(), String> {
    let done = channels::run(pool, channels, OffsetDateTime::now_utc())
        .await
        .map_err(|error| db::error_for_log(&error))?;
    if done != Pushed::default() {
        let Pushed {
            sent,
            failed,
            stopped,
        } = done;
        tracing::info!(sent, failed, stopped, "reminders to other channels done");
    }
    Ok(())
}

/// One run of the reminders, now. Fails when a vehicle failed, so that the next run comes sooner.
async fn remind(pool: &PgPool, rates: &Arc<Rates>) -> Result<(), String> {
    // Before the plans, which rest while costs are switched off.
    db::access_keys::tell(pool, OffsetDateTime::now_utc())
        .await
        .map_err(|error| db::error_for_log(&error))?;
    let done = reminders::run(pool, rates, OffsetDateTime::now_utc())
        .await
        .map_err(|error| db::error_for_log(&error))?;
    let Some(done) = done else {
        return Ok(());
    };
    let Reminded {
        reminders,
        payments,
        contracts,
        failed,
    } = done;
    if done != Reminded::default() {
        tracing::info!(reminders, payments, contracts, "reminders done");
    }
    if failed > 0 {
        return Err(format!("{failed} vehicles failed"));
    }
    Ok(())
}

/// Deletes for good what was deleted more than 30 days ago (architecture, section 4,
/// "The purge"). All in one transaction. `None`: another instance is at it.
pub async fn purge(pool: &PgPool) -> Result<Option<Purged>, sqlx::Error> {
    let mut tx = pool.begin().await?;
    if !db::try_job_lock(&mut tx, JobLock::Purge).await? {
        return Ok(None);
    }
    db::purge::limit_waiting(&mut tx).await?;
    let cutoff = db::purge::cutoff(&mut tx).await?;
    // Vehicles before their stops, costs and plans, the order in which every write locks them.
    let [vehicles, stops, costs, plans] = db::purge::vehicles(&mut tx, cutoff).await?;
    let purged = Purged {
        vehicles,
        fuel_stops: stops + db::purge::stops(&mut tx, cutoff).await?,
        costs: costs + db::purge::costs(&mut tx, cutoff).await?,
        plans: plans + db::purge::plans(&mut tx, cutoff).await?,
    };
    // Not counted: they hold nothing but who, when and the kind of file, or
    // what the app said long ago.
    db::purge::imports(&mut tx).await?;
    db::purge::invitations(&mut tx).await?;
    db::purge::audit_log(&mut tx).await?;
    db::access_keys::purge(&mut *tx).await?;
    db::inbox::clean(&mut tx).await?;
    if purged != Purged::default() {
        db::audit::record(
            &mut *tx,
            None,
            Action::DeletedDataPurged,
            None,
            json!({
                "vehicles": purged.vehicles, "fuel_stops": purged.fuel_stops, "costs": purged.costs,
                "plans": purged.plans
            }),
        )
        .await?;
    }
    tx.commit().await?;
    Ok(Some(purged))
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::AtomicU32;

    use super::*;

    const MINUTE: Duration = Duration::from_mins(1);

    #[test]
    fn the_first_purge_and_every_deletion_are_logged() {
        let nothing = Purged::default();
        let something = Purged {
            costs: 1,
            ..Purged::default()
        };
        assert!(nothing.is_news(true));
        assert!(!nothing.is_news(false));
        assert!(something.is_news(true) && something.is_news(false));
    }

    /// Runs one job whose first runs end as `run` says, for `time` on the paused clock.
    async fn runs_within(
        time: Duration,
        every: Duration,
        run: fn(u32) -> Result<(), &'static str>,
    ) -> u32 {
        let count = Arc::new(AtomicU32::new(0));
        let mut jobs = Jobs::new();
        let counted = Arc::clone(&count);
        jobs.add("test", MINUTE, every, move || {
            let number = counted.fetch_add(1, Ordering::SeqCst);
            async move { run(number) }
        });
        sleep(time).await;
        jobs.stop().await;
        let ran = count.load(Ordering::SeqCst);
        sleep(time * 10).await;
        assert_eq!(count.load(Ordering::SeqCst), ran, "it ran after the stop");
        ran
    }

    #[tokio::test(start_paused = true)]
    async fn a_job_runs_again_after_success_failure_and_a_crash() {
        let hour = 60 * MINUTE;
        // After 1, 61 and 121 minutes.
        assert_eq!(runs_within(MINUTE / 2, hour, |_| Ok(())).await, 0);
        assert_eq!(runs_within(130 * MINUTE, hour, |_| Ok(())).await, 3);
        // Failures come back after 30 minutes: 1, 31, 61, 91, 121.
        assert_eq!(runs_within(130 * MINUTE, hour, |_| Err("no")).await, 5);
        // 1 (crash), 31, 91.
        let crash_first = |number| {
            assert!(number > 0, "the first run crashes on purpose");
            Ok(())
        };
        assert_eq!(runs_within(130 * MINUTE, hour, crash_first).await, 3);
    }

    #[tokio::test(start_paused = true)]
    async fn a_running_job_is_broken_off_at_the_stop() {
        struct OnDrop(Arc<AtomicU32>);
        impl Drop for OnDrop {
            fn drop(&mut self) {
                self.0.fetch_add(1, Ordering::SeqCst);
            }
        }
        let dropped = Arc::new(AtomicU32::new(0));
        let mut jobs = Jobs::new();
        let guard = Arc::clone(&dropped);
        jobs.add("test", Duration::ZERO, MINUTE, move || {
            let guard = OnDrop(Arc::clone(&guard));
            async move {
                std::future::pending::<()>().await;
                drop(guard);
                Ok::<(), &str>(())
            }
        });
        sleep(MINUTE).await;
        let stopper = jobs.stopper();
        stopper.stop();
        tokio::time::timeout(Duration::from_secs(1), jobs.stop())
            .await
            .expect("the stop does not wait for the job");
        assert_eq!(dropped.load(Ordering::SeqCst), 1);
    }
}
