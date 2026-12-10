use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use chrono::{DateTime, NaiveDate};
use regex::Regex;
use serde::Deserialize;
use serde_json::Value;
use walkdir::WalkDir;

use crate::config::WorkspacePaths;
use crate::markdown;
use crate::okf;

#[derive(Debug, Deserialize)]
struct RefusalCatalogue {
    refusals: BTreeMap<String, RefusalEntry>,
}

#[derive(Debug, Deserialize)]
struct RefusalEntry {
    status: u16,
    #[serde(default)]
    extra_fields: Vec<String>,
    description: String,
}

#[derive(Debug, Deserialize)]
struct EdgeContract {
    roles: BTreeMap<String, Value>,
    uniform_malformed_input: UniformMalformed,
    edge_refusals: Vec<EdgeRefusal>,
    routes: Vec<EdgeRoute>,
}

#[derive(Debug, Deserialize)]
struct UniformMalformed {
    unreadable_json_status: u16,
    unreadable_json_refusal: String,
    missing_identity_status: u16,
    missing_identity_refusal: String,
}

#[derive(Debug, Deserialize)]
struct EdgeRefusal {
    code: String,
    status: u16,
}

#[derive(Debug, Deserialize)]
struct EdgeRoute {
    context: String,
    method: String,
    path: String,
    role: String,
    use_case: String,
}

#[derive(Debug, Deserialize)]
struct DataContract {
    context: String,
    json_state_columns_allowed: bool,
    tables: BTreeMap<String, DataTable>,
}

#[derive(Debug, Deserialize)]
struct DataTable {
    columns: BTreeMap<String, DataColumn>,
}

#[derive(Debug, Deserialize)]
struct DataColumn {
    #[serde(rename = "type")]
    col_type: String,
}

#[derive(Debug, Deserialize)]
struct SamplesManifest {
    samples: Vec<SampleEntry>,
}

#[derive(Debug, Deserialize)]
struct SampleEntry {
    file: String,
    kind: String,
    #[serde(default)]
    schema: Option<String>,
    #[serde(default)]
    spec: Option<String>,
}

