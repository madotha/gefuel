//! Single sign-on with `OpenID` Connect: the authorization code flow with PKCE
//! (S256), `state` and `nonce`, done on the server.
//!
//! - Discovery happens on first use, not at startup, so the app starts while
//!   the provider is down. The discovery document and the provider's keys
//!   (JWKS) are kept for [`METADATA_TTL`]; after that the old ones are still
//!   used while one refresh runs in the background. An ID token signed with a
//!   key the app does not know yet fetches them again at once (key rotation),
//!   at most once per [`FORCED_REFRESH_INTERVAL`]. A failed discovery is
//!   remembered for [`FAILURE_TTL`]: while the provider is down, requests do
//!   not queue up behind one slow attempt after another.
//! - The ID token's signature (asymmetric algorithms only, keys from the
//!   provider's JWKS), issuer, audience (no other audiences), expiry and nonce
//!   are checked by `openidconnect`; `azp`, if present, must be our client ID.
//!   The access token is not used for anything.
//! - A flow that must prove a new sign-in at the provider (linking, step-up)
//!   asks for `prompt=login` and `max_age=0` and requires an `auth_time` at
//!   most [`MAX_AUTH_AGE_SECONDS`] old. A plain sign-in passes the provider's
//!   `auth_time` on: a silent sign-in (an old session at the provider) is no
//!   step-up.
//! - Outbound requests never follow redirects (no SSRF through a redirect),
//!   give up after [`HTTP_TIMEOUT`], read at most [`MAX_RESPONSE_BYTES`], and
//!   for an `https://` issuer go to `https://` addresses only.
//! - The provider only says who someone is; the identity is (issuer, subject).
//!   Email addresses and names from the provider are never used to find an
//!   account; a label (`preferred_username` or `email`) is kept for display.

use std::{
    sync::{Arc, Mutex},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use openidconnect::{
    AdditionalProviderMetadata, AuthType, AuthenticationFlow, AuthorizationCode,
    ClaimsVerificationError, ClientId, ClientSecret, CsrfToken, HttpRequest, HttpResponse,
    IssuerUrl, Nonce, PkceCodeChallenge, PkceCodeVerifier, ProviderMetadata, RedirectUrl,
    RequestTokenError, Scope, SignatureVerificationError, TokenResponse,
    core::{
        CoreAuthDisplay, CoreAuthPrompt, CoreClaimName, CoreClaimType, CoreClient,
        CoreClientAuthMethod, CoreGrantType, CoreIdTokenVerifier, CoreJsonWebKey,
        CoreJweContentEncryptionAlgorithm, CoreJweKeyManagementAlgorithm, CoreJwsSigningAlgorithm,
        CoreResponseMode, CoreResponseType, CoreSubjectIdentifierType,
    },
    http, reqwest,
};
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use tokio::time::Instant;

use crate::{config::OidcSettings, secret::Secret};

/// The redirect URI is `PUBLIC_URL` and this path.
pub const CALLBACK_PATH: &str = "/api/v1/auth/oidc/callback";
/// The discovery document and keys are fetched again after this time.
pub const METADATA_TTL: Duration = Duration::from_hours(1);
/// An unknown key in an ID token fetches the keys again, but not more often.
pub const FORCED_REFRESH_INTERVAL: Duration = Duration::from_secs(10);
/// A failed discovery is not tried again for this long.
pub const FAILURE_TTL: Duration = Duration::from_secs(15);
/// Each request to the provider (discovery, keys, token) ends after this.
pub const HTTP_TIMEOUT: Duration = Duration::from_secs(10);
/// Discovery (document and keys together) ends after this.
pub const DISCOVERY_TIMEOUT: Duration = Duration::from_secs(15);
/// Longest answer read from the provider.
pub const MAX_RESPONSE_BYTES: usize = 1024 * 1024;
/// A flow that needs a new sign-in at the provider accepts an `auth_time` at
/// most this old (and at most this far in the future: clock skew).
pub const MAX_AUTH_AGE_SECONDS: i64 = 60;
/// Scopes asked for. Only `openid` (the subject) is used to find the account;
/// see the module docs.
pub const SCOPES: [&str; 2] = ["profile", "email"];
/// Longest display label kept.
const LABEL_MAX: usize = 100;

/// Signature algorithms accepted for ID tokens: asymmetric only. An HMAC
/// signature (keyed with the client secret) or none at all is refused even if
/// the provider offers it.
const ALLOWED_ALGS: [CoreJwsSigningAlgorithm; 9] = [
    CoreJwsSigningAlgorithm::RsaSsaPkcs1V15Sha256,
    CoreJwsSigningAlgorithm::RsaSsaPkcs1V15Sha384,
    CoreJwsSigningAlgorithm::RsaSsaPkcs1V15Sha512,
    CoreJwsSigningAlgorithm::RsaSsaPssSha256,
    CoreJwsSigningAlgorithm::RsaSsaPssSha384,
    CoreJwsSigningAlgorithm::RsaSsaPssSha512,
    CoreJwsSigningAlgorithm::EcdsaP256Sha256,
    CoreJwsSigningAlgorithm::EcdsaP384Sha384,
    CoreJwsSigningAlgorithm::EdDsa,
];

/// The one discovery field beyond the standard ones that matters here
/// (RFC 9207): whether the provider always sends `iss` with its answer.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct IssParameter {
    #[serde(default)]
    authorization_response_iss_parameter_supported: bool,
}

