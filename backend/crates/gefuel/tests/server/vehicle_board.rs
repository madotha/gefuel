//! A vehicle's own tiles on the overview: which list counts, whose it is, and when it goes. The rules of a list are tested
//! with the common choice (`tests/server/first_run.rs`) and in `board.rs`. All data is made up.

use crate::common;

use axum::http::{Method, StatusCode};
use serde_json::{Value, json};
use sqlx::PgPool;

use common::{
    NewUser, Reply, create_user, login,
    plans::{MEMBER, OWNER, PASSWORD, READER, Setup, setup},
};

fn own(tiles: &[&str]) -> Value {
    json!({ "tiles": tiles })
}

impl Setup {
    async fn choose(&self, who: usize, body: &Value) -> Reply {
        self.send(who, Method::PATCH, "board", Some(body)).await
    }

    /// What the vehicle says of its board, the same in the list and on its own.
    async fn board(&self, who: usize) -> Value {
        let listed = self.get(who, "/vehicles").await;
        let id = self.vehicle.to_string();
        let mut listed = listed.as_array().unwrap().iter();
        let listed = listed.find(|vehicle| vehicle["id"] == id.as_str()).unwrap();
        let shown = self.get(who, &format!("/vehicles/{id}")).await;
        assert_eq!(listed["board"], shown["board"]);
        shown["board"].clone()
    }

    async fn boards(&self) -> i64 {
        self.number("SELECT count(*) FROM vehicle_boards").await
    }
}

