//! The schema as the migrations create it.

use sqlx::PgPool;

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn migrations_create_exactly_these_tables(pool: PgPool) {
    let tables: Vec<String> = sqlx::query_scalar(
        "SELECT table_name::text FROM information_schema.tables
         WHERE table_schema = 'public' AND table_type = 'BASE TABLE'
           AND table_name <> '_sqlx_migrations'
         ORDER BY table_name",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        tables,
        [
            "access_keys",
            "archived_defaults",
            "audit_log",
            "auth_identities",
            "channel_outbox",
            "costs",
            "exchange_rates",
            "fuel_stops",
            "import_vehicles",
            "imports",
            "inbox_entries",
            "instance_settings",
            "invitations",
            "job_leases",
            "login_failures",
            "login_flows",
            "login_known_networks",
            "mail_code_limits",
            "notify_channels",
            "places",
            "plan_completions",
            "plan_snoozes",
            "plans",
            "push_devices",
            "push_outbox",
            "reminders_sent",
            "sessions",
            "station_data",
            "station_motorway",
            "stations",
            "totp_credentials",
            "totp_recovery_codes",
            "users",
            "vehicle_boards",
            "vehicle_members",
            "vehicle_notifications",
            "vehicle_photos",
            "vehicle_plates",
            "vehicles"
        ]
    );
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn instance_settings_is_a_single_row_with_defaults(pool: PgPool) {
    let (name, password_login, invite): (String, String, String) = sqlx::query_as(
        "SELECT instance_name, password_login, invite_new_users FROM instance_settings",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        (name.as_str(), password_login.as_str(), invite.as_str()),
        ("Gefuel", "all", "admins")
    );

    let second = sqlx::query("INSERT INTO instance_settings (id) VALUES (false)")
        .execute(&pool)
        .await;
    assert!(second.is_err(), "a second settings row must be impossible");
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn usernames_are_lower_case_ascii_and_unique(pool: PgPool) {
    sqlx::query("INSERT INTO users (username, display_name) VALUES ('admin', 'Admin')")
        .execute(&pool)
        .await
        .unwrap();
    let duplicate =
        sqlx::query("INSERT INTO users (username, display_name) VALUES ('admin', 'Other')")
            .execute(&pool)
            .await;
    assert!(duplicate.is_err());

    let long = "a".repeat(65);
    for refused in ["Admin", "", "al ice", "\u{e4}nna", "a/b", long.as_str()] {
        let insert = sqlx::query("INSERT INTO users (username, display_name) VALUES ($1, 'X')")
            .bind(refused)
            .execute(&pool)
            .await;
        assert!(insert.is_err(), "{refused:?} must be refused");
    }
    for accepted in ["anna.m", "b_2", "c-3", &"z".repeat(64)] {
        sqlx::query("INSERT INTO users (username, display_name) VALUES ($1, 'X')")
            .bind(accepted)
            .execute(&pool)
            .await
            .unwrap();
    }
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn each_test_gets_its_own_database(pool: PgPool) {
    // Another test inserts a user too; if databases were shared, one of them would fail.
    sqlx::query("INSERT INTO users (username, display_name) VALUES ('isolated', 'Isolated')")
        .execute(&pool)
        .await
        .unwrap();
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM users")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(count, 1);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn deleting_a_user_ends_their_sessions_but_keeps_the_audit_log(pool: PgPool) {
    let user: uuid::Uuid = sqlx::query_scalar(
        "INSERT INTO users (username, display_name) VALUES ('u', 'U') RETURNING id",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO sessions (token_hash, user_id, state, auth_method, authenticated_at,
                               last_seen_at, idle_expires_at, absolute_expires_at)
         VALUES (decode(repeat('ab', 32), 'hex'), $1, 'active', 'password',
                 now(), now(), now() + interval '30 days', now() + interval '180 days')",
    )
    .bind(user)
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query("INSERT INTO audit_log (actor_user_id, action) VALUES ($1, 'login')")
        .bind(user)
        .execute(&pool)
        .await
        .unwrap();

    sqlx::query("DELETE FROM users WHERE id = $1")
        .bind(user)
        .execute(&pool)
        .await
        .unwrap();

    let sessions: i64 = sqlx::query_scalar("SELECT count(*) FROM sessions")
        .fetch_one(&pool)
        .await
        .unwrap();
    let audit: (i64, i64) = sqlx::query_as("SELECT count(*), count(actor_user_id) FROM audit_log")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(sessions, 0);
    assert_eq!(audit, (1, 0), "one entry kept, its actor cleared");
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn activity_does_not_count_as_a_change_of_the_account(pool: PgPool) {
    let id: uuid::Uuid = sqlx::query_scalar(
        "INSERT INTO users (username, display_name, updated_at)
         VALUES ('sam', 'Sam', now() - interval '1 day') RETURNING id",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let old = |pool: PgPool| async move {
        sqlx::query_scalar::<_, bool>(
            "SELECT updated_at < now() - interval '1 hour' FROM users WHERE username = 'sam'",
        )
        .fetch_one(&pool)
        .await
        .unwrap()
    };
    sqlx::query("UPDATE users SET last_active_at = now() WHERE id = $1")
        .bind(id)
        .execute(&pool)
        .await
        .unwrap();
    assert!(old(pool.clone()).await, "activity left updated_at alone");
    sqlx::query("UPDATE users SET display_name = 'Sam K.' WHERE id = $1")
        .bind(id)
        .execute(&pool)
        .await
        .unwrap();
    assert!(!old(pool.clone()).await, "a real change sets updated_at");
}

/// The newest migration of release 0.1.3. Everything after it says "vehicle".
const RELEASE_0_1_3: i64 = 20_261_224_000_000;

/// A database as release 0.1.3 leaves it: its migrations, two users, an
/// invitation in every state it knows, a sign-up on its way through the
/// identity provider, a session and audit entries.
async fn database_of_0_1_3(pool: &PgPool) {
    let released: Vec<_> = gefuel::db::MIGRATOR
        .iter()
        .filter(|migration| migration.version <= RELEASE_0_1_3)
        .cloned()
        .collect();
    assert_eq!(released.len(), 7, "the migrations of 0.1.3");
    sqlx::migrate::Migrator::with_migrations(released)
        .run(pool)
        .await
        .unwrap();
    sqlx::raw_sql(
        "UPDATE instance_settings SET setup_completed_at = now(), default_currency = 'CHF';
         INSERT INTO users (id, username, display_name, password_hash, is_admin, default_currency, updated_at)
         VALUES ('00000000-0000-7000-8000-000000000001', 'admin', 'Admin', 'hash', true, 'CHF',
                 '2026-12-01T00:00Z');
         INSERT INTO users (id, username, display_name, password_hash)
         VALUES ('00000000-0000-7000-8000-000000000002', 'mia', 'Mia', 'hash');

         INSERT INTO invitations (token_hash, note, created_by, expires_at)
         VALUES (sha256('open'), 'open', '00000000-0000-7000-8000-000000000001', now() + interval '7 days');
         INSERT INTO invitations (token_hash, note, created_by, expires_at, accepted_at, accepted_by)
         VALUES (sha256('used'), 'used', '00000000-0000-7000-8000-000000000001', now() + interval '1 day',
                 now(), '00000000-0000-7000-8000-000000000002');
         INSERT INTO invitations (token_hash, note, created_by, expires_at, revoked_at)
         VALUES (sha256('revoked'), 'revoked', '00000000-0000-7000-8000-000000000001', now(), now());

         INSERT INTO login_flows (state_hash, browser_hash, nonce, pkce_verifier, return_to, purpose,
                                  expires_at, invitation_id, signup_username)
         SELECT sha256('state'), sha256('browser'), repeat('n', 16), repeat('v', 43), '/invite', 'signup',
                now() + interval '5 minutes', id, 'newcomer'
         FROM invitations WHERE note = 'open';

         INSERT INTO sessions (token_hash, user_id, state, auth_method, authenticated_at, last_seen_at,
                               idle_expires_at, absolute_expires_at)
         VALUES (sha256('session'), '00000000-0000-7000-8000-000000000002', 'active', 'password', now(),
                 now(), now() + interval '30 days', now() + interval '180 days');

         INSERT INTO audit_log (actor_user_id, action, target_type, target_id, detail)
         VALUES ('00000000-0000-7000-8000-000000000001', 'login', NULL, NULL, '{}'),
                ('00000000-0000-7000-8000-000000000001', 'invitation_created', 'invitation', uuidv7(),
                 '{}');",
    )
    .execute(pool)
    .await
    .unwrap();
}

/// Every row of a table as text, only the columns 0.1.3 knows.
async fn rows(pool: &PgPool, table: &str) -> Vec<String> {
    sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT (to_jsonb(t) - 'default_vehicle_id' - 'vehicle_id' - 'news_seen'
           - 'install_hint_closed_at' - 'form_fields' - 'board' - 'history_columns' - 'costs_hidden' - 'time_zone' - 'lead_days'
           - 'lead_km' - 'notify_detail')::text FROM {table} t ORDER BY id"
    )))
    .fetch_all(pool)
    .await
    .unwrap()
}

/// An install that ran 0.1.3 updates: everything in it stays as it was, and
/// the new columns work.
#[sqlx::test(migrations = false)]
async fn a_database_of_release_0_1_3_updates(pool: PgPool) {
    database_of_0_1_3(&pool).await;
    let tables = [
        "users",
        "invitations",
        "login_flows",
        "sessions",
        "audit_log",
    ];
    let mut before = Vec::new();
    for table in tables {
        before.push(rows(&pool, table).await);
    }
    gefuel::db::migrate(&pool).await.unwrap();
    for (table, before) in tables.into_iter().zip(before) {
        assert_eq!(rows(&pool, table).await, before, "{table}");
    }

    // Only the leftovers are still named after cars.
    let leftovers: Vec<String> = sqlx::query_scalar(
        "SELECT name FROM (
             SELECT relname::text FROM pg_class WHERE relnamespace = 'public'::regnamespace
             UNION ALL
             SELECT c.relname::text || '.' || a.attname::text
             FROM pg_attribute a JOIN pg_class c ON c.oid = a.attrelid
             WHERE c.relnamespace = 'public'::regnamespace AND NOT a.attisdropped
             UNION ALL
             SELECT conname::text FROM pg_constraint WHERE connamespace = 'public'::regnamespace
             UNION ALL
             SELECT tgname::text FROM pg_trigger
             UNION ALL
             SELECT proname::text || ' ' || prosrc FROM pg_proc
             WHERE pronamespace = 'public'::regnamespace
         ) AS names (name)
         WHERE name ~* '(^|[^a-z])cars?([^a-z]|$)' ORDER BY name",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(leftovers, ["invitations.car_id", "users.default_car_id"]);

    // A vehicle becomes the default, which is a change of the account.
    let vehicle: uuid::Uuid = sqlx::query_scalar(
        "INSERT INTO vehicles (owner_id, name, fuel_type, currency)
         SELECT id, 'First', 'petrol', 'CHF' FROM users WHERE username = 'admin' RETURNING id",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let admin: (Option<uuid::Uuid>, bool) = sqlx::query_as(
        "SELECT default_vehicle_id, updated_at > '2026-12-01T00:00Z' FROM users WHERE username = 'admin'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(admin, (Some(vehicle), true));

    // An invitation to a vehicle names it and a role; no other kind does.
    let invite = |kind: &'static str, vehicle: Option<uuid::Uuid>, role: Option<&'static str>| {
        let pool = pool.clone();
        async move {
            sqlx::query(
                "INSERT INTO invitations (token_hash, kind, vehicle_id, role, created_by, expires_at)
                 SELECT sha256(uuidv7()::text::bytea), $1, $2, $3, id, now() + interval '7 days'
                 FROM users WHERE username = 'admin'",
            )
            .bind(kind)
            .bind(vehicle)
            .bind(role)
            .execute(&pool)
            .await
            .is_ok()
        }
    };
    assert!(invite("vehicle", Some(vehicle), Some("member")).await);
    assert!(invite("instance", None, None).await);
    assert!(!invite("vehicle", None, Some("member")).await);
    assert!(!invite("vehicle", Some(vehicle), None).await);
    assert!(!invite("instance", Some(vehicle), None).await);
    assert!(!invite("instance", Some(vehicle), Some("member")).await);
    assert!(!invite("vehicle", Some(uuid::Uuid::now_v7()), Some("member")).await);
}

/// The previous release must stay startable on the new schema (architecture,
/// section 4): statements copied from the code of 0.1.3, in the order of a
/// sign-in, an invitation and its use. That the old image itself starts is a
/// check of its own.
#[sqlx::test(migrations = false)]
async fn release_0_1_3_works_on_the_new_schema(pool: PgPool) {
    database_of_0_1_3(&pool).await;
    gefuel::db::migrate(&pool).await.unwrap();
    // A vehicle and an invitation to it, made by the newer release before going back.
    sqlx::raw_sql(
        "INSERT INTO vehicles (owner_id, name, fuel_type, currency)
         SELECT id, 'First', 'petrol', 'CHF' FROM users WHERE username = 'admin';
         INSERT INTO invitations (token_hash, kind, vehicle_id, role, created_by, expires_at)
         SELECT sha256('vehicle'), 'vehicle', id, 'member', owner_id, now() + interval '7 days'
         FROM vehicles;",
    )
    .execute(&pool)
    .await
    .unwrap();

    // Sign-in, then GET /me.
    let (admin, _, _, is_admin, disabled): (uuid::Uuid, String, Option<String>, bool, bool) =
        sqlx::query_as(
            r#"SELECT id, username, password_hash, is_admin, disabled_at IS NOT NULL AS "disabled!"
               FROM users WHERE username = $1"#,
        )
        .bind("admin")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert!(is_admin && !disabled);
    sqlx::query(
        "INSERT INTO sessions (token_hash, user_id, state, auth_method, authenticated_at,
                               last_seen_at, idle_expires_at, absolute_expires_at, user_agent)
         VALUES ($1, $2, $3, $4, now(), now(),
                 now() + make_interval(days => $5), now() + make_interval(days => $6), $7)",
    )
    .bind(vec![1_u8; 32])
    .bind(admin)
    .bind("active")
    .bind("password")
    .bind(30)
    .bind(180)
    .bind("old release")
    .execute(&pool)
    .await
    .unwrap();
    let session: (uuid::Uuid, String, bool, bool) = sqlx::query_as(
        "SELECT s.user_id, u.username, u.is_admin, u.must_change_password
           FROM sessions s JOIN users u ON u.id = s.user_id
           WHERE s.token_hash = $1
             AND s.idle_expires_at > now()
             AND s.absolute_expires_at > now()
             AND (s.state = 'active' OR s.created_at > now() - interval '5 minutes')
             AND u.disabled_at IS NULL",
    )
    .bind(vec![1_u8; 32])
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(session, (admin, "admin".to_owned(), true, false));
    let profile: (String, bool, bool) = sqlx::query_as(
        r#"SELECT u.display_name,
                  (u.is_admin AND s.setup_completed_at IS NULL) AS "setup_pending!",
                  (u.is_admin OR s.invite_new_users = 'everyone') AS "can_invite!"
           FROM users u CROSS JOIN instance_settings s WHERE u.id = $1"#,
    )
    .bind(admin)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(profile, ("Admin".to_owned(), false, true));

    // Create and list: the invitation to a vehicle is not one of its kinds.
    let token = vec![2_u8; 32];
    sqlx::query(
        "INSERT INTO invitations (token_hash, kind, note, created_by, expires_at)
         VALUES ($1, 'instance', $2, $3, now() + make_interval(days => $4))",
    )
    .bind(&token)
    .bind("from the old release")
    .bind(admin)
    .bind(7)
    .execute(&pool)
    .await
    .unwrap();
    let list = "SELECT i.note
           FROM invitations i
           JOIN users u ON u.id = i.created_by
           CROSS JOIN instance_settings s
           WHERE i.kind = 'instance'
             AND i.accepted_at IS NULL AND i.revoked_at IS NULL AND i.expires_at > now()
             AND u.disabled_at IS NULL
             AND (u.is_admin OR s.invite_new_users = 'everyone')
             AND ($1::uuid IS NULL OR i.created_by = $1)
           ORDER BY i.id DESC";
    let listed: Vec<Option<String>> = sqlx::query_scalar(list)
        .bind(None::<uuid::Uuid>)
        .fetch_all(&pool)
        .await
        .unwrap();
    assert_eq!(
        listed,
        [
            Some("from the old release".to_owned()),
            Some("open".to_owned())
        ]
    );

    // Redeem it.
    let mut tx = pool.begin().await.unwrap();
    let invitation: uuid::Uuid = sqlx::query_scalar(
        "SELECT i.id
           FROM invitations i
           JOIN users u ON u.id = i.created_by
           CROSS JOIN instance_settings s
           WHERE i.token_hash = $1 AND i.kind = 'instance'
             AND i.accepted_at IS NULL AND i.revoked_at IS NULL AND i.expires_at > now()
             AND u.disabled_at IS NULL
             AND (u.is_admin OR s.invite_new_users = 'everyone')
           FOR UPDATE OF i FOR SHARE OF u, s",
    )
    .bind(&token)
    .fetch_one(&mut *tx)
    .await
    .unwrap();
    let created: uuid::Uuid = sqlx::query_scalar(
        "INSERT INTO users (username, display_name, password_hash, password_changed_at)
         VALUES ($1, $2, $3, CASE WHEN $3::text IS NOT NULL THEN now() END)
         ON CONFLICT (username) DO NOTHING
         RETURNING id",
    )
    .bind("newcomer")
    .bind("Newcomer")
    .bind(Some("hash"))
    .fetch_one(&mut *tx)
    .await
    .unwrap();
    sqlx::query("UPDATE invitations SET accepted_at = now(), accepted_by = $2 WHERE id = $1")
        .bind(invitation)
        .bind(created)
        .execute(&mut *tx)
        .await
        .unwrap();
    tx.commit().await.unwrap();

    // Disabling an account revokes everything it has open, of any kind.
    let revoked = sqlx::query(
        "UPDATE invitations SET revoked_at = now()
         WHERE created_by = $1 AND accepted_at IS NULL AND revoked_at IS NULL",
    )
    .bind(admin)
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(revoked.rows_affected(), 2);
}

/// The newest migration of release 0.2.0, the last one without `vehicle_kind`.
const RELEASE_0_2_0: i64 = 20_261_226_000_000;

/// The vehicle list of release 0.2.0, reduced to what the kinds touch.
const LIST_0_2_0: &str = "SELECT c.name, c.vehicle_type, c.version
           FROM vehicle_access a
           JOIN vehicles c ON c.id = a.vehicle_id
           JOIN users o ON o.id = c.owner_id
           WHERE a.user_id = $1
           ORDER BY lower(c.name), c.id";

/// The previous release must stay startable: vehicles made by 0.2.0 keep their
/// type, and on the new schema its own statements (copied from its code) read
/// and write every vehicle, whatever kind it got meanwhile.
#[sqlx::test(migrations = false)]
async fn release_0_2_0_works_with_vehicle_kinds(pool: PgPool) {
    let released: Vec<_> = gefuel::db::MIGRATOR
        .iter()
        .filter(|migration| migration.version <= RELEASE_0_2_0)
        .cloned()
        .collect();
    assert_eq!(released.len(), 9, "the migrations of 0.2.0");
    sqlx::migrate::Migrator::with_migrations(released)
        .run(&pool)
        .await
        .unwrap();
    let owner: uuid::Uuid = sqlx::query_scalar(
        "INSERT INTO users (username, display_name) VALUES ('mia', 'Mia') RETURNING id",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let create = "WITH c AS (
               INSERT INTO vehicles (owner_id, name, vehicle_type, fuel_type, fuel_type_other,
                                     tank_capacity_l, currency, purchase_date, purchase_odometer_km)
               VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
               RETURNING *)
           SELECT c.id FROM c JOIN users o ON o.id = c.owner_id";
    let add = |name: &'static str, coarse: &'static str| {
        sqlx::query_scalar::<_, uuid::Uuid>(create)
            .bind(owner)
            .bind(name)
            .bind(coarse)
            .bind("petrol")
            .bind(None::<String>)
            .bind(None::<rust_decimal::Decimal>)
            .bind("CHF")
            .bind(None::<time::Date>)
            .bind(None::<rust_decimal::Decimal>)
            .fetch_one(&pool)
    };
    for coarse in ["car", "moped", "motorbike", "other", "van"] {
        add(coarse, coarse).await.unwrap();
    }
    let before: Vec<String> =
        sqlx::query_scalar("SELECT to_jsonb(v)::text FROM vehicles v ORDER BY id")
            .fetch_all(&pool)
            .await
            .unwrap();

    gefuel::db::migrate(&pool).await.unwrap();
    let after: Vec<String> = sqlx::query_scalar(
        "SELECT (to_jsonb(v) - '{vehicle_kind,import_id,purchase_full_tank,archived_on,archived_at,
                                 archive_reason,archive_odometer_km,sale_price}'::text[])::text
         FROM vehicles v ORDER BY id",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(after, before, "every vehicle is as it was");
    let kind = |id: uuid::Uuid| {
        sqlx::query_as::<_, (String, Option<String>)>(
            "SELECT vehicle_type, vehicle_kind FROM vehicles WHERE id = $1",
        )
        .bind(id)
        .fetch_one(&pool)
    };

    // 0.2.0 creates on the new schema; then the new release chooses finer kinds.
    let family = add("family", "car").await.unwrap();
    assert_eq!(kind(family).await.unwrap(), ("car".to_owned(), None));
    sqlx::query("UPDATE vehicles SET vehicle_kind = 'estate', version = 2 WHERE id = $1")
        .bind(family)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("UPDATE vehicles SET vehicle_kind = 'tractor' WHERE name = 'other'")
        .execute(&pool)
        .await
        .unwrap();

    // Back on 0.2.0: it finds only types it knows.
    let listed: Vec<(String, String, i32)> = sqlx::query_as(LIST_0_2_0)
        .bind(owner)
        .fetch_all(&pool)
        .await
        .unwrap();
    let types: Vec<&str> = listed.iter().map(|vehicle| vehicle.1.as_str()).collect();
    assert_eq!(types, ["car", "car", "moped", "motorbike", "other", "van"]);

    let edit = |name: &'static str, coarse: &'static str| {
        sqlx::query(
            "UPDATE vehicles SET name = $3, vehicle_type = $4, fuel_type = $5, fuel_type_other = $6,
                             tank_capacity_l = $7, currency = $8, purchase_date = $9,
                             purchase_odometer_km = $10, version = version + 1
         WHERE id = $1 AND owner_id = $2 AND deleted_at IS NULL",
        )
        .bind(family)
        .bind(owner)
        .bind(name)
        .bind(coarse)
        .bind("diesel")
        .bind(None::<String>)
        .bind(None::<rust_decimal::Decimal>)
        .bind("CHF")
        .bind(None::<time::Date>)
        .bind(None::<rust_decimal::Decimal>)
        .execute(&pool)
    };
    // It edits another field and writes the type it was shown: the kind stays.
    assert_eq!(edit("renamed", "car").await.unwrap().rows_affected(), 1);
    assert_eq!(
        kind(family).await.unwrap(),
        ("car".to_owned(), Some("estate".to_owned()))
    );
    // It chooses another type: the old kind does not come back later.
    assert_eq!(edit("renamed", "moped").await.unwrap().rows_affected(), 1);
    assert_eq!(kind(family).await.unwrap(), ("moped".to_owned(), None));
    assert_eq!(edit("renamed", "car").await.unwrap().rows_affected(), 1);
    assert_eq!(kind(family).await.unwrap(), ("car".to_owned(), None));
    // The new release changes type and kind together, also to another pair.
    for (coarse, finer) in [("van", "camper"), ("other", "truck"), ("car", "suv")] {
        sqlx::query("UPDATE vehicles SET vehicle_type = $2, vehicle_kind = $3 WHERE id = $1")
            .bind(family)
            .bind(coarse)
            .bind(finer)
            .execute(&pool)
            .await
            .unwrap();
        assert_eq!(
            kind(family).await.unwrap(),
            (coarse.to_owned(), Some(finer.to_owned()))
        );
    }
}

/// The newest migration of release 0.8.0, the last one without imports.
const RELEASE_0_8_0: i64 = 20_270_105_000_000;

/// The previous release must stay startable: vehicles and stops of 0.8.0 stay as they are, and its
/// own statements (copied from its code) log, change and purge on the new schema, also what an
/// import has stored meanwhile.
#[sqlx::test(migrations = false)]
async fn release_0_8_0_works_with_imports(pool: PgPool) {
    let released: Vec<_> = gefuel::db::MIGRATOR
        .iter()
        .filter(|migration| migration.version <= RELEASE_0_8_0)
        .cloned()
        .collect();
    sqlx::migrate::Migrator::with_migrations(released)
        .run(&pool)
        .await
        .unwrap();
    let user = |name: &'static str| {
        sqlx::query_scalar::<_, uuid::Uuid>(
            "INSERT INTO users (username, display_name) VALUES ($1, $1) RETURNING id",
        )
        .bind(name)
        .fetch_one(&pool)
    };
    let (owner, member) = (user("owner").await.unwrap(), user("member").await.unwrap());
    let vehicle = || {
        sqlx::query_scalar::<_, uuid::Uuid>(
            "INSERT INTO vehicles (owner_id, name, vehicle_type, vehicle_kind, fuel_type,
                                   fuel_type_other, tank_capacity_l, currency, purchase_date,
                                   purchase_odometer_km)
             VALUES ($1, 'Vehicle', 'car', NULL, 'petrol', NULL, NULL, 'CHF', NULL, 9000)
             RETURNING id",
        )
        .bind(owner)
        .fetch_one(&pool)
    };
    let stop = |vehicle: uuid::Uuid| {
        sqlx::query_scalar::<_, uuid::Uuid>(
            "INSERT INTO fuel_stops (vehicle_id, created_by, updated_by, occurred_at, local_date,
                 utc_offset_minutes, volume_l, price_entry, pump_total, pump_price_per_l, paid_total,
                 currency, fx_rate, fx_source, paid_total_vehicle)
             VALUES ($1, $2, $2, '2026-03-08T08:00Z', '2026-03-08', 0, 40, 'total', 80, 2, 80, 'CHF',
                 1, 'same', 80) RETURNING id",
        )
        .bind(vehicle)
        .bind(member)
        .fetch_one(&pool)
    };
    let kept = vehicle().await.unwrap();
    stop(kept).await.unwrap();
    let everything = "SELECT (to_jsonb(v) - '{import_id,purchase_full_tank,archived_on,archived_at,
                                                archive_reason,archive_odometer_km,sale_price}'::text[])::text
                          || (to_jsonb(s) - 'import_id')::text
                      FROM vehicles v JOIN fuel_stops s ON s.vehicle_id = v.id ORDER BY s.id";
    let rows = || sqlx::query_scalar::<_, String>(everything).fetch_all(&pool);
    let before = rows().await.unwrap();
    gefuel::db::migrate(&pool).await.unwrap();
    assert_eq!(rows().await.unwrap(), before, "everything is as it was");
    let full: bool = sqlx::query_scalar("SELECT purchase_full_tank FROM vehicles")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert!(!full);

    // The new release imports: the member into the kept vehicle and one that is purged later.
    let gone = vehicle().await.unwrap();
    let import = uuid::Uuid::now_v7();
    sqlx::query("INSERT INTO imports (id, user_id, file_kind) VALUES ($1, $2, 'csv')")
        .bind(import)
        .bind(member)
        .execute(&pool)
        .await
        .unwrap();
    for (position, vehicle) in [(0_i16, kept), (1, gone)] {
        let id = stop(vehicle).await.unwrap();
        sqlx::query("UPDATE fuel_stops SET import_id = $1 WHERE id = $2")
            .bind(import)
            .bind(id)
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO import_vehicles (import_id, vehicle_id, position, fuel_stops)
             VALUES ($1, $2, $3, 1)",
        )
        .bind(import)
        .bind(vehicle)
        .bind(position)
        .execute(&pool)
        .await
        .unwrap();
    }
    sqlx::query("UPDATE vehicles SET import_id = $1, purchase_full_tank = true WHERE id = $2")
        .bind(import)
        .bind(gone)
        .execute(&pool)
        .await
        .unwrap();

    // Back on 0.8.0: it logs a stop, purges the vehicle and a stop, and removes the account.
    stop(kept).await.unwrap();
    for (sql, count) in [
        (
            "UPDATE vehicles SET deleted_at = now() - interval '31 days' WHERE id = $1",
            1,
        ),
        (
            "DELETE FROM vehicles WHERE id = $1 AND deleted_at < now() - interval '30 days'",
            1,
        ),
    ] {
        let done = sqlx::query(sql).bind(gone).execute(&pool).await.unwrap();
        assert_eq!(done.rows_affected(), count, "{sql}");
    }
    let done = sqlx::query("DELETE FROM users WHERE id = $1")
        .bind(member)
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(done.rows_affected(), 1);
    let left: (i64, i64, i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM fuel_stops), (SELECT count(*) FROM import_vehicles),
                (SELECT count(*) FROM imports WHERE user_id IS NULL),
                (SELECT count(*) FROM fuel_stops WHERE import_id IS NOT NULL)",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(left, (3, 1, 1, 1));
}

