//! The HTTP layer: router, request context (ID, logging), server start.

use std::{net::SocketAddr, sync::Arc, time::Instant};

use axum::{
    Extension, RequestExt, Router,
    extract::{DefaultBodyLimit, MatchedPath, Request},
    http::{HeaderValue, StatusCode, header},
    middleware::{self, Next},
    response::{IntoResponse, Response},
};
use sqlx::PgPool;
use tokio::net::TcpListener;
use uuid::Uuid;

use crate::{
    api::{self, arriving::Arriving, imports::RunningImports},
    auth::{Auth, oidc::Oidc},
    channels::Channels,
    config::Config,
    csrf, db,
    error::{ApiError, REQUEST_ID},
    first_run,
    jobs::Jobs,
    maps::{ChosenPicture, Maps},
    photo,
    push::Push,
    rates::Rates,
    security::{self, AppCsp, SecurityPolicy},
    static_app::{self, StaticApp},
};

/// JSON bodies are small; anything bigger is refused.
const BODY_LIMIT: usize = 64 * 1024;
/// The routes with a bigger body, up to 5000 fuel stops or costs, and their limits: IDs, IDs with versions,
/// and whole stops; and the photo of a vehicle.
const BIGGER_BODIES: [(&str, usize); 5] = [
    ("/api/v1/vehicles/{vehicle_id}/export.csv", 256 * 1024),
    ("/api/v1/vehicles/{vehicle_id}/export-costs.csv", 256 * 1024),
    ("/api/v1/vehicles/{vehicle_id}/fuel-stops/gaps", 384 * 1024),
    ("/api/v1/imports", 4 * 1024 * 1024),
    (csrf::PHOTO_ROUTE, photo::MOST_SENT),
];

#[derive(Clone)]
pub struct AppState {
    pub config: Arc<Config>,
    pub pool: PgPool,
    pub auth: Arc<Auth>,
    /// Single sign-on, when configured.
    pub oidc: Option<Arc<Oidc>>,
    /// Imports at work, at most one per user.
    pub imports: Arc<RunningImports>,
    /// Large bodies on their way in.
    pub arriving: Arc<Arriving>,
    /// Automatic exchange rates.
    pub rates: Arc<Rates>,
    /// The maps of countries on this server.
    pub maps: Arc<Maps>,
    pub map_picture: Arc<ChosenPicture>,
    /// Push messages to people's devices.
    pub push: Arc<Push>,
    /// Reminders by mail, Telegram and Discord.
    pub channels: Arc<Channels>,
}

impl AppState {
    #[must_use]
    pub fn new(config: Config, pool: PgPool) -> Self {
        let auth = Auth::new(&config.public_url);
        Self::with_auth(config, pool, auth)
    }

    /// With the given authentication state (tests use a manual limiter clock).
    #[must_use]
    pub fn with_auth(config: Config, pool: PgPool, auth: Auth) -> Self {
        let oidc = Oidc::new(config.oidc.as_ref(), &config.public_url).map(Arc::new);
        let rates = Arc::new(Rates::new(config.fx_provider));
        let maps = Maps::new(config.map_dir.clone(), config.map_source.clone());
        let map_picture = ChosenPicture::new(config.map_picture);
        let push = Arc::new(Push::new(&config));
        let channels = Arc::new(Channels::new(&config));
        Self {
            config: Arc::new(config),
            pool,
            auth: Arc::new(auth),
            oidc,
            imports: Arc::default(),
            arriving: Arc::default(),
            rates,
            maps: Arc::new(maps),
            map_picture: Arc::new(map_picture),
            push,
            channels,
        }
    }
}

/// Like [`try_router`]; panics when `STATIC_DIR` cannot be read (tests, where
/// the configuration is known good).
pub fn router(state: AppState) -> Router {
    try_router(state).expect("STATIC_DIR must hold a readable index.html")
}

