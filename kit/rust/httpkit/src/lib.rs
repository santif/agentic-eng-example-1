//! Project-agnostic Axum HTTP primitives: uniform refusal bodies, media-type/JSON body extraction,
//! header validation, `/healthz` + `/readyz` probes, graceful shutdown, and CLI healthcheck.

use std::future::Future;
use std::net::SocketAddr;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use axum::body::Bytes;
use axum::http::{HeaderMap, HeaderName, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value, json};
use tokio::net::TcpListener;
use tokio::sync::watch;

/// Builds a uniform JSON refusal response `{"refusal": "<code>"}`.
pub fn refusal(status: StatusCode, code: &str) -> Response {
    let body = json!({ "refusal": code }).to_string();
    json_response(status, body, &[])
}

/// Builds a uniform JSON refusal response with extra structured fields.
pub fn refusal_with_fields(
    status: StatusCode,
    code: &str,
    fields: impl IntoIterator<Item = (String, Value)>,
) -> Response {
    let mut map = Map::new();
    map.insert("refusal".to_owned(), Value::String(code.to_owned()));
    for (k, v) in fields {
        map.insert(k, v);
    }
    json_response(status, Value::Object(map).to_string(), &[])
}

/// Builds a refusal response with additional HTTP headers (e.g. `WWW-Authenticate`, `Allow`, `Retry-After`).
pub fn refusal_with_headers(
    status: StatusCode,
    code: &str,
    headers: &[(HeaderName, HeaderValue)],
) -> Response {
    let body = json!({ "refusal": code }).to_string();
    json_response(status, body, headers)
}

/// Builds a JSON response with explicit status code and `application/json` content type.
pub fn json_value(status: StatusCode, value: &Value) -> Response {
    json_response(status, value.to_string(), &[])
}

fn json_response(
    status: StatusCode,
    body: String,
    extra_headers: &[(HeaderName, HeaderValue)],
) -> Response {
    let mut resp = (status, body).into_response();
    resp.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/json"),
    );
    for (name, val) in extra_headers {
        resp.headers_mut().insert(name.clone(), val.clone());
    }
    resp
}

/// Extracts a trimmed non-blank header value by name.
pub fn non_blank_header(headers: &HeaderMap, name: &str) -> Option<String> {
    headers
        .get(name)
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
}

/// Returns `true` if the `Content-Type` header is `application/json` (ignoring parameters like charset).
pub fn is_json_content_type(headers: &HeaderMap) -> bool {
    let Some(raw) = headers
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
    else {
        return false;
    };
    let media = raw
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    media == "application/json"
}

/// Enforces `Content-Type: application/json` (`415 unsupported-media-type`) and parses JSON into `T`
/// (`400 request-unreadable`) in exact unified priority order.
#[allow(clippy::result_large_err)]
pub fn parse_json_body<T: DeserializeOwned>(
    headers: &HeaderMap,
    body: &Bytes,
) -> Result<T, Response> {
    if !is_json_content_type(headers) {
        return Err(refusal(
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            "unsupported-media-type",
        ));
    }
    serde_json::from_slice::<T>(body)
        .map_err(|_| refusal(StatusCode::BAD_REQUEST, "request-unreadable"))
}

/// Decodes an optional URL query string (`a=1&b=hello%20world`) into a map of raw string values,
/// returning uniform `400 {"refusal": "request-unreadable"}` JSON on invalid percent-encoding,
/// invalid UTF-8, or embedded NUL (`0x00` / `%00`) bytes.
#[allow(clippy::result_large_err)]
pub fn parse_query_params(
    raw_query: Option<&str>,
) -> Result<std::collections::HashMap<String, String>, Response> {
    let mut map = std::collections::HashMap::new();
    let Some(q) = raw_query else {
        return Ok(map);
    };
    for pair in q.split('&') {
        if pair.is_empty() {
            continue;
        }
        let (raw_k, raw_v) = pair.split_once('=').unwrap_or((pair, ""));
        let Some(k) = percent_decode_query_component(raw_k) else {
            return Err(refusal(StatusCode::BAD_REQUEST, "request-unreadable"));
        };
        let Some(v) = percent_decode_query_component(raw_v) else {
            return Err(refusal(StatusCode::BAD_REQUEST, "request-unreadable"));
        };
        map.insert(k, v);
    }
    Ok(map)
}

fn percent_decode_query_component(input: &str) -> Option<String> {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut idx = 0;
    while idx < bytes.len() {
        match bytes[idx] {
            b'+' => {
                out.push(b' ');
                idx += 1;
            }
            b'%' => {
                if idx + 2 >= bytes.len() {
                    return None;
                }
                let hi = (bytes[idx + 1] as char).to_digit(16)?;
                let lo = (bytes[idx + 2] as char).to_digit(16)?;
                out.push(((hi << 4) | lo) as u8);
                idx += 3;
            }
            other => {
                out.push(other);
                idx += 1;
            }
        }
    }
    if out.contains(&0) {
        return None;
    }
    String::from_utf8(out).ok()
}

/// Readiness probe closure type.
pub type ReadinessCheck =
    Arc<dyn Fn() -> Pin<Box<dyn Future<Output = Result<(), String>> + Send>> + Send + Sync>;

/// Returns a readiness probe that always reports healthy.
pub fn always_ready() -> ReadinessCheck {
    Arc::new(|| Box::pin(async { Ok(()) }))
}

