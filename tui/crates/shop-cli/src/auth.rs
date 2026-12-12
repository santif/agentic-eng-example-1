//! OIDC authentication flows (PKCE loopback, RFC 8628 Device Flow, token refresh, and role resolution).
//! @implements ADR-0015, ADR-0016

use std::process::Command;
use std::time::Duration;

use oidckit::{
    DeviceAuthorization, IdentityClaims, LoopbackAuthParams, LoopbackAuthSession, OidcError,
    PkcePair, TokenSet, TokenStore, TokenStoreError, exchange_authorization_code,
    exchange_password_grant, fetch_discovery, parse_identity_claims, poll_device_token,
    refresh_access_token, request_device_authorization,
};
use serde::Serialize;
use shop_api_client::GatewayEndpoints;
use thiserror::Error;

use crate::config::ProfileConfig;

/// The four canonical domain actor roles supported by The Shop gateways.
pub const ACTOR_ROLES: [&str; 4] = ["customer", "merchandiser", "picker", "carrier"];

#[derive(Debug, Error)]
pub enum AuthError {
    #[error("not authenticated: no stored token for profile '{0}'. Run `the-shop login`.")]
    NotAuthenticated(String),
    #[error("OIDC authentication error: {0}")]
    Oidc(#[from] OidcError),
    #[error("token storage error: {0}")]
    Store(#[from] TokenStoreError),
    #[error("failed to inspect JWT claims: {0}")]
    Claims(String),
    #[error("HTTP client error: {0}")]
    Http(String),
}

/// Authenticated session summary exposed by `whoami` and used by TUI role selection.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SessionInfo {
    pub profile: String,
    pub subject: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub email: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preferred_username: Option<String>,
    pub roles: Vec<String>,
    pub authorized_roles: Vec<String>,
    pub available_command_groups: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expires_at: Option<u64>,
    pub endpoints: GatewayEndpoints,
}

/// Extracts `IdentityClaims` from a raw JWT using the profile's configured role claim plus fallbacks.
pub fn inspect_token(token: &str, profile: &ProfileConfig) -> Result<IdentityClaims, AuthError> {
    let candidates = [
        profile.role_claim.as_str(),
        "roles",
        "realm_access.roles",
        "role",
    ];
    parse_identity_claims(token, &candidates).map_err(|e| AuthError::Claims(e.to_string()))
}

/// Filters JWT roles down to recognized domain actor roles in deterministic order.
pub fn filter_actor_roles(raw_roles: &[String]) -> Vec<String> {
    ACTOR_ROLES
        .iter()
        .filter(|actor| raw_roles.iter().any(|r| r == **actor))
        .map(|s| (*s).to_owned())
        .collect()
}

/// Maps authorized domain actor roles to enabled CLI command groups.
pub fn command_groups_for_roles(actor_roles: &[String]) -> Vec<String> {
    let mut groups = Vec::new();
    for role in actor_roles {
        let to_add: &[&str] = match role.as_str() {
            "customer" => &["orders", "catalogue"],
            "merchandiser" => &["products"],
            "picker" => &["picking"],
            "carrier" => &["shipments"],
            _ => &[],
        };
        for g in to_add {
            if !groups.iter().any(|existing| existing == g) {
                groups.push((*g).to_owned());
            }
        }
    }
    groups
}

/// Builds a `SessionInfo` view from a token and profile.
pub fn build_session_info(
    profile_name: &str,
    profile: &ProfileConfig,
    token: &str,
) -> Result<SessionInfo, AuthError> {
    let claims = inspect_token(token, profile)?;
    let authorized_roles = filter_actor_roles(&claims.roles);
    let available_command_groups = command_groups_for_roles(&authorized_roles);
    Ok(SessionInfo {
        profile: profile_name.to_owned(),
        subject: claims.subject,
        email: claims.email,
        preferred_username: claims.preferred_username,
        roles: claims.roles,
        authorized_roles,
        available_command_groups,
        expires_at: claims.expires_at,
        endpoints: profile.endpoints.clone(),
    })
}

/// Detects headless/SSH environments where Device Authorization Grant should be preferred over browser loopback.
pub fn prefer_device_flow(explicit_flag: bool) -> bool {
    explicit_flag
        || std::env::var_os("SSH_CONNECTION").is_some()
        || std::env::var_os("SSH_TTY").is_some()
}

/// Best-effort portable browser launcher (never fails the login flow if unavailable).
pub fn try_open_browser(url: &str) -> bool {
    #[cfg(target_os = "macos")]
    let cmd = Command::new("open").arg(url).status();
    #[cfg(target_os = "windows")]
    let cmd = Command::new("cmd").args(["/C", "start", "", url]).status();
    #[cfg(all(not(target_os = "macos"), not(target_os = "windows")))]
    let cmd = Command::new("xdg-open").arg(url).status();

    cmd.map(|s| s.success()).unwrap_or(false)
}

fn build_http_client() -> Result<reqwest::Client, AuthError> {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(20))
        .build()
        .map_err(|e| AuthError::Http(e.to_string()))
}

