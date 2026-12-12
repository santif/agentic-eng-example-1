//! Project-agnostic OIDC native client toolkit supporting discovery, RFC 8252 PKCE loopback,
//! RFC 8628 Device Authorization Grant, JWT role claim extraction, and pluggable token storage.

pub mod claims;
pub mod flows;
pub mod pkce;
pub mod store;

pub use claims::{
    ClaimsError, IdentityClaims, decode_unverified_jwt_claims, extract_claim_value,
    extract_roles_from_claims, parse_identity_claims,
};
pub use flows::{
    DeviceAuthorization, LoopbackAuthParams, LoopbackAuthSession, OidcDiscovery, OidcError,
    exchange_authorization_code, exchange_password_grant, fetch_discovery, poll_device_token,
    refresh_access_token, request_device_authorization,
};
pub use pkce::{PkcePair, random_urlsafe_token};
#[cfg(feature = "os-keyring")]
pub use store::KeyringTokenStore;
pub use store::{FileTokenStore, MemoryTokenStore, TokenSet, TokenStore, TokenStoreError};

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;

    use axum::Form;
    use axum::Router;
    use axum::extract::State;
    use axum::http::StatusCode;
    use axum::response::IntoResponse;
    use axum::routing::{get, post};
    use serde_json::json;
    use tokio::net::TcpListener;
    use url::Url;

    use super::*;

    #[derive(Clone)]
    struct MockIdpState {
        base_url: String,
        device_polls: Arc<AtomicUsize>,
    }

    async fn spawn_mock_idp() -> String {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let base_url = format!("http://{addr}/realms/demo");
        let state = MockIdpState {
            base_url: base_url.clone(),
            device_polls: Arc::new(AtomicUsize::new(0)),
        };

        let app =
            Router::new()
                .route(
                    "/realms/demo/.well-known/openid-configuration",
                    get(|State(st): State<MockIdpState>| async move {
                        axum::Json(json!({
                            "issuer": st.base_url,
                            "authorization_endpoint": format!("{}/auth", st.base_url),
                            "token_endpoint": format!("{}/token", st.base_url),
                            "device_authorization_endpoint": format!("{}/device", st.base_url),
                            "jwks_uri": format!("{}/certs", st.base_url)
                        }))
                    }),
                )
                .route(
                    "/realms/demo/device",
                    post(|State(st): State<MockIdpState>| async move {
                        axum::Json(json!({
                            "device_code": "dev-code-1",
                            "user_code": "ABCD-EFGH",
                            "verification_uri": format!("{}/verify", st.base_url),
                            "expires_in": 30,
                            "interval": 1
                        }))
                    }),
                )
                .route(
                    "/realms/demo/token",
                    post(
                        |State(st): State<MockIdpState>,
                         Form(form): Form<HashMap<String, String>>| async move {
                            let grant = form.get("grant_type").map(String::as_str).unwrap_or("");
                            match grant {
                                "authorization_code" => {
                                    if form.get("code").map(String::as_str) == Some("auth-code-ok")
                                        && form.contains_key("code_verifier")
                                    {
                                        (
                                            StatusCode::OK,
                                            axum::Json(json!({
                                                "access_token": "tok-pkce-1",
                                                "refresh_token": "ref-pkce-1",
                                                "token_type": "Bearer",
                                                "expires_in": 3600
                                            })),
                                        )
                                            .into_response()
                                    } else {
                                        (
                                            StatusCode::BAD_REQUEST,
                                            axum::Json(json!({
                                                "error": "invalid_grant",
                                                "error_description": "bad code"
                                            })),
                                        )
                                            .into_response()
                                    }
                                }
                                "refresh_token" => (
                                    StatusCode::OK,
                                    axum::Json(json!({
                                        "access_token": "tok-refreshed-2",
                                        "refresh_token": "ref-2",
                                        "token_type": "Bearer",
                                        "expires_in": 3600
                                    })),
                                )
                                    .into_response(),
                                "urn:ietf:params:oauth:grant-type:device_code" => {
                                    let attempt = st.device_polls.fetch_add(1, Ordering::SeqCst);
                                    if attempt == 0 {
                                        (
                                            StatusCode::BAD_REQUEST,
                                            axum::Json(json!({
                                                "error": "authorization_pending",
                                                "error_description": "waiting for user"
                                            })),
                                        )
                                            .into_response()
                                    } else {
                                        (
                                            StatusCode::OK,
                                            axum::Json(json!({
                                                "access_token": "tok-device-1",
                                                "refresh_token": "ref-device-1",
                                                "token_type": "Bearer",
                                                "expires_in": 1800
                                            })),
                                        )
                                            .into_response()
                                    }
                                }
                                _ => (
                                    StatusCode::BAD_REQUEST,
                                    axum::Json(json!({
                                        "error": "unsupported_grant_type",
                                        "error_description": grant
                                    })),
                                )
                                    .into_response(),
                            }
                        },
                    ),
                )
                .with_state(state);

        tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });
        base_url
    }

    #[tokio::test]
    async fn end_to_end_discovery_pkce_loopback_refresh_and_device_flow() {
        let issuer = spawn_mock_idp().await;
        let client = reqwest::Client::new();

        // 1. Discovery
        let disc = fetch_discovery(&client, &issuer).await.unwrap();
        assert_eq!(disc.issuer, issuer);
        assert!(disc.device_authorization_endpoint.is_some());

        // 2. PKCE loopback happy path
        let session = LoopbackAuthSession::start(LoopbackAuthParams {
            authorization_endpoint: disc.authorization_endpoint.clone(),
            client_id: "demo-cli".to_owned(),
            scopes: vec!["openid".to_owned(), "email".to_owned()],
            callback_path: "/callback".to_owned(),
        })
        .await
        .unwrap();

        let parsed = Url::parse(&session.authorize_url).unwrap();
        let query: HashMap<_, _> = parsed.query_pairs().into_owned().collect();
        assert_eq!(
            query.get("code_challenge_method").map(String::as_str),
            Some("S256")
        );
        assert_eq!(query.get("state").unwrap(), &session.state);

        let cb_url = format!(
            "{}?code=auth-code-ok&state={}",
            session.redirect_uri, session.state
        );
        let redirect_uri = session.redirect_uri.clone();
        let verifier = session.pkce.verifier.clone();
        let http_cb = client.clone();
        tokio::spawn(async move {
            let resp = http_cb.get(&cb_url).send().await.unwrap();
            assert_eq!(resp.status(), reqwest::StatusCode::OK);
        });

        let code = session.wait_for_code(Duration::from_secs(5)).await.unwrap();
        assert_eq!(code, "auth-code-ok");

        let tokens = exchange_authorization_code(
            &client,
            &disc.token_endpoint,
            "demo-cli",
            &code,
            &redirect_uri,
            &verifier,
        )
        .await
        .unwrap();
        assert_eq!(tokens.access_token, "tok-pkce-1");

        // 3. Refresh token
        let refreshed = refresh_access_token(
            &client,
            &disc.token_endpoint,
            "demo-cli",
            tokens.refresh_token.as_deref().unwrap(),
        )
        .await
        .unwrap();
        assert_eq!(refreshed.access_token, "tok-refreshed-2");

        // 4. Loopback state mismatch rejected (Login CSRF defense)
        let bad_session = LoopbackAuthSession::start(LoopbackAuthParams {
            authorization_endpoint: disc.authorization_endpoint.clone(),
            client_id: "demo-cli".to_owned(),
            scopes: vec![],
            callback_path: "/callback".to_owned(),
        })
        .await
        .unwrap();
        let bad_cb = format!("{}?code=evil&state=wrong-state", bad_session.redirect_uri);
        let http_bad = client.clone();
        tokio::spawn(async move {
            let resp = http_bad.get(&bad_cb).send().await.unwrap();
            assert_eq!(resp.status(), reqwest::StatusCode::BAD_REQUEST);
        });
        let err = bad_session
            .wait_for_code(Duration::from_secs(5))
            .await
            .unwrap_err();
        assert!(matches!(err, OidcError::StateMismatch));

        // 5. Device Authorization Grant (with PKCE S256, pending -> ok)
        let dev_pkce = PkcePair::generate();
        let dev_auth = request_device_authorization(
            &client,
            disc.device_authorization_endpoint.as_deref().unwrap(),
            "demo-cli",
            &[],
            Some(&dev_pkce),
        )
        .await
        .unwrap();
        assert_eq!(dev_auth.user_code, "ABCD-EFGH");

        let dev_tokens = poll_device_token(
            &client,
            &disc.token_endpoint,
            "demo-cli",
            &dev_auth,
            Some(&dev_pkce),
            Some(Duration::from_millis(20)),
        )
        .await
        .unwrap();
        assert_eq!(dev_tokens.access_token, "tok-device-1");
    }
}