/// The newest migration of release 0.9.0, the last one without costs.
const RELEASE_0_9_0: i64 = 20_270_106_000_000;

/// The previous release must stay startable: what it stored is as it was, and its own statements
/// (copied from its code) keep a vehicle's costs right although it does not know them.
#[sqlx::test(migrations = false)]
async fn release_0_9_0_works_with_costs(pool: PgPool) {
    let released: Vec<_> = gefuel::db::MIGRATOR
        .iter()
        .filter(|migration| migration.version <= RELEASE_0_9_0)
        .cloned()
        .collect();
    sqlx::migrate::Migrator::with_migrations(released)
        .run(&pool)
        .await
        .unwrap();
    let owner: uuid::Uuid = sqlx::query_scalar(
        "INSERT INTO users (username, display_name) VALUES ('owner', 'owner') RETURNING id",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let vehicle = || {
        sqlx::query_scalar::<_, uuid::Uuid>(
            "INSERT INTO vehicles (owner_id, name, fuel_type, currency)
             VALUES ($1, 'Vehicle', 'petrol', 'CHF') RETURNING id",
        )
        .bind(owner)
        .fetch_one(&pool)
    };
    let (with_costs, without, purged) = (
        vehicle().await.unwrap(),
        vehicle().await.unwrap(),
        vehicle().await.unwrap(),
    );
    let rows = || {
        sqlx::query_scalar::<_, String>(
            "SELECT (to_jsonb(v) - '{archived_on,archived_at,archive_reason,archive_odometer_km,
                                     sale_price}'::text[])::text FROM vehicles v
             UNION ALL SELECT (to_jsonb(u) - 'board' - 'history_columns' - 'costs_hidden' - 'time_zone' - 'lead_days' - 'lead_km'
                                - 'notify_detail')::text FROM users u
             UNION ALL SELECT (to_jsonb(i) - 'costs_enabled' - 'station_finder' - 'push_enabled'
                                - 'mail_reminders' - 'telegram_reminders' - 'discord_reminders' - 'photos_enabled' - 'access_keys_enabled')::text
                       FROM instance_settings i",
        )
        .fetch_all(&pool)
    };
    let before = rows().await.unwrap();
    gefuel::db::migrate(&pool).await.unwrap();
    assert_eq!(rows().await.unwrap(), before, "everything is as it was");

    // The new release logs costs, one of them deleted since.
    for (vehicle, deleted) in [(with_costs, true), (purged, false)] {
        sqlx::query(
            "INSERT INTO costs (vehicle_id, created_by, occurred_at, local_date, utc_offset_minutes,
                 category, amount, currency, fx_rate, fx_source, amount_vehicle, deleted_at)
             VALUES ($1, $2, '2026-03-08T08:00Z', '2026-03-08', 0, 'service', 80, 'CHF', 1, 'same', 80,
                 CASE WHEN $3 THEN now() END)",
        )
        .bind(vehicle)
        .bind(owner)
        .bind(deleted)
        .execute(&pool)
        .await
        .unwrap();
    }

    // Back on 0.9.0, which asks for fuel stops only before it changes the currency.
    let edit = |vehicle: uuid::Uuid, name: &'static str, currency: &'static str| {
        sqlx::query(
            "UPDATE vehicles SET name = $2, currency = $3, version = version + 1
             WHERE id = $1 AND deleted_at IS NULL",
        )
        .bind(vehicle)
        .bind(name)
        .bind(currency)
        .execute(&pool)
    };
    let refused = edit(with_costs, "Renamed", "EUR").await.unwrap_err();
    let refused = refused.into_database_error().unwrap();
    assert_eq!(refused.code().as_deref(), Some("23514"), "{refused}");
    edit(with_costs, "Renamed", "CHF").await.unwrap();
    edit(without, "Renamed", "EUR").await.unwrap();
    let vehicles: Vec<(String, String)> =
        sqlx::query_as("SELECT name, currency::text FROM vehicles ORDER BY id")
            .fetch_all(&pool)
            .await
            .unwrap();
    let text = |name: &str, currency: &str| (name.to_owned(), currency.to_owned());
    let expected = [
        text("Renamed", "CHF"),
        text("Renamed", "EUR"),
        text("Vehicle", "CHF"),
    ];
    assert_eq!(vehicles, expected);

    // It writes the settings and the account, and purges a vehicle.
    for sql in [
        "UPDATE instance_settings SET instance_name = 'Other', fuel_price_links = false",
        "UPDATE users SET color_mode = 'dark'",
        "UPDATE vehicles SET deleted_at = now() - interval '31 days' WHERE name = 'Vehicle'",
        "DELETE FROM vehicles WHERE deleted_at < now() - interval '30 days'",
    ] {
        let done = sqlx::query(sql).execute(&pool).await.unwrap();
        assert_eq!(done.rows_affected(), 1, "{sql}");
    }
    let left: Vec<uuid::Uuid> = sqlx::query_scalar("SELECT vehicle_id FROM costs")
        .fetch_all(&pool)
        .await
        .unwrap();
    assert_eq!(left, [with_costs]);
}