/// Every role chooses for itself; the common choice, other people and other vehicles stay as they are.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_vehicle_has_a_list_of_its_own_for_each_person(pool: PgPool) {
    let s = setup(pool).await;
    let second = s
        .create(
            OWNER,
            "/vehicles",
            &json!({ "name": "Second", "fuel_type": "diesel" }),
        )
        .await;
    assert_eq!(second["board"], Value::Null);
    let common = own(&["price"]);
    let everywhere = s
        .send(OWNER, Method::PATCH, "/me/board", Some(&common))
        .await;
    everywhere.assert(StatusCode::OK);
    assert_eq!(s.board(OWNER).await, Value::Null, "the common choice");

    // An empty list is a choice, too.
    for (who, tiles) in [
        (OWNER, own(&["savings", "price"])),
        (MEMBER, own(&[])),
        (READER, own(&["stations"])),
    ] {
        assert_eq!(s.board(who).await, Value::Null, "nobody else's");
        let version = s.get(who, "/vehicles").await[0]["version"].clone();
        let reply = s.choose(who, &tiles).await;
        reply.assert(StatusCode::OK);
        assert_eq!(reply.json["board"], tiles);
        assert_eq!(reply.json["version"], version, "no edit of the vehicle");
        assert_eq!(s.board(who).await, tiles);
    }
    let listed = s.get(OWNER, "/vehicles").await;
    let other = listed.as_array().unwrap().iter();
    let mut other = other.filter(|vehicle| vehicle["id"] == second["id"]);
    assert_eq!(other.next().unwrap()["board"], Value::Null);
    assert_eq!(s.get(OWNER, "/me").await["board"], common);
    assert_eq!(
        s.get(READER, "/me").await["board"],
        json!({ "tiles": null })
    );

    // Refused as a whole, by the rules of the common list; a field left out changes nothing.
    let chosen = own(&["savings", "price"]);
    for (body, field, code) in [
        (own(&["price", "from_the_future"]), "tiles", "unknown"),
        (own(&["price", "price"]), "tiles", "duplicate"),
        (own(&["price"; 17]), "tiles", "too_many"),
        (
            json!({ "tiles": [], "user_id": s.member }),
            "body",
            "invalid",
        ),
    ] {
        let refused = s.choose(OWNER, &body).await;
        refused.assert(StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(
            refused.json["errors"],
            json!([{ "field": field, "code": code }]),
            "{body}"
        );
    }
    let nothing = s.choose(OWNER, &json!({})).await;
    assert_eq!(nothing.assert(StatusCode::OK).json["board"], chosen);

    // What a newer release stored: the tiles this one knows, and without one of them the common choice.
    for (stored, read) in [
        (r#"{"tiles":["from_the_future","price"]}"#, own(&["price"])),
        (r#"{"tiles":["from_the_future"]}"#, Value::Null),
    ] {
        sqlx::query("UPDATE vehicle_boards SET board = $1::text::jsonb WHERE user_id = $2")
            .bind(stored)
            .bind(s.owner)
            .execute(&s.pool)
            .await
            .unwrap();
        assert_eq!(s.board(OWNER).await, read);
    }

    // Back to the common choice, also twice: only one's own list goes.
    for _ in 0..2 {
        let back = s.choose(OWNER, &json!({ "tiles": null })).await;
        assert_eq!(back.assert(StatusCode::OK).json["board"], Value::Null);
    }
    assert_eq!(s.boards().await, 2);
    assert_eq!(s.board(READER).await, own(&["stations"]));
    assert_eq!(s.get(OWNER, "/me").await["board"], common);
}

/// Whoever does not see the vehicle gets the answer of one that does not exist, an instance admin too, and leaves nothing behind.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn only_who_sees_the_vehicle_can_choose_for_it(pool: PgPool) {
    let s = setup(pool).await;
    let path = format!("/api/v1/vehicles/{}/board", s.vehicle);
    for (name, admin) in [("stranger", false), ("admin", true)] {
        let new = NewUser {
            admin,
            ..NewUser::default()
        };
        create_user(&s.pool, name, PASSWORD, new).await;
        let token = login(&s.app, name, PASSWORD).await;
        for body in [own(&["price"]), json!({ "tiles": null }), json!({})] {
            let reply = common::call(Method::PATCH, &path)
                .token(&token)
                .json(&body)
                .send(&s.app)
                .await;
            reply.assert(StatusCode::NOT_FOUND);
            assert_eq!(reply.code(), "not_found");
        }
    }
    assert_eq!(s.boards().await, 0);
}

/// It goes when the access ends, whichever way, and is not there again with a new access; a transfer ends nobody's.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn it_goes_with_the_access(pool: PgPool) {
    let s = setup(pool).await;
    let chosen = own(&["price", "distance"]);
    for who in [OWNER, MEMBER, READER] {
        s.choose(who, &chosen).await.assert(StatusCode::OK);
    }

    // Another role is no end, and neither is a transfer, for both.
    let role = json!({ "role": "read_only" });
    s.send(
        OWNER,
        Method::PUT,
        &format!("members/{}", s.member),
        Some(&role),
    )
    .await
    .assert(StatusCode::OK);
    assert_eq!(s.board(MEMBER).await, chosen);
    let to = json!({ "user_id": s.member });
    s.send(OWNER, Method::POST, "transfer", Some(&to))
        .await
        .assert(StatusCode::OK);
    for who in [OWNER, MEMBER, READER] {
        assert_eq!(s.board(who).await, chosen);
    }

    // The old owner leaves, the reader is taken off.
    s.send(OWNER, Method::POST, "leave", None)
        .await
        .assert(StatusCode::NO_CONTENT);
    s.send(
        MEMBER,
        Method::DELETE,
        &format!("members/{}", s.reader),
        None,
    )
    .await
    .assert(StatusCode::NO_CONTENT);
    assert_eq!(s.boards().await, 1);
    for who in [OWNER, READER] {
        s.choose(who, &chosen).await.assert(StatusCode::NOT_FOUND);
    }
    assert_eq!(s.boards().await, 1);
    s.run_sql(
        "INSERT INTO vehicle_members (vehicle_id, user_id, role)
         SELECT v.id, u.id, 'member' FROM vehicles v, users u WHERE u.username = 'reader'",
    )
    .await;
    assert_eq!(s.board(READER).await, Value::Null, "shared again");
    s.choose(READER, &chosen).await.assert(StatusCode::OK);

    // Deleted: nobody else keeps anything of it.
    let vehicle = format!("/vehicles/{}", s.vehicle);
    s.send(MEMBER, Method::DELETE, &vehicle, None)
        .await
        .assert(StatusCode::NO_CONTENT);
    let left = "SELECT count(*) FROM vehicle_boards b JOIN users u ON u.id = b.user_id
                WHERE u.username <> 'member'";
    assert_eq!(s.number(left).await, 0);
    s.choose(MEMBER, &chosen)
        .await
        .assert(StatusCode::NOT_FOUND);
}

/// An archived vehicle can still be looked at, so its overview can still be arranged, by everybody who sees it.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn an_archived_vehicle_keeps_and_takes_one(pool: PgPool) {
    let s = setup(pool).await;
    s.choose(OWNER, &own(&["price"]))
        .await
        .assert(StatusCode::OK);
    s.run_sql(
        "UPDATE vehicles SET archived_on = '2026-03-08', archived_at = now(), archive_reason = 'other'",
    )
    .await;
    assert_eq!(s.board(OWNER).await, own(&["price"]));
    for who in [OWNER, READER] {
        let reply = s.choose(who, &own(&["per_tank"])).await;
        assert_eq!(
            reply.assert(StatusCode::OK).json["board"],
            own(&["per_tank"])
        );
    }
}