pub fn check_contracts(ws: &WorkspacePaths) -> Result<Vec<String>> {
    let Some(ref contracts_rel) = ws.project.project.contracts_root else {
        return Ok(Vec::new());
    };
    let contracts_dir = ws.root.join(contracts_rel);
    if !contracts_dir.is_dir() {
        return Ok(Vec::new());
    }

    let mut errors = Vec::new();
    let kb_scan = okf::check_bundle(ws, &[])?;

    // Collect known KB Use Case IDs and KB Event titles
    let mut kb_use_cases = BTreeSet::new();
    let mut kb_events: BTreeSet<String> = BTreeSet::new();
    for kd in &kb_scan.knowledge_docs {
        match kd.doc.get_scalar("type").map(|s| s.value.as_str()) {
            Some("Use Case") => {
                if let Some(id) = kd.doc.fields.iter().find_map(|f| {
                    if f.key.ends_with("-id")
                        && let crate::frontmatter::FieldValue::Scalar(ref s) = f.value
                    {
                        return Some(s.value.clone());
                    }
                    None
                }) {
                    kb_use_cases.insert(id);
                }
            }
            Some("Event Catalog") => {
                let headings = markdown::extract_headings(&kd.doc.body, kd.doc.body_start_line);
                for h in headings.into_iter().filter(|h| h.level == 2) {
                    kb_events.insert(h.text);
                }
            }
            _ => {}
        }
    }

    // 1. Validate refusals.yaml
    let refusals_path = contracts_dir.join("refusals.yaml");
    let kebab_re = Regex::new(r"^[a-z][a-z0-9-]*$").expect("valid regex");
    let refusals: BTreeMap<String, RefusalEntry> = if refusals_path.is_file() {
        match read_yaml::<RefusalCatalogue>(&refusals_path) {
            Ok(cat) => {
                for (code, entry) in &cat.refusals {
                    if !kebab_re.is_match(code) {
                        errors.push(format!(
                            "contracts/refusals.yaml: refusal code '{code}' must be kebab-case"
                        ));
                    }
                    if !(400..=599).contains(&entry.status) {
                        errors.push(format!(
                            "contracts/refusals.yaml: refusal '{code}' has invalid HTTP status {}",
                            entry.status
                        ));
                    }
                    if entry.description.trim().is_empty() {
                        errors.push(format!(
                            "contracts/refusals.yaml: refusal '{code}' has blank description"
                        ));
                    }
                }
                cat.refusals
            }
            Err(e) => {
                errors.push(format!("contracts/refusals.yaml: {e}"));
                BTreeMap::new()
            }
        }
    } else {
        errors.push("contracts/refusals.yaml: file is missing".to_owned());
        BTreeMap::new()
    };

    // 2. Validate HTTP OpenAPI specs & collect (method, path) -> (context, use_case)
    let mut openapi_specs: BTreeMap<String, Value> = BTreeMap::new();
    let mut openapi_routes: BTreeMap<(String, String), (String, String)> = BTreeMap::new();
    let http_dir = contracts_dir.join("http");

    for (ctx_name, ctx_spec) in &ws.project.contexts {
        if !ctx_spec.has_http {
            continue;
        }
        let rel = format!("http/{ctx_name}.openapi.yaml");
        let path = contracts_dir.join(&rel);
        if !path.is_file() {
            errors.push(format!(
                "contracts/{rel}: missing OpenAPI contract for HTTP context '{ctx_name}'"
            ));
            continue;
        }
        match read_yaml::<Value>(&path) {
            Ok(val) => {
                validate_openapi_spec(
                    &rel,
                    Some(ctx_name),
                    &val,
                    &kb_use_cases,
                    &refusals,
                    &mut openapi_routes,
                    &mut errors,
                );
                openapi_specs.insert(rel, val);
            }
            Err(e) => errors.push(format!("contracts/{rel}: {e}")),
        }
    }

    // Also parse external OpenAPI specs (e.g. contracts/external/*.openapi.yaml)
    let external_dir = contracts_dir.join("external");
    if external_dir.is_dir() {
        for entry in fs::read_dir(&external_dir)? {
            let entry = entry?;
            let p = entry.path();
            if p.is_file() && p.extension().is_some_and(|e| e == "yaml" || e == "yml") {
                let rel = format!("external/{}", entry.file_name().to_string_lossy());
                match read_yaml::<Value>(&p) {
                    Ok(val) => {
                        let mut dummy_routes = BTreeMap::new();
                        validate_openapi_spec(
                            &rel,
                            None,
                            &val,
                            &kb_use_cases,
                            &refusals,
                            &mut dummy_routes,
                            &mut errors,
                        );
                        openapi_specs.insert(rel, val);
                    }
                    Err(e) => errors.push(format!("contracts/{rel}: {e}")),
                }
            }
        }
    }

    // Check no stray http/*.openapi.yaml for unknown context
    if http_dir.is_dir() {
        for entry in fs::read_dir(&http_dir)? {
            let entry = entry?;
            let fname = entry.file_name().to_string_lossy().to_string();
            if let Some(ctx) = fname.strip_suffix(".openapi.yaml")
                && !ws.project.contexts.contains_key(ctx)
            {
                errors.push(format!(
                    "contracts/http/{fname}: unknown context '{ctx}' not declared in project.toml"
                ));
            }
        }
    }

    // 3. Validate edge.yaml against refusals.yaml and OpenAPI routes (1:1 parity)
    let edge_path = contracts_dir.join("edge.yaml");
    if edge_path.is_file() {
        match read_yaml::<EdgeContract>(&edge_path) {
            Ok(edge) => {
                check_refusal_match(
                    "contracts/edge.yaml (uniform_malformed_input)",
                    &edge.uniform_malformed_input.unreadable_json_refusal,
                    edge.uniform_malformed_input.unreadable_json_status,
                    &refusals,
                    &mut errors,
                );
                check_refusal_match(
                    "contracts/edge.yaml (uniform_malformed_input)",
                    &edge.uniform_malformed_input.missing_identity_refusal,
                    edge.uniform_malformed_input.missing_identity_status,
                    &refusals,
                    &mut errors,
                );
                for er in &edge.edge_refusals {
                    check_refusal_match(
                        "contracts/edge.yaml (edge_refusals)",
                        &er.code,
                        er.status,
                        &refusals,
                        &mut errors,
                    );
                }

                let mut edge_route_keys = BTreeSet::new();
                for r in &edge.routes {
                    if !edge.roles.contains_key(&r.role) {
                        errors.push(format!(
                            "contracts/edge.yaml: route {} {} uses undeclared role '{}'",
                            r.method, r.path, r.role
                        ));
                    }
                    if !kb_use_cases.contains(&r.use_case) {
                        errors.push(format!(
                            "contracts/edge.yaml: route {} {} cites undefined use case '{}'",
                            r.method, r.path, r.use_case
                        ));
                    }
                    let key = (r.method.to_uppercase(), r.path.clone());
                    if !edge_route_keys.insert(key.clone()) {
                        errors.push(format!(
                            "contracts/edge.yaml: duplicate route {} {}",
                            r.method, r.path
                        ));
                    }
                    match openapi_routes.get(&key) {
                        Some((o_ctx, o_uc)) => {
                            if o_ctx != &r.context || o_uc != &r.use_case {
                                errors.push(format!(
                                    "contracts/edge.yaml: route {} {} ({}/{}) disagrees with OpenAPI ({}/{})",
                                    r.method, r.path, r.context, r.use_case, o_ctx, o_uc
                                ));
                            }
                        }
                        None => errors.push(format!(
                            "contracts/edge.yaml: route {} {} is not declared in contracts/http/*.openapi.yaml",
                            r.method, r.path
                        )),
                    }
                }
                for (method, path) in openapi_routes.keys() {
                    if !edge_route_keys.contains(&(method.clone(), path.clone())) {
                        errors.push(format!(
                            "contracts/edge.yaml: missing edge policy for OpenAPI route {method} {path}"
                        ));
                    }
                }
            }
            Err(e) => errors.push(format!("contracts/edge.yaml: {e}")),
        }
    } else {
        errors.push("contracts/edge.yaml: file is missing".to_owned());
    }

    // 4. Validate Event JSON Schemas against KB Event Catalogs and project.toml
    let events_dir = contracts_dir.join("events");
    let mut event_schemas: BTreeMap<String, Value> = BTreeMap::new();
    let mut schema_event_titles: BTreeSet<String> = BTreeSet::new();

    if events_dir.is_dir() {
        let env_path = events_dir.join("envelope.schema.json");
        if !env_path.is_file() {
            errors.push(
                "contracts/events/envelope.schema.json: missing common envelope schema".to_owned(),
            );
        } else if let Err(e) = read_json(&env_path) {
            errors.push(format!("contracts/events/envelope.schema.json: {e}"));
        }

        for entry in fs::read_dir(&events_dir)? {
            let entry = entry?;
            let p = entry.path();
            let fname = entry.file_name().to_string_lossy().to_string();
            if !p.is_file() || !fname.ends_with(".schema.json") || fname == "envelope.schema.json" {
                continue;
            }
            let rel = format!("events/{fname}");
            let expected_topic = fname.trim_end_matches(".schema.json");
            match read_json(&p) {
                Ok(val) => {
                    if val.get("x-spec-topic").and_then(Value::as_str) != Some(expected_topic) {
                        errors.push(format!(
                            "contracts/{rel}: x-spec-topic must equal '{expected_topic}'"
                        ));
                    }
                    if let Some(title) = val.get("title").and_then(Value::as_str) {
                        schema_event_titles.insert(title.to_owned());
                    }
                    match val.get("x-spec-publisher").and_then(Value::as_str) {
                        Some(pub_ctx) => match ws.project.contexts.get(pub_ctx) {
                            Some(spec) if spec.publishes_events => {}
                            Some(_) => errors.push(format!(
                                "contracts/{rel}: publisher context '{pub_ctx}' has publishes_events = false in project.toml"
                            )),
                            None => errors.push(format!(
                                "contracts/{rel}: unknown publisher context '{pub_ctx}'"
                            )),
                        },
                        None => errors.push(format!(
                            "contracts/{rel}: missing x-spec-publisher"
                        )),
                    }
                    if let Some(consumers) = val.get("x-spec-consumers").and_then(Value::as_array) {
                        for c in consumers {
                            if let Some(cname) = c.as_str()
                                && !ws.project.contexts.contains_key(cname)
                            {
                                errors.push(format!(
                                    "contracts/{rel}: unknown consumer context '{cname}'"
                                ));
                            }
                        }
                    } else {
                        errors.push(format!("contracts/{rel}: missing x-spec-consumers array"));
                    }
                    event_schemas.insert(rel, val);
                }
                Err(e) => errors.push(format!("contracts/{rel}: {e}")),
            }
        }

        for kb_ev in &kb_events {
            if !schema_event_titles.contains(kb_ev) {
                errors.push(format!(
                    "contracts/events: KB event '{kb_ev}' has no matching JSON Schema"
                ));
            }
        }
        for sc_ev in &schema_event_titles {
            if !kb_events.is_empty() && !kb_events.contains(sc_ev) {
                errors.push(format!(
                    "contracts/events: JSON Schema '{sc_ev}' is not declared in kb/events/"
                ));
            }
        }
    } else {
        errors.push("contracts/events: directory is missing".to_owned());
    }

    // 5. Validate normative relational data specs (zero json/jsonb columns)
    for ctx_name in ws.project.contexts.keys() {
        let rel = format!("data/{ctx_name}.yaml");
        let path = contracts_dir.join(&rel);
        if !path.is_file() {
            errors.push(format!(
                "contracts/{rel}: missing relational data contract for context '{ctx_name}'"
            ));
            continue;
        }
        match read_yaml::<DataContract>(&path) {
            Ok(dc) => {
                if dc.context != *ctx_name {
                    errors.push(format!(
                        "contracts/{rel}: context field '{}' does not match filename '{ctx_name}'",
                        dc.context
                    ));
                }
                if dc.json_state_columns_allowed {
                    errors.push(format!(
                        "contracts/{rel}: json_state_columns_allowed must be false"
                    ));
                }
                for (table_name, table) in &dc.tables {
                    for (col_name, col) in &table.columns {
                        let lower = col.col_type.to_lowercase();
                        if lower.contains("json") {
                            errors.push(format!(
                                "contracts/{rel}: table '{table_name}' column '{col_name}' uses forbidden type '{}'",
                                col.col_type
                            ));
                        }
                    }
                }
            }
            Err(e) => errors.push(format!("contracts/{rel}: {e}")),
        }
    }

    // 6. Validate golden samples against manifest.json & schemas
    let samples_dir = contracts_dir.join("samples");
    let manifest_path = samples_dir.join("manifest.json");
    if manifest_path.is_file() {
        match read_json_as::<SamplesManifest>(&manifest_path) {
            Ok(manifest) => {
                let mut listed_files = BTreeSet::new();
                let mut covered_event_schemas = BTreeSet::new();

                for entry in &manifest.samples {
                    listed_files.insert(entry.file.clone());
                    let sample_path = samples_dir.join(&entry.file);
                    let sample_val = match read_json(&sample_path) {
                        Ok(v) => v,
                        Err(e) => {
                            errors.push(format!("contracts/samples/{}: {e}", entry.file));
                            continue;
                        }
                    };

                    match entry.kind.as_str() {
                        "event" => {
                            let Some(ref schema_rel) = entry.schema else {
                                errors.push(format!(
                                    "contracts/samples/manifest.json: event sample '{}' missing 'schema'",
                                    entry.file
                                ));
                                continue;
                            };
                            covered_event_schemas.insert(schema_rel.clone());
                            match event_schemas.get(schema_rel) {
                                Some(schema_val) => {
                                    let mut errs = Vec::new();
                                    validate_value(
                                        &sample_val,
                                        schema_val,
                                        schema_val,
                                        "$",
                                        &mut errs,
                                    );
                                    for e in errs {
                                        errors.push(format!("contracts/samples/{}: {e}", entry.file));
                                    }
                                }
                                None => errors.push(format!(
                                    "contracts/samples/manifest.json: unknown event schema '{schema_rel}' for '{}'",
                                    entry.file
                                )),
                            }
                        }
                        "openapi" => {
                            let (Some(spec_rel), Some(schema_name)) =
                                (entry.spec.as_ref(), entry.schema.as_ref())
                            else {
                                errors.push(format!(
                                    "contracts/samples/manifest.json: openapi sample '{}' requires 'spec' and 'schema'",
                                    entry.file
                                ));
                                continue;
                            };
                            match openapi_specs.get(spec_rel) {
                                Some(spec_root) => {
                                    let target = spec_root
                                        .get("components")
                                        .and_then(|c| c.get("schemas"))
                                        .and_then(|s| s.get(schema_name));
                                    match target {
                                        Some(schema_val) => {
                                            let mut errs = Vec::new();
                                            validate_value(
                                                &sample_val,
                                                schema_val,
                                                spec_root,
                                                "$",
                                                &mut errs,
                                            );
                                            for e in errs {
                                                errors.push(format!(
                                                    "contracts/samples/{}: {e}",
                                                    entry.file
                                                ));
                                            }
                                        }
                                        None => errors.push(format!(
                                            "contracts/samples/manifest.json: schema '{schema_name}' not found in '{spec_rel}'"
                                        )),
                                    }
                                }
                                None => errors.push(format!(
                                    "contracts/samples/manifest.json: unknown OpenAPI spec '{spec_rel}' for '{}'",
                                    entry.file
                                )),
                            }
                        }
                        "refusal" => match sample_val.as_object() {
                            Some(obj) => match obj.get("refusal").and_then(Value::as_str) {
                                Some(code) => match refusals.get(code) {
                                    Some(ref_entry) => {
                                        let allowed: BTreeSet<&str> = std::iter::once("refusal")
                                            .chain(
                                                ref_entry.extra_fields.iter().map(String::as_str),
                                            )
                                            .collect();
                                        for k in obj.keys() {
                                            if !allowed.contains(k.as_str()) {
                                                errors.push(format!(
                                                    "contracts/samples/{}: unexpected field '{k}' for refusal '{code}' (allowed: {allowed:?})",
                                                    entry.file
                                                ));
                                            }
                                        }
                                        for req_extra in &ref_entry.extra_fields {
                                            if !obj.contains_key(req_extra) {
                                                errors.push(format!(
                                                    "contracts/samples/{}: refusal '{code}' missing extra field '{req_extra}'",
                                                    entry.file
                                                ));
                                            }
                                        }
                                    }
                                    None => errors.push(format!(
                                        "contracts/samples/{}: unknown refusal code '{code}'",
                                        entry.file
                                    )),
                                },
                                None => errors.push(format!(
                                    "contracts/samples/{}: refusal sample missing string field 'refusal'",
                                    entry.file
                                )),
                            },
                            None => errors.push(format!(
                                "contracts/samples/{}: refusal sample must be a JSON object",
                                entry.file
                            )),
                        },
                        other => errors.push(format!(
                            "contracts/samples/manifest.json: unknown sample kind '{other}' for '{}'",
                            entry.file
                        )),
                    }
                }

                // Every event schema must have at least one golden sample
                for ev_schema in event_schemas.keys() {
                    if !covered_event_schemas.contains(ev_schema) {
                        errors.push(format!(
                            "contracts/samples/manifest.json: event schema '{ev_schema}' has no golden sample"
                        ));
                    }
                }

                // Every .json sample file on disk must be registered in manifest.json
                for entry in WalkDir::new(&samples_dir)
                    .into_iter()
                    .filter_map(Result::ok)
                {
                    if entry.file_type().is_file()
                        && entry.path().extension().is_some_and(|e| e == "json")
                    {
                        let rel = okf::rel_posix(&samples_dir, entry.path());
                        if rel != "manifest.json" && !listed_files.contains(&rel) {
                            errors.push(format!(
                                "contracts/samples/{rel}: sample file is not registered in manifest.json"
                            ));
                        }
                    }
                }
            }
            Err(e) => errors.push(format!("contracts/samples/manifest.json: {e}")),
        }
    } else {
        errors.push("contracts/samples/manifest.json: file is missing".to_owned());
    }

    // 7. Validate shared JSON fixtures under tests/fixtures/ if present
    if let Some(ref tests_rel) = ws.project.project.tests_root {
        let fixtures_dir = ws.root.join(tests_rel).join("fixtures");
        if fixtures_dir.is_dir() {
            for entry in WalkDir::new(&fixtures_dir)
                .into_iter()
                .filter_map(Result::ok)
            {
                if entry.file_type().is_file()
                    && entry.path().extension().is_some_and(|e| e == "json")
                    && let Err(e) = read_json(entry.path())
                {
                    let rel = okf::rel_posix(&ws.root, entry.path());
                    errors.push(format!("{rel}: invalid JSON fixture: {e}"));
                }
            }
        }
    }

    Ok(errors)
}

