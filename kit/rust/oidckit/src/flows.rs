use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use axum::Router;
use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::response::{Html, IntoResponse};
use axum::routing::get;
use serde::Deserialize;
use thiserror::Error;
use tokio::net::TcpListener;
use tokio::sync::{Mutex, oneshot};
use url::Url;

use crate::pkce::{PkcePair, random_urlsafe_token};
use crate::store::TokenSet;

#[derive(Debug, Error)]
pub enum OidcError {
    #[error("HTTP transport error: {0}")]
    Transport(String),
    #[error("invalid OIDC URL '{0}': {1}")]
    InvalidUrl(String, String),
    #[error("OIDC discovery failed ({status}): {body}")]
    DiscoveryFailed { status: u16, body: String },
    #[error("OIDC provider does not advertise required endpoint '{0}'")]
    UnsupportedFlow(&'static str),
    #[error("OAuth2 authorization error '{error}': {description}")]
    AuthorizationRejected { error: String, description: String },
    #[error("OIDC callback state mismatch (possible Login CSRF)")]
    StateMismatch,
    #[error("OIDC callback timed out before completion")]
    Timeout,
    #[error("token endpoint error ({status}, code={error}): {description}")]
    TokenExchangeFailed {
        status: u16,
        error: String,
        description: String,
    },
    #[error("device authorization expired before approval")]
    DeviceExpired,
    #[error("device authorization denied by user")]
    DeviceAccessDenied,
    #[error("failed to bind localhost loopback listener: {0}")]
    LoopbackBind(String),
}

/// Subset of OIDC Discovery metadata (`/.well-known/openid-configuration`).
#[derive(Debug, Clone, Deserialize)]
pub struct OidcDiscovery {
    pub issuer: String,
    pub authorization_endpoint: String,
    pub token_endpoint: String,
    #[serde(default)]
    pub device_authorization_endpoint: Option<String>,
    #[serde(default)]
    pub end_session_endpoint: Option<String>,
    #[serde(default)]
    pub jwks_uri: Option<String>,
}

/// Fetches OIDC discovery metadata from `<issuer>/.well-known/openid-configuration`.
pub async fn fetch_discovery(
    client: &reqwest::Client,
    issuer_url: &str,
) -> Result<OidcDiscovery, OidcError> {
    let base = issuer_url.trim_end_matches('/');
    let url = format!("{base}/.well-known/openid-configuration");
    let resp = client
        .get(&url)
        .send()
        .await
        .map_err(|e| OidcError::Transport(e.to_string()))?;
    let status = resp.status().as_u16();
    let text = resp
        .text()
        .await
        .map_err(|e| OidcError::Transport(e.to_string()))?;
    if !(200..300).contains(&status) {
        return Err(OidcError::DiscoveryFailed { status, body: text });
    }
    serde_json::from_str(&text).map_err(|e| OidcError::DiscoveryFailed {
        status,
        body: e.to_string(),
    })
}

/// Parameters for starting an RFC 8252 PKCE loopback authorization session.
#[derive(Debug, Clone)]
pub struct LoopbackAuthParams {
    pub authorization_endpoint: String,
    pub client_id: String,
    pub scopes: Vec<String>,
    pub callback_path: String,
}

/// Active RFC 8252 loopback session holding the ephemeral localhost listener, PKCE verifier, and URL.
pub struct LoopbackAuthSession {
    pub authorize_url: String,
    pub redirect_uri: String,
    pub pkce: PkcePair,
    pub state: String,
    pub nonce: String,
    callback_rx: oneshot::Receiver<Result<String, OidcError>>,
    shutdown_tx: Option<oneshot::Sender<()>>,
}

type CallbackSender = Arc<Mutex<Option<oneshot::Sender<Result<String, OidcError>>>>>;

#[derive(Clone)]
struct CallbackState {
    expected_state: String,
    tx: CallbackSender,
}

impl LoopbackAuthSession {
    /// Binds an ephemeral `127.0.0.1:0` HTTP listener and builds the PKCE `S256` authorization URL.
    pub async fn start(params: LoopbackAuthParams) -> Result<Self, OidcError> {
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .map_err(|e| OidcError::LoopbackBind(e.to_string()))?;
        let addr: SocketAddr = listener
            .local_addr()
            .map_err(|e| OidcError::LoopbackBind(e.to_string()))?;

        let callback_path = if params.callback_path.starts_with('/') {
            params.callback_path
        } else {
            format!("/{}", params.callback_path)
        };
        let redirect_uri = format!("http://127.0.0.1:{}{}", addr.port(), callback_path);

        let pkce = PkcePair::generate();
        let state = random_urlsafe_token(24);
        let nonce = random_urlsafe_token(24);
        let scope = if params.scopes.is_empty() {
            "openid profile email".to_owned()
        } else {
            params.scopes.join(" ")
        };

        let mut url = Url::parse(&params.authorization_endpoint)
            .map_err(|e| OidcError::InvalidUrl(params.authorization_endpoint, e.to_string()))?;
        url.query_pairs_mut()
            .append_pair("response_type", "code")
            .append_pair("client_id", &params.client_id)
            .append_pair("redirect_uri", &redirect_uri)
            .append_pair("scope", &scope)
            .append_pair("state", &state)
            .append_pair("nonce", &nonce)
            .append_pair("code_challenge", &pkce.challenge)
            .append_pair("code_challenge_method", "S256");

        let (callback_tx, callback_rx) = oneshot::channel();
        let (shutdown_tx, shutdown_rx) = oneshot::channel::<()>();
        let cb_state = CallbackState {
            expected_state: state.clone(),
            tx: Arc::new(Mutex::new(Some(callback_tx))),
        };

        let app = Router::new()
            .route(&callback_path, get(handle_loopback_callback))
            .with_state(cb_state);

        tokio::spawn(async move {
            let _ = axum::serve(listener, app)
                .with_graceful_shutdown(async move {
                    let _ = shutdown_rx.await;
                })
                .await;
        });

        Ok(Self {
            authorize_url: url.to_string(),
            redirect_uri,
            pkce,
            state,
            nonce,
            callback_rx,
            shutdown_tx: Some(shutdown_tx),
        })
    }

