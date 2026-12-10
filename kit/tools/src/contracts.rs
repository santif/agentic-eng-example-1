use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use anyhow::{Context, Result};
use chrono::DateTime;
use jsonschema::{Draft, Validator};
use regex::Regex;
use serde::Deserialize;
use serde_json::{Map, Value};
use walkdir::WalkDir;

use crate::config::WorkspacePaths;
use crate::markdown;
use crate::okf;

static UTC_WHOLE_SECOND_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9]{2}:[0-9]{2}:[0-9]{2}Z$").expect("valid regex")
});

static PARTIAL_UNIQUE_COLS_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)partial\s+unique\s*\(([^)]+)\)").expect("valid regex"));

#[derive(Debug, Deserialize)]
struct RefusalCatalogue {
    #[serde(default)]
    extra_field_schemas: BTreeMap<String, Value>,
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
    #[serde(default)]
    unsupported_media_type_status: Option<u16>,
    #[serde(default)]
    unsupported_media_type_refusal: Option<String>,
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
    #[serde(default)]
    request_fingerprints: Option<RequestFingerprints>,
    tables: BTreeMap<String, DataTable>,
}

#[derive(Debug, Deserialize)]
struct RequestFingerprints {
    #[serde(default)]
    commands: Vec<FingerprintCommand>,
}