/// Release 0.11.0 knows no plans: it deletes a cost that completed one, and its purge takes a vehicle with
/// plans, reminders and entries of the inbox.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn release_0_11_0_works_with_plans(pool: PgPool) {
    for sql in [
        "INSERT INTO users (username, display_name) VALUES ('owner', 'owner')",
        "INSERT INTO vehicles (owner_id, name, fuel_type, currency)
         SELECT id, 'Vehicle', 'petrol', 'CHF' FROM users",
        "INSERT INTO costs (vehicle_id, occurred_at, local_date, utc_offset_minutes, category)
         SELECT id, '2026-03-08T08:00Z', '2026-03-08', 0, 'service' FROM vehicles",
        "INSERT INTO plans (vehicle_id, kind, category, due_date, due_day, repeat_from)
         SELECT id, 'task', 'service', '2027-03-08', 8, 'done' FROM vehicles",
        "INSERT INTO plan_completions (cost_id, plan_id, automatic, ended)
         SELECT c.id, p.id, false, false FROM costs c, plans p",
        "INSERT INTO plan_snoozes (plan_id, user_id, until)
         SELECT p.id, u.id, '2027-04-01' FROM plans p, users u",
        "INSERT INTO reminders_sent (user_id, plan_id, subject, due_date, stage, sent_at)
         SELECT u.id, p.id, 'due', p.due_date, 1, now() FROM plans p, users u",
        "INSERT INTO inbox_entries (user_id, kind, vehicle_id, plan_id, subject, due_date, stage,
             created_at, updated_at)
         SELECT u.id, 'plan_due', p.vehicle_id, p.id, 'due', p.due_date, 1, now(), now()
         FROM plans p, users u",
        // Its own statements.
        "UPDATE costs SET deleted_at = now(), version = version + 1 WHERE deleted_at IS NULL",
        "UPDATE vehicles SET deleted_at = now() - interval '31 days'",
        "DELETE FROM vehicles WHERE deleted_at < now() - interval '30 days'",
    ] {
        let done = sqlx::query(sql).execute(&pool).await.unwrap();
        assert_eq!(done.rows_affected(), 1, "{sql}");
    }
    let left: i64 = sqlx::query_scalar(
        "SELECT (SELECT count(*) FROM plans) + (SELECT count(*) FROM plan_completions)
              + (SELECT count(*) FROM plan_snoozes) + (SELECT count(*) FROM reminders_sent)
              + (SELECT count(*) FROM inbox_entries)",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(left, 0);
}