impl AdditionalProviderMetadata for IssParameter {}

type Metadata = ProviderMetadata<
    IssParameter,
    CoreAuthDisplay,
    CoreClientAuthMethod,
    CoreClaimName,
    CoreClaimType,
    CoreGrantType,
    CoreJweContentEncryptionAlgorithm,
    CoreJweKeyManagementAlgorithm,
    CoreJsonWebKey,
    CoreResponseMode,
    CoreResponseType,
    CoreSubjectIdentifierType,
>;

/// What can go wrong with the provider. Logged as a reason, never with
/// tokens or codes.
#[derive(Debug, thiserror::Error)]
pub enum OidcError {
    /// Discovery, keys or the token endpoint could not be reached or answered
    /// nonsense.
    #[error("identity provider unavailable: {0}")]
    Unavailable(String),
    /// The token endpoint refused the code (expired, used, wrong verifier).
    #[error("code exchange refused: {0}")]
    Exchange(String),
    /// The answer or the ID token did not pass a check (issuer, signature,
    /// audience, expiry, nonce, `auth_time`), or the ID token is missing.
    #[error("invalid answer: {0}")]
    InvalidToken(String),
}

/// A started login: send the browser to `url`; keep the rest for the callback.
pub struct Started {
    pub url: String,
    pub state: Secret<String>,
    pub nonce: Secret<String>,
    pub pkce_verifier: Secret<String>,
}

/// Who the provider says the person is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Identity {
    pub issuer: String,
    pub subject: String,
}

/// A checked answer of the provider.
#[derive(Debug, Clone)]
pub struct Verified {
    pub identity: Identity,
    /// When the person last signed in at the provider (`auth_time`), if it
    /// says.
    pub auth_time: Option<OffsetDateTime>,
    /// `preferred_username` or `email`, for display only.
    pub label: Option<String>,
    /// The person's name (`name`), if the provider sends it: the display name
    /// of an account created at the first sign-in (`OIDC_SIGNUP=open`).
    pub name: Option<String>,
}

/// Whether the flow must prove a new sign-in at the provider (linking and
/// step-up) or may use the provider's existing session (a sign-in).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Freshness {
    Any,
    NewSignIn,
}

struct Cached {
    metadata: Metadata,
    fetched_at: Instant,
}

#[derive(Default)]
struct Cache {
    current: Option<Cached>,
    failed_at: Option<Instant>,
    last_forced: Option<Instant>,
    refreshing: bool,
}

