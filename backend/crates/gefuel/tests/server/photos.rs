//! The photo of a vehicle through the API: who sees and changes it, when it goes, the limits, the instance's switch.
//! What happens to the bytes is tested in `photo.rs`. All pictures are made here.

use crate::common;

use axum::http::{Method, StatusCode, header};
use image::ImageFormat;
use serde_json::{Value, json};
use sqlx::PgPool;

use common::{
    NewUser, Reply, call, create_user, get_as, login,
    plans::{MEMBER, OWNER, PASSWORD, READER, Setup, setup},
    png,
};

impl Setup {
    fn photo_path(&self) -> String {
        format!("/api/v1/vehicles/{}/photo", self.vehicle)
    }

    async fn put_photo(&self, who: usize, kind: &str, bytes: &[u8]) -> Reply {
        let request = call(Method::PUT, &self.photo_path()).bytes(kind, bytes);
        request.token(&self.tokens[who]).send(&self.app).await
    }

    async fn photo(&self, who: usize) -> Reply {
        let request = get_as(&self.photo_path(), &self.tokens[who]);
        request.send(&self.app).await
    }

    /// The same in the list and on its own.
    async fn photo_version(&self, who: usize) -> Value {
        let listed = self.get(who, "/vehicles").await[0]["photo_version"].clone();
        let shown = self.get(who, &format!("/vehicles/{}", self.vehicle)).await;
        assert_eq!(listed, shown["photo_version"]);
        listed
    }