/// Release 0.12.0 started again on the schema of 0.13.0: signing out (which ends the device, too), a change of
/// an entry, its clean-up and the purge work with devices, waiting messages and an entry of a kind it does
/// not know.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn release_0_12_0_works_with_push_messages(pool: PgPool) {
    for sql in [
        "INSERT INTO users (username, display_name) VALUES ('owner', 'owner')",
        "INSERT INTO sessions (token_hash, user_id, state, auth_method, authenticated_at, last_seen_at,
                               idle_expires_at, absolute_expires_at)
         SELECT sha256('session'), id, 'active', 'password', now(), now(), now() + interval '1 day',
                now() + interval '1 day' FROM users",
        "INSERT INTO vehicles (owner_id, name, fuel_type, currency)
         SELECT id, 'Vehicle', 'petrol', 'CHF' FROM users",
        "INSERT INTO plans (vehicle_id, kind, category, due_date, due_day, repeat_from)
         SELECT id, 'task', 'service', '2027-03-08', 8, 'done' FROM vehicles",
        "INSERT INTO inbox_entries (user_id, kind, vehicle_id, plan_id, subject, due_date, stage,
             created_at, updated_at)
         SELECT u.id, 'plan_due', p.vehicle_id, p.id, 'due', p.due_date, 1, now(), now()
         FROM plans p, users u",
        "INSERT INTO push_devices (user_id, session_id, endpoint_hash, sealed, language)
         SELECT user_id, id, sha256('address'), 'sealed', 'de' FROM sessions",
        "INSERT INTO push_outbox (device_id, entry_id, created_at)
         SELECT d.id, e.id, now() FROM push_devices d, inbox_entries e",
        "INSERT INTO inbox_entries (user_id, kind, device_name, created_at, updated_at)
         SELECT id, 'channel_stopped', 'Browser', now(), now() FROM users",
        // Its own statements.
        "DELETE FROM sessions",
        "UPDATE inbox_entries SET stage = 2, version = version + 1 WHERE kind = 'plan_due'",
        "DELETE FROM inbox_entries WHERE vehicle_id IS NULL AND kind <> 'access_removed'",
        "UPDATE vehicles SET deleted_at = now() - interval '31 days'",
        "DELETE FROM vehicles WHERE deleted_at < now() - interval '30 days'",
    ] {
        let done = sqlx::query(sql).execute(&pool).await.unwrap();
        assert_eq!(done.rows_affected(), 1, "{sql}");
    }
    let left: i64 = sqlx::query_scalar(
        "SELECT (SELECT count(*) FROM push_devices) + (SELECT count(*) FROM push_outbox)
              + (SELECT count(*) FROM inbox_entries)",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(left, 0);
}

