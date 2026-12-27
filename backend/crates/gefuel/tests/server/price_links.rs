//! The instance setting that switches the page with links to fuel price services on or off.

use crate::common;

use axum::http::{Method, StatusCode};
use serde_json::{Value, json};
use sqlx::PgPool;

use common::{NewUser, app, call, create_user, get_as, login};

const PASSWORD: &str = "correct horse battery";

fn put(session: &str, links: Option<bool>) -> common::Call {
    let mut body = json!({
        "instance_name": "Gefuel", "default_language": "de", "default_currency": "CHF"
    });
    if let Some(on) = links {
        body["fuel_price_links"] = json!(on);
    }
    call(Method::PUT, "/api/v1/admin/instance")
        .token(session)
        .json(&body)
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn an_admin_switches_the_page_and_everyone_is_told(pool: PgPool) {
    create_user(
        &pool,
        "admin",
        PASSWORD,
        NewUser {
            admin: true,
            ..NewUser::default()
        },
    )
    .await;
    create_user(&pool, "mia", PASSWORD, NewUser::default()).await;
    let app = app(pool.clone());
    let admin = login(&app, "admin", PASSWORD).await;
    let mia = login(&app, "mia", PASSWORD).await;

    // As installed: on, and every signed-in user is told.
    for session in [&admin, &mia] {
        let me = get_as("/api/v1/me", session).send(&app).await;
        assert_eq!(me.json["fuel_price_links"], true);
    }
    let read = get_as("/api/v1/admin/instance", &admin).send(&app).await;
    assert_eq!(read.json["fuel_price_links"], true);
    // Nothing public names it.
    let public = common::get(&app, "/api/v1/instance").await;
    assert!(public.json.get("fuel_price_links").is_none());

    // Only an admin changes it.
    put(&mia, Some(false))
        .send(&app)
        .await
        .assert(StatusCode::FORBIDDEN);

    // Left out: stays. Off, then on again, without the step-up (it only hides links).
    let saved = put(&admin, None).send(&app).await;
    saved.assert(StatusCode::OK);
    assert_eq!(saved.json["fuel_price_links"], true);
    let saved = put(&admin, Some(false)).send(&app).await;
    saved.assert(StatusCode::OK);
    assert_eq!(saved.json["fuel_price_links"], false);
    let read = get_as("/api/v1/admin/instance", &admin).send(&app).await;
    assert_eq!(read.json, saved.json);
    for session in [&admin, &mia] {
        let me = get_as("/api/v1/me", session).send(&app).await;
        assert_eq!(me.json["fuel_price_links"], false);
    }
    // Saving something else keeps it off.
    let saved = put(&admin, None).send(&app).await;
    assert_eq!(saved.json["fuel_price_links"], false);
    let saved = put(&admin, Some(true)).send(&app).await;
    assert_eq!(saved.json["fuel_price_links"], true);

    // Audited: only the changes name it.
    let details: Vec<Value> = sqlx::query_scalar(
        "SELECT detail FROM audit_log WHERE action = 'instance_settings_changed' ORDER BY id",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    let named: Vec<Option<&Value>> = details
        .iter()
        .map(|detail| detail.get("fuel_price_links"))
        .collect();
    assert_eq!(
        named,
        vec![None, Some(&json!(false)), None, Some(&json!(true))]
    );
}
