//! The instance setting that switches the page for finding fuel stations on or off. Who may ask for
//! the stations themselves is in the role matrix in `tests/server/vehicles.rs`.

use crate::common;

use axum::http::{Method, StatusCode};
use serde_json::{Value, json};
use sqlx::PgPool;

use common::{NewUser, app, call, create_user, get_as, login};

const PASSWORD: &str = "correct horse battery";

fn put(finder: Option<bool>) -> common::Call {
    let mut body = json!({
        "instance_name": "Gefuel", "default_language": "de", "default_currency": "CHF"
    });
    if let Some(on) = finder {
        body["station_finder"] = json!(on);
    }
    call(Method::PUT, "/api/v1/admin/instance").json(&body)
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn only_an_admin_switches_the_page_on_and_everyone_is_told(pool: PgPool) {
    let admins = NewUser {
        admin: true,
        ..NewUser::default()
    };
    create_user(&pool, "admin", PASSWORD, admins).await;
    create_user(&pool, "mia", PASSWORD, NewUser::default()).await;
    let app = app(pool.clone());
    let admin = login(&app, "admin", PASSWORD).await;
    let mia = login(&app, "mia", PASSWORD).await;

    // Refused without a session and without the role: it is off, as installed.
    let unknown = put(Some(true)).send(&app).await;
    unknown.assert(StatusCode::UNAUTHORIZED);
    let refused = put(Some(true)).token(&mia).send(&app).await;
    refused.assert(StatusCode::FORBIDDEN);
    for session in [&admin, &mia] {
        let me = get_as("/api/v1/me", session).send(&app).await;
        assert_eq!(me.json["station_finder"], false);
    }
    // Nothing public names it.
    let public = common::get(&app, "/api/v1/instance").await;
    assert!(public.json.get("station_finder").is_none());

    // On; left out it stays, and so do the other switches.
    let saved = put(Some(true)).token(&admin).send(&app).await;
    saved.assert(StatusCode::OK);
    assert_eq!(saved.json["station_finder"], true);
    assert_eq!(saved.json["fuel_price_links"], true);
    let kept = put(None).token(&admin).send(&app).await;
    assert_eq!(kept.json, saved.json);
    let read = get_as("/api/v1/admin/instance", &admin).send(&app).await;
    assert_eq!(read.json, saved.json);
    let me = get_as("/api/v1/me", &mia).send(&app).await;
    assert_eq!(me.json["station_finder"], true);
    let off = put(Some(false)).token(&admin).send(&app).await;
    assert_eq!(off.json["station_finder"], false);

    // Audited: only the changes name it.
    let details: Vec<Value> = sqlx::query_scalar(
        "SELECT detail FROM audit_log WHERE action = 'instance_settings_changed' ORDER BY id",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    let named: Vec<Option<&Value>> = details
        .iter()
        .map(|detail| detail.get("station_finder"))
        .collect();
    assert_eq!(named, [Some(&json!(true)), None, Some(&json!(false))]);
}