/// Release 0.13.2 started again on the schema of 0.14.0, with a channel, a waiting message and entries it does
/// not know. The statements are those of the tag `v0.13.2`, word for word (without the names sqlx takes from
/// `AS "count!"`).
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
#[allow(clippy::too_many_lines)] // one statement after the other
async fn release_0_13_2_works_with_channels(pool: PgPool) {
    // `db::inbox::tell`
    const TELL: &str = "WITH marked AS (
             INSERT INTO reminders_sent AS r (user_id, plan_id, subject, due_date, due_km, stage, sent_at)
             SELECT f.user_id, f.plan_id, f.subject, f.due_date, f.due_km, f.stage, $8
             FROM unnest($1::uuid[], $2::uuid[], $3::text[], $4::date[], $5::numeric[], $6::smallint[])
                  AS f(user_id, plan_id, subject, due_date, due_km, stage)
             ON CONFLICT ON CONSTRAINT reminders_sent_key DO UPDATE
                 SET stage = EXCLUDED.stage, sent_at = EXCLUDED.sent_at
                 WHERE r.stage < EXCLUDED.stage
             RETURNING r.user_id, r.plan_id, r.subject, r.due_date, r.due_km, r.stage),
         told AS (INSERT INTO inbox_entries AS e (user_id, kind, vehicle_id, plan_id, subject, due_date, due_km,
                                         stage, created_at, updated_at)
         SELECT m.user_id, 'plan_due', $7, m.plan_id, m.subject, m.due_date, m.due_km, m.stage, $8, $8
         FROM marked m
         ON CONFLICT (user_id, plan_id, subject, due_date, due_km) WHERE plan_id IS NOT NULL DO UPDATE
             SET stage = EXCLUDED.stage, updated_at = EXCLUDED.updated_at, read_at = NULL,
                 resolved_at = NULL, version = e.version + 1
         RETURNING e.id, e.user_id),
         queued AS (
             INSERT INTO push_outbox (device_id, entry_id, created_at)
             SELECT d.id, t.id, $8 FROM told t JOIN push_devices d ON d.user_id = t.user_id
             WHERE d.paused_at IS NULL AND (SELECT push_enabled FROM instance_settings)
             -- One that is just being removed is left out, instead of failing the whole run.
             FOR KEY SHARE OF d
             ON CONFLICT (device_id, entry_id) DO UPDATE SET created_at = EXCLUDED.created_at)
         SELECT count(*) FROM told";
    // `db::inbox::tell_stopped`
    const TELL_STOPPED: &str =
        "INSERT INTO inbox_entries (user_id, kind, device_name, created_at, updated_at)
         VALUES ($1, 'channel_stopped', $2, $3, $3)";
    // `db::inbox::unread`
    const UNREAD: &str =
        "SELECT count(*) FROM inbox_readable WHERE user_id = $1 AND read_at IS NULL";
    // `db::inbox::seen`
    const SEEN: &str = "UPDATE inbox_entries SET read_at = now()
         WHERE id IN (
             SELECT e.id FROM inbox_entries e
             JOIN unnest($2::uuid[], $3::integer[]) AS s(id, version) ON e.id = s.id AND e.version = s.version
             WHERE e.user_id = $1 AND e.read_at IS NULL
             FOR UPDATE OF e SKIP LOCKED)";
    // `db::inbox::clean`
    const CLEAN: &str = "DELETE FROM inbox_entries WHERE id IN (
             SELECT id FROM (
                 SELECT id, updated_at, kind, vehicle_id,
                        row_number() OVER (PARTITION BY user_id ORDER BY updated_at DESC, id DESC) AS place
                 FROM inbox_entries) e
             WHERE e.updated_at < now() - make_interval(hours => 90 * 24) OR e.place > $1
                OR (e.vehicle_id IS NULL AND e.kind NOT IN ('access_removed', 'channel_stopped')))";
    // `db::instance::update_basics`
    const UPDATE_BASICS: &str = "UPDATE instance_settings
           SET instance_name = $1, default_language = $2, default_currency = $3,
               share_from_list = $4, share_by_link = $5, fuel_price_links = $6,
               costs_enabled = $7, station_finder = $8, map_picture = COALESCE($9, map_picture),
               push_enabled = $10
           RETURNING instance_name, default_language, default_currency,
                     password_login, invite_new_users, share_from_list, share_by_link,
                     fuel_price_links, costs_enabled, station_finder, push_enabled, map_picture,
                     setup_completed_at";
    // `db::purge::vehicles`
    const PURGE_VEHICLES: &str = "DELETE FROM vehicles WHERE id = ANY($1) AND deleted_at < $2";
    // `db::sessions::delete_all_of_user`
    const DELETE_SESSIONS: &str = "WITH devices AS (DELETE FROM push_devices WHERE user_id = $1)
         DELETE FROM sessions WHERE user_id = $1";

    // As 0.14.0 left it.
    for sql in [
        "INSERT INTO users (username, display_name) VALUES ('owner', 'owner')",
        "INSERT INTO vehicles (owner_id, name, fuel_type, currency)
         SELECT id, 'Vehicle', 'petrol', 'CHF' FROM users",
        "INSERT INTO plans (vehicle_id, kind, category, due_date, due_day, repeat_from)
         SELECT id, 'task', 'service', '2027-03-08', 8, 'done' FROM vehicles",
        "INSERT INTO push_devices (user_id, endpoint_hash, sealed, language)
         SELECT id, sha256('address'), 'sealed', 'de' FROM users",
        "INSERT INTO notify_channels (user_id, kind, sealed, language, confirmed_at)
         SELECT id, 'mail', 'sealed', 'de', now() FROM users",
        "UPDATE instance_settings SET mail_reminders = true",
        "INSERT INTO inbox_entries (user_id, kind, channel, created_at, updated_at)
         SELECT id, 'channel_stopped', 'discord', now(), now() FROM users",
        "INSERT INTO inbox_entries (user_id, kind, channel, created_at, updated_at)
         SELECT id, 'channel_added', 'mail', now(), now() FROM users",
    ] {
        let done = sqlx::query(sql).execute(&pool).await.unwrap();
        assert_eq!(done.rows_affected(), 1, "{sql}");
    }
    let id = async |sql: &'static str| {
        let found = sqlx::query_scalar::<_, uuid::Uuid>(sql).fetch_one(&pool);
        found.await.unwrap()
    };
    let count = async |sql: &'static str| {
        let found = sqlx::query_scalar::<_, i64>(sql).fetch_one(&pool);
        found.await.unwrap()
    };
    let user = id("SELECT id FROM users").await;
    let vehicle = id("SELECT id FROM vehicles").await;
    let plan = id("SELECT id FROM plans").await;
    let due = time::macros::date!(2027 - 03 - 08);
    let now = time::OffsetDateTime::now_utc();

    // An admin saves the settings; the switches it does not know stay.
    sqlx::query(UPDATE_BASICS)
        .bind("Other")
        .bind("de")
        .bind("CHF")
        .bind(false)
        .bind(true)
        .bind(true)
        .bind(true)
        .bind(false)
        .bind(None::<String>)
        .bind(true)
        .fetch_one(&pool)
        .await
        .unwrap();
    let kept =
        "SELECT count(*) FROM instance_settings WHERE mail_reminders AND instance_name = 'Other'";
    assert_eq!(count(kept).await, 1);

    // The hourly job tells two stages, for the device alone; an entry that waits for a channel can stay.
    for stage in [1_i16, 2] {
        let told: i64 = sqlx::query_scalar(TELL)
            .bind(vec![user])
            .bind(vec![plan])
            .bind(vec!["due".to_owned()])
            .bind(vec![Some(due)])
            .bind(vec![None::<rust_decimal::Decimal>])
            .bind(vec![stage])
            .bind(vehicle)
            .bind(now)
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(told, 1);
        let waits = "INSERT INTO channel_outbox (channel_id, entry_id, created_at)
                     SELECT c.id, e.id, now() FROM notify_channels c, inbox_entries e
                     WHERE e.kind = 'plan_due' ON CONFLICT DO NOTHING";
        sqlx::query(waits).execute(&pool).await.unwrap();
    }
    assert_eq!(count("SELECT count(*) FROM push_outbox").await, 1);
    assert_eq!(count("SELECT count(*) FROM channel_outbox").await, 1);
    sqlx::query(TELL_STOPPED)
        .bind(user)
        .bind("Browser")
        .bind(now)
        .execute(&pool)
        .await
        .unwrap();
    // It counts the entry it does not know, too, until its clean-up removes it, and only that one.
    let unread = async || {
        let found = sqlx::query_scalar::<_, i64>(UNREAD).bind(user);
        found.fetch_one(&pool).await.unwrap()
    };
    assert_eq!(unread().await, 4);
    let done = sqlx::query(CLEAN).bind(200_i64).execute(&pool).await;
    assert_eq!(done.unwrap().rows_affected(), 1);
    assert_eq!(unread().await, 3);
    let entry = id("SELECT id FROM inbox_entries WHERE kind = 'plan_due'").await;
    let done = sqlx::query(SEEN)
        .bind(user)
        .bind(vec![entry])
        .bind(vec![2_i32])
        .execute(&pool)
        .await;
    assert_eq!(done.unwrap().rows_affected(), 1);

    // A reset, and the purge of a vehicle with a message that waits.
    let done = sqlx::query(DELETE_SESSIONS).bind(user).execute(&pool).await;
    done.unwrap();
    assert_eq!(count("SELECT count(*) FROM push_devices").await, 0);
    sqlx::query("UPDATE vehicles SET deleted_at = now() - interval '31 days'")
        .execute(&pool)
        .await
        .unwrap();
    let done = sqlx::query(PURGE_VEHICLES)
        .bind(vec![vehicle])
        .bind(now - time::Duration::days(30))
        .execute(&pool)
        .await;
    assert_eq!(done.unwrap().rows_affected(), 1);
    assert_eq!(count("SELECT count(*) FROM channel_outbox").await, 0);
    assert_eq!(count("SELECT count(*) FROM notify_channels").await, 1);
}

