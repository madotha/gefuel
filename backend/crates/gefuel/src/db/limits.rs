//! How much one account can store (architecture, section 4, "Limits per account"), so that one account of a
//! public instance cannot fill the server. Far above what a person needs, and without a setting.
//!
//! Only adding more is refused. What is there stays, also above a limit. What is deleted counts until the
//! purge removes it for good: it can still come back, and it still takes room.
//!
//! Every check runs in the transaction that adds, after a lock that lets only one of them at a time through.

use std::collections::HashMap;

use sqlx::{PgConnection, PgExecutor};
use uuid::Uuid;

/// Vehicles of one owner, archived ones included.
pub const VEHICLES_MAX: i64 = 100;
/// Fuel stops on one vehicle, and as many costs.
pub const ENTRIES_MAX: i64 = 20_000;
/// Fuel stops on all vehicles of one owner, and as many costs.
pub const ENTRIES_OF_OWNER_MAX: i64 = 100_000;
/// People one vehicle is shared with.
pub const MEMBERS_MAX: i64 = 50;
/// Devices one account is signed in on: the one that was not used for the longest time is signed out.
pub const SESSIONS_MAX: i64 = 50;
/// Networks the app remembers of one account, those used last.
pub const KNOWN_NETWORKS_MAX: i64 = 200;

/// Whether the owner may have `adding` more vehicles. With `lock` others who add one for the same person wait
/// until the transaction ends; without it the answer is only a forecast.
pub async fn vehicles_fit(
    conn: &mut PgConnection,
    owner_id: Uuid,
    adding: usize,
    lock: bool,
) -> Result<bool, sqlx::Error> {
    if adding == 0 {
        return Ok(true);
    }
    if lock {
        sqlx::query!(
            "SELECT id FROM users WHERE id = $1 FOR NO KEY UPDATE",
            owner_id
        )
        .fetch_optional(&mut *conn)
        .await?;
    }
    let there = sqlx::query_scalar!(
        r#"SELECT count(*) AS "count!" FROM vehicles WHERE owner_id = $1"#,
        owner_id,
    )
    .fetch_one(conn)
    .await?;
    Ok(there + size(adding) <= VEHICLES_MAX)
}

/// What is counted on a vehicle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryKind {
    FuelStop,
    Cost,
}

/// So many new entries for a vehicle.
#[derive(Debug, Clone, Copy)]
pub struct Adding {
    pub vehicle_id: Uuid,
    /// The vehicle does not exist yet and will belong to this user.
    pub new_of: Option<Uuid>,
    pub entries: usize,
}

/// Whether the vehicles and their owners have room for these entries. The caller holds the locks of the
/// vehicles that exist. With `lock` others who add to any vehicle of the same owners wait until the
/// transaction ends; without it the answer is only a forecast.
pub async fn entries_fit(
    conn: &mut PgConnection,
    entry: EntryKind,
    adding: &[Adding],
    lock: bool,
) -> Result<bool, sqlx::Error> {
    let vehicles: Vec<Uuid> = adding.iter().map(|add| add.vehicle_id).collect();
    let new_owners: Vec<Uuid> = adding.iter().filter_map(|add| add.new_of).collect();
    if lock {
        // Always taken last and in the same order, so nobody waits in a circle.
        sqlx::query!(
            "SELECT pg_advisory_xact_lock(k.key) FROM (
                 SELECT DISTINCT hashtextextended('entries of ' || o.id, 0) AS key
                 FROM (SELECT owner_id AS id FROM vehicles WHERE id = ANY($1)
                       UNION SELECT unnest($2::uuid[])) o
                 ORDER BY key) k",
            &vehicles,
            &new_owners,
        )
        .execute(&mut *conn)
        .await?;
    }
    // A statement of its own: it sees what those before us have stored.
    let there = sqlx::query!(
        r#"SELECT v.id, v.owner_id,
                  CASE WHEN $3 THEN (SELECT count(*) FROM fuel_stops f WHERE f.vehicle_id = v.id)
                       ELSE (SELECT count(*) FROM costs c WHERE c.vehicle_id = v.id) END AS "entries!"
           FROM vehicles v
           WHERE v.owner_id IN (SELECT owner_id FROM vehicles WHERE id = ANY($1)
                                UNION SELECT unnest($2::uuid[]))"#,
        &vehicles,
        &new_owners,
        entry == EntryKind::FuelStop,
    )
    .fetch_all(conn)
    .await?;
    let mut of_owner: HashMap<Uuid, i64> = HashMap::new();
    let mut of_vehicle: HashMap<Uuid, (Uuid, i64)> = HashMap::new();
    for row in there {
        *of_owner.entry(row.owner_id).or_default() += row.entries;
        of_vehicle.insert(row.id, (row.owner_id, row.entries));
    }
    for add in adding {
        let known = of_vehicle.get(&add.vehicle_id).copied();
        // Neither there nor new: gone in the meantime, which the caller finds out itself.
        let Some((owner, stored)) = known.or(add.new_of.map(|owner| (owner, 0))) else {
            continue;
        };
        let total = of_owner.entry(owner).or_default();
        *total += size(add.entries);
        if stored + size(add.entries) > ENTRIES_MAX || *total > ENTRIES_OF_OWNER_MAX {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Whether the vehicle can be shared with one more person. The caller holds its lock.
pub async fn member_fits(
    executor: impl PgExecutor<'_>,
    vehicle_id: Uuid,
) -> Result<bool, sqlx::Error> {
    let there = sqlx::query_scalar!(
        r#"SELECT count(*) AS "count!" FROM vehicle_members WHERE vehicle_id = $1"#,
        vehicle_id,
    )
    .fetch_one(executor)
    .await?;
    Ok(there < MEMBERS_MAX)
}

fn size(count: usize) -> i64 {
    i64::try_from(count).unwrap_or(i64::MAX / 2)
}
