//! Keys with which another program reads from Gefuel, instead of a session.
//!
//! - `gfl_<prefix>_<secret>`: 8 characters to recognise the key in the list, and 32 random bytes. The database
//!   holds only the SHA-256 of the whole.
//! - Closed by default: a key reaches the routes of [`KeyKind::allows`] with `GET`, and nothing else. A new route of
//!   the API is closed to keys until it is written down here.

use axum::http::{HeaderMap, Method, header};
use sha2::{Digest, Sha256};

use crate::{auth::session::Token, error::ApiError, secret::Secret};

const MARK: &str = "gfl_";
const PREFIX_CHARS: usize = 8;

/// The numbers of one vehicle for a dashboard.
pub const WIDGET_ROUTE: &str = "/api/v1/widget";

/// What a key that reads everything may ask for. Left out on purpose: the account, devices and keys, invitations and
/// members, the inbox, imports, the whole backup, photos, the map, and the administration.
pub const READ_ROUTES: &[&str] = &[
    "/api/v1/vehicles",
    "/api/v1/vehicles/{vehicle_id}",
    "/api/v1/vehicles/{vehicle_id}/plates",
    "/api/v1/vehicles/{vehicle_id}/fuel-stops",
    "/api/v1/vehicles/{vehicle_id}/fuel-stops/months",
    "/api/v1/vehicles/{vehicle_id}/fuel-stops/{stop_id}",
    "/api/v1/vehicles/{vehicle_id}/costs/years",
    "/api/v1/vehicles/{vehicle_id}/costs/{cost_id}",
    "/api/v1/vehicles/{vehicle_id}/history",
    "/api/v1/vehicles/{vehicle_id}/history/months",
    "/api/v1/vehicles/{vehicle_id}/plans",
    "/api/v1/vehicles/{vehicle_id}/plans/{plan_id}",
    "/api/v1/vehicles/{vehicle_id}/stations",
    "/api/v1/vehicles/{vehicle_id}/summary",
    "/api/v1/vehicles/{vehicle_id}/years",
    "/api/v1/vehicles/{vehicle_id}/stats/consumption",
    "/api/v1/vehicles/{vehicle_id}/stats/distance",
    "/api/v1/vehicles/{vehicle_id}/stats/fuel-costs",
    "/api/v1/vehicles/{vehicle_id}/stats/price",
    "/api/v1/vehicles/{vehicle_id}/stats/savings",
    "/api/v1/vehicles/{vehicle_id}/stats/stations",
    "/api/v1/vehicles/{vehicle_id}/stats/stops",
    "/api/v1/vehicles/{vehicle_id}/export.csv",
    "/api/v1/vehicles/{vehicle_id}/export-costs.csv",
];

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, utoipa::ToSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum KeyKind {
    /// Only `GET /widget`: a few numbers of one vehicle.
    Widget,
    /// The vehicles with their fuel stops, costs, plans, stations and statistics.
    Read,
}

impl KeyKind {
    /// As stored and sent by the API.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Widget => "widget",
            Self::Read => "read",
        }
    }

    #[must_use]
    pub fn parse(stored: &str) -> Option<Self> {
        match stored {
            "widget" => Some(Self::Widget),
            "read" => Some(Self::Read),
            _ => None,
        }
    }

    /// Whether a key of this kind may call the route (its template).
    #[must_use]
    pub fn allows(self, method: &Method, route: &str) -> bool {
        // HEAD is answered by GET routes and changes nothing either.
        (*method == Method::GET || *method == Method::HEAD)
            && match self {
                Self::Widget => route == WIDGET_ROUTE,
                Self::Read => READ_ROUTES.contains(&route),
            }
    }
}

/// A key as it travels in the header.
#[derive(Debug, Clone)]
pub struct AccessKey {
    prefix: String,
    whole: Secret<String>,
}

impl AccessKey {
    #[must_use]
    pub fn generate() -> Self {
        let prefix = format!("{:08x}", rand::random::<u32>());
        let whole = format!("{MARK}{prefix}_{}", Token::generate().expose());
        Self {
            prefix,
            whole: Secret::new(whole),
        }
    }