/// What [`Oidc::metadata`] does, decided under the cache lock.
#[derive(Debug, PartialEq, Eq)]
enum Decision {
    /// Use the cached metadata.
    Use,
    /// Use the cached metadata and refresh it in the background.
    UseAndRefresh,
    /// The last attempt failed a moment ago.
    RecentlyFailed,
    /// Fetch now and wait for it.
    Fetch,
}

fn decide(cache: &Cache, now: Instant, force: bool) -> Decision {
    let recently_failed = cache
        .failed_at
        .is_some_and(|at| now.duration_since(at) < FAILURE_TTL);
    match &cache.current {
        Some(_) if force => {
            let recently_forced = cache
                .last_forced
                .is_some_and(|at| now.duration_since(at) < FORCED_REFRESH_INTERVAL);
            if recently_forced || recently_failed {
                Decision::Use
            } else {
                Decision::Fetch
            }
        }
        Some(cached) => {
            if now.duration_since(cached.fetched_at) < METADATA_TTL
                || cache.refreshing
                || recently_failed
            {
                Decision::Use
            } else {
                Decision::UseAndRefresh
            }
        }
        None if recently_failed => Decision::RecentlyFailed,
        None => Decision::Fetch,
    }
}

/// What a request to the provider can fail with.
#[derive(Debug, thiserror::Error)]
pub enum FetchError {
    #[error("refused: {0} is not https")]
    NotHttps(String),
    #[error("answer larger than {MAX_RESPONSE_BYTES} bytes")]
    TooLarge,
    #[error(transparent)]
    Request(#[from] reqwest::Error),
    #[error(transparent)]
    Http(#[from] http::Error),
}

/// The HTTP client for the provider: no redirects, timeouts, a size limit, and
/// `https://` only when the issuer is.
#[derive(Clone)]
struct Http {
    client: reqwest::Client,
    https_only: bool,
}

impl Http {
    /// For `openidconnect`: each request's future owns its client (the
    /// background refresh needs a `Send + 'static` future).
    fn caller(
        &self,
    ) -> impl Fn(
        HttpRequest,
    )
        -> std::pin::Pin<Box<dyn Future<Output = Result<HttpResponse, FetchError>> + Send>> {
        let http = self.clone();
        move |request| {
            let http = http.clone();
            Box::pin(async move { http.send(request).await })
        }
    }

    async fn send(&self, request: HttpRequest) -> Result<HttpResponse, FetchError> {
        if self.https_only && request.uri().scheme_str() != Some("https") {
            return Err(FetchError::NotHttps(request.uri().to_string()));
        }
        let (parts, body) = request.into_parts();
        let mut response = self
            .client
            .request(parts.method, parts.uri.to_string())
            .headers(parts.headers)
            .body(body)
            .send()
            .await?;
        if response
            .content_length()
            .is_some_and(|length| length > MAX_RESPONSE_BYTES as u64)
        {
            return Err(FetchError::TooLarge);
        }
        let mut body = Vec::new();
        while let Some(chunk) = response.chunk().await? {
            if body.len() + chunk.len() > MAX_RESPONSE_BYTES {
                return Err(FetchError::TooLarge);
            }
            body.extend_from_slice(&chunk);
        }
        let mut answer = http::Response::builder()
            .status(response.status())
            .body(body)?;
        *answer.headers_mut() = response.headers().clone();
        Ok(answer)
    }
}

/// The shared part: also used by the background refresh.
struct Shared {
    issuer: String,
    http: Http,
    cache: Mutex<Cache>,
    /// One fetch at a time; whoever waited for it uses its result.
    fetching: tokio::sync::Mutex<()>,
}

impl Shared {
    fn cache(&self) -> std::sync::MutexGuard<'_, Cache> {
        self.cache
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Fetches the discovery document and keys and stores them (or the failure).
    async fn fetch(&self) -> Result<Metadata, OidcError> {
        let result = self.discover().await;
        let mut cache = self.cache();
        match &result {
            Ok(metadata) => {
                cache.current = Some(Cached {
                    metadata: metadata.clone(),
                    fetched_at: Instant::now(),
                });
                cache.failed_at = None;
            }
            Err(error) => {
                tracing::warn!(%error, "single sign-on: discovery failed");
                cache.failed_at = Some(Instant::now());
            }
        }
        result
    }

    async fn discover(&self) -> Result<Metadata, OidcError> {
        let issuer = IssuerUrl::new(self.issuer.clone())
            .map_err(|error| OidcError::Unavailable(format!("issuer URL: {error}")))?;
        let http = self.http.caller();
        // Checks that the document names the same issuer.
        let metadata =
            tokio::time::timeout(DISCOVERY_TIMEOUT, Metadata::discover_async(issuer, &http))
                .await
                .map_err(|_| OidcError::Unavailable("discovery timed out".to_owned()))?
                .map_err(|error| OidcError::Unavailable(format!("discovery: {error}")))?;
        let endpoints = [
            Some(metadata.authorization_endpoint().as_str()),
            metadata.token_endpoint().map(|url| url.as_str()),
            Some(metadata.jwks_uri().as_str()),
        ];
        endpoints_allowed(self.http.https_only, endpoints.into_iter().flatten())
            .map_err(OidcError::Unavailable)?;
        Ok(metadata)
    }
}

/// With an `https://` issuer, the provider's endpoints must be `https://` too.
fn endpoints_allowed<'a>(
    https_only: bool,
    mut endpoints: impl Iterator<Item = &'a str>,
) -> Result<(), String> {
    match endpoints.find(|url| https_only && !url.starts_with("https://")) {
        Some(url) => Err(format!("endpoint is not https: {url}")),
        None => Ok(()),
    }
}

/// The configured provider, with its discovery document cached.
pub struct Oidc {
    settings: OidcSettings,
    redirect_uri: RedirectUrl,
    shared: Arc<Shared>,
}

impl Oidc {
    /// `None` when single sign-on is not configured.
    #[must_use]
    pub fn new(settings: Option<&OidcSettings>, public_url: &str) -> Option<Self> {
        let settings = settings?.clone();
        let redirect_uri = RedirectUrl::new(format!("{public_url}{CALLBACK_PATH}"))
            .expect("PUBLIC_URL is a valid origin");
        let client = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(HTTP_TIMEOUT)
            .connect_timeout(HTTP_TIMEOUT)
            .build()
            .expect("the HTTP client builds");
        let https_only = settings.issuer.starts_with("https://");
        Some(Self {
            shared: Arc::new(Shared {
                issuer: settings.issuer.clone(),
                http: Http { client, https_only },
                cache: Mutex::new(Cache::default()),
                fetching: tokio::sync::Mutex::new(()),
            }),
            settings,
            redirect_uri,
        })
    }