#[derive(Debug, Deserialize)]
struct FingerprintCommand {
    kind: String,
    #[serde(default)]
    fields: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct DataTable {
    #[serde(default)]
    parent: Option<String>,
    #[serde(default)]
    primary_key: Vec<String>,
    #[serde(default)]
    optimistic_version_column: Option<String>,
    #[serde(default)]
    stage_column: Option<String>,
    #[serde(default)]
    stages: Vec<String>,
    #[serde(default)]
    unique_constraints: Vec<Value>,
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

const VALID_SCHEMA_KEYWORDS: &[&str] = &[
    // Draft 2020-12 core
    "$schema",
    "$id",
    "$ref",
    "$dynamicRef",
    "$anchor",
    "$dynamicAnchor",
    "$defs",
    "$vocabulary",
    "$comment",
    // Applicators
    "prefixItems",
    "items",
    "contains",
    "additionalProperties",
    "properties",
    "patternProperties",
    "dependentSchemas",
    "propertyNames",
    "if",
    "then",
    "else",
    "allOf",
    "anyOf",
    "oneOf",
    "not",
    "unevaluatedItems",
    "unevaluatedProperties",
    // Validation
    "type",
    "enum",
    "const",
    "multipleOf",
    "maximum",
    "exclusiveMaximum",
    "minimum",
    "exclusiveMinimum",
    "maxLength",
    "minLength",
    "pattern",
    "maxItems",
    "minItems",
    "uniqueItems",
    "maxContains",
    "minContains",
    "maxProperties",
    "minProperties",
    "required",
    "dependentRequired",
    // Format & content
    "format",
    "contentEncoding",
    "contentMediaType",
    "contentSchema",
    // Metadata
    "title",
    "description",
    "default",
    "deprecated",
    "readOnly",
    "writeOnly",
    "examples",
    // OpenAPI 3.1 Schema Object vocabulary
    "discriminator",
    "xml",
    "externalDocs",
    "example",
];

const OAS_ROOT_KEYS: &[&str] = &[
    "openapi",
    "info",
    "jsonSchemaDialect",
    "servers",
    "paths",
    "webhooks",
    "components",
    "security",
    "tags",
    "externalDocs",
];

const OAS_INFO_KEYS: &[&str] = &[
    "title",
    "summary",
    "description",
    "termsOfService",
    "contact",
    "license",
    "version",
];

const OAS_PATH_ITEM_KEYS: &[&str] = &[
    "$ref",
    "summary",
    "description",
    "get",
    "put",
    "post",
    "delete",
    "options",
    "head",
    "patch",
    "trace",
    "servers",
    "parameters",
];

const OAS_OPERATION_KEYS: &[&str] = &[
    "tags",
    "summary",
    "description",
    "externalDocs",
    "operationId",
    "parameters",
    "requestBody",
    "responses",
    "callbacks",
    "deprecated",
    "security",
    "servers",
];

const OAS_PARAMETER_KEYS: &[&str] = &[
    "$ref",
    "name",
    "in",
    "description",
    "required",
    "deprecated",
    "allowEmptyValue",
    "style",
    "explode",
    "allowReserved",
    "schema",
    "example",
    "examples",
    "content",
];

const OAS_REQUEST_BODY_KEYS: &[&str] = &["$ref", "description", "content", "required"];

const OAS_RESPONSE_KEYS: &[&str] = &["$ref", "description", "headers", "content", "links"];

const OAS_MEDIA_TYPE_KEYS: &[&str] = &["schema", "example", "examples", "encoding"];

const OAS_HEADER_KEYS: &[&str] = &[
    "$ref",
    "description",
    "required",
    "deprecated",
    "allowEmptyValue",
    "style",
    "explode",
    "allowReserved",
    "schema",
    "example",
    "examples",
    "content",
];

const OAS_COMPONENTS_KEYS: &[&str] = &[
    "schemas",
    "responses",
    "parameters",
    "examples",
    "requestBodies",
    "headers",
    "securitySchemes",
    "links",
    "callbacks",
    "pathItems",
];

pub fn check_contracts(ws: &WorkspacePaths) -> Result<Vec<String>> {
    let Some(ref contracts_rel) = ws.project.project.contracts_root else {
        return Ok(Vec::new());
    };
    let contracts_dir = ws.root.join(contracts_rel);
    if !contracts_dir.is_dir() {
        return Ok(vec![format!(
            "{}: contracts directory is missing",
            contracts_rel.display()
        )]);
    }

    let mut errors = Vec::new();
    let kb_scan = okf::check_bundle(ws, &[])?;

    // Collect known KB Use Case IDs, actor-triggered Use Cases, and KB Event titles
    let mut kb_use_cases = BTreeSet::new();
    let mut actor_use_cases = BTreeSet::new();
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
                    let is_actor = kd.doc.fields.iter().any(|f| {
                        f.key.ends_with("-trigger")
                            && matches!(
                                &f.value,
                                crate::frontmatter::FieldValue::Scalar(s) if s.value == "actor"
                            )
                    });
                    if is_actor {
                        actor_use_cases.insert(id.clone());
                    }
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

    // 1. Validate refusals.yaml (catalogue + extra_field_schemas)
    let refusals_path = contracts_dir.join("refusals.yaml");
    let kebab_re = Regex::new(r"^[a-z][a-z0-9-]*$").expect("valid regex");
    let mut extra_field_validators: BTreeMap<String, Validator> = BTreeMap::new();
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
                for (schema_key, schema_val) in &cat.extra_field_schemas {
                    match schema_key.split_once('.') {
                        Some((ref_code, field_name)) => match cat.refusals.get(ref_code) {
                            Some(ref_entry) => {
                                if !ref_entry.extra_fields.iter().any(|f| f == field_name) {
                                    errors.push(format!(
                                        "contracts/refusals.yaml: extra_field_schemas '{schema_key}' names field '{field_name}' not listed in refusal '{ref_code}' extra_fields"
                                    ));
                                }
                            }
                            None => errors.push(format!(
                                "contracts/refusals.yaml: extra_field_schemas '{schema_key}' references unknown refusal '{ref_code}'"
                            )),
                        },
                        None => errors.push(format!(
                            "contracts/refusals.yaml: extra_field_schemas key '{schema_key}' must have format '<refusal-code>.<field>'"
                        )),
                    }
                    let origin =
                        format!("contracts/refusals.yaml (extra_field_schemas.{schema_key})");
                    validate_schema_definition(schema_val, schema_val, &origin, "$", &mut errors);
                    match compile_validator(schema_val) {
                        Ok(v) => {
                            extra_field_validators.insert(schema_key.clone(), v);
                        }
                        Err(e) => errors.push(format!("{origin}: {e}")),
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

    // 2. Validate HTTP & External OpenAPI specs against OpenAPI 3.1 + Draft 2020-12 meta-schema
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

    // Parse external OpenAPI specs (e.g. contracts/external/*.openapi.yaml)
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

    // Verify every actor-triggered Use Case in KB has an HTTP route
    let covered_use_cases: BTreeSet<&str> =
        openapi_routes.values().map(|(_, uc)| uc.as_str()).collect();
    for uc in &actor_use_cases {
        if !covered_use_cases.contains(uc.as_str()) {
            errors.push(format!(
                "contracts/http: actor-triggered use case '{uc}' has no HTTP route in contracts/http/*.openapi.yaml"
            ));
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
                match (
                    &edge.uniform_malformed_input.unsupported_media_type_refusal,
                    edge.uniform_malformed_input.unsupported_media_type_status,
                ) {
                    (Some(code), Some(status)) => check_refusal_match(
                        "contracts/edge.yaml (uniform_malformed_input)",
                        code,
                        status,
                        &refusals,
                        &mut errors,
                    ),
                    (Some(_), None) | (None, Some(_)) => errors.push(
                        "contracts/edge.yaml (uniform_malformed_input): unsupported_media_type_refusal and unsupported_media_type_status must be set together".to_owned(),
                    ),
                    (None, None) => {}
                }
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

    // 4. Validate Event JSON Schemas against Draft 2020-12 meta-schema, envelope, KB Event Catalogs, and project.toml
    let events_dir = contracts_dir.join("events");
    let mut event_validators: BTreeMap<String, Validator> = BTreeMap::new();
    let mut envelope_validator: Option<Validator> = None;
    let mut envelope_schema_val: Option<Value> = None;
    let mut schema_event_titles: BTreeSet<String> = BTreeSet::new();

    if events_dir.is_dir() {
        let env_path = events_dir.join("envelope.schema.json");
        if !env_path.is_file() {
            errors.push(
                "contracts/events/envelope.schema.json: missing common envelope schema".to_owned(),
            );
        } else {
            match read_json(&env_path) {
                Ok(env_val) => {
                    validate_schema_definition(
                        &env_val,
                        &env_val,
                        "contracts/events/envelope.schema.json",
                        "$",
                        &mut errors,
                    );
                    match compile_validator(&env_val) {
                        Ok(v) => envelope_validator = Some(v),
                        Err(e) => {
                            errors.push(format!("contracts/events/envelope.schema.json: {e}"))
                        }
                    }
                    envelope_schema_val = Some(env_val);
                }
                Err(e) => errors.push(format!("contracts/events/envelope.schema.json: {e}")),
            }
        }

        for entry in fs::read_dir(&events_dir)? {
            let entry = entry?;
            let p = entry.path();
            let fname = entry.file_name().to_string_lossy().to_string();
            if !p.is_file() || !fname.ends_with(".schema.json") || fname == "envelope.schema.json" {
                continue;
            }
            let rel = format!("events/{fname}");
            let origin = format!("contracts/{rel}");
            let expected_topic = fname.trim_end_matches(".schema.json");
            match read_json(&p) {
                Ok(val) => {
                    validate_schema_definition(&val, &val, &origin, "$", &mut errors);

                    if val.get("x-spec-topic").and_then(Value::as_str) != Some(expected_topic) {
                        errors.push(format!(
                            "{origin}: x-spec-topic must equal '{expected_topic}'"
                        ));
                    }
                    if let Some(title) = val.get("title").and_then(Value::as_str) {
                        schema_event_titles.insert(title.to_owned());
                    }
                    match val.get("x-spec-publisher").and_then(Value::as_str) {
                        Some(pub_ctx) => match ws.project.contexts.get(pub_ctx) {
                            Some(spec) if spec.publishes_events => {}
                            Some(_) => errors.push(format!(
                                "{origin}: publisher context '{pub_ctx}' has publishes_events = false in project.toml"
                            )),
                            None => errors.push(format!(
                                "{origin}: unknown publisher context '{pub_ctx}'"
                            )),
                        },
                        None => errors.push(format!("{origin}: missing x-spec-publisher")),
                    }
                    if let Some(consumers) = val.get("x-spec-consumers").and_then(Value::as_array) {
                        for c in consumers {
                            if let Some(cname) = c.as_str()
                                && !ws.project.contexts.contains_key(cname)
                            {
                                errors
                                    .push(format!("{origin}: unknown consumer context '{cname}'"));
                            }
                        }
                    } else {
                        errors.push(format!("{origin}: missing x-spec-consumers array"));
                    }

                    if let Some(ref env_val) = envelope_schema_val {
                        check_event_envelope_conformance(
                            &origin,
                            expected_topic,
                            &val,
                            env_val,
                            &mut errors,
                        );
                    }

                    match compile_validator(&val) {
                        Ok(v) => {
                            event_validators.insert(rel, v);
                        }
                        Err(e) => errors.push(format!("{origin}: {e}")),
                    }
                }
                Err(e) => errors.push(format!("{origin}: {e}")),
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

    // 5. Validate normative relational data specs (zero json/jsonb columns + key/column integrity)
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
                if let Some(ref fps) = dc.request_fingerprints {
                    for cmd in &fps.commands {
                        if cmd.kind.trim().is_empty() {
                            errors.push(format!(
                                "contracts/{rel}: request_fingerprints command has blank kind"
                            ));
                        }
                        if cmd.fields.is_empty() {
                            errors.push(format!(
                                "contracts/{rel}: request_fingerprints command '{}' must declare non-empty fields",
                                cmd.kind
                            ));
                        }
                    }
                }
                for (table_name, table) in &dc.tables {
                    if let Some(ref parent) = table.parent
                        && !dc.tables.contains_key(parent)
                    {
                        errors.push(format!(
                            "contracts/{rel}: table '{table_name}' references unknown parent table '{parent}'"
                        ));
                    }
                    for pk_col in &table.primary_key {
                        if !table.columns.contains_key(pk_col) {
                            errors.push(format!(
                                "contracts/{rel}: table '{table_name}' primary_key column '{pk_col}' does not exist in columns"
                            ));
                        }
                    }
                    if let Some(ref ver_col) = table.optimistic_version_column
                        && !table.columns.contains_key(ver_col)
                    {
                        errors.push(format!(
                            "contracts/{rel}: table '{table_name}' optimistic_version_column '{ver_col}' does not exist in columns"
                        ));
                    }
                    if let Some(ref stage_col) = table.stage_column {
                        if !table.columns.contains_key(stage_col) {
                            errors.push(format!(
                                "contracts/{rel}: table '{table_name}' stage_column '{stage_col}' does not exist in columns"
                            ));
                        }
                    } else if !table.stages.is_empty() {
                        errors.push(format!(
                            "contracts/{rel}: table '{table_name}' defines stages without stage_column"
                        ));
                    }
                    for uc in &table.unique_constraints {
                        match uc {
                            Value::Array(cols) => {
                                for c in cols {
                                    if let Some(col_name) = c.as_str()
                                        && !table.columns.contains_key(col_name)
                                    {
                                        errors.push(format!(
                                            "contracts/{rel}: table '{table_name}' unique_constraints column '{col_name}' does not exist in columns"
                                        ));
                                    }
                                }
                            }
                            Value::String(expr) => {
                                if let Some(caps) = PARTIAL_UNIQUE_COLS_RE.captures(expr) {
                                    for raw_col in caps[1].split(',') {
                                        let col_name = raw_col.trim();
                                        if !col_name.is_empty()
                                            && !table.columns.contains_key(col_name)
                                        {
                                            errors.push(format!(
                                                "contracts/{rel}: table '{table_name}' partial unique constraint column '{col_name}' does not exist in columns"
                                            ));
                                        }
                                    }
                                }
                            }
                            _ => errors.push(format!(
                                "contracts/{rel}: table '{table_name}' unique_constraints entry must be an array of columns or partial-unique string"
                            )),
                        }
                    }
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

    // 6. Validate golden samples against manifest.json & compiled JSON Schema validators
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
                            if let Some(ref env_v) = envelope_validator {
                                for err in env_v.iter_errors(&sample_val) {
                                    errors.push(format!(
                                        "contracts/samples/{} (envelope): {}",
                                        entry.file,
                                        format_validation_error(&err)
                                    ));
                                }
                            }
                            match event_validators.get(schema_rel) {
                                Some(validator) => {
                                    for err in validator.iter_errors(&sample_val) {
                                        errors.push(format!(
                                            "contracts/samples/{}: {}",
                                            entry.file,
                                            format_validation_error(&err)
                                        ));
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
                                            match compile_openapi_schema_validator(
                                                spec_root, schema_val,
                                            ) {
                                                Ok(validator) => {
                                                    for err in validator.iter_errors(&sample_val) {
                                                        errors.push(format!(
                                                            "contracts/samples/{}: {}",
                                                            entry.file,
                                                            format_validation_error(&err)
                                                        ));
                                                    }
                                                }
                                                Err(e) => errors.push(format!(
                                                    "contracts/samples/{}: cannot compile schema '{schema_name}': {e}",
                                                    entry.file
                                                )),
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
                                            match obj.get(req_extra) {
                                                Some(extra_val) => {
                                                    let key = format!("{code}.{req_extra}");
                                                    if let Some(validator) =
                                                        extra_field_validators.get(&key)
                                                    {
                                                        for err in validator.iter_errors(extra_val)
                                                        {
                                                            errors.push(format!(
                                                                "contracts/samples/{} ({req_extra}): {}",
                                                                entry.file,
                                                                format_validation_error(&err)
                                                            ));
                                                        }
                                                    }
                                                }
                                                None => errors.push(format!(
                                                    "contracts/samples/{}: refusal '{code}' missing extra field '{req_extra}'",
                                                    entry.file
                                                )),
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
                for ev_schema in event_validators.keys() {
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
    let origin = format!("contracts/{rel}");

    // 1. Validate against OpenAPI 3.1 typed specification using `oas3`
    match serde_json::from_value::<oas3::Spec>(val.clone()) {
        Ok(spec) => {
            if let Err(e) = spec.validate_version() {
                errors.push(format!("{origin}: OpenAPI 3.1 version error: {e}"));
            }
        }
        Err(e) => {
            errors.push(format!("{origin}: invalid OpenAPI 3.1 document: {e}"));
        }
    }

    // 2. Strict OpenAPI 3.1 object key validation + exhaustive $ref resolution + embedded JSON Schema validation
    let Some(root_obj) = val.as_object() else {
        errors.push(format!("{origin}: OpenAPI document must be an object"));
        return;
    };
    check_allowed_keys(root_obj, OAS_ROOT_KEYS, &origin, "$", errors);

    if let Some(info_obj) = root_obj.get("info").and_then(Value::as_object) {
        check_allowed_keys(info_obj, OAS_INFO_KEYS, &origin, "$.info", errors);
    } else {
        errors.push(format!("{origin}: missing required 'info' object"));
    }

    // Exhaustively check every $ref anywhere in the OpenAPI document
    check_all_refs_in_value(val, val, &origin, "$", errors);

    // Validate components
    if let Some(comp_obj) = root_obj.get("components").and_then(Value::as_object) {
        check_allowed_keys(
            comp_obj,
            OAS_COMPONENTS_KEYS,
            &origin,
            "$.components",
            errors,
        );
        if let Some(schemas) = comp_obj.get("schemas").and_then(Value::as_object) {
            for (name, schema_val) in schemas {
                let sp = format!("$.components.schemas.{name}");
                validate_openapi_schema(val, schema_val, &origin, &sp, errors);
            }
        }
        if let Some(params) = comp_obj.get("parameters").and_then(Value::as_object) {
            for (name, param_val) in params {
                let pp = format!("$.components.parameters.{name}");
                validate_openapi_parameter(val, param_val, &origin, &pp, errors);
            }
        }
        if let Some(headers) = comp_obj.get("headers").and_then(Value::as_object) {
            for (name, hdr_val) in headers {
                let hp = format!("$.components.headers.{name}");
                validate_openapi_header(val, hdr_val, &origin, &hp, errors);
            }
        }
        if let Some(bodies) = comp_obj.get("requestBodies").and_then(Value::as_object) {
            for (name, body_val) in bodies {
                let bp = format!("$.components.requestBodies.{name}");
                validate_openapi_request_body(val, body_val, &origin, &bp, errors);
            }
        }
        if let Some(resps) = comp_obj.get("responses").and_then(Value::as_object) {
            for (name, resp_val) in resps {
                let rp = format!("$.components.responses.{name}");
                validate_openapi_response(val, resp_val, &origin, &rp, errors);
            }
        }
    }

    // 3. Validate paths, operations, parameters, bodies, responses, and project extensions
    let Some(paths) = root_obj.get("paths").and_then(Value::as_object) else {
        errors.push(format!("{origin}: missing 'paths' object"));
        return;
    };
    if paths.is_empty() {
        errors.push(format!("{origin}: 'paths' must not be empty"));
    }

    for (path_str, path_item_val) in paths {
        if !path_str.starts_with('/') && !path_str.starts_with("x-") {
            errors.push(format!(
                "{origin}: path key '{path_str}' must start with '/'"
            ));
        }
        let Some(path_item) = path_item_val.as_object() else {
            errors.push(format!("{origin}: path '{path_str}' must be an object"));
            continue;
        };
        let path_loc = format!("$.paths['{path_str}']");
        check_allowed_keys(path_item, OAS_PATH_ITEM_KEYS, &origin, &path_loc, errors);

        if let Some(params) = path_item.get("parameters").and_then(Value::as_array) {
            for (i, p) in params.iter().enumerate() {
                validate_openapi_parameter(
                    val,
                    p,
                    &origin,
                    &format!("{path_loc}.parameters[{i}]"),
                    errors,
                );
            }
        }

        for (method, op) in path_item {
            let m_lower = method.to_lowercase();
            if !matches!(
                m_lower.as_str(),
                "get" | "post" | "put" | "patch" | "delete" | "options" | "head" | "trace"
            ) {
                continue;
            }
            let m_upper = method.to_uppercase();
            let op_loc = format!("{path_loc}.{method}");
            let Some(op_obj) = op.as_object() else {
                errors.push(format!("{origin}: {op_loc} must be an object"));
                continue;
            };
            check_allowed_keys(op_obj, OAS_OPERATION_KEYS, &origin, &op_loc, errors);

            if let Some(params) = op_obj.get("parameters").and_then(Value::as_array) {
                for (i, p) in params.iter().enumerate() {
                    validate_openapi_parameter(
                        val,
                        p,
                        &origin,
                        &format!("{op_loc}.parameters[{i}]"),
                        errors,
                    );
                }
            }
            if let Some(req_body) = op_obj.get("requestBody") {
                validate_openapi_request_body(
                    val,
                    req_body,
                    &origin,
                    &format!("{op_loc}.requestBody"),
                    errors,
                );
            }
            if let Some(resps) = op_obj.get("responses").and_then(Value::as_object) {
                for (code, resp_val) in resps {
                    validate_openapi_response(
                        val,
                        resp_val,
                        &origin,
                        &format!("{op_loc}.responses['{code}']"),
                        errors,
                    );
                }
            }

            if op_obj.get("operationId").and_then(Value::as_str).is_none() {
                errors.push(format!(
                    "{origin}: {m_upper} {path_str} missing operationId"
                ));
            }
            let responses = op_obj.get("responses").and_then(Value::as_object);
            if responses.is_none_or(Map::is_empty) {
                errors.push(format!("{origin}: {m_upper} {path_str} missing responses"));
            }

            if let Some(ctx) = context {
                match op_obj.get("x-spec-use-case").and_then(Value::as_str) {
                    Some(uc) => {
                        if !kb_use_cases.contains(uc) {
                            errors.push(format!(
                                "{origin}: {m_upper} {path_str} cites undefined use case '{uc}'"
                            ));
                        }
                        routes_out.insert(
                            (m_upper.clone(), path_str.clone()),
                            (ctx.to_owned(), uc.to_owned()),
                        );
                    }
                    None => errors.push(format!(
                        "{origin}: {m_upper} {path_str} missing x-spec-use-case"
                    )),
                }

                if let Some(ref_list) = op_obj.get("x-spec-refusals").and_then(Value::as_array) {
                    let mut seen_refusals = BTreeSet::new();
                    for r in ref_list {
                        if let Some(code) = r.as_str() {
                            if !seen_refusals.insert(code) {
                                errors.push(format!(
                                    "{origin}: {m_upper} {path_str} lists duplicate refusal '{code}'"
                                ));
                            }
                            match refusals.get(code) {
                                Some(entry) => {
                                    let st = entry.status.to_string();
                                    if !responses.is_some_and(|rm| rm.contains_key(&st)) {
                                        errors.push(format!(
                                            "{origin}: {m_upper} {path_str} lists refusal '{code}' (HTTP {st}) but omits response '{st}'"
                                        ));
                                    }
                                }
                                None => errors.push(format!(
                                    "{origin}: {m_upper} {path_str} cites unknown refusal '{code}'"
                                )),
                            }
                        }
                    }
                }
            }
        }
    }
}

fn validate_openapi_parameter(
    spec_root: &Value,
    val: &Value,
    origin: &str,
    loc: &str,
    errors: &mut Vec<String>,
) {
    let Some(obj) = val.as_object() else {
        errors.push(format!("{origin} ({loc}): parameter must be an object"));
        return;
    };
    check_allowed_keys(obj, OAS_PARAMETER_KEYS, origin, loc, errors);
    if let Some(schema) = obj.get("schema") {
        validate_openapi_schema(spec_root, schema, origin, &format!("{loc}.schema"), errors);
    }
    if let Some(content) = obj.get("content").and_then(Value::as_object) {
        validate_openapi_content(
            spec_root,
            content,
            origin,
            &format!("{loc}.content"),
            errors,
        );
    }
}

fn validate_openapi_header(
    spec_root: &Value,
    val: &Value,
    origin: &str,
    loc: &str,
    errors: &mut Vec<String>,
) {
    let Some(obj) = val.as_object() else {
        errors.push(format!("{origin} ({loc}): header must be an object"));
        return;
    };
    check_allowed_keys(obj, OAS_HEADER_KEYS, origin, loc, errors);
    if let Some(schema) = obj.get("schema") {
        validate_openapi_schema(spec_root, schema, origin, &format!("{loc}.schema"), errors);
    }
    if let Some(content) = obj.get("content").and_then(Value::as_object) {
        validate_openapi_content(
            spec_root,
            content,
            origin,
            &format!("{loc}.content"),
            errors,
        );
    }
}

fn validate_openapi_request_body(
    spec_root: &Value,
    val: &Value,
    origin: &str,
    loc: &str,
    errors: &mut Vec<String>,
) {
    let Some(obj) = val.as_object() else {
        errors.push(format!("{origin} ({loc}): requestBody must be an object"));
        return;
    };
    check_allowed_keys(obj, OAS_REQUEST_BODY_KEYS, origin, loc, errors);
    if let Some(content) = obj.get("content").and_then(Value::as_object) {
        validate_openapi_content(
            spec_root,
            content,
            origin,
            &format!("{loc}.content"),
            errors,
        );
    }
}

fn validate_openapi_response(
    spec_root: &Value,
    val: &Value,
    origin: &str,
    loc: &str,
    errors: &mut Vec<String>,
) {
    let Some(obj) = val.as_object() else {
        errors.push(format!("{origin} ({loc}): response must be an object"));
        return;
    };
    check_allowed_keys(obj, OAS_RESPONSE_KEYS, origin, loc, errors);
    if let Some(headers) = obj.get("headers").and_then(Value::as_object) {
        for (hdr_name, hdr_val) in headers {
            validate_openapi_header(
                spec_root,
                hdr_val,
                origin,
                &format!("{loc}.headers['{hdr_name}']"),
                errors,
            );
        }
    }
    if let Some(content) = obj.get("content").and_then(Value::as_object) {
        validate_openapi_content(
            spec_root,
            content,
            origin,
            &format!("{loc}.content"),
            errors,
        );
    }
}

fn validate_openapi_content(
    spec_root: &Value,
    content: &Map<String, Value>,
    origin: &str,
    loc: &str,
    errors: &mut Vec<String>,
) {
    for (mt, mt_val) in content {
        let mt_loc = format!("{loc}['{mt}']");
        let Some(mt_obj) = mt_val.as_object() else {
            errors.push(format!("{origin} ({mt_loc}): media type must be an object"));
            continue;
        };
        check_allowed_keys(mt_obj, OAS_MEDIA_TYPE_KEYS, origin, &mt_loc, errors);
        if let Some(schema) = mt_obj.get("schema") {
            validate_openapi_schema(
                spec_root,
                schema,
                origin,
                &format!("{mt_loc}.schema"),
                errors,
            );
        }
    }
}

fn validate_openapi_schema(
    spec_root: &Value,
    schema_val: &Value,
    origin: &str,
    loc: &str,
    errors: &mut Vec<String>,
) {
    let prev_len = errors.len();
    validate_schema_definition(schema_val, spec_root, origin, loc, errors);
    if errors.len() == prev_len
        && let Err(e) = compile_openapi_schema_validator(spec_root, schema_val)
    {
        errors.push(format!("{origin} ({loc}): schema compilation failed: {e}"));
    }
}

fn validate_schema_definition(
    schema: &Value,
    root_doc: &Value,
    origin: &str,
    loc: &str,
    errors: &mut Vec<String>,
) {
    if let Err(err) = jsonschema::draft202012::meta::validate(schema) {
        errors.push(format!(
            "{origin} ({loc}): violates JSON Schema Draft 2020-12 meta-schema: {}",
            format_validation_error(&err)
        ));
    }
    check_schema_keywords_and_refs(schema, root_doc, origin, loc, errors);
}

fn check_schema_keywords_and_refs(
    schema: &Value,
    root_doc: &Value,
    origin: &str,
    loc: &str,
    errors: &mut Vec<String>,
) {
    if schema.is_boolean() {
        return;
    }
    let Some(obj) = schema.as_object() else {
        errors.push(format!(
            "{origin} ({loc}): schema must be an object or boolean"
        ));
        return;
    };

    for key in obj.keys() {
        if !key.starts_with("x-") && !VALID_SCHEMA_KEYWORDS.contains(&key.as_str()) {
            errors.push(format!(
                "{origin} ({loc}): unknown JSON Schema keyword '{key}'"
            ));
        }
    }

    if let Some(ref_val) = obj.get("$ref") {
        match ref_val.as_str() {
            Some(ref_str) => {
                if resolve_pointer(root_doc, ref_str).is_none() {
                    errors.push(format!("{origin} ({loc}): unresolved $ref '{ref_str}'"));
                }
            }
            None => errors.push(format!("{origin} ({loc}): $ref must be a string")),
        }
    }

    // If additionalProperties is false and no combinators/patternProperties exist, every required key must appear in properties
    if obj.get("additionalProperties") == Some(&Value::Bool(false))
        && !obj.contains_key("allOf")
        && !obj.contains_key("anyOf")
        && !obj.contains_key("oneOf")
        && !obj.contains_key("patternProperties")
        && let Some(req_arr) = obj.get("required").and_then(Value::as_array)
        && let Some(props) = obj.get("properties").and_then(Value::as_object)
    {
        for req_k in req_arr.iter().filter_map(Value::as_str) {
            if !props.contains_key(req_k) {
                errors.push(format!(
                    "{origin} ({loc}): required property '{req_k}' is not declared in properties while additionalProperties is false"
                ));
            }
        }
    }

    // Recurse into subschema maps
    for map_kw in [
        "properties",
        "patternProperties",
        "$defs",
        "dependentSchemas",
    ] {
        if let Some(map) = obj.get(map_kw).and_then(Value::as_object) {
            for (k, sub) in map {
                check_schema_keywords_and_refs(
                    sub,
                    root_doc,
                    origin,
                    &format!("{loc}.{map_kw}.{k}"),
                    errors,
                );
            }
        }
    }

    // Recurse into single subschema keywords
    for single_kw in [
        "items",
        "contains",
        "additionalProperties",
        "propertyNames",
        "not",
        "if",
        "then",
        "else",
        "contentSchema",
        "unevaluatedItems",
        "unevaluatedProperties",
    ] {
        if let Some(sub) = obj.get(single_kw) {
            check_schema_keywords_and_refs(
                sub,
                root_doc,
                origin,
                &format!("{loc}.{single_kw}"),
                errors,
            );
        }
    }

    // Recurse into subschema array keywords
    for arr_kw in ["prefixItems", "allOf", "anyOf", "oneOf"] {
        if let Some(arr) = obj.get(arr_kw).and_then(Value::as_array) {
            for (idx, sub) in arr.iter().enumerate() {
                check_schema_keywords_and_refs(
                    sub,
                    root_doc,
                    origin,
                    &format!("{loc}.{arr_kw}[{idx}]"),
                    errors,
                );
            }
        }
    }
}

fn check_all_refs_in_value(
    node: &Value,
    root_doc: &Value,
    origin: &str,
    loc: &str,
    errors: &mut Vec<String>,
) {
    match node {
        Value::Object(map) => {
            if let Some(ref_val) = map.get("$ref") {
                match ref_val.as_str() {
                    Some(ref_str) => {
                        if resolve_pointer(root_doc, ref_str).is_none() {
                            errors.push(format!("{origin} ({loc}): unresolved $ref '{ref_str}'"));
                        }
                    }
                    None => errors.push(format!("{origin} ({loc}): $ref must be a string")),
                }
            }
            for (k, v) in map {
                if k == "$ref" {
                    continue;
                }
                check_all_refs_in_value(v, root_doc, origin, &format!("{loc}.{k}"), errors);
            }
        }
        Value::Array(arr) => {
            for (i, item) in arr.iter().enumerate() {
                check_all_refs_in_value(item, root_doc, origin, &format!("{loc}[{i}]"), errors);
            }
        }
        _ => {}
    }
}

fn check_allowed_keys(
    obj: &Map<String, Value>,
    allowed: &[&str],
    origin: &str,
    loc: &str,
    errors: &mut Vec<String>,
) {
    for key in obj.keys() {
        if !key.starts_with("x-") && !allowed.contains(&key.as_str()) {
            errors.push(format!(
                "{origin} ({loc}): unknown OpenAPI 3.1 field '{key}'"
            ));
        }
    }
}

fn check_event_envelope_conformance(
    origin: &str,
    expected_topic: &str,
    event_schema: &Value,
    envelope_schema: &Value,
    errors: &mut Vec<String>,
) {
    if event_schema.get("type").and_then(Value::as_str) != Some("object") {
        errors.push(format!(
            "{origin}: event schema must declare top-level type 'object'"
        ));
        return;
    }

    let env_disallow_extra =
        envelope_schema.get("additionalProperties") == Some(&Value::Bool(false));
    if env_disallow_extra && event_schema.get("additionalProperties") != Some(&Value::Bool(false)) {
        errors.push(format!(
            "{origin}: event schema must set top-level additionalProperties: false to match envelope"
        ));
    }

    let env_required: BTreeSet<&str> = envelope_schema
        .get("required")
        .and_then(Value::as_array)
        .map(|arr| arr.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    let ev_required: BTreeSet<&str> = event_schema
        .get("required")
        .and_then(Value::as_array)
        .map(|arr| arr.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();

    for req_field in &env_required {
        if !ev_required.contains(req_field) {
            errors.push(format!(
                "{origin}: event schema does not conform to envelope (missing required field '{req_field}')"
            ));
        }
    }

    let env_props = envelope_schema.get("properties").and_then(Value::as_object);
    let ev_props = event_schema.get("properties").and_then(Value::as_object);

    match (env_props, ev_props) {
        (Some(ep), Some(sp)) => {
            if env_disallow_extra {
                for key in sp.keys() {
                    if !ep.contains_key(key) {
                        errors.push(format!(
                            "{origin}: top-level property '{key}' is not allowed by envelope.schema.json"
                        ));
                    }
                }
            }
            for (field, env_prop) in ep {
                let Some(ev_prop) = sp.get(field) else {
                    errors.push(format!(
                        "{origin}: event schema missing envelope property '{field}'"
                    ));
                    continue;
                };
                if let Some(env_type) = env_prop.get("type")
                    && ev_prop.get("type") != Some(env_type)
                {
                    errors.push(format!(
                        "{origin}: envelope property '{field}' must have type {env_type}"
                    ));
                }
                if let Some(env_fmt) = env_prop.get("format")
                    && ev_prop.get("format") != Some(env_fmt)
                {
                    errors.push(format!(
                        "{origin}: envelope property '{field}' must preserve format {env_fmt}"
                    ));
                }
                if let Some(env_pat) = env_prop.get("pattern")
                    && ev_prop.get("pattern") != Some(env_pat)
                {
                    errors.push(format!(
                        "{origin}: envelope property '{field}' must preserve pattern {env_pat}"
                    ));
                }
            }

            if ep.contains_key("event_type")
                && let Some((_, slug)) = expected_topic.split_once('.')
                && let Some(ev_type_prop) = sp.get("event_type")
                && ev_type_prop.get("const").and_then(Value::as_str) != Some(slug)
            {
                errors.push(format!(
                    "{origin}: properties.event_type.const must equal '{slug}'"
                ));
            }
        }
        (Some(_), None) => {
            errors.push(format!(
                "{origin}: event schema missing top-level 'properties' object"
            ));
        }
        _ => {}
    }
}

fn compile_validator(schema: &Value) -> Result<Validator, String> {
    jsonschema::options()
        .with_draft(Draft::Draft202012)
        .should_validate_formats(true)
        .should_ignore_unknown_formats(true)
        .with_format("date-time", is_whole_second_utc)
        .build(schema)
        .map_err(|e| format_validation_error(&e))
}

fn compile_openapi_schema_validator(
    spec_root: &Value,
    schema_val: &Value,
) -> Result<Validator, String> {
    let wrapped = match spec_root.get("components") {
        Some(components) => serde_json::json!({
            "$schema": "https://json-schema.org/draft/2020-12/schema",
            "allOf": [schema_val],
            "components": components,
        }),
        None => schema_val.clone(),
    };
    compile_validator(&wrapped)
}

fn is_whole_second_utc(value: &str) -> bool {
    UTC_WHOLE_SECOND_RE.is_match(value) && DateTime::parse_from_rfc3339(value).is_ok()
}

fn format_validation_error(err: &jsonschema::ValidationError<'_>) -> String {
    let loc = err.instance_path().to_string();
    let msg = err.to_string();
    if msg.contains("is not a \"date-time\"") {
        return format!("{loc}: {msg} (must be whole-second RFC 3339 UTC YYYY-MM-DDTHH:MM:SSZ)");
    }
    if loc.is_empty() {
        msg
    } else {
        format!("{loc}: {msg}")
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