/// The newest migration of release 0.14.0, the last one without the archive.
const RELEASE_0_14_0: i64 = 20_270_111_000_000;

/// An install of 0.14.0 with two people, a shared vehicle, a plan, and stops of every kind it can write; then the
/// update.
async fn updated_from_0_14_0(pool: &PgPool) {
    let released: Vec<_> = gefuel::db::MIGRATOR
        .iter()
        .filter(|migration| migration.version <= RELEASE_0_14_0)
        .cloned()
        .collect();
    sqlx::migrate::Migrator::with_migrations(released)
        .run(pool)
        .await
        .unwrap();
    for (sql, rows) in [
        ("INSERT INTO users (username, display_name) VALUES ('owner', 'owner'), ('member', 'member')", 2),
        (
            "INSERT INTO vehicles (owner_id, name, fuel_type, currency)
             SELECT id, 'Vehicle', 'petrol', 'CHF' FROM users WHERE username = 'owner'",
            1,
        ),
        (
            "INSERT INTO vehicle_members (vehicle_id, user_id, role)
             SELECT v.id, u.id, 'member' FROM vehicles v, users u WHERE u.username = 'member'",
            1,
        ),
        (
            "INSERT INTO plans (vehicle_id, kind, category, due_date, due_day, repeat_from)
             SELECT id, 'task', 'service', '2027-03-08', 8, 'done' FROM vehicles",
            1,
        ),
        // Plain; the least there can be; with a coupon; abroad with a typed amount; deleted.
        (
            "INSERT INTO fuel_stops (vehicle_id, occurred_at, local_date, utc_offset_minutes, volume_l,
                 price_entry, pump_total, pump_price_per_l, coupon_per_l, paid_entry, paid_total, currency,
                 fx_rate, fx_source, paid_total_vehicle, deleted_at)
             SELECT v.id, '2026-03-08T08:00Z', '2026-03-08', 0, r.*
             FROM vehicles v, (VALUES
                 (40, 'total', 80, 2, NULL::numeric, 'calculated', 80, 'CHF', 1, 'same', 80, NULL::timestamptz),
                 (10, 'total', 0.01, 0.001, NULL, 'calculated', 0.01, 'CHF', 1, 'same', 0.01, NULL),
                 (40, 'unit', 80, 2, 0.05, 'calculated', 78, 'CHF', 1, 'same', 78, NULL),
                 (40, 'total', 80, 2, NULL, 'typed', 85, 'EUR', 0.95, 'manual', 80.75, NULL),
                 (40, 'total', 80, 2, NULL, 'calculated', 80, 'CHF', 1, 'same', 80, now())) r",
            5,
        ),
    ] {
        let done = sqlx::query(sql).execute(pool).await.unwrap();
        assert_eq!(done.rows_affected(), rows, "{sql}");
    }
    let stops = "SELECT string_agg(to_jsonb(s)::text, '' ORDER BY id) FROM fuel_stops s";
    let before: String = sqlx::query_scalar(stops).fetch_one(pool).await.unwrap();
    gefuel::db::migrate(pool).await.unwrap();
    let after: String = sqlx::query_scalar(stops).fetch_one(pool).await.unwrap();
    assert_eq!(after, before, "every stop is as it was");
}