    /// The name for the sign-in button, if configured.
    #[must_use]
    pub fn name(&self) -> Option<&str> {
        self.settings.name.as_deref()
    }

    #[must_use]
    pub fn issuer(&self) -> &str {
        &self.settings.issuer
    }

    /// The discovery document and keys: cached, or fetched now. `force`: the
    /// keys may have changed (an unknown key ID); fetch unless that was done
    /// within [`FORCED_REFRESH_INTERVAL`].
    async fn metadata(&self, force: bool) -> Result<Metadata, OidcError> {
        let asked_at = Instant::now();
        {
            let mut cache = self.shared.cache();
            match decide(&cache, asked_at, force) {
                Decision::Use => {
                    return Ok(cache
                        .current
                        .as_ref()
                        .expect("decided on it")
                        .metadata
                        .clone());
                }
                Decision::UseAndRefresh => {
                    cache.refreshing = true;
                    let shared = Arc::clone(&self.shared);
                    tokio::spawn(async move {
                        let _fetching = shared.fetching.lock().await;
                        // A failure keeps the old metadata (and is remembered).
                        let _ = shared.fetch().await;
                        shared.cache().refreshing = false;
                    });
                    return Ok(cache
                        .current
                        .as_ref()
                        .expect("decided on it")
                        .metadata
                        .clone());
                }
                Decision::RecentlyFailed => {
                    return Err(OidcError::Unavailable(
                        "discovery failed a moment ago".to_owned(),
                    ));
                }
                Decision::Fetch => {
                    if force {
                        cache.last_forced = Some(asked_at);
                    }
                }
            }
        }
        let _fetching = self.shared.fetching.lock().await;
        // Someone else may have fetched (or failed) while this one waited.
        {
            let cache = self.shared.cache();
            if let Some(cached) = &cache.current
                && cached.fetched_at >= asked_at
            {
                return Ok(cached.metadata.clone());
            }
            if cache.failed_at.is_some_and(|at| at >= asked_at) {
                return Err(OidcError::Unavailable(
                    "discovery failed a moment ago".to_owned(),
                ));
            }
        }
        self.shared.fetch().await
    }