    async fn photos(&self) -> i64 {
        self.number("SELECT count(*) FROM vehicle_photos").await
    }
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn the_owner_changes_it_and_everyone_with_access_sees_it(pool: PgPool) {
    let s = setup(pool).await;
    assert_eq!(s.photo_version(OWNER).await, Value::Null);
    s.photo(OWNER).await.assert(StatusCode::NOT_FOUND);

    for who in [MEMBER, READER] {
        let refused = s.put_photo(who, "image/png", &png(20)).await;
        refused.assert(StatusCode::FORBIDDEN);
    }
    let before = s.get(OWNER, "/vehicles").await[0]["version"].clone();
    let added = s.put_photo(OWNER, "image/png", &png(20)).await;
    added.assert(StatusCode::OK);
    let version = added.json["photo_version"].clone();
    assert!(version.is_string());
    assert_eq!(added.json["version"], before, "no edit of the vehicle");
    for who in [OWNER, MEMBER, READER] {
        assert_eq!(s.photo_version(who).await, version);
        let shown = s.photo(who).await;
        shown.assert(StatusCode::OK);
        assert_eq!(shown.headers[header::CONTENT_TYPE], "image/jpeg");
        assert_eq!(shown.headers[header::CACHE_CONTROL], "private, no-cache");
        assert_eq!(shown.headers[header::X_CONTENT_TYPE_OPTIONS], "nosniff");
        assert_eq!(
            image::guess_format(&shown.body).unwrap(),
            ImageFormat::Jpeg,
            "written anew"
        );
    }

    // The browser asks whether its copy is still the one.
    let tag = format!("\"{}\"", version.as_str().unwrap());
    let ask = |tag: String, who: usize| {
        let request = get_as(&s.photo_path(), &s.tokens[who]);
        request.header("if-none-match", &tag).send(&s.app)
    };
    let kept = ask(tag.clone(), READER).await;
    kept.assert(StatusCode::NOT_MODIFIED);
    assert_eq!(kept.body, b"");
    let replaced = s.put_photo(OWNER, "image/png", &png(30)).await;
    assert_ne!(replaced.json["photo_version"], version);
    assert_eq!(s.photos().await, 1, "in the place of the first");
    ask(tag.clone(), READER).await.assert(StatusCode::OK);

    // Nobody else: not without a session, not strangers, not an instance admin.
    let nobody = common::get(&s.app, &s.photo_path()).await;
    nobody.assert(StatusCode::UNAUTHORIZED);
    let admin = NewUser {
        admin: true,
        ..NewUser::default()
    };
    create_user(&s.pool, "admin", PASSWORD, admin).await;
    let admin = login(&s.app, "admin", PASSWORD).await;
    for request in [
        get_as(&s.photo_path(), &admin),
        get_as(&s.photo_path(), &admin).header("if-none-match", &tag),
        call(Method::PUT, &s.photo_path())
            .token(&admin)
            .bytes("image/png", &png(20)),
        call(Method::DELETE, &s.photo_path()).token(&admin),
    ] {
        request.send(&s.app).await.assert(StatusCode::NOT_FOUND);
    }
    // Access that ends takes the photo along, also for a browser that has a copy.
    s.run_sql("DELETE FROM vehicle_members WHERE role = 'read_only'")
        .await;
    let current = format!("\"{}\"", replaced.json["photo_version"].as_str().unwrap());
    ask(current, READER).await.assert(StatusCode::NOT_FOUND);

    for who in [MEMBER, READER] {
        let refused = s.send(who, Method::DELETE, "photo", None).await;
        assert_ne!(refused.status, StatusCode::OK);
    }
    for _ in 0..2 {
        let gone = s.send(OWNER, Method::DELETE, "photo", None).await;
        assert_eq!(
            gone.assert(StatusCode::OK).json["photo_version"],
            Value::Null
        );
    }
    s.photo(OWNER).await.assert(StatusCode::NOT_FOUND);
    // The audit log says that it was changed, twice added and once removed, and no more.
    let entries: Vec<Value> =
        sqlx::query_scalar("SELECT detail FROM audit_log WHERE action = 'vehicle_updated'")
            .fetch_all(&s.pool)
            .await
            .unwrap();
    assert_eq!(entries, vec![json!({ "fields": ["photo"] }); 3]);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn what_is_no_picture_or_too_much_is_refused_and_the_photo_stays(pool: PgPool) {
    let s = setup(pool).await;
    let first = s.put_photo(OWNER, "image/png", &png(20)).await;
    let version = first.json["photo_version"].clone();
    let html = b"<html><script>alert(1)</script></html>";
    let refused = s.put_photo(OWNER, "image/jpeg", html).await;
    refused.assert(StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        refused.json["errors"],
        json!([{ "field": "photo", "code": "unsupported" }])
    );
    let wide = s.put_photo(OWNER, "image/png", &png(2561)).await;
    assert_eq!(wide.json["errors"][0]["code"], "too_many_pixels");
    let typed = s.put_photo(OWNER, "image/svg+xml", b"<svg/>").await;
    typed.assert(StatusCode::UNSUPPORTED_MEDIA_TYPE);
    let big = s
        .put_photo(OWNER, "image/png", &vec![0; 2 * 1024 * 1024 + 1])
        .await;
    big.assert(StatusCode::PAYLOAD_TOO_LARGE);
    // Another page cannot send one in the name of the owner.
    let foreign = call(Method::PUT, &s.photo_path())
        .bytes("image/png", &png(20))
        .no_fetch_metadata()
        .header("sec-fetch-site", "cross-site")
        .token(&s.tokens[OWNER]);
    foreign.send(&s.app).await.assert(StatusCode::FORBIDDEN);
    assert_eq!(s.photo_version(OWNER).await, version);

    let webp = s.put_photo(OWNER, "image/webp", b"RIFF").await;
    webp.assert(StatusCode::UNSUPPORTED_MEDIA_TYPE);

    // Six a minute for each person.
    let mut last = s.put_photo(OWNER, "image/png", &png(20)).await;
    for _ in 0..6 {
        if last.status == StatusCode::OK {
            last = s.put_photo(OWNER, "image/png", &png(20)).await;
        }
    }
    last.assert(StatusCode::TOO_MANY_REQUESTS);
}

/// Archived it can be looked at; handed over it goes along; deleted for good it is gone.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn it_shares_the_life_of_the_vehicle(pool: PgPool) {
    let s = setup(pool).await;
    s.put_photo(OWNER, "image/png", &png(20)).await;
    s.run_sql(
        "UPDATE vehicles SET archived_on = '2026-01-02', archived_at = now(), archive_reason = 'sold'",
    )
    .await;
    s.photo(READER).await.assert(StatusCode::OK);
    for refused in [
        s.put_photo(OWNER, "image/png", &png(20)).await,
        s.send(OWNER, Method::DELETE, "photo", None).await,
    ] {
        assert_eq!(
            refused.assert(StatusCode::CONFLICT).code(),
            "vehicle_archived"
        );
    }
    s.run_sql("UPDATE vehicles SET archived_on = NULL, archived_at = NULL, archive_reason = NULL")
        .await;

    let to = json!({ "user_id": s.member });
    let handed = s.send(OWNER, Method::POST, "transfer", Some(&to)).await;
    assert!(handed.status.is_success(), "{:?}", handed.json);
    s.photo(MEMBER).await.assert(StatusCode::OK);
    let new_owner = s.put_photo(MEMBER, "image/png", &png(20)).await;
    new_owner.assert(StatusCode::OK);

    let path = format!("/vehicles/{}", s.vehicle);
    let gone = s.send(MEMBER, Method::DELETE, &path, None).await;
    gone.assert(StatusCode::NO_CONTENT);
    s.photo(MEMBER).await.assert(StatusCode::NOT_FOUND);
    assert_eq!(
        s.photos().await,
        1,
        "kept as long as the vehicle can come back"
    );
    s.run_sql("DELETE FROM vehicles").await;
    assert_eq!(s.photos().await, 0);
}

/// Off: nobody sees or adds one, and it is as if there were none; the owner can still remove it. On again it is back.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn an_admin_switches_photos_off_for_the_instance(pool: PgPool) {
    let s = setup(pool).await;
    let first = s.put_photo(OWNER, "image/png", &png(20)).await;
    let version = first.json["photo_version"].clone();
    let admin = NewUser {
        admin: true,
        ..NewUser::default()
    };
    create_user(&s.pool, "admin", PASSWORD, admin).await;
    let admin = login(&s.app, "admin", PASSWORD).await;
    let switch = |on: Option<bool>, token: &str| {
        let mut body = json!({
            "instance_name": "Gefuel", "default_language": "de", "default_currency": "CHF"
        });
        if let Some(on) = on {
            body["photos_enabled"] = json!(on);
        }
        call(Method::PUT, "/api/v1/admin/instance")
            .json(&body)
            .token(token)
            .send(&s.app)
    };
    let owner = s.tokens[OWNER].clone();
    switch(Some(false), &owner)
        .await
        .assert(StatusCode::FORBIDDEN);
    assert_eq!(s.get(OWNER, "/me").await["photos_enabled"], true);

    let off = switch(Some(false), &admin).await;
    assert_eq!(off.assert(StatusCode::OK).json["photos_enabled"], false);
    assert_eq!(switch(None, &admin).await.json["photos_enabled"], false);
    assert_eq!(s.get(OWNER, "/me").await["photos_enabled"], false);
    assert_eq!(s.photo_version(OWNER).await, Value::Null);
    s.photo(OWNER).await.assert(StatusCode::NOT_FOUND);
    let refused = s.put_photo(OWNER, "image/png", &png(20)).await;
    assert_eq!(refused.assert(StatusCode::FORBIDDEN).code(), "photos_off");
    switch(Some(true), &admin).await;
    assert_eq!(s.photo_version(OWNER).await, version, "still there");

    switch(Some(false), &admin).await;
    let gone = s.send(OWNER, Method::DELETE, "photo", None).await;
    gone.assert(StatusCode::OK);
    assert_eq!(s.photos().await, 0);
}