/// Release 0.14.0 started again on the schema of 0.15.0 with an archived vehicle: for it that is a vehicle like any
/// other. The statements are those of 0.14.0, word for word (without the names sqlx takes from `AS "count!"`).
#[sqlx::test(migrations = false)]
#[allow(clippy::too_many_lines)] // one statement after the other
async fn release_0_14_0_works_with_archived_vehicles(pool: PgPool) {
    // `db::vehicles::role`
    const ROLE: &str = "SELECT role FROM vehicle_access WHERE vehicle_id = $1 AND user_id = $2";
    // `db::vehicles::list_visible`
    const LIST: &str = "SELECT c.id
           FROM vehicle_reminders a
           JOIN vehicles c ON c.id = a.vehicle_id
           JOIN users o ON o.id = c.owner_id
           WHERE a.user_id = $1
           ORDER BY lower(c.name), c.id";
    // `db::fuel_stops::lock_vehicle`
    const LOCK: &str = "SELECT currency FROM vehicles
           WHERE id = $1 AND deleted_at IS NULL FOR UPDATE";
    // `db::vehicles::update`
    const UPDATE: &str =
        "UPDATE vehicles SET name = $3, vehicle_type = $4, vehicle_kind = $5, fuel_type = $6,
                             fuel_type_other = $7, tank_capacity_l = $8, currency = $9,
                             purchase_date = $10, purchase_odometer_km = $11,
                             purchase_full_tank = $12, version = version + 1
         WHERE id = $1 AND owner_id = $2 AND deleted_at IS NULL";
    // `db::vehicles::create`, what counts of it
    const CREATE: &str =
        "INSERT INTO vehicles (owner_id, name, vehicle_type, vehicle_kind, fuel_type,
                                     fuel_type_other, tank_capacity_l, currency, purchase_date,
                                     purchase_odometer_km, purchase_full_tank, id, import_id)
               VALUES ($1, 'Second', 'car', NULL, 'petrol', NULL, NULL, 'CHF', NULL, NULL, false,
                       uuidv7(), NULL)
               ON CONFLICT (id) DO NOTHING
               RETURNING id";
    // `db::inbox::vehicles_with_plans`
    const WITH_PLANS: &str =
        "SELECT DISTINCT p.vehicle_id FROM plans p JOIN vehicles v ON v.id = p.vehicle_id
         WHERE p.deleted_at IS NULL AND p.ended_at IS NULL AND v.deleted_at IS NULL
         ORDER BY p.vehicle_id";
    // `db::inbox::unread`
    const UNREAD: &str =
        "SELECT count(*) FROM inbox_readable WHERE user_id = $1 AND read_at IS NULL";
    // `db::inbox::list`, what counts of it
    const INBOX: &str = "SELECT count(*) FROM inbox_readable e
           LEFT JOIN vehicles v ON v.id = e.vehicle_id
           LEFT JOIN users u ON u.id = e.actor_id
           LEFT JOIN plans p ON p.id = e.plan_id
           LEFT JOIN costs c ON c.id = e.cost_id
           WHERE e.user_id = $1";
    // `db::inbox::clean`
    const CLEAN: &str = "DELETE FROM inbox_entries WHERE id IN (
             SELECT id FROM (
                 SELECT id, updated_at, kind, vehicle_id,
                        row_number() OVER (PARTITION BY user_id ORDER BY updated_at DESC, id DESC) AS place
                 FROM inbox_entries) e
             WHERE e.updated_at < now() - make_interval(hours => 90 * 24) OR e.place > $1
                OR (e.vehicle_id IS NULL AND e.kind NOT IN ('access_removed', 'channel_stopped', 'channel_added')))";
    // `db::vehicles::soft_delete`
    const DELETE: &str = "UPDATE vehicles SET deleted_at = now(), version = version + 1
         WHERE id = $1 AND owner_id = $2 AND deleted_at IS NULL";
    // `db::purge::vehicles`
    const PURGE: &str = "DELETE FROM vehicles WHERE id = ANY($1) AND deleted_at < $2";

    // As 0.15.0 left it.
    updated_from_0_14_0(&pool).await;
    for sql in [
        "UPDATE vehicles SET archived_on = '2026-12-01', archived_at = now(), archive_reason = 'sold',
             archive_odometer_km = 90000, sale_price = 4500",
        "INSERT INTO inbox_entries (user_id, kind, vehicle_id, actor_id, created_at, updated_at)
         SELECT m.user_id, 'vehicle_archived', v.id, v.owner_id, now(), now()
         FROM vehicle_members m JOIN vehicles v ON v.id = m.vehicle_id",
    ] {
        let done = sqlx::query(sql).execute(&pool).await.unwrap();
        assert_eq!(done.rows_affected(), 1, "{sql}");
    }
    let id = async |sql: &'static str| {
        let found = sqlx::query_scalar::<_, uuid::Uuid>(sql).fetch_one(&pool);
        found.await.unwrap()
    };
    let owner = id("SELECT id FROM users WHERE username = 'owner'").await;
    let member = id("SELECT id FROM users WHERE username = 'member'").await;
    let vehicle = id("SELECT id FROM vehicles").await;

    // Seen and used as ever, also by the job.
    for (user, role) in [(owner, "owner"), (member, "member")] {
        let found: String = sqlx::query_scalar(ROLE)
            .bind(vehicle)
            .bind(user)
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(found, role);
        let list = sqlx::query_scalar::<_, uuid::Uuid>(LIST).bind(user);
        assert_eq!(list.fetch_all(&pool).await.unwrap(), [vehicle]);
        // The entry it does not know is neither listed nor counted, and stays for later.
        for sql in [UNREAD, INBOX] {
            let count = sqlx::query_scalar::<_, i64>(sql).bind(user);
            assert_eq!(count.fetch_one(&pool).await.unwrap(), 0);
        }
    }
    let with_plans = sqlx::query_scalar::<_, uuid::Uuid>(WITH_PLANS);
    assert_eq!(with_plans.fetch_all(&pool).await.unwrap(), [vehicle]);
    let cleaned = sqlx::query(CLEAN).bind(200_i64).execute(&pool).await;
    assert_eq!(cleaned.unwrap().rows_affected(), 0);

    // A write, and an edit; another currency is refused, because the sale price is in the old one.
    let currency: String = sqlx::query_scalar(LOCK)
        .bind(vehicle)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(currency, "CHF");
    let update = async |currency: &'static str| {
        sqlx::query(UPDATE)
            .bind(vehicle)
            .bind(owner)
            .bind("Renamed")
            .bind("van")
            .bind(None::<String>)
            .bind("diesel")
            .bind(None::<String>)
            .bind(None::<rust_decimal::Decimal>)
            .bind(currency)
            .bind(None::<time::Date>)
            .bind(None::<rust_decimal::Decimal>)
            .bind(false)
            .execute(&pool)
            .await
    };
    assert_eq!(update("CHF").await.unwrap().rows_affected(), 1);
    assert!(update("EUR").await.is_err());

    // The default vehicle: the database leaves the archived one out here, too.
    let default = async || {
        let found = sqlx::query_scalar::<_, Option<uuid::Uuid>>(
            "SELECT default_vehicle_id FROM users WHERE id = $1",
        );
        found.bind(owner).fetch_one(&pool).await.unwrap()
    };
    assert_eq!(default().await, None);
    let second: uuid::Uuid = sqlx::query_scalar(CREATE)
        .bind(owner)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(default().await, Some(second));

    // Back on 0.15.0 it is archived as before.
    let kept =
        "SELECT count(*) FROM vehicles WHERE archived_on = '2026-12-01' AND sale_price = 4500";
    let count = async |sql: &'static str| {
        let found = sqlx::query_scalar::<_, i64>(sql).fetch_one(&pool);
        found.await.unwrap()
    };
    assert_eq!(count(kept).await, 1);
    assert_eq!(count("SELECT count(*) FROM inbox_visible").await, 1);

    // Deleted and purged like any other.
    let done = sqlx::query(DELETE).bind(vehicle).bind(owner);
    assert_eq!(done.execute(&pool).await.unwrap().rows_affected(), 1);
    let done = sqlx::query(PURGE)
        .bind(vec![vehicle])
        .bind(time::OffsetDateTime::now_utc() + time::Duration::DAY)
        .execute(&pool)
        .await;
    assert_eq!(done.unwrap().rows_affected(), 1);
}