fn validate_openapi_spec(
    rel: &str,
    context: Option<&str>,
    val: &Value,
    kb_use_cases: &BTreeSet<String>,
    refusals: &BTreeMap<String, RefusalEntry>,
    routes_out: &mut BTreeMap<(String, String), (String, String)>,
    errors: &mut Vec<String>,
) {
    let version = val.get("openapi").and_then(Value::as_str).unwrap_or("");
    if !version.starts_with("3.") {
        errors.push(format!("contracts/{rel}: expected OpenAPI 3.x version"));
    }
    let Some(paths) = val.get("paths").and_then(Value::as_object) else {
        errors.push(format!("contracts/{rel}: missing 'paths' object"));
        return;
    };
    if paths.is_empty() {
        errors.push(format!("contracts/{rel}: 'paths' must not be empty"));
    }

    for (path_str, methods_val) in paths {
        let Some(methods) = methods_val.as_object() else {
            continue;
        };
        for (method, op) in methods {
            let m_upper = method.to_uppercase();
            if !matches!(
                m_upper.as_str(),
                "GET" | "POST" | "PUT" | "PATCH" | "DELETE"
            ) {
                continue;
            }
            if op.get("operationId").and_then(Value::as_str).is_none() {
                errors.push(format!(
                    "contracts/{rel}: {m_upper} {path_str} missing operationId"
                ));
            }
            let responses = op.get("responses").and_then(Value::as_object);
            if responses.is_none_or(serde_json::Map::is_empty) {
                errors.push(format!(
                    "contracts/{rel}: {m_upper} {path_str} missing responses"
                ));
            }

            if let Some(ctx) = context {
                match op.get("x-spec-use-case").and_then(Value::as_str) {
                    Some(uc) => {
                        if !kb_use_cases.contains(uc) {
                            errors.push(format!(
                                "contracts/{rel}: {m_upper} {path_str} cites undefined use case '{uc}'"
                            ));
                        }
                        routes_out.insert(
                            (m_upper.clone(), path_str.clone()),
                            (ctx.to_owned(), uc.to_owned()),
                        );
                    }
                    None => errors.push(format!(
                        "contracts/{rel}: {m_upper} {path_str} missing x-spec-use-case"
                    )),
                }

                if let Some(ref_list) = op.get("x-spec-refusals").and_then(Value::as_array) {
                    for r in ref_list {
                        if let Some(code) = r.as_str() {
                            match refusals.get(code) {
                                Some(entry) => {
                                    let st = entry.status.to_string();
                                    if !responses.is_some_and(|rm| rm.contains_key(&st)) {
                                        errors.push(format!(
                                            "contracts/{rel}: {m_upper} {path_str} lists refusal '{code}' (HTTP {st}) but omits response '{st}'"
                                        ));
                                    }
                                }
                                None => errors.push(format!(
                                    "contracts/{rel}: {m_upper} {path_str} cites unknown refusal '{code}'"
                                )),
                            }
                        }
                    }
                }
            }
        }
    }
}