    /// Checks an ID token: signature with the provider's keys (asymmetric
    /// algorithms only), issuer, audience (our client ID), expiry; the nonce is
    /// passed to `claims`. For [`Freshness::NewSignIn`] also `auth_time`.
    fn verifier(&self, metadata: &Metadata, freshness: Freshness) -> CoreIdTokenVerifier<'static> {
        let verifier = CoreIdTokenVerifier::new_confidential_client(
            ClientId::new(self.settings.client_id.clone()),
            self.client_secret(),
            metadata.issuer().clone(),
            metadata.jwks().clone(),
        )
        .set_allowed_algs(ALLOWED_ALGS);
        match freshness {
            Freshness::Any => verifier,
            Freshness::NewSignIn => verifier.set_auth_time_verifier_fn(|auth_time| {
                let Some(auth_time) = auth_time else {
                    return Err("no auth_time, but a new sign-in was asked for".to_owned());
                };
                let age = unix_now() - auth_time.timestamp();
                if (-MAX_AUTH_AGE_SECONDS..=MAX_AUTH_AGE_SECONDS).contains(&age) {
                    Ok(())
                } else {
                    Err(format!(
                        "auth_time is {age} seconds old, a new sign-in was asked for"
                    ))
                }
            }),
        }
    }

    fn client_secret(&self) -> ClientSecret {
        ClientSecret::new(self.settings.client_secret.expose().clone())
    }

    /// A new flow: the address of the provider's sign-in page, with a fresh
    /// `state`, `nonce` and PKCE challenge. [`Freshness::NewSignIn`] asks the
    /// provider for a new sign-in (`prompt=login`, `max_age=0`).
    pub async fn start(&self, freshness: Freshness) -> Result<Started, OidcError> {
        let metadata = self.metadata(false).await?;
        let client = CoreClient::from_provider_metadata(
            metadata,
            ClientId::new(self.settings.client_id.clone()),
            Some(self.client_secret()),
        )
        .set_redirect_uri(self.redirect_uri.clone());
        let (challenge, verifier) = PkceCodeChallenge::new_random_sha256();
        let mut request = client
            .authorize_url(
                AuthenticationFlow::<CoreResponseType>::AuthorizationCode,
                CsrfToken::new_random,
                Nonce::new_random,
            )
            .set_pkce_challenge(challenge);
        for scope in SCOPES {
            request = request.add_scope(Scope::new(scope.to_owned()));
        }
        if freshness == Freshness::NewSignIn {
            request = request
                .add_prompt(CoreAuthPrompt::Login)
                .set_max_age(Duration::ZERO);
        }
        let (url, state, nonce) = request.url();
        Ok(Started {
            url: url.to_string(),
            state: Secret::new(state.secret().clone()),
            nonce: Secret::new(nonce.secret().clone()),
            pkce_verifier: Secret::new(verifier.secret().clone()),
        })
    }