/// Release 0.14.0 started again with free fuel in the table. Nothing in its statements minds a 0, copied from its code;
/// an edit it refuses itself (`not_positive`) until a price is typed.
#[sqlx::test(migrations = false)]
async fn release_0_14_0_works_with_free_stops(pool: PgPool) {
    // `db::fuel_stops::update`; setting a station sends the amounts as they are.
    const UPDATE: &str = "UPDATE fuel_stops SET
             updated_by = $3, occurred_at = $4, local_date = $5, utc_offset_minutes = $6,
             odometer_km = $7, is_full = $8, missed_previous = $9, volume_l = $10,
             price_entry = $11, pump_total = $12, pump_price_per_l = $13, coupon_per_l = $14,
             paid_entry = $15, paid_total = $16, currency = $17, fx_rate = $18, fx_source = $19,
             fx_rate_date = $20, paid_total_vehicle = $21, fuel_type = $22, fuel_type_other = $23,
             station_name = $24, station_lat = $25, station_lon = $26, tags = $27, note = $28,
             trip_a_km = $29, trip_b_km = $30, station_osm_id = $31,
             version = version + 1
         WHERE id = $1 AND vehicle_id = $2 AND deleted_at IS NULL";
    // `db::fuel_stops::soft_delete`
    const DELETE: &str =
        "UPDATE fuel_stops SET deleted_at = now(), updated_by = $3, version = version + 1
         WHERE id = $1 AND vehicle_id = $2 AND deleted_at IS NULL";
    // `db::fuel_stops::restore`
    const RESTORE: &str =
        "UPDATE fuel_stops SET deleted_at = NULL, updated_by = $3, version = version + 1
         WHERE id = $1 AND vehicle_id = $2 AND deleted_at IS NOT NULL";
    // `db::fuel_stops::station_stops`
    const STATIONS: &str = "SELECT pump_price_per_l
           FROM fuel_stops
           WHERE vehicle_id = $1 AND deleted_at IS NULL AND station_name IS NOT NULL";
    use rust_decimal::Decimal;

    updated_from_0_14_0(&pool).await;
    let checked: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM pg_constraint WHERE conrelid = 'fuel_stops'::regclass AND NOT convalidated",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(checked, 0, "every constraint has looked at every row");

    let (stop, vehicle, owner): (uuid::Uuid, uuid::Uuid, uuid::Uuid) = sqlx::query_as(
        "INSERT INTO fuel_stops (vehicle_id, occurred_at, local_date, utc_offset_minutes, volume_l,
             price_entry, pump_total, pump_price_per_l, paid_total, currency, fx_rate, fx_source,
             paid_total_vehicle)
         SELECT id, '2026-03-09T08:00Z', '2026-03-09', 0, 40, 'total', 0, 0, 0, 'CHF', 1, 'same', 0
         FROM vehicles RETURNING id, vehicle_id, (SELECT owner_id FROM vehicles)",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let update = async |total: Decimal, price: Decimal| {
        let done = sqlx::query(UPDATE)
            .bind(stop)
            .bind(vehicle)
            .bind(owner)
            .bind(time::macros::datetime!(2026-03-09 08:00 UTC))
            .bind(time::macros::date!(2026 - 03 - 09))
            .bind(0_i16)
            .bind(None::<Decimal>)
            .bind(true)
            .bind(false)
            .bind(Decimal::from(40))
            .bind("total")
            .bind(total)
            .bind(price)
            .bind(None::<Decimal>)
            .bind("calculated")
            .bind(total)
            .bind("CHF")
            .bind(Decimal::ONE)
            .bind("same")
            .bind(None::<time::Date>)
            .bind(total)
            .bind(None::<String>)
            .bind(None::<String>)
            .bind("Garage")
            .bind(None::<Decimal>)
            .bind(None::<Decimal>)
            .bind(Vec::<String>::new())
            .bind(None::<String>)
            .bind(None::<Decimal>)
            .bind(None::<Decimal>)
            .bind(None::<String>)
            .execute(&pool)
            .await;
        assert_eq!(done.unwrap().rows_affected(), 1);
    };
    // Another station.
    update(Decimal::ZERO, Decimal::ZERO).await;
    let prices: Vec<Decimal> = sqlx::query_scalar(STATIONS)
        .bind(vehicle)
        .fetch_all(&pool)
        .await
        .unwrap();
    assert_eq!(prices, [Decimal::ZERO]);
    for sql in [DELETE, RESTORE] {
        let done = sqlx::query(sql).bind(stop).bind(vehicle).bind(owner);
        let done = done.execute(&pool).await.unwrap();
        assert_eq!(done.rows_affected(), 1, "{sql}");
    }
    update(Decimal::from(80), Decimal::from(2)).await;
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_database_with_newer_migrations_is_accepted(pool: PgPool) {
    gefuel::db::migrate(&pool).await.unwrap();
    let none: [i64; 0] = [];
    assert_eq!(gefuel::db::unknown_migrations(&pool).await.unwrap(), none);

    let newer = 99_990_101_000_000_i64;
    sqlx::query(
        "INSERT INTO _sqlx_migrations (version, description, success, checksum, execution_time)
         VALUES ($1, 'from a later release', true, '\\x00', 0)",
    )
    .bind(newer)
    .execute(&pool)
    .await
    .unwrap();
    gefuel::db::migrate(&pool).await.unwrap();
    assert_eq!(
        gefuel::db::unknown_migrations(&pool).await.unwrap(),
        [newer]
    );
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_known_migration_with_other_content_is_refused(pool: PgPool) {
    let version: i64 = sqlx::query_scalar(
        "UPDATE _sqlx_migrations SET checksum = '\\x00'
         WHERE version = (SELECT min(version) FROM _sqlx_migrations) RETURNING version",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let error = gefuel::db::migrate(&pool).await.unwrap_err();
    assert!(
        matches!(error, sqlx::migrate::MigrateError::VersionMismatch(v) if v == version),
        "{error}"
    );
}
