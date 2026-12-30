//! `login_failures` (one row per failed attempt, kept one day) and
//! `login_known_networks` (networks with a successful login, kept 90 days).

use ipnet::IpNet;
use sqlx::{PgConnection, PgExecutor};
use uuid::Uuid;

use crate::{
    auth::throttle::{Failures, lock_key, network_hash},
    db::limits::KNOWN_NETWORKS_MAX,
};

/// Serialises attempts on one key until the transaction ends, so concurrent
/// attempts are counted one after the other.
pub async fn lock(conn: &mut PgConnection, key: &[u8]) -> Result<(), sqlx::Error> {
    sqlx::query!("SELECT pg_advisory_xact_lock($1)", lock_key(key))
        .execute(conn)
        .await?;
    Ok(())
}

/// The counts the pause rules need, and the database's clock. `user_id`: the
/// account the key belongs to, if it exists (for the known networks).
pub async fn counts(
    conn: &mut PgConnection,
    key: &[u8],
    network: IpNet,
    user_id: Option<Uuid>,
) -> Result<(Failures, time::OffsetDateTime), sqlx::Error> {
    let row = sqlx::query!(
        r#"SELECT
             count(*) FILTER (WHERE client_network = $2) AS "from_network!",
             max(at) FILTER (WHERE client_network = $2) AS last_from_network,
             count(*) FILTER (WHERE at > now() - interval '1 hour') AS "last_hour!",
             max(at) FILTER (WHERE at > now() - interval '1 hour') AS last_in_hour,
             EXISTS (SELECT 1 FROM login_known_networks
                     WHERE user_id = $3 AND network_hash = $4
                       AND last_success_at > now() - interval '90 days') AS "known_network!",
             now() AS "now!"
           FROM login_failures
           WHERE username_hash = $1"#,
        key,
        network,
        user_id,
        network_hash(network),
    )
    .fetch_one(conn)
    .await?;
    Ok((
        Failures {
            from_network: row.from_network,
            last_from_network: row.last_from_network,
            last_hour: row.last_hour,
            last_in_hour: row.last_in_hour,
            known_network: row.known_network,
        },
        row.now,
    ))
}

/// Whether anybody whose account is enabled signed in from this network in the last 90 days.
pub async fn is_known_network(
    executor: impl PgExecutor<'_>,
    network: IpNet,
) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar!(
        r#"SELECT EXISTS (
               SELECT 1 FROM login_known_networks k JOIN users u ON u.id = k.user_id
               WHERE k.network_hash = $1 AND k.last_success_at > now() - interval '90 days'
                 AND u.disabled_at IS NULL) AS "known!""#,
        network_hash(network),
    )
    .fetch_one(executor)
    .await
}

/// Records an attempt as failed before the password is checked; removed again
/// by [`release`] on success. Also deletes records older than a day.
pub async fn reserve(
    conn: &mut PgConnection,
    key: &[u8],
    network: IpNet,
) -> Result<Uuid, sqlx::Error> {
    // Keep in step with `KEEP_FAILURES`.
    sqlx::query!("DELETE FROM login_failures WHERE at < now() - interval '1 day'")
        .execute(&mut *conn)
        .await?;
    sqlx::query_scalar!(
        "INSERT INTO login_failures (username_hash, client_network) VALUES ($1, $2) RETURNING id",
        key,
        network,
    )
    .fetch_one(conn)
    .await
}

/// The attempt never got to the password check (for example `busy`).
pub async fn cancel(conn: &mut PgConnection, reservation: Uuid) -> Result<(), sqlx::Error> {
    sqlx::query!("DELETE FROM login_failures WHERE id = $1", reservation)
        .execute(conn)
        .await?;
    Ok(())
}

/// After a success: the reservation and the failures from that network no
/// longer count ("in a row"). Failures from elsewhere stay (they still count
/// for the hour).
pub async fn release(
    conn: &mut PgConnection,
    key: &[u8],
    network: IpNet,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "DELETE FROM login_failures WHERE username_hash = $1 AND client_network = $2",
        key,
        network,
    )
    .execute(conn)
    .await?;
    Ok(())
}

/// Remembers a network the user logged in from; forgets ones unused for 90 days, and all but the
/// [`KNOWN_NETWORKS_MAX`] used last.
pub async fn remember_network(
    conn: &mut PgConnection,
    user_id: Uuid,
    network: IpNet,
) -> Result<(), sqlx::Error> {
    // Keep in step with `KEEP_KNOWN_NETWORKS`.
    sqlx::query!(
        "DELETE FROM login_known_networks WHERE last_success_at < now() - interval '90 days'"
    )
    .execute(&mut *conn)
    .await?;
    sqlx::query!(
        "INSERT INTO login_known_networks (user_id, network_hash) VALUES ($1, $2)
         ON CONFLICT (user_id, network_hash) DO UPDATE SET last_success_at = now()",
        user_id,
        network_hash(network),
    )
    .execute(&mut *conn)
    .await?;
    sqlx::query!(
        "DELETE FROM login_known_networks WHERE user_id = $1 AND network_hash IN (
             SELECT network_hash FROM login_known_networks WHERE user_id = $1
             ORDER BY last_success_at DESC, network_hash OFFSET $2)",
        user_id,
        KNOWN_NETWORKS_MAX,
    )
    .execute(conn)
    .await?;
    Ok(())
}

/// Removes every failure recorded under these keys, from all networks (a
/// password reset by an operator lifts the pauses).
pub async fn forget(executor: impl PgExecutor<'_>, keys: &[Vec<u8>]) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "DELETE FROM login_failures WHERE username_hash = ANY($1)",
        keys
    )
    .execute(executor)
    .await?;
    Ok(())
}