    /// The callback: checks the answer's `iss` (RFC 9207), exchanges the code
    /// (with the PKCE verifier) and checks the ID token against the nonce of
    /// this flow.
    pub async fn finish(
        &self,
        code: &str,
        iss: Option<&str>,
        pkce_verifier: &str,
        nonce: &str,
        freshness: Freshness,
    ) -> Result<Verified, OidcError> {
        let metadata = self.metadata(false).await?;
        // RFC 9207: an issuer in the answer must be ours (mix-up attacks); a
        // provider that says it always sends one must have sent it.
        match iss {
            Some(iss) if iss != self.issuer() => {
                return Err(OidcError::InvalidToken(
                    "iss of the answer is another issuer".to_owned(),
                ));
            }
            None if metadata
                .additional_metadata()
                .authorization_response_iss_parameter_supported =>
            {
                return Err(OidcError::InvalidToken(
                    "iss missing in the answer".to_owned(),
                ));
            }
            _ => {}
        }
        let basic_auth = metadata
            .token_endpoint_auth_methods_supported()
            .is_none_or(|methods| {
                methods.contains(&CoreClientAuthMethod::ClientSecretBasic)
                    || !methods.contains(&CoreClientAuthMethod::ClientSecretPost)
            });
        let verified_with = metadata.clone();
        let mut client = CoreClient::from_provider_metadata(
            metadata,
            ClientId::new(self.settings.client_id.clone()),
            Some(self.client_secret()),
        )
        .set_redirect_uri(self.redirect_uri.clone());
        if !basic_auth {
            client = client.set_auth_type(AuthType::RequestBody);
        }
        let http = self.shared.http.caller();
        let response = client
            .exchange_code(AuthorizationCode::new(code.to_owned()))
            .map_err(|error| OidcError::Unavailable(format!("no token endpoint: {error}")))?
            .set_pkce_verifier(PkceCodeVerifier::new(pkce_verifier.to_owned()))
            .request_async(&http)
            .await
            .map_err(|error| match error {
                RequestTokenError::ServerResponse(response) => {
                    OidcError::Exchange(response.error().to_string())
                }
                other => OidcError::Unavailable(format!("token endpoint: {other}")),
            })?;
        let id_token = response
            .id_token()
            .ok_or_else(|| OidcError::InvalidToken("no ID token in the answer".to_owned()))?;
        let nonce = Nonce::new(nonce.to_owned());
        let verify = |metadata: &Metadata| {
            id_token
                .claims(&self.verifier(metadata, freshness), &nonce)
                .and_then(|claims| {
                    // `openidconnect` leaves `azp` alone; if present it must be us.
                    match claims.authorized_party() {
                        Some(azp) if **azp != self.settings.client_id => {
                            Err(ClaimsVerificationError::InvalidAudience(
                                "azp is another client".to_owned(),
                            ))
                        }
                        _ => Ok(claims),
                    }
                })
                .map(|claims| Verified {
                    identity: Identity {
                        issuer: claims.issuer().to_string(),
                        subject: claims.subject().to_string(),
                    },
                    auth_time: claims
                        .auth_time()
                        .and_then(|at| OffsetDateTime::from_unix_timestamp(at.timestamp()).ok()),
                    label: label(
                        claims
                            .preferred_username()
                            .map(|name| name.as_str())
                            .or_else(|| claims.email().map(|email| email.as_str())),
                    ),
                    name: label(
                        claims
                            .name()
                            .and_then(|name| name.get(None))
                            .map(|name| name.as_str()),
                    ),
                })
        };
        match verify(&verified_with) {
            Ok(verified) => Ok(verified),
            // A key the app does not know yet: the provider may have rotated
            // its keys. Fetch them again and check once more.
            Err(ClaimsVerificationError::SignatureVerification(
                SignatureVerificationError::NoMatchingKey,
            )) => {
                let metadata = self.metadata(true).await?;
                verify(&metadata).map_err(|error| OidcError::InvalidToken(error.to_string()))
            }
            Err(error) => Err(OidcError::InvalidToken(error.to_string())),
        }
    }
}

fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| {
            i64::try_from(since.as_secs()).unwrap_or(i64::MAX)
        })
}