/// Attaches standard `/healthz` and `/readyz` endpoints to a router.
pub fn with_health_routes(router: Router, ready_check: ReadinessCheck) -> Router {
    let ready_router = Router::new()
        .route(
            "/healthz",
            get(|| async { json_value(StatusCode::OK, &json!({"status": "ok"})) }),
        )
        .route(
            "/readyz",
            get(move || {
                let check = Arc::clone(&ready_check);
                async move {
                    match check().await {
                        Ok(()) => json_value(StatusCode::OK, &json!({"status": "ready"})),
                        Err(reason) => json_value(
                            StatusCode::SERVICE_UNAVAILABLE,
                            &json!({"status": "not-ready", "reason": reason}),
                        ),
                    }
                }
            }),
        );
    router.merge(ready_router)
}

/// Runs an Axum HTTP server on `addr` until `SIGTERM`/`SIGINT` or an external shutdown watch trigger.
pub async fn serve_with_shutdown(
    addr: SocketAddr,
    app: Router,
    mut external_shutdown: Option<watch::Receiver<bool>>,
) -> Result<(), std::io::Error> {
    let listener = TcpListener::bind(addr).await?;
    tracing::info!(%addr, "HTTP server listening");
    axum::serve(listener, app)
        .with_graceful_shutdown(async move {
            let sig = shutdown_signal();
            match &mut external_shutdown {
                Some(rx) => {
                    tokio::select! {
                        _ = sig => {}
                        _ = async {
                            while !*rx.borrow() {
                                if rx.changed().await.is_err() {
                                    break;
                                }
                            }
                        } => {}
                    }
                }
                None => sig.await,
            }
        })
        .await
}

/// Installs OS `SIGTERM` / `SIGINT` listeners and returns a broadcast watch receiver for workers.
pub fn install_shutdown_channel() -> watch::Receiver<bool> {
    let (tx, rx) = watch::channel(false);
    tokio::spawn(async move {
        shutdown_signal().await;
        let _ = tx.send(true);
    });
    rx
}

async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let terminate = async {
        if let Ok(mut sigterm) =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        {
            sigterm.recv().await;
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => {},
        _ = terminate => {},
    }
    tracing::info!("shutdown signal received");
}

/// Distroless container CLI probe (`<binary> healthcheck [url]`).
pub async fn run_healthcheck(url: &str) -> Result<(), String> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(3))
        .build()
        .map_err(|e| e.to_string())?;
    let resp = client.get(url).send().await.map_err(|e| e.to_string())?;
    if resp.status().is_success() {
        Ok(())
    } else {
        Err(format!("healthcheck returned HTTP {}", resp.status()))
    }
}

/// Checks if CLI arguments request `healthcheck [url]`, executing the probe if so.
pub async fn maybe_run_healthcheck(default_port: u16) -> Option<i32> {
    let mut args = std::env::args().skip(1);
    if args.next().as_deref() != Some("healthcheck") {
        return None;
    }
    let url = args
        .next()
        .unwrap_or_else(|| format!("http://127.0.0.1:{default_port}/healthz"));
    match run_healthcheck(&url).await {
        Ok(()) => Some(0),
        Err(err) => {
            eprintln!("healthcheck failed: {err}");
            Some(1)
        }
    }
}

#[cfg(test)]
mod tests {
    use axum::body::to_bytes;
    use axum::http::Request;
    use serde::Deserialize;
    use tower::ServiceExt;

    use super::*;

    #[derive(Debug, Deserialize, PartialEq)]
    struct Sample {
        count: i32,
    }

    #[test]
    fn enforces_media_type_and_uniform_json_errors() {
        let mut h = HeaderMap::new();
        let bad_ct = parse_json_body::<Sample>(&h, &Bytes::from_static(b"{}")).unwrap_err();
        assert_eq!(bad_ct.status(), StatusCode::UNSUPPORTED_MEDIA_TYPE);

        h.insert(
            header::CONTENT_TYPE,
            HeaderValue::from_static("application/json; charset=utf-8"),
        );
        let bad_json = parse_json_body::<Sample>(&h, &Bytes::from_static(b"not-json")).unwrap_err();
        assert_eq!(bad_json.status(), StatusCode::BAD_REQUEST);

        let ok = parse_json_body::<Sample>(&h, &Bytes::from_static(b"{\"count\":3}")).unwrap();
        assert_eq!(ok, Sample { count: 3 });
    }

    #[tokio::test]
    async fn parse_query_params_rejects_nul_bytes_and_malformed_percent_escapes() {
        let ok = parse_query_params(Some("limit=10&q=fresh+fruit%20mix")).unwrap();
        assert_eq!(ok.get("limit").map(String::as_str), Some("10"));
        assert_eq!(ok.get("q").map(String::as_str), Some("fresh fruit mix"));

        for bad in [
            "q=abc%00def",
            "q%00=abc",
            "q=abc\0def",
            "cursor=%FF%FE",
            "q=%2",
            "q=%ZZ",
        ] {
            let err_resp = parse_query_params(Some(bad)).expect_err(bad);
            assert_eq!(err_resp.status(), StatusCode::BAD_REQUEST, "input: {bad}");
            let bytes = to_bytes(err_resp.into_body(), 1024).await.unwrap();
            assert_eq!(
                bytes.as_ref(),
                br#"{"refusal":"request-unreadable"}"#,
                "input: {bad}"
            );
        }
    }

    #[tokio::test]
    async fn serves_healthz_and_readyz_probes() {
        let app = with_health_routes(Router::new(), always_ready());
        let resp = app
            .clone()
            .oneshot(
                Request::get("/healthz")
                    .body(axum::body::Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
        let bytes = to_bytes(resp.into_body(), 1024).await.unwrap();
        assert_eq!(bytes.as_ref(), br#"{"status":"ok"}"#);

        let not_ready = with_health_routes(
            Router::new(),
            Arc::new(|| Box::pin(async { Err("db down".to_owned()) })),
        );
        let resp2 = not_ready
            .oneshot(
                Request::get("/readyz")
                    .body(axum::body::Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp2.status(), StatusCode::SERVICE_UNAVAILABLE);
    }
}