fn check_refusal_match(
    source: &str,
    code: &str,
    status: u16,
    refusals: &BTreeMap<String, RefusalEntry>,
    errors: &mut Vec<String>,
) {
    match refusals.get(code) {
        Some(entry) if entry.status == status => {}
        Some(entry) => errors.push(format!(
            "{source}: refusal '{code}' declares HTTP {status}, but refusals.yaml declares HTTP {}",
            entry.status
        )),
        None => errors.push(format!(
            "{source}: refusal '{code}' is not defined in contracts/refusals.yaml"
        )),
    }
}

/// Deterministic JSON Schema Draft 2020-12 validator covering the contract subset.
pub fn validate_value(
    value: &Value,
    schema: &Value,
    root_doc: &Value,
    path: &str,
    errors: &mut Vec<String>,
) {
    // Handle $ref
    if let Some(ref_str) = schema.get("$ref").and_then(Value::as_str) {
        match resolve_pointer(root_doc, ref_str) {
            Some(target) => validate_value(value, target, root_doc, path, errors),
            None => errors.push(format!("{path}: unresolved $ref '{ref_str}'")),
        }
        return;
    }

    // Handle oneOf
    if let Some(branches) = schema.get("oneOf").and_then(Value::as_array) {
        let mut matched = 0;
        for b in branches {
            let mut branch_errs = Vec::new();
            validate_value(value, b, root_doc, path, &mut branch_errs);
            if branch_errs.is_empty() {
                matched += 1;
            }
        }
        if matched != 1 {
            errors.push(format!(
                "{path}: expected value to match exactly 1 oneOf branch, matched {matched}"
            ));
        }
        return;
    }

    // const
    if let Some(expected) = schema.get("const")
        && value != expected
    {
        errors.push(format!("{path}: expected const {expected}, got {value}"));
        return;
    }

    // enum
    if let Some(allowed) = schema.get("enum").and_then(Value::as_array)
        && !allowed.contains(value)
    {
        errors.push(format!("{path}: value {value} is not in enum {allowed:?}"));
        return;
    }

    // type (single string or array of strings, e.g. ["integer", "null"])
    if let Some(type_val) = schema.get("type") {
        let allowed_types: Vec<&str> = match type_val {
            Value::String(s) => vec![s.as_str()],
            Value::Array(arr) => arr.iter().filter_map(Value::as_str).collect(),
            _ => Vec::new(),
        };
        if !allowed_types.is_empty() && !allowed_types.iter().any(|t| matches_json_type(value, t)) {
            errors.push(format!(
                "{path}: type mismatch (expected {allowed_types:?}, got {value})"
            ));
            return;
        }
    }

    // String constraints
    if let Some(s) = value.as_str() {
        if let Some(min_len) = schema.get("minLength").and_then(Value::as_u64)
            && (s.chars().count() as u64) < min_len
        {
            errors.push(format!(
                "{path}: string length {} < minLength {min_len}",
                s.chars().count()
            ));
        }
        if let Some(pat) = schema.get("pattern").and_then(Value::as_str)
            && let Ok(re) = Regex::new(pat)
            && !re.is_match(s)
        {
            errors.push(format!(
                "{path}: string '{s}' does not match pattern '{pat}'"
            ));
        }
        if let Some(fmt) = schema.get("format").and_then(Value::as_str) {
            match fmt {
                "date" => {
                    if NaiveDate::parse_from_str(s, "%Y-%m-%d").is_err() {
                        errors.push(format!("{path}: '{s}' is not a valid YYYY-MM-DD date"));
                    }
                }
                "date-time" => {
                    let utc_re =
                        Regex::new(r"^[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9]{2}:[0-9]{2}:[0-9]{2}Z$")
                            .expect("valid regex");
                    if !utc_re.is_match(s) || DateTime::parse_from_rfc3339(s).is_err() {
                        errors.push(format!(
                            "{path}: '{s}' must be whole-second RFC 3339 UTC (YYYY-MM-DDTHH:MM:SSZ)"
                        ));
                    }
                }
                _ => {}
            }
        }
    }

    // Integer / Number bounds
    if let Some(n) = value.as_i64() {
        if let Some(min) = schema.get("minimum").and_then(Value::as_i64)
            && n < min
        {
            errors.push(format!("{path}: {n} < minimum {min}"));
        }
        if let Some(max) = schema.get("maximum").and_then(Value::as_i64)
            && n > max
        {
            errors.push(format!("{path}: {n} > maximum {max}"));
        }
    }

    // Array constraints
    if let Some(arr) = value.as_array() {
        if let Some(min_items) = schema.get("minItems").and_then(Value::as_u64)
            && (arr.len() as u64) < min_items
        {
            errors.push(format!(
                "{path}: array length {} < minItems {min_items}",
                arr.len()
            ));
        }
        if let Some(item_schema) = schema.get("items") {
            for (idx, item) in arr.iter().enumerate() {
                validate_value(
                    item,
                    item_schema,
                    root_doc,
                    &format!("{path}[{idx}]"),
                    errors,
                );
            }
        }
    }

    // Object constraints
    if let Some(obj) = value.as_object() {
        if let Some(req) = schema.get("required").and_then(Value::as_array) {
            for k in req.iter().filter_map(Value::as_str) {
                if !obj.contains_key(k) {
                    errors.push(format!("{path}: missing required property '{k}'"));
                }
            }
        }
        let props = schema.get("properties").and_then(Value::as_object);
        let disallow_extra = schema.get("additionalProperties") == Some(&Value::Bool(false));
        for (k, v) in obj {
            let child_path = format!("{path}.{k}");
            if let Some(prop_schema) = props.and_then(|p| p.get(k)) {
                validate_value(v, prop_schema, root_doc, &child_path, errors);
            } else if disallow_extra {
                errors.push(format!("{child_path}: unexpected additional property"));
            }
        }
    }
}