/// A display label: printable characters only (no control or invisible
/// format characters), at most [`LABEL_MAX`].
fn label(value: Option<&str>) -> Option<String> {
    let cleaned: String = value?
        .chars()
        .filter(|c| !crate::text::is_hidden(*c))
        .take(LABEL_MAX)
        .collect();
    let cleaned = cleaned.trim();
    (!cleaned.is_empty()).then(|| cleaned.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cached(fetched_at: Instant) -> Cached {
        let metadata: Metadata = serde_json::from_value(serde_json::json!({
            "issuer": "https://id.example.org",
            "authorization_endpoint": "https://id.example.org/authorize",
            "jwks_uri": "https://id.example.org/jwks",
            "response_types_supported": ["code"],
            "subject_types_supported": ["public"],
            "id_token_signing_alg_values_supported": ["RS256"],
        }))
        .unwrap();
        Cached {
            metadata,
            fetched_at,
        }
    }

    #[test]
    fn the_cache_is_used_refreshed_in_the_background_and_failures_wait() {
        let start = Instant::now();
        let later = |d: Duration| start + d;
        // Nothing yet: fetch; a failure a moment ago: wait for FAILURE_TTL.
        let mut cache = Cache::default();
        assert_eq!(decide(&cache, start, false), Decision::Fetch);
        cache.failed_at = Some(start);
        assert_eq!(
            decide(&cache, later(Duration::from_secs(5)), false),
            Decision::RecentlyFailed
        );
        assert_eq!(decide(&cache, later(FAILURE_TTL), false), Decision::Fetch);

        // Fresh: used. Stale: used while one refresh runs.
        let mut cache = Cache {
            current: Some(cached(start)),
            ..Cache::default()
        };
        assert_eq!(
            decide(&cache, later(Duration::from_secs(60)), false),
            Decision::Use
        );
        let stale = later(METADATA_TTL + Duration::from_secs(1));
        assert_eq!(decide(&cache, stale, false), Decision::UseAndRefresh);
        cache.refreshing = true;
        assert_eq!(decide(&cache, stale, false), Decision::Use);
        cache.refreshing = false;
        cache.failed_at = Some(stale);
        assert_eq!(decide(&cache, stale, false), Decision::Use);

        // Forced (unknown key): fetched, but not again within the interval.
        let mut cache = Cache {
            current: Some(cached(start)),
            ..Cache::default()
        };
        assert_eq!(
            decide(&cache, later(Duration::from_secs(1)), true),
            Decision::Fetch
        );
        cache.last_forced = Some(later(Duration::from_secs(1)));
        assert_eq!(
            decide(&cache, later(Duration::from_secs(5)), true),
            Decision::Use
        );
        assert_eq!(
            decide(
                &cache,
                later(Duration::from_secs(1) + FORCED_REFRESH_INTERVAL),
                true
            ),
            Decision::Fetch
        );
    }

    #[test]
    fn an_https_issuer_needs_https_endpoints() {
        let endpoints = [
            "https://id.example.org/authorize",
            "http://id.example.org/jwks",
        ];
        assert!(endpoints_allowed(true, endpoints.into_iter()).is_err());
        assert!(endpoints_allowed(false, endpoints.into_iter()).is_ok());
        assert!(endpoints_allowed(true, ["https://id.example.org/token"].into_iter()).is_ok());
    }

    #[tokio::test]
    async fn the_client_refuses_http_for_an_https_issuer() {
        let http = Http {
            client: reqwest::Client::new(),
            https_only: true,
        };
        let request = http::Request::builder()
            .uri("http://127.0.0.1:9/jwks")
            .body(Vec::new())
            .unwrap();
        assert!(matches!(
            http.send(request).await,
            Err(FetchError::NotHttps(_))
        ));
    }

    #[test]
    fn labels_are_printable_and_short() {
        assert_eq!(label(None), None);
        assert_eq!(label(Some("  ")), None);
        assert_eq!(label(Some("dana\u{7}\n")).as_deref(), Some("dana"));
        assert_eq!(
            label(Some("\u{202e}dana\u{200b} k\u{2066}")).as_deref(),
            Some("dana k")
        );
        assert_eq!(label(Some(&"x".repeat(300))).unwrap().len(), LABEL_MAX);
    }
}
