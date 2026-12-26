//! For the tests of plans and reminders: a vehicle with an owner, a member and a reader. All data is made
//! up.

use axum::{
    Router,
    http::{Method, StatusCode},
};
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

use super::{NewUser, Reply, app, call, create_user, login};

pub const PASSWORD: &str = "correct horse battery";

pub struct Setup {
    pub pool: PgPool,
    pub app: Router,
    pub vehicle: Uuid,
    pub owner: Uuid,
    pub member: Uuid,
    pub reader: Uuid,
    /// Session tokens: owner, member, reader.
    pub tokens: [String; 3],
}

pub const OWNER: usize = 0;
pub const MEMBER: usize = 1;
pub const READER: usize = 2;

pub async fn setup(pool: PgPool) -> Setup {
    let mut ids = Vec::new();
    for name in ["owner", "member", "reader"] {
        ids.push(create_user(&pool, name, PASSWORD, NewUser::default()).await);
    }
    let vehicle: Uuid = sqlx::query_scalar(
        "INSERT INTO vehicles (owner_id, name, fuel_type, currency)
         VALUES ($1, 'Vehicle', 'petrol', 'CHF') RETURNING id",
    )
    .bind(ids[OWNER])
    .fetch_one(&pool)
    .await
    .unwrap();
    for (user, role) in [(ids[MEMBER], "member"), (ids[READER], "read_only")] {
        sqlx::query("INSERT INTO vehicle_members (vehicle_id, user_id, role) VALUES ($1, $2, $3)")
            .bind(vehicle)
            .bind(user)
            .bind(role)
            .execute(&pool)
            .await
            .unwrap();
    }
    let app = app(pool.clone());
    let tokens = [
        login(&app, "owner", PASSWORD).await,
        login(&app, "member", PASSWORD).await,
        login(&app, "reader", PASSWORD).await,
    ];
    Setup {
        pool,
        app,
        vehicle,
        owner: ids[OWNER],
        member: ids[MEMBER],
        reader: ids[READER],
        tokens,
    }
}

impl Setup {
    /// `path`: below the vehicle, or from `/` on below the API.
    pub async fn send(
        &self,
        who: usize,
        method: Method,
        path: &str,
        body: Option<&Value>,
    ) -> Reply {
        let path = match path.strip_prefix('/') {
            Some(rest) => format!("/api/v1/{rest}"),
            None => format!("/api/v1/vehicles/{}/{path}", self.vehicle),
        };
        let mut request = call(method, &path).token(&self.tokens[who]);
        if let Some(body) = body {
            request = request.json(body);
        }
        request.send(&self.app).await
    }

    pub async fn get(&self, who: usize, path: &str) -> Value {
        let reply = self.send(who, Method::GET, path, None).await;
        reply.assert(StatusCode::OK);
        reply.json
    }

    pub async fn create(&self, who: usize, path: &str, body: &Value) -> Value {
        let reply = self.send(who, Method::POST, path, Some(body)).await;
        reply.assert(StatusCode::CREATED);
        reply.json
    }

    pub async fn plan(&self, id: &Value) -> Value {
        self.get(OWNER, &format!("plans/{}", id.as_str().unwrap()))
            .await
    }

    /// Completes the plan as it is now with a cost of 100 on this day.
    pub async fn done(&self, plan: &Value, day: &str, changes: &Value) -> Value {
        let plan = self.plan(&plan["id"]).await;
        let mut body = json!({
            "occurred_at": format!("{day}T18:00:00+01:00"), "category": plan["category"],
            "amount": "100", "completes": { "plan_id": plan["id"], "version": plan["version"] }
        });
        for (key, value) in changes.as_object().unwrap() {
            body[key] = value.clone();
        }
        self.create(OWNER, "costs", &body).await
    }

    pub async fn run_sql(&self, sql: &'static str) {
        sqlx::query(sql).execute(&self.pool).await.unwrap();
    }

    pub async fn number(&self, sql: &'static str) -> i64 {
        sqlx::query_scalar(sql).fetch_one(&self.pool).await.unwrap()
    }
}