/// Executes interactive OAuth2 PKCE loopback login (RFC 8252).
pub async fn login_pkce_loopback<F>(
    profile_name: &str,
    profile: &ProfileConfig,
    store: &dyn TokenStore,
    on_authorize_url: F,
) -> Result<TokenSet, AuthError>
where
    F: FnOnce(&str, bool),
{
    let client = build_http_client()?;
    let disc = fetch_discovery(&client, &profile.issuer_url).await?;
    let session = LoopbackAuthSession::start(LoopbackAuthParams {
        authorization_endpoint: disc.authorization_endpoint,
        client_id: profile.client_id.clone(),
        scopes: profile.scopes.clone(),
        callback_path: "/callback".to_owned(),
    })
    .await?;

    let opened = try_open_browser(&session.authorize_url);
    on_authorize_url(&session.authorize_url, opened);

    let redirect_uri = session.redirect_uri.clone();
    let verifier = session.pkce.verifier.clone();
    let code = session.wait_for_code(Duration::from_secs(180)).await?;
    let tokens = exchange_authorization_code(
        &client,
        &disc.token_endpoint,
        &profile.client_id,
        &code,
        &redirect_uri,
        &verifier,
    )
    .await?;
    store.save(profile_name, &tokens)?;
    Ok(tokens)
}

/// Executes RFC 8628 Device Authorization Grant login for headless/SSH terminals.
pub async fn login_device_flow<F>(
    profile_name: &str,
    profile: &ProfileConfig,
    store: &dyn TokenStore,
    on_device_prompt: F,
) -> Result<TokenSet, AuthError>
where
    F: FnOnce(&DeviceAuthorization),
{
    let client = build_http_client()?;
    let disc = fetch_discovery(&client, &profile.issuer_url).await?;
    let device_endpoint = disc
        .device_authorization_endpoint
        .ok_or(OidcError::UnsupportedFlow("device_authorization_endpoint"))?;
    let pkce = PkcePair::generate();
    let device_auth = request_device_authorization(
        &client,
        &device_endpoint,
        &profile.client_id,
        &profile.scopes,
        Some(&pkce),
    )
    .await?;
    on_device_prompt(&device_auth);
    let tokens = poll_device_token(
        &client,
        &disc.token_endpoint,
        &profile.client_id,
        &device_auth,
        Some(&pkce),
        None,
    )
    .await?;
    store.save(profile_name, &tokens)?;
    Ok(tokens)
}

/// Executes direct username/password grant (for local dev/CI automation against Keycloak dev realm).
pub async fn login_password_grant(
    profile_name: &str,
    profile: &ProfileConfig,
    store: &dyn TokenStore,
    username: &str,
    password: &str,
) -> Result<TokenSet, AuthError> {
    let client = build_http_client()?;
    let disc = fetch_discovery(&client, &profile.issuer_url).await?;
    let tokens = exchange_password_grant(
        &client,
        &disc.token_endpoint,
        &profile.client_id,
        username,
        password,
        &profile.scopes,
    )
    .await?;
    store.save(profile_name, &tokens)?;
    Ok(tokens)
}

/// Resolves an active bearer access token from explicit override or `TokenStore`, refreshing silently if expired.
pub async fn resolve_access_token(
    explicit_token: Option<&str>,
    profile_name: &str,
    profile: &ProfileConfig,
    store: &dyn TokenStore,
) -> Result<String, AuthError> {
    if let Some(tok) = explicit_token.filter(|s| !s.trim().is_empty()) {
        return Ok(tok.trim().to_owned());
    }
    let Some(tokens) = store.load(profile_name)? else {
        return Err(AuthError::NotAuthenticated(profile_name.to_owned()));
    };
    if !tokens.is_expired_now(30) {
        return Ok(tokens.access_token);
    }
    let Some(refresh_tok) = tokens.refresh_token.as_deref() else {
        return Err(AuthError::NotAuthenticated(profile_name.to_owned()));
    };
    let client = build_http_client()?;
    let disc = fetch_discovery(&client, &profile.issuer_url).await?;
    let refreshed = refresh_access_token(
        &client,
        &disc.token_endpoint,
        &profile.client_id,
        refresh_tok,
    )
    .await?;
    store.save(profile_name, &refreshed)?;
    Ok(refreshed.access_token)
}