fn matches_json_type(value: &Value, expected: &str) -> bool {
    match expected {
        "null" => value.is_null(),
        "boolean" => value.is_boolean(),
        "integer" => value.is_i64() || value.is_u64(),
        "number" => value.is_number(),
        "string" => value.is_string(),
        "array" => value.is_array(),
        "object" => value.is_object(),
        _ => true,
    }
}

fn resolve_pointer<'a>(root: &'a Value, ref_str: &str) -> Option<&'a Value> {
    let ptr = ref_str.strip_prefix('#')?;
    root.pointer(ptr)
}

fn read_yaml<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T> {
    let src =
        fs::read_to_string(path).with_context(|| format!("failed to read {}", path.display()))?;
    serde_yaml_ng::from_str(&src).with_context(|| format!("invalid YAML in {}", path.display()))
}

fn read_json(path: &Path) -> Result<Value> {
    let src =
        fs::read_to_string(path).with_context(|| format!("failed to read {}", path.display()))?;
    serde_json::from_str(&src).with_context(|| format!("invalid JSON in {}", path.display()))
}

fn read_json_as<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T> {
    let src =
        fs::read_to_string(path).with_context(|| format!("failed to read {}", path.display()))?;
    serde_json::from_str(&src).with_context(|| format!("invalid JSON in {}", path.display()))
}

pub fn contracts_dir(ws: &WorkspacePaths) -> Option<PathBuf> {
    ws.project
        .project
        .contracts_root
        .as_ref()
        .map(|rel| ws.root.join(rel))
}
