//! End-to-end CLI binary tests verifying `describe --json`, `whoami --json`, `doctor --json`,
//! `--dry-run`, golden-sample operations, and semantic exit codes (0, 3, 4, 5).
//! @implements ADR-0016, ADR-0017, UC-001, UC-005, UC-010, UC-011, UC-014, UC-015, UC-016, UC-017

use std::fs;
use std::path::PathBuf;
use std::process::Command;

use axum::Router;
use axum::http::{HeaderMap, StatusCode};
use axum::response::IntoResponse;
use axum::routing::{get, post};
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde_json::{Value, json};
use tokio::net::TcpListener;

fn bin_path() -> &'static str {
    env!("CARGO_BIN_EXE_the-shop")
}

fn load_sample(name: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../contracts/samples/http")
        .join(name);
    fs::read_to_string(&path).unwrap()
}

fn fake_jwt(payload: Value) -> String {
    let h = URL_SAFE_NO_PAD.encode(br#"{"alg":"RS256","typ":"JWT"}"#);
    let b = URL_SAFE_NO_PAD.encode(serde_json::to_vec(&payload).unwrap());
    format!("{h}.{b}.sig")
}

#[test]
fn describe_json_lists_all_commands_exit_codes_and_single_command_lookup() {
    let out = Command::new(bin_path())
        .args(["describe", "--json"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let doc: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(doc["binary"], "the-shop");
    assert_eq!(doc["exit_codes"].as_array().unwrap().len(), 6);
    assert!(
        doc["commands"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c["command"] == "orders place" && c["use_case"] == "UC-001")
    );

    let single = Command::new(bin_path())
        .args(["describe", "orders pay", "--json"])
        .output()
        .unwrap();
    assert!(single.status.success());
    let pay_doc: Value = serde_json::from_slice(&single.stdout).unwrap();
    assert_eq!(pay_doc["use_case"], "UC-002");
    assert_eq!(pay_doc["required_role"], "customer");
    assert_eq!(pay_doc["idempotency_key_required"], true);
}

#[test]
fn dry_run_and_whoami_multi_role_json_work_without_network() {
    let tmp_cfg = std::env::temp_dir().join(format!("shop-cli-test-{}.toml", std::process::id()));
    let tok = fake_jwt(json!({
        "sub": "multi-1",
        "email": "multi@theshop.example",
        "roles": ["customer", "merchandiser", "picker", "carrier"],
        "exp": 4_102_444_800u64
    }));

    // 1. whoami --json resolves all 4 roles and command groups
    let who = Command::new(bin_path())
        .args([
            "--config",
            tmp_cfg.to_str().unwrap(),
            "--token",
            &tok,
            "whoami",
            "--json",
        ])
        .output()
        .unwrap();
    assert!(
        who.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&who.stderr)
    );
    let who_json: Value = serde_json::from_slice(&who.stdout).unwrap();
    assert_eq!(who_json["subject"], "multi-1");
    assert_eq!(
        who_json["authorized_roles"],
        json!(["customer", "merchandiser", "picker", "carrier"])
    );
    assert_eq!(
        who_json["available_command_groups"],
        json!(["orders", "catalogue", "products", "picking", "shipments"])
    );

    // 2. --dry-run on products add emits exact HTTP preview with exit 0
    let dry = Command::new(bin_path())
        .args([
            "--config",
            tmp_cfg.to_str().unwrap(),
            "products",
            "add",
            "--code",
            "PEAR-CONF",
            "--name",
            "Conference Pear",
            "--selling-method",
            "weighed",
            "--price-cents",
            "450",
            "--idempotency-key",
            "dry-1",
            "--dry-run",
            "--json",
        ])
        .output()
        .unwrap();
    assert!(dry.status.success());
    let dry_json: Value = serde_json::from_slice(&dry.stdout).unwrap();
    assert_eq!(dry_json["dry_run"], true);
    assert_eq!(dry_json["method"], "POST");
    assert_eq!(dry_json["idempotency_key"], "dry-1");
    assert_eq!(dry_json["body"]["code"], "PEAR-CONF");

    // 3. Unauthenticated whoami returns semantic exit code 3
    let unauth = Command::new(bin_path())
        .env_remove("THE_SHOP_TOKEN")
        .args(["--config", tmp_cfg.to_str().unwrap(), "whoami", "--json"])
        .output()
        .unwrap();
    assert_eq!(unauth.status.code(), Some(3));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn cli_executes_against_mock_gateways_with_semantic_exit_codes() {
    let picking_sample = load_sample("shipping-picking-list.json");
    let refusal_sample = load_sample("refusal-order-request-invalid.json");

    let app = Router::new()
        .route("/healthz", get(|| async { StatusCode::OK }))
        .route(
            "/realms/the-shop/.well-known/openid-configuration",
            get(|| async {
                axum::Json(json!({
                    "issuer": "http://127.0.0.1/realms/the-shop",
                    "authorization_endpoint": "http://127.0.0.1/auth",
                    "token_endpoint": "http://127.0.0.1/token",
                    "device_authorization_endpoint": "http://127.0.0.1/device"
                }))
            }),
        )
        .route(
            "/shipping/picking-list",
            get({
                let list = picking_sample.clone();
                move |headers: HeaderMap| {
                    let list = list.clone();
                    async move {
                        let auth = headers
                            .get("authorization")
                            .and_then(|v| v.to_str().ok())
                            .unwrap_or("");
                        if auth.contains("forbidden") {
                            return (
                                StatusCode::FORBIDDEN,
                                json!({"refusal": "not-authorised"}).to_string(),
                            )
                                .into_response();
                        }
                        (StatusCode::OK, list).into_response()
                    }
                }
            }),
        )
        .route(
            "/ordering/orders",
            post({
                let refusal = refusal_sample.clone();
                move || {
                    let refusal = refusal.clone();
                    async move { (StatusCode::UNPROCESSABLE_ENTITY, refusal) }
                }
            }),
        );

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });

    let cfg_path = std::env::temp_dir().join(format!("shop-cli-e2e-{}.toml", std::process::id()));
    let cfg_toml = format!(
        r#"active_profile = "test"
[profiles.test]
issuer_url = "{base}/realms/the-shop"
client_id = "shop-cli"
role_claim = "roles"
[profiles.test.endpoints]
ordering = "{base}"
billing = "{base}"
shipping = "{base}"
"#
    );
    fs::write(&cfg_path, cfg_toml).unwrap();

    let ok_tok = fake_jwt(json!({
        "sub": "paco",
        "roles": ["picker"],
        "exp": 4_102_444_800u64
    }));

    // 1. picking list -> exit 0 + golden sample JSON
    let list_out = Command::new(bin_path())
        .args([
            "--config",
            cfg_path.to_str().unwrap(),
            "--token",
            &ok_tok,
            "picking",
            "list",
            "--json",
        ])
        .output()
        .unwrap();
    assert_eq!(list_out.status.code(), Some(0));
    let list_val: Value = serde_json::from_slice(&list_out.stdout).unwrap();
    assert!(!list_val["shipments"].as_array().unwrap().is_empty());

    // 2. 403 not-authorised -> exit 4 + verbatim refusal JSON on stdout
    let forb_out = Command::new(bin_path())
        .args([
            "--config",
            cfg_path.to_str().unwrap(),
            "--token",
            "forbidden-token",
            "picking",
            "list",
            "--json",
        ])
        .output()
        .unwrap();
    assert_eq!(forb_out.status.code(), Some(4));
    let forb_val: Value = serde_json::from_slice(&forb_out.stdout).unwrap();
    assert_eq!(forb_val["refusal"], "not-authorised");

    // 3. 422 domain refusal -> exit 5 + verbatim refusal JSON on stdout
    let place_sample = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../contracts/samples/http/ordering-place-order-request.json");
    let ref_out = Command::new(bin_path())
        .args([
            "--config",
            cfg_path.to_str().unwrap(),
            "--token",
            &ok_tok,
            "orders",
            "place",
            "--input",
            &format!("@{}", place_sample.display()),
            "--json",
        ])
        .output()
        .unwrap();
    assert_eq!(ref_out.status.code(), Some(5));
    let ref_val: Value = serde_json::from_slice(&ref_out.stdout).unwrap();
    assert_eq!(ref_val["refusal"], "order-request-invalid");

    // 4. doctor --json -> exit 0 and healthy=true
    let doc_out = Command::new(bin_path())
        .args([
            "--config",
            cfg_path.to_str().unwrap(),
            "--token",
            &ok_tok,
            "doctor",
            "--json",
        ])
        .output()
        .unwrap();
    assert_eq!(doc_out.status.code(), Some(0));
    let doc_val: Value = serde_json::from_slice(&doc_out.stdout).unwrap();
    assert_eq!(doc_val["healthy"], true);

    let _ = fs::remove_file(&cfg_path);
}