    /// Waits up to `timeout` for the browser redirect callback and returns the verified authorization code.
    pub async fn wait_for_code(mut self, timeout: Duration) -> Result<String, OidcError> {
        let result = match tokio::time::timeout(timeout, &mut self.callback_rx).await {
            Ok(Ok(res)) => res,
            Ok(Err(_)) => Err(OidcError::Timeout),
            Err(_) => Err(OidcError::Timeout),
        };
        if let Some(tx) = self.shutdown_tx.take() {
            let _ = tx.send(());
        }
        result
    }
}

impl Drop for LoopbackAuthSession {
    fn drop(&mut self) {
        if let Some(tx) = self.shutdown_tx.take() {
            let _ = tx.send(());
        }
    }
}

async fn handle_loopback_callback(
    State(state): State<CallbackState>,
    Query(params): Query<HashMap<String, String>>,
) -> impl IntoResponse {
    if let Some(err_code) = params.get("error") {
        let description = params
            .get("error_description")
            .cloned()
            .unwrap_or_else(|| "authorization failed".to_owned());
        if let Some(tx) = state.tx.lock().await.take() {
            let _ = tx.send(Err(OidcError::AuthorizationRejected {
                error: err_code.clone(),
                description,
            }));
        }
        return (
            StatusCode::BAD_REQUEST,
            Html(
                "<h1>Authentication cancelled</h1><p>You may close this tab and return to your terminal.</p>",
            ),
        );
    }

    let returned_state = params.get("state").map(String::as_str).unwrap_or("");
    if returned_state != state.expected_state {
        if let Some(tx) = state.tx.lock().await.take() {
            let _ = tx.send(Err(OidcError::StateMismatch));
        }
        return (
            StatusCode::BAD_REQUEST,
            Html(
                "<h1>Authentication rejected</h1><p>State validation failed. Please retry from your terminal.</p>",
            ),
        );
    }

    let Some(code) = params.get("code").filter(|c| !c.trim().is_empty()).cloned() else {
        if let Some(tx) = state.tx.lock().await.take() {
            let _ = tx.send(Err(OidcError::AuthorizationRejected {
                error: "missing_code".to_owned(),
                description: "callback did not include an authorization code".to_owned(),
            }));
        }
        return (
            StatusCode::BAD_REQUEST,
            Html("<h1>Authentication incomplete</h1><p>Missing authorization code.</p>"),
        );
    };

    if let Some(tx) = state.tx.lock().await.take() {
        let _ = tx.send(Ok(code));
    }
    (
        StatusCode::OK,
        Html(
            "<h1>Authentication complete</h1><p>You may close this tab and return to your terminal.</p>",
        ),
    )
}

#[derive(Debug, Deserialize)]
struct RawTokenResponse {
    access_token: String,
    #[serde(default)]
    refresh_token: Option<String>,
    #[serde(default)]
    id_token: Option<String>,
    #[serde(default)]
    token_type: Option<String>,
    #[serde(default)]
    expires_in: Option<u64>,
}

#[derive(Debug, Deserialize)]
struct RawOAuthError {
    #[serde(default)]
    error: String,
    #[serde(default)]
    error_description: String,
}

fn raw_to_token_set(raw: RawTokenResponse) -> TokenSet {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    TokenSet {
        access_token: raw.access_token,
        refresh_token: raw.refresh_token,
        id_token: raw.id_token,
        token_type: raw.token_type.unwrap_or_else(|| "Bearer".to_owned()),
        expires_at_epoch_secs: raw.expires_in.map(|secs| now.saturating_add(secs)),
    }
}

async fn post_token_form(
    client: &reqwest::Client,
    token_endpoint: &str,
    form: &[(&str, &str)],
) -> Result<TokenSet, OidcError> {
    let resp = client
        .post(token_endpoint)
        .form(form)
        .send()
        .await
        .map_err(|e| OidcError::Transport(e.to_string()))?;
    let status = resp.status().as_u16();
    let text = resp
        .text()
        .await
        .map_err(|e| OidcError::Transport(e.to_string()))?;
    if (200..300).contains(&status) {
        let parsed: RawTokenResponse =
            serde_json::from_str(&text).map_err(|e| OidcError::TokenExchangeFailed {
                status,
                error: "invalid_response".to_owned(),
                description: e.to_string(),
            })?;
        return Ok(raw_to_token_set(parsed));
    }
    let oauth_err = serde_json::from_str::<RawOAuthError>(&text).unwrap_or(RawOAuthError {
        error: "token_error".to_owned(),
        error_description: text,
    });
    Err(OidcError::TokenExchangeFailed {
        status,
        error: oauth_err.error,
        description: oauth_err.error_description,
    })
}

/// Exchanges a PKCE authorization code for a `TokenSet`.
pub async fn exchange_authorization_code(
    client: &reqwest::Client,
    token_endpoint: &str,
    client_id: &str,
    code: &str,
    redirect_uri: &str,
    code_verifier: &str,
) -> Result<TokenSet, OidcError> {
    post_token_form(
        client,
        token_endpoint,
        &[
            ("grant_type", "authorization_code"),
            ("client_id", client_id),
            ("code", code),
            ("redirect_uri", redirect_uri),
            ("code_verifier", code_verifier),
        ],
    )
    .await
}

/// Refreshes a `TokenSet` using an OAuth 2.0 `refresh_token`.
pub async fn refresh_access_token(
    client: &reqwest::Client,
    token_endpoint: &str,
    client_id: &str,
    refresh_token: &str,
) -> Result<TokenSet, OidcError> {
    post_token_form(
        client,
        token_endpoint,
        &[
            ("grant_type", "refresh_token"),
            ("client_id", client_id),
            ("refresh_token", refresh_token),
        ],
    )
    .await
}

/// Exchanges direct username/password credentials (for local dev/automated verification only).
pub async fn exchange_password_grant(
    client: &reqwest::Client,
    token_endpoint: &str,
    client_id: &str,
    username: &str,
    password: &str,
    scopes: &[String],
) -> Result<TokenSet, OidcError> {
    let scope = if scopes.is_empty() {
        "openid profile email".to_owned()
    } else {
        scopes.join(" ")
    };
    post_token_form(
        client,
        token_endpoint,
        &[
            ("grant_type", "password"),
            ("client_id", client_id),
            ("username", username),
            ("password", password),
            ("scope", &scope),
        ],
    )
    .await
}

/// RFC 8628 Device Authorization Grant prompt data returned by the IdP.
#[derive(Debug, Clone, Deserialize)]
pub struct DeviceAuthorization {
    pub device_code: String,
    pub user_code: String,
    pub verification_uri: String,
    #[serde(default)]
    pub verification_uri_complete: Option<String>,
    pub expires_in: u64,
    #[serde(default = "default_device_interval")]
    pub interval: u64,
}

fn default_device_interval() -> u64 {
    5
}

/// Initiates an RFC 8628 Device Authorization Grant request (with optional PKCE `S256` challenge).
pub async fn request_device_authorization(
    client: &reqwest::Client,
    device_endpoint: &str,
    client_id: &str,
    scopes: &[String],
    pkce: Option<&PkcePair>,
) -> Result<DeviceAuthorization, OidcError> {
    let scope = if scopes.is_empty() {
        "openid profile email".to_owned()
    } else {
        scopes.join(" ")
    };
    let mut form: Vec<(&str, &str)> = vec![("client_id", client_id), ("scope", scope.as_str())];
    if let Some(pair) = pkce {
        form.push(("code_challenge", pair.challenge.as_str()));
        form.push(("code_challenge_method", "S256"));
    }
    let resp = client
        .post(device_endpoint)
        .form(&form)
        .send()
        .await
        .map_err(|e| OidcError::Transport(e.to_string()))?;
    let status = resp.status().as_u16();
    let text = resp
        .text()
        .await
        .map_err(|e| OidcError::Transport(e.to_string()))?;
    if !(200..300).contains(&status) {
        let oauth_err = serde_json::from_str::<RawOAuthError>(&text).unwrap_or(RawOAuthError {
            error: "device_auth_error".to_owned(),
            error_description: text,
        });
        return Err(OidcError::TokenExchangeFailed {
            status,
            error: oauth_err.error,
            description: oauth_err.error_description,
        });
    }
    serde_json::from_str(&text).map_err(|e| OidcError::TokenExchangeFailed {
        status,
        error: "invalid_response".to_owned(),
        description: e.to_string(),
    })
}

/// Polls the token endpoint for an RFC 8628 Device Authorization Grant until approval, denial, or expiry.
pub async fn poll_device_token(
    client: &reqwest::Client,
    token_endpoint: &str,
    client_id: &str,
    device_auth: &DeviceAuthorization,
    pkce: Option<&PkcePair>,
    initial_interval: Option<Duration>,
) -> Result<TokenSet, OidcError> {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(device_auth.expires_in.max(1));
    let mut interval =
        initial_interval.unwrap_or_else(|| Duration::from_secs(device_auth.interval.max(1)));

    let mut form: Vec<(&str, &str)> = vec![
        ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
        ("client_id", client_id),
        ("device_code", &device_auth.device_code),
    ];
    if let Some(pair) = pkce {
        form.push(("code_verifier", pair.verifier.as_str()));
    }

    loop {
        if tokio::time::Instant::now() >= deadline {
            return Err(OidcError::DeviceExpired);
        }

        match post_token_form(client, token_endpoint, &form).await {
            Ok(tokens) => return Ok(tokens),
            Err(OidcError::TokenExchangeFailed { error, .. })
                if error == "authorization_pending" =>
            {
                tokio::time::sleep(interval).await;
            }
            Err(OidcError::TokenExchangeFailed { error, .. }) if error == "slow_down" => {
                interval += Duration::from_secs(5);
                tokio::time::sleep(interval).await;
            }
            Err(OidcError::TokenExchangeFailed { error, .. }) if error == "access_denied" => {
                return Err(OidcError::DeviceAccessDenied);
            }
            Err(OidcError::TokenExchangeFailed { error, .. }) if error == "expired_token" => {
                return Err(OidcError::DeviceExpired);
            }
            Err(other) => return Err(other),
        }
    }
}
