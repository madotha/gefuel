//! Serves the built web app (`SvelteKit` static build) from `STATIC_DIR`.
//!
//! Unknown paths that look like app routes answer `index.html` (client-side
//! routing). Unknown `/api` paths, missing assets (`/_app/...`, anything with a
//! file extension) and path-traversal attempts never do.

use std::{io, path::Path};

use axum::{
    Extension,
    body::Body,
    extract::Request,
    response::{IntoResponse, Response},
};
use tower::ServiceExt;
use tower_http::services::{ServeDir, ServeFile};

use crate::error::ApiError;

#[derive(Clone)]
pub struct StaticApp {
    /// Files, with `index.html` as fallback for app routes.
    with_fallback: ServeDir<ServeFile>,
    /// Files only: a missing one is a plain 404.
    files_only: ServeDir,
    pub index_html: String,
}

impl StaticApp {
    pub fn load(dir: &Path) -> io::Result<Self> {
        let index = dir.join("index.html");
        let index_html = std::fs::read_to_string(&index)?;
        let serve = |dir: &Path| ServeDir::new(dir).precompressed_br().precompressed_gzip();
        Ok(Self {
            with_fallback: serve(dir).fallback(ServeFile::new(index)),
            files_only: serve(dir),
            index_html,
        })
    }
}

/// Decodes `%xx` escapes; invalid ones are kept as they are.
fn percent_decode(path: &str) -> Vec<u8> {
    let bytes = path.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = |b: u8| (b as char).to_digit(16);
        if bytes[i] == b'%'
            && let (Some(high), Some(low)) = (
                bytes.get(i + 1).copied().and_then(hex),
                bytes.get(i + 2).copied().and_then(hex),
            )
        {
            out.push(u8::try_from(high * 16 + low).unwrap_or(b'?'));
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    out
}

/// True for paths that try to leave the directory or are not plain paths.
fn is_unsafe(path: &str) -> bool {
    let decoded = percent_decode(path);
    decoded.iter().any(|&b| b == 0 || b == b'\\')
        || decoded.split(|&b| b == b'/').any(|part| part == b"..")
}

fn is_api(path: &str) -> bool {
    path == "/api" || path.starts_with("/api/")
}

/// An asset request: must exist, never answered with the page.
fn is_asset(path: &str) -> bool {
    path.starts_with("/_app/")
        || path
            .rsplit('/')
            .next()
            .is_some_and(|name| name.contains('.'))
}

pub async fn handler(Extension(app): Extension<StaticApp>, request: Request) -> Response {
    let path = request.uri().path();
    if is_api(path) || is_unsafe(path) {
        return ApiError::NotFound.into_response();
    }
    let service = if is_asset(path) {
        app.files_only
            .oneshot(request)
            .await
            .map(|response| response.map(Body::new))
    } else {
        app.with_fallback
            .oneshot(request)
            .await
            .map(|response| response.map(Body::new))
    };
    match service {
        Ok(response) => response,
        Err(error) => match error {},
    }
}