/// The whole app: `/api/v1`, the static web app (when `STATIC_DIR` is set),
/// security headers on every response.
pub fn try_router(state: AppState) -> std::io::Result<Router> {
    let mut policy = SecurityPolicy {
        app_csp: None,
        picture: Arc::clone(&state.map_picture),
        hsts: state.config.public_url.starts_with("https://"),
    };
    let mut app = Router::new().nest("/api/v1", api::router(&state));
    app = if let Some(dir) = &state.config.static_dir {
        let files = StaticApp::load(dir)?;
        policy.app_csp = Some(AppCsp::new(&files.index_html));
        app.fallback(static_app::handler).layer(Extension(files))
    } else {
        app.fallback(api::not_found)
    };
    Ok(app
        .layer(middleware::from_fn(limit_body))
        .layer(middleware::from_fn(request_context))
        .layer(middleware::from_fn_with_state(policy, security::middleware))
        .with_state(state))
}

/// Refuses a body above the route's limit: at once when its length is announced, else as
/// soon as that much was read.
async fn limit_body(mut request: Request, next: Next) -> Response {
    let route = request.extensions().get::<MatchedPath>();
    let limit = route
        .and_then(|route| {
            BIGGER_BODIES
                .iter()
                .find(|(path, _)| *path == route.as_str())
        })
        .map_or(BODY_LIMIT, |(_, limit)| *limit);
    let announced = request
        .headers()
        .get(header::CONTENT_LENGTH)
        .and_then(|value| value.to_str().ok()?.parse::<usize>().ok());
    if announced.is_some_and(|length| length > limit) {
        return ApiError::PayloadTooLarge.into_response();
    }
    DefaultBodyLimit::max(limit).apply(&mut request);
    next.run(request.with_limited_body()).await
}

/// Gives every request an ID (never taken from the client), returns it in
/// `X-Request-Id` and logs one line per request.
///
/// Logged: ID, method, route template, status, duration. Never the path
/// parameters, query string, headers or bodies.
async fn request_context(request: Request, next: Next) -> Response {
    let request_id = Uuid::now_v7().to_string();
    REQUEST_ID
        .scope(request_id.clone(), async move {
            let method = request.method().clone();
            let route = request
                .extensions()
                .get::<MatchedPath>()
                .map_or("unmatched", MatchedPath::as_str)
                .to_owned();
            let started = Instant::now();
            let mut response = next.run(request).await;

            if response.status() == StatusCode::PAYLOAD_TOO_LARGE {
                response = ApiError::PayloadTooLarge.into_response();
            }
            if let Ok(value) = HeaderValue::from_str(&request_id) {
                response.headers_mut().insert("x-request-id", value);
            }
            tracing::info!(
                request_id,
                %method,
                route,
                status = response.status().as_u16(),
                duration_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
                "request"
            );
            response
        })
        .await
}

pub async fn serve(config: Config) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let pool = db::connect(&config).await?;
    db::migrate(&pool).await?;
    tracing::info!("database ready, migrations applied");
    let bind_addr = config.bind_addr;
    let state = AppState::new(config, pool);
    let outcome = first_run::ensure_admin(
        &state.pool,
        &state.auth.hasher,
        state.config.initial_admin_password.as_ref(),
    )
    .await?;
    first_run::print_outcome(
        &outcome,
        state.config.log_format,
        state.config.initial_admin_password.is_some(),
    );
    drop(outcome);
    state.map_picture.refresh(&state.pool).await?;
    // The dummy hash for unknown users is made now, not at the first login.
    state.auth.hasher.warm_up().await?;
    let app = try_router(state.clone())?;
    let listener = TcpListener::bind(bind_addr).await?;
    tracing::info!(addr = %listener.local_addr()?, "listening");
    let jobs = Jobs::start(&state);
    let stopper = jobs.stopper();
    // The peer address is needed for the client IP (rate limits, lockouts).
    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(async move {
        shutdown_signal().await;
        // At once, not only when the last request is answered.
        stopper.stop();
    })
    .await?;
    jobs.stop().await;
    Ok(())
}

async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let terminate = async {
        if let Ok(mut signal) =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        {
            signal.recv().await;
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();
    tokio::select! {
        () = ctrl_c => {},
        () = terminate => {},
    }
    tracing::info!("shutting down");
}