    /// Accepts only the exact shape we issue.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        let (prefix, secret) = value.strip_prefix(MARK)?.split_once('_')?;
        let known = prefix.len() == PREFIX_CHARS
            && prefix.bytes().all(|b| b.is_ascii_hexdigit())
            && Token::parse(secret).is_some();
        known.then(|| Self {
            prefix: prefix.to_owned(),
            whole: Secret::new(value.to_owned()),
        })
    }

    #[must_use]
    pub fn prefix(&self) -> &str {
        &self.prefix
    }

    /// What the database stores and looks up.
    #[must_use]
    pub fn hash(&self) -> Vec<u8> {
        Sha256::digest(self.whole.expose().as_bytes()).to_vec()
    }

    /// The key itself, for the one answer that hands it to its person. Never logged or stored.
    #[must_use]
    pub fn expose(&self) -> &str {
        self.whole.expose()
    }
}

/// The key of a request. Only what begins like one of ours counts: a proxy in front may add an `Authorization` of its
/// own, and the app has to go on working behind it. `401` for a key that is none, and for one beside a session cookie:
/// no program of ours sends both, and it must not be a guess who is asking.
pub fn from_headers(headers: &HeaderMap, has_cookie: bool) -> Result<Option<AccessKey>, ApiError> {
    let mut found = None;
    for value in headers.get_all(header::AUTHORIZATION) {
        let Some((scheme, value)) = value.to_str().ok().and_then(|text| text.split_once(' '))
        else {
            continue;
        };
        let value = value.trim();
        if !scheme.eq_ignore_ascii_case("bearer") || !value.starts_with(MARK) {
            continue;
        }
        if has_cookie || found.is_some() {
            return Err(ApiError::Unauthorized);
        }
        found = Some(AccessKey::parse(value).ok_or(ApiError::Unauthorized)?);
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn headers(values: &[&str]) -> HeaderMap {
        let mut map = HeaderMap::new();
        for value in values {
            map.append(header::AUTHORIZATION, value.parse().unwrap());
        }
        map
    }

    #[test]
    fn a_new_key_is_read_back_and_never_printed() {
        let key = AccessKey::generate();
        let text = key.expose().to_owned();
        assert_eq!(text.len(), 4 + 8 + 1 + 43);
        let read = AccessKey::parse(&text).unwrap();
        assert_eq!((read.hash(), read.prefix()), (key.hash(), key.prefix()));
        assert_ne!(AccessKey::generate().hash(), key.hash());
        let secret = &text[13..];
        assert!(!format!("{key:?}").contains(secret));
    }

    #[test]
    fn only_our_shape_is_a_key() {
        let text = AccessKey::generate().expose().to_owned();
        for wrong in [
            "",
            "gfl_",
            "gfl_12345678_",
            &text[1..],
            &text[..text.len() - 1],
            &format!("{text}x"),
            &text.replacen("gfl_", "gfl_z", 1),
        ] {
            assert!(AccessKey::parse(wrong).is_none(), "{wrong}");
        }
    }

    #[test]
    fn what_a_proxy_adds_is_no_key_and_a_cookie_beside_one_is_refused() {
        let key = format!("Bearer {}", AccessKey::generate().expose());
        assert!(from_headers(&headers(&[]), true).unwrap().is_none());
        for other in ["Basic Z2ZsXw==", "Bearer eyJhbGciOi.x.y", "Bearer", ""] {
            assert!(from_headers(&headers(&[other]), true).unwrap().is_none());
        }
        assert!(from_headers(&headers(&[&key]), false).unwrap().is_some());
        let lower = key.replacen("Bearer", "bearer", 1);
        assert!(from_headers(&headers(&[&lower]), false).unwrap().is_some());
        assert!(from_headers(&headers(&[&key]), true).is_err());
        assert!(from_headers(&headers(&[&key, &key]), false).is_err());
        assert!(from_headers(&headers(&["Bearer gfl_x"]), false).is_err());
    }
}
