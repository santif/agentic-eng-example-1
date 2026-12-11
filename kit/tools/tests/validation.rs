use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use specctl::attest::{AttestFilter, VerifyOptions};
use specctl::config::WorkspacePaths;
use specctl::{attest, contracts, extract, invariants, okf, profile, trace};

struct TempWorkspace(PathBuf);

impl TempWorkspace {
    fn new(tag: &str) -> Self {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let dir =
            std::env::temp_dir().join(format!("specctl-test-{tag}-{}-{nonce}", std::process::id()));
        fs::create_dir_all(&dir).expect("create temp workspace");
        Self(dir)
    }

    fn path(&self) -> &Path {
        &self.0
    }

    fn write(&self, rel: &str, content: &str) {
        let target = self.0.join(rel);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).expect("create parent dirs");
        }
        fs::write(target, content).expect("write fixture file");
    }
}

impl Drop for TempWorkspace {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn seed_valid_workspace(ws: &TempWorkspace) {
    // Copy canonical profile from repo kit/kb-profile
    let profile_src = fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../kb-profile/profile.toml"),
    )
    .expect("read profile.toml");
    ws.write("kit/kb-profile/profile.toml", &profile_src);
    ws.write(
        "kit/skills/sample-skill/SKILL.md",
        r#"---
name: sample-skill
description: "Reusable domain-neutral skill runbook with \"quoted\" detail and trailing slash \\"
---

# Sample Skill
"#,
    );

    ws.write(
        "project.toml",
        r#"[project]
name = "sample-domain"
display_name = "Sample Domain"
description = "Synthetic multi-context domain for specctl verification."
kb_root = "kb"
profile = "kit/kb-profile/profile.toml"
kit_root = "kit"

[contexts.alpha]
code = "ALP"
display_name = "Alpha"
has_http = true
publishes_events = true

[contexts.beta]
code = "BET"
display_name = "Beta"
has_http = false
publishes_events = false

[taxonomy]
shared_owner = "shared"
general_code = "GEN"
topic_tags = ["intake", "audit"]

[purity]
forbidden_terms = ["secret_widget"]
forbidden_id_prefixes = ["BR-ALP-"]
"#,
    );

    ws.write(
        "kb/index.md",
        r#"---
okf_version: "0.3"
title: "Sample Domain Bundle"
description: "Synthetic OKF v0.3 bundle for integration tests."
---

# Sample Domain Bundle

- [Contexts](contexts/index.md)
- [Concepts](concepts/index.md)
- [Rules](rules/index.md)
- [Use Cases](use-cases/index.md)
- [Reactions](reactions/index.md)
- [Requirements](requirements/index.md)
- [Log](log.md)
"#,
    );

    ws.write(
        "kb/log.md",
        r#"# Update Log

## 2026-12-10

- Seeded synthetic contexts, rule, use case, reaction, and requirement set.
"#,
    );

    ws.write(
        "kb/contexts/index.md",
        r#"# Bounded Contexts

- [Alpha](alpha.md) - Alpha owns intake records and validates incoming items.
"#,
    );

    ws.write(
        "kb/contexts/alpha.md",
        r#"---
type: Bounded Context
title: "Alpha"
description: "Alpha owns intake records and validates incoming items."
tags: [alpha, context]
status: draft
generated: { by: "agent/test", at: "2026-12-10T10:00:00Z" }
---

# Purpose

Alpha owns intake records and validates incoming items.

# Owned terms

- [ticket](../concepts/ticket.md)
"#,
    );

    ws.write(
        "kb/concepts/index.md",
        r#"# Concepts

- [ticket](ticket.md) - A ticket represents an incoming intake record.
"#,
    );

    ws.write(
        "kb/concepts/ticket.md",
        r#"---
type: Noun Concept
title: "ticket"
description: "A ticket represents an incoming intake record."
tags: [alpha, subject, intake]
status: draft
generated: { by: "agent/test", at: "2026-12-10T10:00:00Z" }
x-spec-concept-kind: subject
x-spec-owner-context: alpha
---

# Definition

A ticket represents an incoming intake record.

# Classification

- Concept kind: `subject`
- Owner context: [Alpha](../contexts/alpha.md)
"#,
    );

    ws.write(
        "kb/rules/index.md",
        r#"# Business Rules

- [BR-ALP-001 Positive count](br-alp-001-positive-count.md) - Every ticket count must be at least one.
"#,
    );

    ws.write(
        "kb/rules/br-alp-001-positive-count.md",
        r#"---
type: Business Rule
title: "BR-ALP-001 Positive count"
description: "Every ticket count must be at least one."
tags: [alpha, behavioral, value, intake]
status: draft
generated: { by: "agent/test", at: "2026-12-10T10:00:00Z" }
x-spec-id: BR-ALP-001
x-spec-rule-kind: behavioral
x-spec-rule-scope: value
---

# Statement

Every [ticket](../concepts/ticket.md) count must be at least one.

# Examples

| Count | Outcome |
| :---- | :---- |
| `1` | accepted |
| `0` | refused |

# Applies in

- [UC-001](../use-cases/uc-001-submit-ticket.md)
- [BET-R001](../reactions/beta.md#bet-r001-record-ticket)
"#,
    );

    ws.write(
        "kb/use-cases/index.md",
        r#"# Use Cases

- [UC-001 Submit ticket](uc-001-submit-ticket.md) - Submits a new ticket into Alpha.
"#,
    );

    ws.write(
        "kb/use-cases/uc-001-submit-ticket.md",
        r#"---
type: Use Case
title: "UC-001 Submit ticket"
description: "Submits a new ticket into Alpha."
tags: [alpha, command, intake]
status: draft
generated: { by: "agent/test", at: "2026-12-10T10:00:00Z" }
x-spec-id: UC-001
x-spec-operation-kind: command
x-spec-trigger: actor
x-spec-validation-mode: accumulate
---

# Goal

Accept a valid [ticket](../concepts/ticket.md).

# Actors and context

- Actor: submitter
- Context: [Alpha](../contexts/alpha.md)

# Trigger

Actor invokes submission.

# Main success scenario

1. Validate input and persist ticket.

# Rules applied

- [BR-ALP-001](../rules/br-alp-001-positive-count.md)

# Requirements

- [FR-ALP-001](../requirements/alpha.md)
"#,
    );

    ws.write(
        "kb/reactions/index.md",
        r#"# Reactions

- [Beta reactions](beta.md) - Event reactions owned by Beta.
"#,
    );

    ws.write(
        "kb/reactions/beta.md",
        r#"---
type: Reaction Catalog
title: "Beta reactions"
description: "Event reactions owned by Beta."
tags: [beta, reaction, audit]
status: draft
generated: { by: "agent/test", at: "2026-12-10T10:00:00Z" }
---

# Overview

Reactions owned by Beta.

# Reactions

## BET-R001 Record ticket

- Rules applied: [BR-ALP-001](../rules/br-alp-001-positive-count.md)
- Requirements: [FR-ALP-001](../requirements/alpha.md)
"#,
    );

    ws.write(
        "kb/requirements/index.md",
        r#"# Requirements

- [Alpha requirements](alpha.md) - Functional requirements of Alpha.
"#,
    );

    ws.write(
        "kb/requirements/alpha.md",
        r#"---
type: Requirement Set
title: "Alpha requirements"
description: "Functional requirements of Alpha."
tags: [alpha, requirement, intake]
status: draft
generated: { by: "agent/test", at: "2026-12-10T10:00:00Z" }
---

# Requirements

| ID | Statement | Operations |
| :---- | :---- | :---- |
| FR-ALP-001 | Submitters can record tickets with positive counts. | UC-001, BET-R001 |
"#,
    );
}

#[test]
fn valid_bundle_passes_okf_profile_and_stamping_workflow() {
    let tmp = TempWorkspace::new("valid");
    seed_valid_workspace(&tmp);

    let ws = WorkspacePaths::load(tmp.path()).expect("load workspace");
    let scan = okf::check_bundle(&ws, &[]).expect("okf check");
    assert!(scan.errors.is_empty(), "okf errors: {:?}", scan.errors);

    let prof_errors = profile::check_profile(&ws).expect("profile check");
    assert!(prof_errors.is_empty(), "profile errors: {prof_errors:?}");

    let rule_path = PathBuf::from("kb/rules/br-alp-001-positive-count.md");

    // Machine actors cannot sign documents
    let err = okf::stamp_targets(
        &ws,
        "process:attester",
        Some("2026-12-10T10:05:00Z"),
        None,
        false,
        std::slice::from_ref(&rule_path),
    )
    .expect_err("process actor must not stamp");
    assert!(err.to_string().contains("human:"));

    // Human actor stamps and promotes to stable
    okf::stamp_targets(
        &ws,
        "human:reviewer",
        Some("2026-12-10T10:10:00Z"),
        Some("stable"),
        false,
        std::slice::from_ref(&rule_path),
    )
    .expect("human stamp");

    let prof_errors_after = profile::check_profile(&ws).expect("profile check after stamp");
    assert!(
        prof_errors_after.is_empty(),
        "unexpected errors after stamp: {prof_errors_after:?}"
    );
}

#[test]
fn detects_broken_bidirectional_traceability_and_stale_verified_timestamp() {
    let tmp = TempWorkspace::new("broken");
    seed_valid_workspace(&tmp);

    // Break backlink in rule AND set verified.at <= generated.at
    tmp.write(
        "kb/rules/br-alp-001-positive-count.md",
        r#"---
type: Business Rule
title: "BR-ALP-001 Positive count"
description: "Every ticket count must be at least one."
tags: [alpha, behavioral, value, intake]
status: draft
generated: { by: "agent/test", at: "2026-12-10T10:00:00Z" }
verified: { by: "human:reviewer", at: "2026-12-10T09:59:00Z" }
x-spec-id: BR-ALP-001
x-spec-rule-kind: behavioral
x-spec-rule-scope: value
---

# Statement

Every ticket count must be at least one.

# Examples

| Count | Outcome |
| :---- | :---- |
| `1` | accepted |

# Applies in

- [UC-001](../use-cases/uc-001-submit-ticket.md)
"#,
    );

    let ws = WorkspacePaths::load(tmp.path()).expect("load workspace");
    let scan = okf::check_bundle(&ws, &[]).expect("okf check");
    assert!(
        scan.errors
            .iter()
            .any(|e| e.contains("strictly later than generated.at")),
        "expected stale timestamp error, got: {:?}",
        scan.errors
    );

    let prof = profile::check_profile(&ws).expect("profile check");
    assert!(
        prof.iter().any(|e| e.contains("BET-R001")),
        "expected missing backlink for BET-R001, got: {prof:?}"
    );
}

#[test]
fn rejects_two_digit_rule_and_use_case_ids() {
    let tmp = TempWorkspace::new("two-digit");
    seed_valid_workspace(&tmp);
    tmp.write(
        "kb/rules/br-alp-001-positive-count.md",
        r#"---
type: Business Rule
title: "BR-ALP-01 Positive count"
description: "Every ticket count must be at least one."
tags: [alpha, behavioral, value, intake]
status: draft
generated: { by: "agent/test", at: "2026-12-10T10:00:00Z" }
x-spec-id: BR-ALP-01
x-spec-rule-kind: behavioral
x-spec-rule-scope: value
---

# Statement

Every ticket count must be at least one.

# Examples

| Count | Outcome |
| :---- | :---- |
| `1` | accepted |

# Applies in

- [UC-001](../use-cases/uc-001-submit-ticket.md)
"#,
    );

    let ws = WorkspacePaths::load(tmp.path()).expect("load workspace");
    let prof = profile::check_profile(&ws).expect("profile check");
    assert!(
        prof.iter().any(|e| e.contains("BR-<CTX>-<NNN>")),
        "expected 3-digit ID error, got: {prof:?}"
    );
}

#[test]
fn extract_check_catches_forbidden_terms_and_workspace_inheritance() {
    let tmp = TempWorkspace::new("purity");
    seed_valid_workspace(&tmp);
    tmp.write(
        "kit/leaked.txt",
        "pub enum SecretWidgetStatus { Active }\n// plural: secret_widgets\n",
    );
    tmp.write(
        "kit/rust/demo/Cargo.toml",
        "[package]\nname = \"demo\"\nversion.workspace = true\n",
    );

    let ws = WorkspacePaths::load(tmp.path()).expect("load workspace");
    let errors = extract::check_extraction(&ws).expect("extract check");
    assert!(
        errors
            .iter()
            .filter(|e| e.contains("secret_widget"))
            .count()
            == 2,
        "expected CamelCase and plural purity violations, got: {errors:?}"
    );
    assert!(
        errors.iter().any(|e| e.contains("must be self-contained")),
        "expected workspace inheritance violation, got: {errors:?}"
    );
}

#[test]
fn profile_check_catches_orphan_rules_tbd_examples_undefined_req_rules_and_one_sided_frs() {
    let tmp = TempWorkspace::new("hardened");
    seed_valid_workspace(&tmp);

    tmp.write(
        "kb/rules/br-alp-002-orphan.md",
        r#"---
type: Business Rule
title: "BR-ALP-002 Orphan rule"
description: "Synthetic orphan rule with placeholder examples."
tags: [alpha, behavioral, value, intake]
status: draft
generated: { by: "agent/test", at: "2026-12-10T10:00:00Z" }
x-spec-id: BR-ALP-002
x-spec-rule-kind: behavioral
x-spec-rule-scope: value
---

# Statement

Every sample item must follow this rule.

# Examples

TBD

# Applies in

None yet.
"#,
    );
    tmp.write(
        "kb/rules/index.md",
        r#"# Business Rules

- [BR-ALP-001 Positive count](br-alp-001-positive-count.md) - Every ticket count must be at least one.
- [BR-ALP-002 Orphan rule](br-alp-002-orphan.md) - Synthetic orphan rule with placeholder examples.
"#,
    );

    tmp.write(
        "kb/requirements/alpha.md",
        r#"---
type: Requirement Set
title: "Alpha requirements"
description: "Functional requirements of Alpha."
tags: [alpha, requirement, intake]
status: draft
generated: { by: "agent/test", at: "2026-12-10T10:00:00Z" }
---

# Requirements

| ID | Statement | Operations | Rules |
| :---- | :---- | :---- | :---- |
| FR-ALP-001 | Submitters can record tickets with positive counts. | BET-R001 | BR-ALP-999 |
"#,
    );

    let ws = WorkspacePaths::load(tmp.path()).expect("load workspace");
    let prof = profile::check_profile(&ws).expect("profile check");

    assert!(
        prof.iter()
            .any(|e| e.contains("BR-ALP-002") && e.contains("no operations")),
        "expected orphan rule error, got: {prof:?}"
    );
    assert!(
        prof.iter()
            .any(|e| e.contains("br-alp-002-orphan.md") && e.contains("# Examples")),
        "expected TBD # Examples error, got: {prof:?}"
    );
    assert!(
        prof.iter().any(|e| e.contains("BR-ALP-999")),
        "expected undefined rule in requirement error, got: {prof:?}"
    );
    assert!(
        prof.iter()
            .any(|e| e.contains("UC-001") && e.contains("FR-ALP-001")),
        "expected reverse FR traceability error, got: {prof:?}"
    );
}

#[test]
fn contracts_check_catches_bad_samples_jsonb_columns_and_missing_edge_routes() {
    let tmp = TempWorkspace::new("contracts");
    seed_valid_workspace(&tmp);
    tmp.write(
        "project.toml",
        r#"[project]
name = "sample-domain"
display_name = "Sample Domain"
description = "Synthetic multi-context domain for contract checks."
kb_root = "kb"
profile = "kit/kb-profile/profile.toml"
contracts_root = "contracts"
kit_root = "kit"

[contexts.alpha]
code = "ALP"
display_name = "Alpha"
has_http = true
publishes_events = true

[contexts.beta]
code = "BET"
display_name = "Beta"
has_http = false
publishes_events = false

[taxonomy]
shared_owner = "shared"
general_code = "GEN"
topic_tags = ["intake", "audit"]
"#,
    );

    tmp.write(
        "contracts/refusals.yaml",
        r#"version: "1.0"
refusals:
  request-unreadable: { status: 400, description: "Bad JSON." }
  requester-not-identified: { status: 401, description: "No identity." }
  not-authenticated: { status: 401, description: "No token." }
"#,
    );

    tmp.write(
        "contracts/edge.yaml",
        r#"version: "1.0"
roles:
  submitter: { headers: { x-submitter-id: "sub" } }
uniform_malformed_input:
  unreadable_json_status: 400
  unreadable_json_refusal: "request-unreadable"
  missing_identity_status: 401
  missing_identity_refusal: "requester-not-identified"
edge_refusals:
  - { code: "not-authenticated", status: 401 }
routes: []
"#,
    );

    tmp.write(
        "contracts/http/alpha.openapi.yaml",
        r#"openapi: "3.1.0"
info: { title: "Alpha API", version: "1.0.0" }
paths:
  /alpha/tickets:
    post:
      operationId: submitTicket
      x-spec-use-case: "UC-001"
      x-spec-refusals: ["unknown-refusal-code"]
      responses:
        "201": { description: "Created" }
components:
  schemas:
    Ticket:
      type: object
      required: ["id", "created_at"]
      additionalProperties: false
      properties:
        id: { type: string, minLength: 1 }
        created_at: { type: string, format: date-time }
"#,
    );

    tmp.write(
        "contracts/events/envelope.schema.json",
        r#"{"type":"object","required":["event_id","event_type","subject_id","occurred_at","data"]}"#,
    );
    tmp.write(
        "contracts/data/alpha.yaml",
        r#"context: "alpha"
json_state_columns_allowed: false
tables:
  tickets:
    columns:
      id: { type: "text" }
      blob: { type: "jsonb" }
"#,
    );
    tmp.write(
        "contracts/data/beta.yaml",
        r#"context: "beta"
json_state_columns_allowed: false
tables: {}
"#,
    );
    tmp.write(
        "contracts/samples/http/bad-ticket.json",
        r#"{"id":"T-1","created_at":"2026-03-02T10:15:00+02:00","extra":true}"#,
    );
    tmp.write(
        "contracts/samples/manifest.json",
        r#"{"samples":[{"file":"http/bad-ticket.json","kind":"openapi","spec":"http/alpha.openapi.yaml","schema":"Ticket"}]}"#,
    );

    let ws = WorkspacePaths::load(tmp.path()).expect("load workspace");
    let errs = contracts::check_contracts(&ws).expect("contracts check");

    assert!(
        errs.iter().any(|e| e.contains("unknown-refusal-code")),
        "expected unknown refusal error, got: {errs:?}"
    );
    assert!(
        errs.iter().any(|e| e.contains("missing edge policy")),
        "expected missing edge route error, got: {errs:?}"
    );
    assert!(
        errs.iter().any(|e| e.contains("forbidden type 'jsonb'")),
        "expected jsonb column error, got: {errs:?}"
    );
    assert!(
        errs.iter().any(|e| e.contains("whole-second RFC 3339 UTC")),
        "expected non-UTC timestamp error, got: {errs:?}"
    );
    assert!(
        errs.iter()
            .any(|e| e.contains("Additional properties are not allowed")),
        "expected additionalProperties error, got: {errs:?}"
    );
}

#[test]
fn contracts_check_fails_when_contracts_dir_is_missing() {
    let tmp = TempWorkspace::new("missing-contracts");
    seed_valid_workspace(&tmp);
    tmp.write(
        "project.toml",
        r#"[project]
name = "sample-domain"
display_name = "Sample Domain"
description = "Synthetic workspace whose contracts directory was removed."
kb_root = "kb"
profile = "kit/kb-profile/profile.toml"
contracts_root = "contracts"
kit_root = "kit"

[contexts.alpha]
code = "ALP"
display_name = "Alpha"
has_http = true
publishes_events = true

[taxonomy]
shared_owner = "shared"
general_code = "GEN"
topic_tags = ["intake", "audit"]
"#,
    );

    let ws = WorkspacePaths::load(tmp.path()).expect("load workspace");
    let errs = contracts::check_contracts(&ws).expect("contracts check");
    assert!(
        errs.iter()
            .any(|e| e.contains("contracts directory is missing")),
        "expected missing contracts directory error, got: {errs:?}"
    );
}

#[test]
fn contracts_check_catches_meta_schema_typos_invalid_types_broken_refs_envelope_keys_and_unrouted_uc()
 {
    let tmp = TempWorkspace::new("contracts-strict");
    seed_valid_workspace(&tmp);
    tmp.write(
        "project.toml",
        r#"[project]
name = "sample-domain"
display_name = "Sample Domain"
description = "Synthetic workspace testing strict contract validation."
kb_root = "kb"
profile = "kit/kb-profile/profile.toml"
contracts_root = "contracts"
kit_root = "kit"

[contexts.alpha]
code = "ALP"
display_name = "Alpha"
has_http = true
publishes_events = true

[contexts.beta]
code = "BET"
display_name = "Beta"
has_http = false
publishes_events = false

[taxonomy]
shared_owner = "shared"
general_code = "GEN"
topic_tags = ["intake", "audit"]
"#,
    );

    // Add UC-002 (actor-triggered, intentionally unrouted) and UC-003 (time-triggered, legitimately unrouted)
    tmp.write(
        "kb/use-cases/uc-002-cancel-ticket.md",
        r#"---
type: Use Case
title: "UC-002 Cancel ticket"
description: "Actor-triggered use case missing an HTTP route."
tags: [alpha, command, intake]
status: draft
generated: { by: "agent/test", at: "2026-12-10T10:00:00Z" }
x-spec-id: UC-002
x-spec-operation-kind: command
x-spec-trigger: actor
x-spec-validation-mode: short-circuit
---

# Goal

Cancel a [ticket](../concepts/ticket.md).

# Actors and context

- Actor: submitter
- Context: [Alpha](../contexts/alpha.md)

# Trigger

Actor requests cancellation.

# Main success scenario

1. Cancel ticket.

# Rules applied

- [BR-ALP-001](../rules/br-alp-001-positive-count.md)

# Requirements

- [FR-ALP-001](../requirements/alpha.md)
"#,
    );
    tmp.write(
        "kb/use-cases/uc-003-expire-ticket.md",
        r#"---
type: Use Case
title: "UC-003 Expire ticket"
description: "Scheduled time-triggered action requiring no HTTP route."
tags: [alpha, scheduled-action, intake]
status: draft
generated: { by: "agent/test", at: "2026-12-10T10:00:00Z" }
x-spec-id: UC-003
x-spec-operation-kind: scheduled-action
x-spec-trigger: time
x-spec-validation-mode: short-circuit
---

# Goal

Expire an open [ticket](../concepts/ticket.md).

# Actors and context

- Actor: scheduler
- Context: [Alpha](../contexts/alpha.md)

# Trigger

Clock reaches deadline.

# Main success scenario

1. Expire ticket.

# Rules applied

- [BR-ALP-001](../rules/br-alp-001-positive-count.md)

# Requirements

- [FR-ALP-001](../requirements/alpha.md)
"#,
    );
    tmp.write(
        "kb/use-cases/index.md",
        r#"# Use Cases

- [UC-001 Submit ticket](uc-001-submit-ticket.md) - Submits a new ticket into Alpha.
- [UC-002 Cancel ticket](uc-002-cancel-ticket.md) - Actor-triggered use case missing an HTTP route.
- [UC-003 Expire ticket](uc-003-expire-ticket.md) - Scheduled time-triggered action requiring no HTTP route.
"#,
    );

    tmp.write(
        "contracts/refusals.yaml",
        r#"version: "1.0"
extra_field_schemas:
  ticket-invalid.violations:
    type: array
    minItems: 1
    items:
      type: object
      required: ["violation"]
      additionalProperties: false
      properties:
        violation: { type: string, enum: ["count-non-positive"] }
refusals:
  request-unreadable: { status: 400, description: "Bad JSON." }
  requester-not-identified: { status: 401, description: "No identity." }
  unsupported-media-type: { status: 415, description: "Not JSON." }
  not-authenticated: { status: 401, description: "No token." }
  ticket-invalid: { status: 422, extra_fields: ["violations"], description: "Invalid ticket." }
"#,
    );

    tmp.write(
        "contracts/edge.yaml",
        r#"version: "1.0"
roles:
  submitter: { headers: { x-submitter-id: "sub" } }
uniform_malformed_input:
  unreadable_json_status: 400
  unreadable_json_refusal: "request-unreadable"
  unsupported_media_type_status: 415
  unsupported_media_type_refusal: "unsupported-media-type"
  missing_identity_status: 401
  missing_identity_refusal: "requester-not-identified"
edge_refusals:
  - { code: "not-authenticated", status: 401 }
routes:
  - context: "alpha"
    method: "POST"
    path: "/alpha/tickets"
    role: "submitter"
    use_case: "UC-001"
"#,
    );

    // Deliberate errors in OpenAPI: typo `requierd`, invalid `type: "bogus"`, broken `$ref`
    tmp.write(
        "contracts/http/alpha.openapi.yaml",
        r##"openapi: "3.1.0"
info: { title: "Alpha API", version: "1.0.0" }
paths:
  /alpha/tickets:
    post:
      operationId: submitTicket
      x-spec-use-case: "UC-001"
      x-spec-refusals: ["requester-not-identified", "unsupported-media-type", "request-unreadable", "ticket-invalid"]
      requestBody:
        required: true
        content:
          application/json:
            schema: { $ref: "#/components/schemas/DoesNotExist" }
      responses:
        "201": { description: "Created" }
        "400": { description: "Bad JSON" }
        "401": { description: "Unidentified" }
        "415": { description: "Wrong media type" }
        "422": { description: "Invalid ticket" }
components:
  schemas:
    BrokenSchema:
      type: object
      requierd: ["id"]
      properties:
        id: { type: bogus }
"##,
    );

    // Common envelope + event schema that violates envelope (missing occurred_at + wrong event_type const)
    tmp.write(
        "contracts/events/envelope.schema.json",
        r#"{
  "$schema": "https://json-schema.org/draft/2020-12/schema",
  "type": "object",
  "required": ["event_id", "event_type", "subject_id", "occurred_at", "data"],
  "additionalProperties": false,
  "properties": {
    "event_id": { "type": "string", "minLength": 1 },
    "event_type": { "type": "string", "minLength": 1 },
    "subject_id": { "type": "string", "minLength": 1 },
    "occurred_at": { "type": "string", "format": "date-time", "pattern": "^[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9]{2}:[0-9]{2}:[0-9]{2}Z$" },
    "data": { "type": "object" }
  }
}"#,
    );
    tmp.write(
        "contracts/events/alpha.ticket-recorded.schema.json",
        r#"{
  "$schema": "https://json-schema.org/draft/2020-12/schema",
  "title": "Ticket Recorded",
  "x-spec-topic": "alpha.ticket-recorded",
  "x-spec-publisher": "alpha",
  "x-spec-consumers": ["beta"],
  "type": "object",
  "required": ["event_id", "event_type", "subject_id", "data"],
  "additionalProperties": false,
  "properties": {
    "event_id": { "type": "string", "minLength": 1 },
    "event_type": { "type": "string", "const": "wrong-slug" },
    "subject_id": { "type": "string", "minLength": 1 },
    "data": { "type": "object" }
  }
}"#,
    );

    // Data contract with nonexistent primary_key, unique_constraints, version column, and empty fingerprint fields
    tmp.write(
        "contracts/data/alpha.yaml",
        r#"context: "alpha"
json_state_columns_allowed: false
request_fingerprints:
  algorithm: "sha256-hex"
  commands:
    - kind: "submit-ticket"
tables:
  tickets:
    primary_key: ["ghost_pk"]
    optimistic_version_column: "ghost_version"
    unique_constraints:
      - ["ghost_unique"]
    columns:
      id: { type: "text" }
"#,
    );
    tmp.write(
        "contracts/data/beta.yaml",
        r#"context: "beta"
json_state_columns_allowed: false
tables: {}
"#,
    );

    // Refusal sample violating extra_field_schemas + valid event sample
    tmp.write(
        "contracts/samples/http/bad-refusal.json",
        r#"{"refusal":"ticket-invalid","violations":[{"violation":"undeclared-code"}]}"#,
    );
    tmp.write(
        "contracts/samples/events/alpha.ticket-recorded.json",
        r#"{"event_id":"E-1","event_type":"wrong-slug","subject_id":"T-1","data":{}}"#,
    );
    tmp.write(
        "contracts/samples/manifest.json",
        r#"{"samples":[{"file":"http/bad-refusal.json","kind":"refusal"},{"file":"events/alpha.ticket-recorded.json","kind":"event","schema":"events/alpha.ticket-recorded.schema.json"}]}"#,
    );

    let ws = WorkspacePaths::load(tmp.path()).expect("load workspace");
    let errs = contracts::check_contracts(&ws).expect("contracts check");

    assert!(
        errs.iter()
            .any(|e| e.contains("unknown JSON Schema keyword 'requierd'")),
        "expected typo keyword error, got: {errs:?}"
    );
    assert!(
        errs.iter()
            .any(|e| e.contains("bogus") || e.contains("meta-schema")),
        "expected invalid schema type error, got: {errs:?}"
    );
    assert!(
        errs.iter()
            .any(|e| e.contains("unresolved $ref '#/components/schemas/DoesNotExist'")),
        "expected unresolved $ref error, got: {errs:?}"
    );
    assert!(
        errs.iter()
            .any(|e| e.contains("occurred_at") && e.contains("envelope")),
        "expected envelope conformance error, got: {errs:?}"
    );
    assert!(
        errs.iter()
            .any(|e| e.contains("event_type.const must equal 'ticket-recorded'")),
        "expected event_type.const mismatch error, got: {errs:?}"
    );
    assert!(
        errs.iter()
            .any(|e| e.contains("primary_key column 'ghost_pk'")),
        "expected nonexistent primary_key column error, got: {errs:?}"
    );
    assert!(
        errs.iter()
            .any(|e| e.contains("unique_constraints column 'ghost_unique'")),
        "expected nonexistent unique_constraints column error, got: {errs:?}"
    );
    assert!(
        errs.iter()
            .any(|e| e.contains("optimistic_version_column 'ghost_version'")),
        "expected nonexistent version column error, got: {errs:?}"
    );
    assert!(
        errs.iter()
            .any(|e| e.contains("must declare non-empty fields")),
        "expected empty fingerprint fields error, got: {errs:?}"
    );
    assert!(
        errs.iter()
            .any(|e| e.contains("actor-triggered use case 'UC-002' has no HTTP route")),
        "expected unrouted actor UC-002 error, got: {errs:?}"
    );
    assert!(
        !errs.iter().any(|e| e.contains("UC-003")),
        "time-triggered UC-003 must not require an HTTP route, got: {errs:?}"
    );
    assert!(
        errs.iter()
            .any(|e| e.contains("bad-refusal.json") && e.contains("undeclared-code")),
        "expected extra_field_schemas violation error, got: {errs:?}"
    );
}

#[test]
fn trace_catches_missing_implements_unknown_ids_domain_test_gaps_and_contract_test_tags() {
    let tmp = TempWorkspace::new("trace-check");
    seed_valid_workspace(&tmp);
    tmp.write(
        "project.toml",
        r#"[project]
name = "sample-domain"
display_name = "Sample Domain"
description = "Synthetic multi-context workspace testing specctl trace."
kb_root = "kb"
profile = "kit/kb-profile/profile.toml"
contracts_root = "contracts"
services_root = "services"
tests_root = "tests"
kit_root = "kit"

[contexts.alpha]
code = "ALP"
display_name = "Alpha"
has_http = true
publishes_events = true

[contexts.beta]
code = "BET"
display_name = "Beta"
has_http = false
publishes_events = false

[taxonomy]
shared_owner = "shared"
general_code = "GEN"
topic_tags = ["intake", "audit"]
"#,
    );

    // Contract with valid UC-001 and unknown UC-999
    tmp.write(
        "contracts/http/alpha.openapi.yaml",
        "openapi: \"3.1.0\"\npaths:\n  /a:\n    post:\n      x-spec-use-case: \"UC-001\"\n  /b:\n    post:\n      x-spec-use-case: \"UC-999\"\n",
    );

    // Missing beta-domain directory altogether + test file trying to spoof BET-R001 & BR-ALP-001
    tmp.write(
        "services/crates/alpha-domain/tests/spoof_test.rs",
        "//! Test spoof.\n//! @implements BR-ALP-001, BET-R001\n#[test]\nfn ignored_for_src_coverage() {}\n",
    );

    // Rust module missing @implements header
    tmp.write(
        "services/crates/alpha-application/src/missing_tag.rs",
        "//! Missing tag.\npub fn noop() {}\n",
    );

    // Rust alpha-domain/src omits BR-ALP-001, has 1 active test + fake commented/ignored tests, and cites unknown BR-ALP-999
    tmp.write(
        "services/crates/alpha-domain/src/lib.rs",
        "//! Alpha domain.\n//! @implements UC-001, BR-ALP-999\n// #[test]\n// fn commented_fake() {}\n/* #[test] fn block_fake() {} */\n#[test]\n#[ignore]\nfn skipped_test() {}\n",
    );

    // Hurl E2E without `# Design:` and race script with unknown ID in `@race:`
    tmp.write(
        "tests/e2e/missing_header.hurl",
        "GET http://127.0.0.1:8080/healthz\nHTTP 200\n",
    );
    tmp.write(
        "tests/e2e/valid_header.hurl",
        "# Design: UC-001, BR-ALP-001\nGET http://127.0.0.1:8080/healthz\nHTTP 200\n",
    );
    tmp.write(
        "tests/races/bad_race.sh",
        "#!/usr/bin/env bash\n# @race: UC-001, BR-ALP-888\necho ok\n",
    );

    let ws = WorkspacePaths::load(tmp.path()).expect("load workspace");
    let report = trace::check_traceability(&ws).expect("trace check");
    assert!(
        report
            .errors
            .iter()
            .any(|e| e.contains("missing @implements") && e.contains("missing_tag.rs")),
        "expected missing @implements error, got: {:?}",
        report.errors
    );
    assert!(
        report
            .errors
            .iter()
            .any(|e| e.contains("missing domain crate directory") && e.contains("beta-domain")),
        "expected missing beta-domain directory error, got: {:?}",
        report.errors
    );
    assert!(
        report.errors.iter().any(
            |e| e.contains("domain rule coverage gap for context 'alpha'")
                && e.contains("BR-ALP-001")
        ),
        "expected tests/ spoof NOT to satisfy alpha-domain/src/ rule coverage, got: {:?}",
        report.errors
    );
    assert!(
        report
            .errors
            .iter()
            .any(|e| e.contains("spec ID 'BET-R001' is not referenced in @implements of any production Rust source module")),
        "expected tests/ spoof NOT to satisfy production src/ coverage, got: {:?}",
        report.errors
    );
    assert!(
        report.domain_rule_coverage["alpha"].rust_domain_tests == 1,
        "commented and #[ignore] tests must not count, got: {}",
        report.domain_rule_coverage["alpha"].rust_domain_tests
    );
    assert!(
        report
            .errors
            .iter()
            .any(|e| e.contains("unknown spec ID 'BR-ALP-999'")),
        "expected unknown spec ID error, got: {:?}",
        report.errors
    );
    assert!(
        report
            .errors
            .iter()
            .any(|e| e.contains("domain test coverage gap for context 'alpha'")),
        "expected domain # Examples test floor error, got: {:?}",
        report.errors
    );
    assert!(
        report
            .errors
            .iter()
            .any(|e| e.contains("unknown spec ID 'UC-999'") && e.contains("alpha.openapi.yaml")),
        "expected unknown contract UC-999 error, got: {:?}",
        report.errors
    );
    assert!(
        report
            .errors
            .iter()
            .any(|e| e.contains("missing # Design:") && e.contains("missing_header.hurl")),
        "expected missing # Design: error in Hurl file, got: {:?}",
        report.errors
    );
    assert!(
        report
            .errors
            .iter()
            .any(|e| e.contains("unknown spec ID 'BR-ALP-888'") && e.contains("bad_race.sh")),
        "expected unknown @race: ID error, got: {:?}",
        report.errors
    );
    assert!(
        report.coverage["UC-001"]
            .e2e_tests
            .iter()
            .any(|p| p.ends_with("valid_header.hurl")),
        "expected valid_header.hurl recorded in UC-001 coverage"
    );
    assert!(
        report.coverage["UC-001"]
            .contracts
            .iter()
            .any(|p| p.ends_with("alpha.openapi.yaml")),
        "expected alpha.openapi.yaml recorded in UC-001 coverage"
    );
}

#[test]
fn invariants_catches_boundary_leaks_jsonb_sql_dev_prod_dockerfile_and_compose_hygiene() {
    let tmp = TempWorkspace::new("invariants-check");
    seed_valid_workspace(&tmp);
    tmp.write(
        "project.toml",
        r#"[project]
name = "sample-domain"
display_name = "Sample Domain"
description = "Synthetic workspace testing specctl invariants."
kb_root = "kb"
profile = "kit/kb-profile/profile.toml"
services_root = "services"
kit_root = "kit"

[contexts.alpha]
code = "ALP"
display_name = "Alpha"
has_http = true
publishes_events = true
schema = "alpha"

[contexts.beta]
code = "BET"
display_name = "Beta"
has_http = false
publishes_events = false
schema = "beta"

[taxonomy]
shared_owner = "shared"
general_code = "GEN"
topic_tags = ["intake", "audit"]

[invariants]
dockerfile = "Dockerfile"
compose_file = "compose.yaml"
env_doc_file = "docs/env.md"
prod_stage_name = "build-prod"
dev_only_features = ["dev-clock"]
dev_only_binaries = ["dev-ops"]
one_shot_services = ["migrator"]
require_localhost_ports = true
require_restart_policy = true
"#,
    );

    // Violate domain purity (serde + foreign context beta-domain)
    tmp.write(
        "services/crates/alpha-domain/Cargo.toml",
        "[package]\nname = \"alpha-domain\"\n[dependencies]\nserde = \"1\"\nbeta-domain = { path = \"../beta-domain\" }\n",
    );
    tmp.write(
        "services/crates/alpha-application/Cargo.toml",
        "[package]\nname = \"alpha-application\"\n[dependencies]\nalpha-infra = { path = \"../alpha-infra\" }\n",
    );
    tmp.write(
        "services/crates/alpha-infra/Cargo.toml",
        "[package]\nname = \"alpha-infra\"\n[dependencies]\n",
    );
    tmp.write(
        "services/crates/alpha-presentation/Cargo.toml",
        "[package]\nname = \"alpha-presentation\"\n[dependencies]\n",
    );
    tmp.write(
        "services/crates/beta-domain/Cargo.toml",
        "[package]\nname = \"beta-domain\"\n[dependencies]\n",
    );
    tmp.write(
        "services/crates/beta-application/Cargo.toml",
        "[package]\nname = \"beta-application\"\n[dependencies]\n",
    );
    tmp.write(
        "services/crates/beta-infra/Cargo.toml",
        "[package]\nname = \"beta-infra\"\n[dependencies]\n",
    );

    // Violate SQL migration purity with jsonb
    tmp.write(
        "services/migrations/alpha/0001_init.sql",
        "CREATE TABLE alpha.tickets (id TEXT PRIMARY KEY, payload JSONB NOT NULL);\n",
    );

    // Document KNOWN_VAR only, while services reads UNLISTED_VAR via envcfg
    tmp.write("docs/env.md", "| `KNOWN_VAR` | documented |\n");
    tmp.write(
        "services/bins/alpha-api/src/main.rs",
        "fn main() { let _ = envcfg::required(\"KNOWN_VAR\"); let _ = envcfg::optional(\"UNLISTED_VAR\"); }\n",
    );

    // Violate prod Dockerfile with dev-clock and --bin dev-ops
    tmp.write(
        "Dockerfile",
        "FROM rust:1 AS build-prod\nRUN cargo build --release --features dev-clock --bin dev-ops\nFROM scratch AS runtime\n",
    );

    // Violate compose: non-localhost port and missing restart policy on long-running service
    tmp.write(
        "compose.yaml",
        r#"services:
  migrator:
    restart: "no"
  alpha-gateway:
    ports:
      - "8081:8080"
"#,
    );

    let ws = WorkspacePaths::load(tmp.path()).expect("load workspace");
    let errs = invariants::check_invariants(&ws).expect("invariants check");
    assert!(
        errs.iter()
            .any(|e| e.contains("alpha-domain") && e.contains("serde")),
        "expected domain serde leak, got: {errs:?}"
    );
    assert!(
        errs.iter()
            .any(|e| e.contains("alpha-domain") && e.contains("beta-domain")),
        "expected cross-context leak, got: {errs:?}"
    );
    assert!(
        errs.iter()
            .any(|e| e.contains("alpha-application") && e.contains("alpha-infra")),
        "expected app->infra leak, got: {errs:?}"
    );
    assert!(
        errs.iter()
            .any(|e| e.contains("forbidden column type 'jsonb'")),
        "expected SQL jsonb error, got: {errs:?}"
    );
    assert!(
        errs.iter()
            .any(|e| e.contains("dev-only feature 'dev-clock'")),
        "expected Dockerfile dev-clock error, got: {errs:?}"
    );
    assert!(
        errs.iter().any(|e| e.contains("dev-only binary 'dev-ops'")),
        "expected Dockerfile dev-ops error, got: {errs:?}"
    );
    assert!(
        errs.iter()
            .any(|e| e.contains("alpha-gateway") && e.contains("non-localhost port")),
        "expected non-localhost port error, got: {errs:?}"
    );
    assert!(
        errs.iter()
            .any(|e| e.contains("alpha-gateway") && e.contains("restart: unless-stopped")),
        "expected missing restart policy error, got: {errs:?}"
    );
    assert!(
        errs.iter()
            .any(|e| e.contains("UNLISTED_VAR") && e.contains("not documented")),
        "expected undocumented envcfg variable error, got: {errs:?}"
    );
    assert!(
        !errs.iter().any(|e| e.contains("KNOWN_VAR")),
        "documented envcfg variable must not trigger error, got: {errs:?}"
    );
}

#[test]
fn attest_run_verify_enforces_rows_artifacts_and_clean_tree() {
    let tmp = TempWorkspace::new("attest-check");
    seed_valid_workspace(&tmp);

    // Add a second example row to BR-ALP-001 so we test multi-row matching + missing-row failure
    tmp.write(
        "kb/rules/br-alp-001-positive-count.md",
        r#"---
type: Business Rule
title: "BR-ALP-001 Positive count"
description: "Every ticket count must be at least one."
tags: [alpha, behavioral, value, intake]
status: draft
generated: { by: "agent/test", at: "2026-12-10T10:00:00Z" }
x-spec-id: BR-ALP-001
x-spec-rule-kind: behavioral
x-spec-rule-scope: value
---

# Statement

Every ticket count must be at least one.

# Examples

| Count | Outcome |
| :---- | :---- |
| `1` | accepted |
| `0` | refused |

# Applies in

- [UC-001](../use-cases/uc-001-submit-ticket.md)
- [BET-R001](../reactions/beta.md)
"#,
    );

    tmp.write(
        "kb/index.md",
        r#"---
okf_version: "0.3"
title: "Sample Domain Bundle"
description: "Synthetic OKF v0.3 bundle for integration tests."
---

# Sample Domain Bundle

- [Contexts](contexts/index.md)
- [Concepts](concepts/index.md)
- [Rules](rules/index.md)
- [Use Cases](use-cases/index.md)
- [Reactions](reactions/index.md)
- [Requirements](requirements/index.md)
- [Computations](computations/index.md)
- [Log](log.md)
"#,
    );
    tmp.write(
        "kb/computations/index.md",
        "# Attested Computations\n\n- [AC-RULE-ALPHA](ac-rule-alpha.md) - Deterministic verification of Alpha rules.\n- [AC-SCENARIO-ALPHA](ac-scenario-alpha.md) - Deterministic scenario for Alpha intake.\n",
    );
    tmp.write(
        "scripts/run-rules.sh",
        "#!/bin/sh\nprintf '{\"context\":\"alpha\",\"passed\":1,\"failed\":0,\"cases_executed\":2,\"cases_passed\":2,\"cases_failed\":0,\"status\":\"passed\",\"rules\":[{\"id\":\"BR-ALP-001\",\"cases_executed\":2,\"cases_passed\":2,\"cases_failed\":0,\"status\":\"passed\",\"cases\":[{\"id\":\"BR-ALP-001#1\",\"example_row\":\"| `1` | accepted |\",\"status\":\"passed\"},{\"id\":\"BR-ALP-001#2\",\"example_row\":\"| `0` | refused |\",\"status\":\"passed\"}]}]}\\n'\n",
    );
    tmp.write(
        "scripts/run-scenario.sh",
        "#!/bin/sh\nprintf 'SCENARIO_OK\\n'\n",
    );
    tmp.write(
        "kb/computations/ac-rule-alpha.md",
        r#"---
type: Attested Computation
title: "AC-RULE-ALPHA Positive count rule verification"
description: "Deterministic verification of Alpha rules."
tags: [alpha, computation, attestation]
status: draft
generated: { by: "agent/test", at: "2026-12-10T10:00:00Z" }
x-spec-id: AC-RULE-ALPHA
x-spec-computation-kind: rule
---

# Specification

Attests [BR-ALP-001](../rules/br-alp-001-positive-count.md).

# Parameters

- Scope: `alpha`

# Runtime

- Runtime artifact: `scripts/run-rules.sh`

```sh
sh scripts/run-rules.sh
```

# Verification

- Exit code: `0`
- Expect json field: `status=passed`
- Expect json field: `failed=0`
"#,
    );
    tmp.write(
        "kb/computations/ac-scenario-alpha.md",
        r#"---
type: Attested Computation
title: "AC-SCENARIO-ALPHA Intake scenario"
description: "Deterministic scenario for Alpha intake."
tags: [alpha, computation, attestation]
status: draft
generated: { by: "agent/test", at: "2026-12-10T10:00:00Z" }
x-spec-id: AC-SCENARIO-ALPHA
x-spec-computation-kind: scenario
---

# Specification

Attests [UC-001](../use-cases/uc-001-submit-ticket.md).

# Parameters

- Script: `scripts/run-scenario.sh`

# Runtime

- Runtime artifact: `scripts/run-scenario.sh`

```sh
sh scripts/run-scenario.sh
```

# Verification

- Exit code: `0`
- Expect stdout contains: `SCENARIO_OK`
"#,
    );
    tmp.write(".gitignore", "/target\n");

    // Initialize a real git repo to exercise git_dirty enforcement
    let git = |args: &[&str]| {
        let out = Command::new("git")
            .args(args)
            .current_dir(tmp.path())
            .output()
            .expect("run git");
        assert!(
            out.status.success(),
            "git {:?} failed: {}",
            args,
            String::from_utf8_lossy(&out.stderr)
        );
    };
    git(&["init", "-q"]);
    git(&["config", "user.email", "test@example.com"]);
    git(&["config", "user.name", "Test"]);

    let ws = WorkspacePaths::load(tmp.path()).expect("load workspace");
    let receipts_dir = tmp.path().join("target/receipts");

    // 1. Running on a DIRTY git working tree records git_dirty=true -> attest verify MUST fail!
    let dirty_run_errs =
        attest::run_computations(&ws, &AttestFilter::default(), &receipts_dir).expect("dirty run");
    assert!(
        dirty_run_errs.is_empty(),
        "unexpected dirty run errors: {dirty_run_errs:?}"
    );
    let dirty_verify_errs = attest::verify_receipts(
        &ws,
        &AttestFilter::default(),
        &receipts_dir,
        VerifyOptions::default(),
    )
    .expect("dirty verify");
    assert!(
        dirty_verify_errs
            .iter()
            .any(|e| e.contains("dirty working tree")),
        "expected dirty working tree rejection, got: {dirty_verify_errs:?}"
    );

    // 2. Commit everything -> clean tree -> attest run + verify succeeds without touching kb/!
    git(&["add", "-A"]);
    git(&["commit", "-q", "-m", "initial"]);

    let run_errs =
        attest::run_computations(&ws, &AttestFilter::default(), &receipts_dir).expect("clean run");
    assert!(run_errs.is_empty(), "unexpected run errors: {run_errs:?}");

    let strict = VerifyOptions {
        strict_commit: true,
        allow_dirty: false,
    };
    let verify_errs = attest::verify_receipts(&ws, &AttestFilter::default(), &receipts_dir, strict)
        .expect("clean verify");
    assert!(
        verify_errs.is_empty(),
        "unexpected verify errors: {verify_errs:?}"
    );
    assert!(
        !attest::is_git_dirty(tmp.path()),
        "attest run + verify must leave the working tree untouched"
    );

    // 3. A human sign-off recorded afterwards must NOT invalidate the receipts
    okf::stamp_targets(
        &ws,
        "human:reviewer",
        Some("2026-12-10T10:10:00Z"),
        None,
        false,
        &[PathBuf::from("kb/rules/br-alp-001-positive-count.md")],
    )
    .expect("human stamp");
    let post_stamp_errs =
        attest::verify_receipts(&ws, &AttestFilter::default(), &receipts_dir, strict)
            .expect("verify after human stamp");
    assert!(
        post_stamp_errs.is_empty(),
        "a human sign-off must not invalidate receipts: {post_stamp_errs:?}"
    );

    // 4. Modifying a runtime artifact (script/executor) invalidates attest verify immediately!
    tmp.write(
        "scripts/run-scenario.sh",
        "#!/bin/sh\n# changed\nprintf 'SCENARIO_OK\\n'\n",
    );
    let art_errs = attest::verify_receipts(
        &ws,
        &AttestFilter {
            kind: Some("scenario".to_owned()),
            id: None,
        },
        &receipts_dir,
        VerifyOptions::default(),
    )
    .expect("verify after artifact change");
    assert!(
        art_errs
            .iter()
            .any(|e| e.contains("runtime artifact") && e.contains("scripts/run-scenario.sh")),
        "expected runtime artifact mismatch, got: {art_errs:?}"
    );

    // 5. Missing a KB # Examples row in executor output MUST fail both run and verify!
    tmp.write(
        "scripts/run-rules.sh",
        "#!/bin/sh\nprintf '{\"context\":\"alpha\",\"passed\":1,\"failed\":0,\"cases_executed\":1,\"cases_passed\":1,\"cases_failed\":0,\"status\":\"passed\",\"rules\":[{\"id\":\"BR-ALP-001\",\"cases_executed\":1,\"cases_passed\":1,\"cases_failed\":0,\"status\":\"passed\",\"cases\":[{\"id\":\"BR-ALP-001#1\",\"example_row\":\"| `1` | accepted |\",\"status\":\"passed\"}]}]}\\n'\n",
    );
    let missing_row_errs = attest::run_computations(
        &ws,
        &AttestFilter {
            kind: Some("rule".to_owned()),
            id: None,
        },
        &receipts_dir,
    )
    .expect("run with missing row");
    assert!(
        missing_row_errs
            .iter()
            .any(|e| e.contains("missing KB # Examples case(s)") && e.contains("BR-ALP-001#2")),
        "expected missing example row failure, got: {missing_row_errs:?}"
    );
}

#[test]
fn attest_rejects_edited_kb_example_row_and_reports_failing_case_and_reason() {
    let tmp = TempWorkspace::new("attest-row-binding");
    seed_valid_workspace(&tmp);

    tmp.write(
        "kb/rules/br-alp-001-positive-count.md",
        r#"---
type: Business Rule
title: "BR-ALP-001 Positive count"
description: "Total calculation matches worked figures."
tags: [alpha, behavioral, value, intake]
status: draft
generated: { by: "agent/test", at: "2026-12-10T10:00:00Z" }
x-spec-id: BR-ALP-001
x-spec-rule-kind: behavioral
x-spec-rule-scope: value
---

# Statement

Every sample total equals subtotal plus surcharge.

# Examples

| Inputs | Subtotal | Final total |
| :---- | :---- | :---- |
| `540 g` + `2` units; surcharge `4.90` | `18.89` | `23.79` |
| `1 g` + `0` units; surcharge `0.00` | `0.00` | `0.00` |

# Applies in

- [UC-001](../use-cases/uc-001-submit-ticket.md)
- [BET-R001](../reactions/beta.md)
"#,
    );
    tmp.write(
        "kb/index.md",
        r#"---
okf_version: "0.3"
title: "Sample Domain Bundle"
description: "Synthetic OKF v0.3 bundle for integration tests."
---

# Sample Domain Bundle

- [Contexts](contexts/index.md)
- [Concepts](concepts/index.md)
- [Rules](rules/index.md)
- [Use Cases](use-cases/index.md)
- [Reactions](reactions/index.md)
- [Requirements](requirements/index.md)
- [Computations](computations/index.md)
- [Log](log.md)
"#,
    );
    tmp.write(
        "kb/computations/index.md",
        "# Attested Computations\n\n- [AC-RULE-ALPHA](ac-rule-alpha.md) - Deterministic verification of Alpha rules.\n",
    );
    tmp.write(
        "kb/computations/ac-rule-alpha.md",
        r#"---
type: Attested Computation
title: "AC-RULE-ALPHA Rule verification"
description: "Deterministic verification of Alpha rules."
tags: [alpha, computation, attestation]
status: draft
generated: { by: "agent/test", at: "2026-12-10T10:00:00Z" }
x-spec-id: AC-RULE-ALPHA
x-spec-computation-kind: rule
---

# Specification

Attests [BR-ALP-001](../rules/br-alp-001-positive-count.md).

# Parameters

- Scope: `alpha`

# Runtime

- Runtime artifact: `scripts/run-rules.sh`

```sh
sh scripts/run-rules.sh
```

# Verification

- Exit code: `0`
- Expect json field: `status=passed`
- Expect json field: `failed=0`
"#,
    );
    // Executor hardcodes the original 23.79 row it implemented (never reads kb/ at runtime).
    tmp.write(
        "scripts/run-rules.sh",
        r#"#!/bin/sh
cat <<'EOF'
{"context":"alpha","passed":1,"failed":0,"cases_executed":2,"cases_passed":2,"cases_failed":0,"status":"passed","rules":[{"id":"BR-ALP-001","cases_executed":2,"cases_passed":2,"cases_failed":0,"status":"passed","cases":[{"id":"BR-ALP-001#1","example_row":"| `540 g` + `2` units; surcharge `4.90` | `18.89` | `23.79` |","status":"passed"},{"id":"BR-ALP-001#2","example_row":"| `1 g` + `0` units; surcharge `0.00` | `0.00` | `0.00` |","status":"passed"}]}]}
EOF
"#,
    );
    tmp.write(".gitignore", "/target\n");

    let git = |args: &[&str]| {
        let out = Command::new("git")
            .args(args)
            .current_dir(tmp.path())
            .output()
            .expect("run git");
        assert!(
            out.status.success(),
            "git {:?} failed: {}",
            args,
            String::from_utf8_lossy(&out.stderr)
        );
    };
    git(&["init", "-q"]);
    git(&["config", "user.email", "test@example.com"]);
    git(&["config", "user.name", "Test"]);
    git(&["add", "-A"]);
    git(&["commit", "-q", "-m", "baseline with 23.79"]);

    let ws = WorkspacePaths::load(tmp.path()).expect("load workspace");
    let receipts_dir = tmp.path().join("target/receipts");

    // 1. Baseline passes cleanly
    let base_run =
        attest::run_computations(&ws, &AttestFilter::default(), &receipts_dir).expect("base run");
    assert!(base_run.is_empty(), "baseline run failed: {base_run:?}");
    let base_verify = attest::verify_receipts(
        &ws,
        &AttestFilter::default(),
        &receipts_dir,
        VerifyOptions {
            strict_commit: true,
            allow_dirty: false,
        },
    )
    .expect("base verify");
    assert!(
        base_verify.is_empty(),
        "baseline verify failed: {base_verify:?}"
    );

    // 2. Edit 23.79 -> 99.99 in KB # Examples and commit it cleanly; BOTH attest run and attest verify MUST fail!
    let rule_path = tmp.path().join("kb/rules/br-alp-001-positive-count.md");
    let edited = fs::read_to_string(&rule_path)
        .expect("read rule")
        .replace("23.79", "99.99");
    fs::write(&rule_path, edited).expect("write mutated rule");
    git(&["add", "-A"]);
    git(&["commit", "-q", "-m", "edit 23.79 to 99.99"]);

    let mutated_run = attest::run_computations(&ws, &AttestFilter::default(), &receipts_dir)
        .expect("mutated run");
    assert!(
        mutated_run.iter().any(|e| {
            e.contains("BR-ALP-001#1")
                && e.contains("example row mismatch")
                && e.contains("99.99")
                && e.contains("23.79")
        }),
        "expected attest run to catch 23.79 -> 99.99 row drift, got: {mutated_run:?}"
    );

    let mutated_verify = attest::verify_receipts(
        &ws,
        &AttestFilter::default(),
        &receipts_dir,
        VerifyOptions {
            strict_commit: true,
            allow_dirty: false,
        },
    )
    .expect("mutated verify");
    assert!(
        mutated_verify.iter().any(|e| {
            e.contains("BR-ALP-001#1")
                && e.contains("example row mismatch")
                && e.contains("99.99")
                && e.contains("23.79")
        }),
        "expected attest verify to catch 23.79 -> 99.99 row drift, got: {mutated_verify:?}"
    );

    // 3. When a rule fails with non-zero exit and EMPTY stderr, attest run MUST report case ID and reason (never blank)!
    tmp.write(
        "scripts/run-rules.sh",
        r#"#!/bin/sh
cat <<'EOF'
{"context":"alpha","passed":0,"failed":1,"cases_executed":2,"cases_passed":1,"cases_failed":1,"status":"failed","rules":[{"id":"BR-ALP-001","cases_executed":2,"cases_passed":1,"cases_failed":1,"status":"failed","cases":[{"id":"BR-ALP-001#1","example_row":"| `540 g` + `2` units; surcharge `4.90` | `18.89` | `99.99` |","status":"failed","error":"computed total 2379 did not match expected 9999"},{"id":"BR-ALP-001#2","example_row":"| `1 g` + `0` units; surcharge `0.00` | `0.00` | `0.00` |","status":"passed"}]}]}
EOF
exit 1
"#,
    );
    let failing_run = attest::run_computations(&ws, &AttestFilter::default(), &receipts_dir)
        .expect("failing run");
    assert!(
        failing_run.iter().any(|e| {
            e.contains("BR-ALP-001#1")
                && e.contains("computed total 2379 did not match expected 9999")
        }),
        "expected failing case ID and reason in attest run output, got: {failing_run:?}"
    );
    assert!(
        !failing_run.iter().any(|e| e.trim_end().ends_with(':')),
        "attest run must never emit an empty trailing message after ':', got: {failing_run:?}"
    );
}

#[test]
fn profile_accepts_only_human_signatures() {
    let tmp = TempWorkspace::new("human-signatures");
    seed_valid_workspace(&tmp);
    let ws = WorkspacePaths::load(tmp.path()).expect("load workspace");

    let rule_rel = "kb/rules/br-alp-001-positive-count.md";
    let unsigned = fs::read_to_string(tmp.path().join(rule_rel)).expect("read rule");
    let signed_by = |entries: &str| {
        let mut lines: Vec<&str> = unsigned.lines().collect();
        let generated = lines
            .iter()
            .position(|l| l.starts_with("generated:"))
            .expect("generated line");
        lines.insert(generated + 1, entries);
        lines.join("\n") + "\n"
    };

    // A machine entry is refused even next to a valid human one
    tmp.write(
        rule_rel,
        &signed_by(
            "verified:\n  - { by: \"human:alice\", at: \"2030-01-01T10:00:00Z\" }\n  - { by: \"process:attester\", at: \"2030-01-01T10:01:00Z\" }",
        ),
    );
    let errors = profile::check_profile(&ws).expect("profile check");
    assert!(
        errors.len() == 1 && errors[0].contains("process:attester"),
        "expected only the machine entry to be refused, got: {errors:?}"
    );

    tmp.write(
        rule_rel,
        &signed_by("verified: { by: \"human:alice\", at: \"2030-01-01T10:00:00Z\" }"),
    );
    let errors = profile::check_profile(&ws).expect("profile check");
    assert!(errors.is_empty(), "human signature refused: {errors:?}");
}

#[test]
fn stale_human_signature_blocks_check_and_new_stamps_until_removed() {
    let tmp = TempWorkspace::new("stale-signature");
    seed_valid_workspace(&tmp);
    let ws = WorkspacePaths::load(tmp.path()).expect("load workspace");

    let rule = PathBuf::from("kb/rules/br-alp-001-positive-count.md");
    let unsigned = fs::read_to_string(tmp.path().join(&rule)).expect("read rule");
    let stamp = |at: &str| {
        okf::stamp_targets(
            &ws,
            "human:alice",
            Some(at),
            None,
            false,
            std::slice::from_ref(&rule),
        )
    };
    stamp("2030-01-01T10:00:00Z").expect("first signature");

    // Refreshing generated.at past the signature makes it stale
    let signed = fs::read_to_string(tmp.path().join(&rule)).expect("read signed rule");
    let generated = unsigned
        .lines()
        .find(|l| l.starts_with("generated:"))
        .expect("generated line");
    let refreshed = "generated: { by: \"agent/test\", at: \"2030-06-01T10:00:00Z\" }";
    tmp.write(
        rule.to_str().expect("utf-8 path"),
        &signed.replace(generated, refreshed),
    );
    let scan = okf::check_bundle(&ws, &[]).expect("okf check");
    assert!(
        scan.errors
            .iter()
            .any(|e| e.contains("strictly later than generated.at")),
        "expected stale signature failure, got: {:?}",
        scan.errors
    );
    assert!(
        stamp("2030-07-01T10:00:00Z").is_err(),
        "okf stamp must refuse a document with a stale signature"
    );

    // Dropping the stale signature allows a new one
    tmp.write(
        rule.to_str().expect("utf-8 path"),
        &unsigned.replace(generated, refreshed),
    );
    stamp("2030-07-01T10:00:00Z").expect("new signature");
}

#[test]
fn attest_rejects_unreferenced_business_rule_and_extract_catches_lowercase_prefix_and_escaped_path()
{
    let tmp = TempWorkspace::new("unattested-rule-and-extract");
    seed_valid_workspace(&tmp);

    // 1. Add a lowercase forbidden prefix (`br-alp-009`), an escaping path dep, and a folded-scalar SKILL.md inside kit/
    tmp.write(
        "kit/skills/broken-skill/SKILL.md",
        "---\nname: wrong-name\ndescription: >-\n  Folded scalar description.\n---\n\n# Broken\n",
    );
    tmp.write(
        "kit/rust/badpkg/Cargo.toml",
        "[package]\nname = \"badpkg\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[dependencies]\noutside = { path = \"../../../outside\" }\n",
    );
    tmp.write(
        "kit/rust/badpkg/src/lib.rs",
        "// Mentions br-alp-009 in lowercase.\n",
    );
    tmp.write(
        "outside/Cargo.toml",
        "[package]\nname = \"outside\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
    );
    tmp.write("outside/src/lib.rs", "");

    let ws = WorkspacePaths::load(tmp.path()).expect("load workspace");
    let ext_errors = extract::check_extraction(&ws).expect("extract check");
    assert!(
        ext_errors
            .iter()
            .any(|e| e.contains("forbidden project identifier prefix 'BR-ALP-'")),
        "expected case-insensitive prefix error, got: {ext_errors:?}"
    );
    assert!(
        ext_errors.iter().any(|e| e.contains("escapes kit/")),
        "expected escaping path dependency error, got: {ext_errors:?}"
    );
    assert!(
        ext_errors
            .iter()
            .any(|e| e.contains("block scalar `description: >-`")),
        "expected block scalar skill description error, got: {ext_errors:?}"
    );
    assert!(
        ext_errors
            .iter()
            .any(|e| e.contains("does not match directory name `broken-skill`")),
        "expected skill name mismatch error, got: {ext_errors:?}"
    );

    // 2. Add a rule computation covering BR-ALP-001, PLUS a second rule BR-ALP-002 left out of AC-RULE-ALPHA
    let _ = fs::remove_dir_all(tmp.path().join("kit/rust/badpkg"));
    let _ = fs::remove_dir_all(tmp.path().join("kit/skills/broken-skill"));
    tmp.write(
        "kb/index.md",
        "---\nokf_version: \"0.3\"\ntitle: \"Sample Domain Bundle\"\ndescription: \"Synthetic OKF v0.3 bundle.\"\n---\n\n# Sample Domain Bundle\n\n- [Contexts](contexts/index.md)\n- [Concepts](concepts/index.md)\n- [Rules](rules/index.md)\n- [Use Cases](use-cases/index.md)\n- [Reactions](reactions/index.md)\n- [Requirements](requirements/index.md)\n- [Computations](computations/index.md)\n- [Log](log.md)\n",
    );
    tmp.write(
        "kb/rules/index.md",
        "# Business Rules\n\n- [BR-ALP-001 Positive count](br-alp-001-positive-count.md) - Every ticket count must be at least one.\n- [BR-ALP-002 Maximum count](br-alp-002-maximum-count.md) - Every ticket count must be at most ten.\n",
    );
    tmp.write(
        "kb/rules/br-alp-002-maximum-count.md",
        "---\ntype: Business Rule\ntitle: \"BR-ALP-002 Maximum count\"\ndescription: \"Every ticket count must be at most ten.\"\ntags: [alpha, behavioral, value, intake]\nstatus: draft\ngenerated: { by: \"agent/test\", at: \"2026-12-10T10:00:00Z\" }\nx-spec-id: BR-ALP-002\nx-spec-rule-kind: behavioral\nx-spec-rule-scope: value\n---\n\n# Statement\n\nEvery [ticket](../concepts/ticket.md) count must be at most ten.\n\n# Examples\n\n| Count | Outcome |\n| :---- | :---- |\n| `10` | accepted |\n| `11` | refused |\n\n# Applies in\n\n- [UC-001](../use-cases/uc-001-submit-ticket.md)\n",
    );
    tmp.write(
        "kb/computations/index.md",
        "# Attested Computations\n\n- [AC-RULE-ALPHA](ac-rule-alpha.md) - Deterministic verification of Alpha rules.\n",
    );
    tmp.write(
        "scripts/run-rules.sh",
        "#!/bin/sh\nprintf '{\"context\":\"alpha\",\"passed\":1,\"failed\":0,\"cases_executed\":2,\"cases_passed\":2,\"cases_failed\":0,\"status\":\"passed\",\"rules\":[{\"id\":\"BR-ALP-001\",\"cases_executed\":2,\"cases_passed\":2,\"cases_failed\":0,\"status\":\"passed\",\"cases\":[{\"id\":\"BR-ALP-001#1\",\"example_row\":\"| `1` | accepted |\",\"status\":\"passed\"},{\"id\":\"BR-ALP-001#2\",\"example_row\":\"| `0` | refused |\",\"status\":\"passed\"}]}]}\\n'\n",
    );
    tmp.write(
        "kb/computations/ac-rule-alpha.md",
        "---\ntype: Attested Computation\ntitle: \"AC-RULE-ALPHA Rule verification\"\ndescription: \"Deterministic verification of Alpha rules.\"\ntags: [alpha, computation, attestation]\nstatus: draft\ngenerated: { by: \"agent/test\", at: \"2026-12-10T10:00:00Z\" }\nx-spec-id: AC-RULE-ALPHA\nx-spec-computation-kind: rule\n---\n\n# Specification\n\nAttests [BR-ALP-001](../rules/br-alp-001-positive-count.md).\n\n# Parameters\n\n- Scope: `alpha`\n\n# Runtime\n\n- Runtime artifact: `scripts/run-rules.sh`\n\n```sh\nsh scripts/run-rules.sh\n```\n\n# Verification\n\n- Exit code: `0`\n- Expect json field: `status=passed`\n",
    );

    let ws = WorkspacePaths::load(tmp.path()).expect("reload workspace");
    let receipts_dir = tmp.path().join("target/receipts");
    let run_errors = attest::run_computations(
        &ws,
        &AttestFilter {
            kind: Some("rule".to_owned()),
            id: None,
        },
        &receipts_dir,
    )
    .expect("attest run");
    assert!(
        run_errors
            .iter()
            .any(|e| e.contains("BR-ALP-002") && e.contains("not referenced in `# Specification`")),
        "expected unbound BR-ALP-002 error, got: {run_errors:?}"
    );
}

#[test]
fn extract_check_validates_skill_manifests() {
    let tmp = TempWorkspace::new("skill-manifests");
    seed_valid_workspace(&tmp);

    // 0. Happy path (including `\"` and `\\"` escapes and exact 1024-char boundary) passes cleanly
    let exact_1024 = "a".repeat(1024);
    tmp.write(
        "kit/skills/max-len/SKILL.md",
        &format!("---\nname: max-len\ndescription: \"{exact_1024}\"\n---\n\n# Max Len\n"),
    );
    // Notice `\\"` at end of string: 2 chars (`\` and `"`) when YAML-decoded, NOT 1!
    // 1023 'a's + `\\` (1 char `\`) + `\"` (1 char `"`) = 1025 decoded chars -> must fail >1024!
    let ws = WorkspacePaths::load(tmp.path()).expect("load workspace");
    let ok_errors = extract::check_extraction(&ws).expect("extract check happy path");
    assert!(
        ok_errors.is_empty(),
        "expected valid skills to pass, got: {ok_errors:?}"
    );

    // 1. Directory without SKILL.md
    fs::create_dir_all(tmp.path().join("kit/skills/empty-dir")).expect("create empty skill dir");
    // 2. Missing opening `---`
    tmp.write(
        "kit/skills/no-open/SKILL.md",
        "name: no-open\ndescription: \"desc\"\n---\n",
    );
    // 3. Missing closing `---`
    tmp.write(
        "kit/skills/no-close/SKILL.md",
        "---\nname: no-close\ndescription: \"desc\"\n# Body\n",
    );
    // 4. Block scalar + indented line + name mismatch
    tmp.write(
        "kit/skills/folded/SKILL.md",
        "---\nname: wrong\ndescription: >-\n  indented line\n---\n\n# Body\n",
    );
    // 5. Unquoted and single-quoted descriptions
    tmp.write(
        "kit/skills/unquoted/SKILL.md",
        "---\nname: unquoted\ndescription: plain text\n---\n\n# Body\n",
    );
    tmp.write(
        "kit/skills/single-quoted/SKILL.md",
        "---\nname: single-quoted\ndescription: 'single quoted'\n---\n\n# Body\n",
    );
    // 6. Unescaped internal double quotes
    tmp.write(
        "kit/skills/unescaped-quote/SKILL.md",
        "---\nname: unescaped-quote\ndescription: \"texto \"roto\" aqui\"\n---\n\n# Body\n",
    );
    // 7. Unclosed string ending with escaped quote
    tmp.write(
        "kit/skills/unclosed-escaped/SKILL.md",
        "---\nname: unclosed-escaped\ndescription: \"sin cerrar\\\"\n---\n\n# Body\n",
    );
    // 8. Invalid YAML syntax in another frontmatter key
    tmp.write(
        "kit/skills/bad-yaml/SKILL.md",
        "---\nname: bad-yaml\ndescription: \"valid\"\nextra: [unclosed\n---\n\n# Body\n",
    );
    // 9. Duplicate frontmatter keys (`name` and `description`)
    tmp.write(
        "kit/skills/dup-keys/SKILL.md",
        "---\nname: wrong-first\nname: dup-keys\ndescription: \"first\"\ndescription: \"second\"\n---\n\n# Body\n",
    );
    // 10. Empty / whitespace-only description
    tmp.write(
        "kit/skills/empty-desc/SKILL.md",
        "---\nname: empty-desc\ndescription: \"   \"\n---\n\n# Body\n",
    );
    // 11. Exceeding 1024 decoded chars (specifically proving `\\\"` decodes to 2 chars `\` + `"`, totaling 1025)
    let prefix_1023 = "b".repeat(1023);
    tmp.write(
        "kit/skills/too-long/SKILL.md",
        &format!(
            "---\nname: too-long\ndescription: \"{prefix_1023}{}\"\n---\n\n# Body\n",
            r#"\\\""#
        ),
    );
    // 12. Missing `name` and missing `description`
    tmp.write(
        "kit/skills/missing-name/SKILL.md",
        "---\ndescription: \"has desc only\"\n---\n\n# Body\n",
    );
    tmp.write(
        "kit/skills/missing-desc/SKILL.md",
        "---\nname: missing-desc\n---\n\n# Body\n",
    );

    let err_list = extract::check_extraction(&ws).expect("extract check negative cases");
    let has = |needle: &str| err_list.iter().any(|e| e.contains(needle));

    assert!(
        has("kit/skills/empty-dir/SKILL.md: missing SKILL.md"),
        "got: {err_list:?}"
    );
    assert!(
        has("kit/skills/no-open/SKILL.md: missing opening YAML frontmatter delimiter"),
        "got: {err_list:?}"
    );
    assert!(
        has("kit/skills/no-close/SKILL.md: missing closing YAML frontmatter delimiter"),
        "got: {err_list:?}"
    );
    assert!(
        has("kit/skills/folded/SKILL.md:3: block scalar `description: >-`"),
        "got: {err_list:?}"
    );
    assert!(
        has("kit/skills/folded/SKILL.md:4: multi-line or indented frontmatter values"),
        "got: {err_list:?}"
    );
    assert!(
        has(
            "kit/skills/folded/SKILL.md: frontmatter `name: wrong` does not match directory name `folded`"
        ),
        "got: {err_list:?}"
    );
    assert!(
        has(
            "kit/skills/unquoted/SKILL.md:3: `description` must be a properly escaped single-line double-quoted string"
        ),
        "got: {err_list:?}"
    );
    assert!(
        has(
            "kit/skills/single-quoted/SKILL.md:3: `description` must be a properly escaped single-line double-quoted string"
        ),
        "got: {err_list:?}"
    );
    assert!(
        has(
            "kit/skills/unescaped-quote/SKILL.md:3: `description` must be a properly escaped single-line double-quoted string"
        ),
        "got: {err_list:?}"
    );
    assert!(
        has(
            "kit/skills/unclosed-escaped/SKILL.md:3: `description` must be a properly escaped single-line double-quoted string"
        ),
        "got: {err_list:?}"
    );
    assert!(
        has("kit/skills/bad-yaml/SKILL.md: invalid YAML frontmatter"),
        "got: {err_list:?}"
    );
    assert!(
        has("kit/skills/dup-keys/SKILL.md:3: duplicate frontmatter key `name`"),
        "got: {err_list:?}"
    );
    assert!(
        has("kit/skills/dup-keys/SKILL.md:5: duplicate frontmatter key `description`"),
        "got: {err_list:?}"
    );
    assert!(
        has("kit/skills/empty-desc/SKILL.md: `description` must not be empty"),
        "got: {err_list:?}"
    );
    assert!(
        has("kit/skills/too-long/SKILL.md: `description` exceeds 1024 characters (1025 chars)"),
        "got: {err_list:?}"
    );
    assert!(
        has("kit/skills/missing-name/SKILL.md: missing `name` in frontmatter"),
        "got: {err_list:?}"
    );
    assert!(
        has("kit/skills/missing-desc/SKILL.md: missing valid `description` in frontmatter"),
        "got: {err_list:?}"
    );
}

#[test]
fn extract_check_validates_typescript_manifests_tsconfig_escapes_and_standalone_check() {
    // 0. Missing root kit/typescript/package.json when subpackage exists (kills M12)
    {
        let tmp = TempWorkspace::new("extract-ts-missing-root");
        seed_valid_workspace(&tmp);
        tmp.write(
            "kit/typescript/packages/sub/package.json",
            r#"{"name":"@kit/sub","version":"0.1.0","scripts":{"check":"node -e \"0\""}}"#,
        );
        let ws = WorkspacePaths::load(tmp.path()).expect("load ws");
        let errs = extract::check_extraction(&ws).expect("extract missing root");
        assert!(
            errs.iter()
                .any(|e| e.contains("missing root package.json for kit/typescript workspace")),
            "expected missing root package.json error, got: {errs:?}"
        );
    }

    // 1. Exhaustive manifest, workspace, tsconfig, symlink, UTF-8, purity-scope, and import escape checks
    //    (kills M7, M8, M9, M10, M13, M14, M15, M21, M1, M2, L3)
    let tmp = TempWorkspace::new("extract-ts");
    seed_valid_workspace(&tmp);

    #[cfg(unix)]
    {
        let outside_dir = tmp.path().join("outside-target");
        fs::create_dir_all(&outside_dir).expect("create outside dir");
        fs::write(outside_dir.join("mod.mjs"), "export const x = 1;\n").expect("write outside");
        let link_parent = tmp.path().join("kit/typescript/packages/ui/src");
        fs::create_dir_all(&link_parent).expect("create link parent");
        std::os::unix::fs::symlink(&outside_dir, link_parent.join("escaped_link"))
            .expect("create symlink");
    }

    tmp.write(
        "kit/typescript/package.json",
        r#"{
  "name": "@kit/ts-root",
  "private": true,
  "workspaces": ["../../../outside-ws/*"],
  "pnpm": {
    "overrides": {
      "escaped-ov": "link:../../../outside-ov"
    }
  },
  "resolutions": {
    "escaped-res": "git+file:../../../outside-res"
  },
  "scripts": {}
}"#,
    );
    tmp.write(
        "kit/typescript/pnpm-workspace.yaml",
        "packages:\n  - \"packages/*\"\n  - \"../../outside-yaml/*\"\noverrides:\n  yaml-ov: \"link:../../outside-yaml-ov\"\n",
    );
    // Missing `version` on non-private package (M13) + missing `scripts.check` (L4)
    tmp.write(
        "kit/typescript/packages/tokens/package.json",
        r#"{
  "name": "@kit/tokens"
}"#,
    );
    tmp.write(
        "kit/typescript/packages/ui/package.json",
        r#"{
  "name": "@kit/ui",
  "version": "0.1.0",
  "scripts": {
    "check": "node -e \"0\""
  },
  "dependencies": {
    "@kit/tokens": "workspace:*",
    "@outside/pkg": "workspace:*",
    "ws-path-escape": "workspace:../../../../outside",
    "file-escape": "file:../../../../outside",
    "link-escape": "link:../../../../outside",
    "portal-escape": "portal:../../../../outside",
    "git-file-escape": "git+file:../../../../outside",
    "bare-rel-escape": "../../../../outside",
    "symlink-escape": "file:./src/escaped_link",
    "unpinned-ext": "^1.0.0"
  }
}"#,
    );
    // Multibyte backslash `\é` inside JSONC string must return a clean JSON error instead of panicking (M2)
    tmp.write(
        "kit/typescript/packages/ui/tsconfig.bad-escape.json",
        "{\"a\":\"\\é\"}\n",
    );
    // Valid JSONC tsconfig exercising non-dot `src/../../../../` + M7/M8/M9 fields
    tmp.write(
        "kit/typescript/packages/ui/tsconfig.json",
        r#"{
  // Comment with "\é" multibyte escape test
  "extends": "../../../../tsconfig.base.json",
  "references": [{ "path": "../../../../ref-outside" }],
  "include": ["src/../../../../../inc-outside/**"],
  "files": ["../../../../file-outside.ts"],
  "compilerOptions": {
    "baseUrl": "../../../../base-outside",
    "rootDir": "../../../../rootdir-outside",
    "outDir": "../../../../outdir-outside",
    "rootDirs": ["../../../../rootdirs-outside"],
    "typeRoots": ["../../../../typeroots-outside"],
    "paths": {
      "@leaked/*": ["../../../../paths-outside/*"],
    },
  },
}"#,
    );
    // Relative source import escaping kit/ (M1)
    tmp.write(
        "kit/typescript/packages/ui/src/index.ts",
        "import { x } from '../../../../../outside/x';\nexport const y = x;\n",
    );
    // Package-root node_modules must be skipped (M21), whereas src/dist, src/coverage, and kit/rust/z/build MUST be scanned (L3)
    tmp.write(
        "kit/typescript/node_modules/third-party/index.js",
        "export const ignored = 'secret_widget';\n",
    );
    tmp.write(
        "kit/typescript/packages/ui/src/dist/leaked.ts",
        "export const bad1 = 'secret_widget';\n",
    );
    tmp.write(
        "kit/typescript/packages/ui/src/coverage/leaked.ts",
        "export const bad2 = 'secret_widget';\n",
    );
    tmp.write(
        "kit/rust/aux/build/leaked.rs",
        "pub const BAD3: &str = \"secret_widget\";\n",
    );

    let ws = WorkspacePaths::load(tmp.path()).expect("load workspace");
    let errs = extract::check_extraction(&ws).expect("extract check");
    let has = |needle: &str| errs.iter().any(|e| e.contains(needle));

    assert!(
        has("`workspaces` entry '../../../outside-ws/*' escapes kit/"),
        "got: {errs:?}"
    );
    assert!(
        has("pnpm.overrides.escaped-ov") && has("escapes kit/"),
        "got: {errs:?}"
    );
    assert!(
        has("resolutions.escaped-res") && has("escapes kit/"),
        "got: {errs:?}"
    );
    assert!(
        has("pnpm-workspace `packages` entry '../../outside-yaml/*' escapes kit/"),
        "got: {errs:?}"
    );
    assert!(
        has("overrides.yaml-ov") && has("escapes kit/"),
        "got: {errs:?}"
    );
    assert!(
        has(
            "packages/tokens/package.json: non-private package.json must declare a non-empty string `version`"
        ),
        "got: {errs:?}"
    );
    assert!(
        has("kit/typescript/package.json: package.json must define a non-empty `scripts.check`"),
        "got: {errs:?}"
    );
    assert!(
        has("packages/tokens/package.json: package.json must define a non-empty `scripts.check`"),
        "got: {errs:?}"
    );
    assert!(
        has("workspace dependency '@outside/pkg'") && has("not defined inside kit/"),
        "got: {errs:?}"
    );
    assert!(
        has("workspace dependency 'ws-path-escape'") && has("escapes kit/"),
        "got: {errs:?}"
    );
    assert!(
        has("dependency 'file-escape'") && has("escapes kit/"),
        "got: {errs:?}"
    );
    assert!(
        has("dependency 'link-escape'") && has("escapes kit/"),
        "got: {errs:?}"
    );
    assert!(
        has("dependency 'portal-escape'") && has("escapes kit/"),
        "got: {errs:?}"
    );
    assert!(
        has("dependency 'git-file-escape'") && has("escapes kit/"),
        "got: {errs:?}"
    );
    assert!(
        has("dependency 'bare-rel-escape'") && has("escapes kit/"),
        "got: {errs:?}"
    );
    #[cfg(unix)]
    assert!(
        has("dependency 'symlink-escape'") && has("escapes kit/"),
        "got: {errs:?}"
    );
    assert!(
        has("missing lockfile while package.json declares external npm dependencies"),
        "got: {errs:?}"
    );
    assert!(
        has("tsconfig.bad-escape.json: invalid JSON/JSONC in tsconfig"),
        "got: {errs:?}"
    );
    assert!(
        has("tsconfig `extends`") && has("escapes kit/"),
        "got: {errs:?}"
    );
    assert!(
        has("tsconfig `references`") && has("ref-outside"),
        "got: {errs:?}"
    );
    assert!(
        has("tsconfig `include`") && has("inc-outside"),
        "got: {errs:?}"
    );
    assert!(
        has("tsconfig `files`") && has("file-outside"),
        "got: {errs:?}"
    );
    assert!(
        has("tsconfig `compilerOptions.baseUrl`") && has("base-outside"),
        "got: {errs:?}"
    );
    assert!(
        has("tsconfig `compilerOptions.rootDir`") && has("rootdir-outside"),
        "got: {errs:?}"
    );
    assert!(
        has("tsconfig `compilerOptions.outDir`") && has("outdir-outside"),
        "got: {errs:?}"
    );
    assert!(
        has("tsconfig `compilerOptions.rootDirs`") && has("rootdirs-outside"),
        "got: {errs:?}"
    );
    assert!(
        has("tsconfig `compilerOptions.typeRoots`") && has("typeroots-outside"),
        "got: {errs:?}"
    );
    assert!(
        has("tsconfig `compilerOptions.paths`") && has("paths-outside"),
        "got: {errs:?}"
    );
    assert!(
        has("packages/ui/src/index.ts:1: module import '../../../../../outside/x' escapes kit/"),
        "got: {errs:?}"
    );
    assert!(
        !errs.iter().any(|e| e.contains("node_modules")),
        "got: {errs:?}"
    );
    assert!(
        has("packages/ui/src/dist/leaked.ts:1: forbidden project term"),
        "got: {errs:?}"
    );
    assert!(
        has("packages/ui/src/coverage/leaked.ts:1: forbidden project term"),
        "got: {errs:?}"
    );
    assert!(
        has("rust/aux/build/leaked.rs:1: forbidden project term"),
        "got: {errs:?}"
    );

    // 2. Verify out-of-repo isolation (ghost package in repo root node_modules must NOT resolve),
    //    `pnpm install --frozen-lockfile` execution (kills M11), and subpackage check execution (L4)
    let clean_tmp = TempWorkspace::new("extract-ts-exec");
    seed_valid_workspace(&clean_tmp);
    clean_tmp.write(
        "node_modules/ghost-from-repo-root/index.js",
        "module.exports = 42;\n",
    );
    clean_tmp.write(
        "kit/typescript/package.json",
        r#"{
  "name": "@kit/ts-root",
  "private": true,
  "scripts": {
    "check": "node -e \"require('ghost-from-repo-root')\""
  }
}"#,
    );
    let exec_ws = WorkspacePaths::load(clean_tmp.path()).expect("load exec ws");
    let ghost_errs = extract::check_extraction(&exec_ws).expect("ghost check");
    assert!(
        ghost_errs
            .iter()
            .any(|e| e.contains("standalone extraction `pnpm run check` failed in kit/typescript")),
        "expected out-of-repo extraction to fail resolving repo-root ghost package, got: {ghost_errs:?}"
    );

    // Malformed pnpm-lock.yaml must trigger `pnpm install --frozen-lockfile` failure (kills M11)
    clean_tmp.write(
        "kit/typescript/package.json",
        r#"{
  "name": "@kit/ts-root",
  "private": true,
  "scripts": {
    "check": "node -e \"0\""
  }
}"#,
    );
    clean_tmp.write(
        "kit/typescript/pnpm-lock.yaml",
        ":::invalid-lockfile-yaml:::\n",
    );
    let bad_lock_errs = extract::check_extraction(&exec_ws).expect("bad lockfile check");
    assert!(
        bad_lock_errs.iter().any(|e| {
            e.contains(
                "standalone extraction `pnpm install --frozen-lockfile` failed in kit/typescript",
            )
        }),
        "expected pnpm install --frozen-lockfile to run and fail on invalid lockfile, got: {bad_lock_errs:?}"
    );

    // Valid minimal offline lockfile + failing subpackage check even when root check passes (L4)
    clean_tmp.write(
        "kit/typescript/pnpm-lock.yaml",
        "lockfileVersion: '9.0'\nimporters:\n  .:\n    {}\n",
    );
    clean_tmp.write(
        "kit/typescript/packages/tokens/package.json",
        r#"{
  "name": "@kit/tokens",
  "version": "0.1.0",
  "scripts": {
    "check": "node -e \"process.exit(1)\""
  }
}"#,
    );
    let sub_fail_errs = extract::check_extraction(&exec_ws).expect("subpackage fail check");
    assert!(
        sub_fail_errs.iter().any(|e| {
            e.contains("standalone extraction `pnpm run check` failed in subpackage kit/typescript/packages/tokens")
        }),
        "expected subpackage check failure to fail extract-check, got: {sub_fail_errs:?}"
    );

    // Fix subpackage check -> clean pass
    clean_tmp.write(
        "kit/typescript/packages/tokens/package.json",
        r#"{
  "name": "@kit/tokens",
  "version": "0.1.0",
  "scripts": {
    "check": "node --test tokens.test.mjs"
  }
}"#,
    );
    clean_tmp.write(
        "kit/typescript/packages/tokens/tokens.test.mjs",
        "import test from 'node:test';\nimport assert from 'node:assert/strict';\ntest('ok', () => assert.equal(2 + 2, 4));\n",
    );
    fs::remove_file(clean_tmp.path().join("kit/typescript/pnpm-lock.yaml"))
        .expect("rm root-only lock");
    let clean_errs = extract::check_extraction(&exec_ws).expect("clean ts extract");
    assert!(
        clean_errs.is_empty(),
        "expected clean standalone TS extraction, got: {clean_errs:?}"
    );
}

#[test]
fn trace_validates_web_gherkin_features_and_typescript_implements_headers() {
    let tmp = TempWorkspace::new("trace-web");
    seed_valid_workspace(&tmp);
    tmp.write(
        "project.toml",
        r#"[project]
name = "sample-domain"
display_name = "Sample Domain"
description = "Synthetic workspace testing web_root traceability."
kb_root = "kb"
profile = "kit/kb-profile/profile.toml"
web_root = "web"
kit_root = "kit"

[contexts.alpha]
code = "ALP"
display_name = "Alpha"
has_http = true
publishes_events = true

[contexts.beta]
code = "BET"
display_name = "Beta"
has_http = false
publishes_events = false

[taxonomy]
shared_owner = "shared"
general_code = "GEN"
topic_tags = ["intake", "audit"]
"#,
    );

    // 1. Missing web_root, empty web_root without apps/, and portal missing src/ (L2)
    let ws = WorkspacePaths::load(tmp.path()).expect("load workspace");
    let missing_report = trace::check_traceability(&ws).expect("trace missing web");
    assert!(
        missing_report
            .errors
            .iter()
            .any(|e| e.contains("configured web_root 'web' does not exist")),
        "got: {:?}",
        missing_report.errors
    );

    fs::create_dir_all(tmp.path().join("web")).expect("mkdir empty web");
    let no_apps_report = trace::check_traceability(&ws).expect("trace no apps");
    assert!(
        no_apps_report
            .errors
            .iter()
            .any(|e| e.contains("must define an 'apps/' directory")),
        "got: {:?}",
        no_apps_report.errors
    );

    fs::create_dir_all(tmp.path().join("web/apps/no-src-portal")).expect("mkdir no-src portal");
    tmp.write(
        "web/apps/empty-portal/src/main.tsx",
        "export const app = 1;\n",
    );

    // 2. Adversarial H1 + L1 + L2 + M16 + M17 + M18 negative probes:
    //    - root `src/all.feature` outside `src/features/<slice>/`
    //    - misplaced `# Design:` after `Feature:`
    //    - `@skip` / `@wip` tags and `Scenario:` with 0 steps
    //    - wrong step filename (`zzz.test.ts`), nested step file (`sub/s.steps.tsx`),
    //      tautological `export const steps = true;` without feature ref or sample binding,
    //      and inline `HttpResponse.json({ ... })` mock payload
    //    - test file trying to spoof `@implements` for missing impl coverage (M17)
    //    - impl module in another folder trying to satisfy slice coverage (M18) and reverse orphan `@implements`
    //    - unfeatured `features/unfeatured/BScreen.tsx` and `routes/secret.tsx`
    tmp.write(
        "web/apps/intake-portal/src/all.feature",
        "# Design: UC-001\nFeature: Root feature not allowed\n  Scenario: S\n    Given x\n",
    );
    tmp.write(
        "web/apps/intake-portal/src/features/misplaced/misplaced.feature",
        "Feature: Misplaced header\n  # Design: UC-001\n  @wip\n  Scenario: Empty scenario without steps\n",
    );
    tmp.write(
        "web/apps/intake-portal/src/features/misplaced/Misplaced.tsx",
        "// @implements UC-001, UC-999\nexport function Misplaced() { return null; }\n",
    );
    tmp.write(
        "web/apps/intake-portal/src/features/misplaced/zzz.test.ts",
        "export const unrelated = true;\n",
    );
    tmp.write(
        "web/apps/intake-portal/src/features/misplaced/sub/misplaced.steps.tsx",
        "export const nested = true;\n",
    );

    // Slice testing `export const steps = true;` + inline mock + test spoofing @implements (M16, M17, H1.6, H1.7)
    tmp.write(
        "web/apps/intake-portal/src/features/spoof/spoof.feature",
        "# Design: UC-001, BR-ALP-001\nFeature: Spoof check\n  Scenario: Has step\n    Given form is open\n",
    );
    tmp.write(
        "web/apps/intake-portal/src/features/spoof/SpoofScreen.tsx",
        "// @implements UC-001\nexport function SpoofScreen() { return null; }\n",
    );
    tmp.write(
        "web/apps/intake-portal/src/features/spoof/spoof.steps.tsx",
        "// @implements UC-001, BR-ALP-001\nexport const steps = true;\nconst bad = HttpResponse.json({ fake: 1 });\n",
    );
    // Remote module in another folder declaring BR-ALP-001 must NOT satisfy `spoof` AND fails reverse check (M18, H1.3)
    tmp.write(
        "web/apps/intake-portal/src/shared/RemoteImpl.tsx",
        "// @implements BR-ALP-001\nexport const remote = 1;\n",
    );
    // Unfeatured slice & route
    tmp.write(
        "web/apps/intake-portal/src/features/unfeatured/BScreen.tsx",
        "export function BScreen() { return null; }\n",
    );
    tmp.write(
        "web/apps/intake-portal/src/routes/secret.tsx",
        "export function SecretRoute() { return null; }\n",
    );

    let broken = trace::check_traceability(&ws).expect("trace broken web");
    let has_err = |needle: &str| broken.errors.iter().any(|e| e.contains(needle));

    assert!(
        has_err("web portal 'web/apps/no-src-portal' is missing a 'src/' directory"),
        "got: {:?}",
        broken.errors
    );
    assert!(
        has_err("web portal 'web/apps/empty-portal' defines no Gherkin .feature"),
        "got: {:?}",
        broken.errors
    );
    assert!(
        has_err("all.feature must reside inside 'web/apps/<portal>/src/features/<slice>/'"),
        "got: {:?}",
        broken.errors
    );
    assert!(
        has_err(
            "misplaced.feature: # Design: header must appear in leading comments before Feature:"
        ),
        "got: {:?}",
        broken.errors
    );
    assert!(has_err("forbidden tag '@wip'"), "got: {:?}", broken.errors);
    assert!(
        has_err("scenario 'Empty scenario without steps' defines no Gherkin steps"),
        "got: {:?}",
        broken.errors
    );
    assert!(
        has_err(
            "misplaced.feature requires a co-located 'misplaced.steps.ts(x)' or 'misplaced.test.ts(x)'"
        ),
        "got: {:?}",
        broken.errors
    );
    assert!(
        has_err("unknown spec ID 'UC-999'"),
        "got: {:?}",
        broken.errors
    );
    assert!(
        has_err("spoof.steps.tsx: inline JSON wire mock payload is forbidden"),
        "got: {:?}",
        broken.errors
    );
    assert!(
        has_err("spoof.steps.tsx must load or reference 'spoof.feature'"),
        "got: {:?}",
        broken.errors
    );
    assert!(
        has_err("spoof.steps.tsx must bind mock handlers to contract golden samples"),
        "got: {:?}",
        broken.errors
    );
    assert!(
        has_err(
            "spoof.feature declares 'BR-ALP-001' in # Design: without a matching @implements in any implementation module directly inside"
        ),
        "got: {:?}",
        broken.errors
    );
    assert!(
        has_err(
            "RemoteImpl.tsx declares @implements [\"BR-ALP-001\"] outside any .feature-governed slice directory"
        ),
        "got: {:?}",
        broken.errors
    );
    assert!(
        has_err(
            "web feature slice 'web/apps/intake-portal/src/features/unfeatured' is missing a co-located .feature"
        ),
        "got: {:?}",
        broken.errors
    );
    assert!(
        has_err(
            "web route/screen module 'web/apps/intake-portal/src/routes/secret.tsx' is not governed by a co-located .feature"
        ),
        "got: {:?}",
        broken.errors
    );

    // Reverse direction mismatch inside a valid slice + non-UC/BR `# Design:` check (H1.3, H1.5)
    fs::remove_dir_all(tmp.path().join("web")).expect("reset web");
    tmp.write(
        "web/apps/intake-portal/src/features/rev/rev.feature",
        "# Design: FR-ALP-001\nFeature: Missing UC or BR\n  Scenario: S\n    Given a step\n",
    );
    tmp.write(
        "web/apps/intake-portal/src/features/rev/RevScreen.tsx",
        "// @implements FR-ALP-001, BR-ALP-001\nexport function RevScreen() { return null; }\n",
    );
    tmp.write(
        "web/apps/intake-portal/src/features/rev/rev.steps.tsx",
        "import { loadContractSample } from '@kit/testing';\nexport const f = 'rev.feature';\nvoid loadContractSample;\n",
    );
    let rev_report = trace::check_traceability(&ws).expect("trace reverse check");
    assert!(
        rev_report
            .errors
            .iter()
            .any(|e| e.contains("must reference at least one UC-* or BR-*")),
        "got: {:?}",
        rev_report.errors
    );
    assert!(
        rev_report.errors.iter().any(|e| e.contains(
            "RevScreen.tsx declares 'BR-ALP-001' in @implements, which is absent from # Design:"
        )),
        "got: {:?}",
        rev_report.errors
    );

    // 3. Clean slice: verifies `Example:` synonym (L1), JSDoc `@implements {Interface}` ignore (L1),
    //    `@implements` inside string literal ignore (L1), `.d.ts` exclusion (M19), and test module exclusion from web_modules (M20)
    fs::remove_dir_all(tmp.path().join("web")).expect("reset web for clean run");
    tmp.write(
        "web/apps/intake-portal/src/features/ticket-form/types.d.ts",
        "// @implements UC-999\nexport interface TicketProps { id: string; }\n",
    );
    tmp.write(
        "web/apps/intake-portal/src/features/ticket-form/ticket-form.feature",
        "# Design: UC-001, BR-ALP-001\nFeature: Submit intake ticket\n  Example: Valid ticket submission\n    Given the intake form is open\n    When the operator submits code \"T-100\"\n    Then confirmation is shown\n",
    );
    tmp.write(
        "web/apps/intake-portal/src/features/ticket-form/TicketFormScreen.tsx",
        "/* @implements UC-001, BR-ALP-001 */\n/** @implements {TicketViewInterface} */\nexport function TicketFormScreen() {\n  const literal = '@implements UC-999';\n  return literal;\n}\n",
    );
    tmp.write(
        "web/apps/intake-portal/src/features/ticket-form/ticket-form.steps.tsx",
        "// @implements UC-001\nimport { loadContractSample } from '@kit/testing';\nconst featureFile = 'ticket-form.feature';\nvoid loadContractSample;\nvoid featureFile;\n",
    );

    let clean_report = trace::check_traceability(&ws).expect("trace clean web");
    assert!(
        clean_report.errors.is_empty(),
        "expected clean web trace, got: {:?}",
        clean_report.errors
    );
    assert_eq!(clean_report.web_feature_files_scanned, 1);
    // Exactly 2 non-.d.ts modules scanned (`TicketFormScreen.tsx` + `ticket-form.steps.tsx`), killing M19!
    assert_eq!(clean_report.web_modules_scanned, 2);
    assert_eq!(
        clean_report.coverage["UC-001"].web_features,
        vec!["web/apps/intake-portal/src/features/ticket-form/ticket-form.feature"]
    );
    // Only non-test module appears in `web_modules` (kills M20!)
    assert_eq!(
        clean_report.coverage["UC-001"].web_modules,
        vec!["web/apps/intake-portal/src/features/ticket-form/TicketFormScreen.tsx"]
    );
}

#[test]
fn invariants_catches_cross_portal_imports_services_imports_and_arbitrary_hex_colors() {
    let tmp = TempWorkspace::new("invariants-web");
    seed_valid_workspace(&tmp);
    tmp.write(
        "project.toml",
        r#"[project]
name = "sample-domain"
display_name = "Sample Domain"
description = "Synthetic workspace testing web_root and services_root invariants."
kb_root = "kb"
profile = "kit/kb-profile/profile.toml"
services_root = "services"
web_root = "web"
kit_root = "kit"

[contexts.alpha]
code = "ALP"
display_name = "Alpha"
has_http = true
publishes_events = true

[contexts.beta]
code = "BET"
display_name = "Beta"
has_http = false
publishes_events = false

[taxonomy]
shared_owner = "shared"
general_code = "GEN"
topic_tags = ["intake", "audit"]
"#,
    );

    // Minimal valid Rust crate manifests so `services_root` checks pass while enabling M1 & M2 checks
    for crate_rel in [
        "alpha-domain",
        "alpha-application",
        "alpha-infra",
        "alpha-presentation",
        "beta-domain",
        "beta-application",
        "beta-infra",
    ] {
        tmp.write(
            &format!("services/crates/{crate_rel}/Cargo.toml"),
            &format!(
                "[package]\nname = \"{crate_rel}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n"
            ),
        );
    }
    tmp.write("services/internal.ts", "export const secret = 1;\n");

    // 0. Missing web_root directory must error (kills M6)
    let ws = WorkspacePaths::load(tmp.path()).expect("load workspace");
    let missing_errs = specctl::invariants::check_invariants(&ws).expect("missing web invariants");
    assert!(
        missing_errs
            .iter()
            .any(|e| e.contains("configured web_root") && e.contains("does not exist")),
        "expected missing web_root error, got: {missing_errs:?}"
    );

    // 1. Rogue directory outside `apps/` and `packages/` (H3)
    tmp.write("web/rogue-portal/src/index.ts", "export const r = 1;\n");

    // 2. Portal A with services_root dep (M1), sibling file/link/workspace-alias deps (M3),
    //    tsconfig path aliases to portal-b and services_root (H3), JSX apostrophe `Don't` before violations (H2),
    //    multi-line/glob/new-URL/template imports to portal-b & services_root (M2, H3),
    //    default Tailwind colors, bracket hex/rgb/oklab/named colors (M5, H2), SVG hex/named fill,
    //    multi-line CSS gradient & url(https://...) #hex, .jsx, .scss, src/e2e/, and index.html!
    tmp.write(
        "web/apps/portal-a/package.json",
        r#"{
  "name": "@sample-web/portal-a",
  "private": true,
  "dependencies": {
    "svc-dep": "file:../../../services",
    "sib-file": "link:../portal-b",
    "sib-alias": "workspace:@sample-web/portal-b@*"
  }
}"#,
    );
    tmp.write(
        "web/apps/portal-a/tsconfig.bad-escape.json",
        "{\"a\":\"\\é\"}\n",
    );
    tmp.write(
        "web/apps/portal-a/tsconfig.json",
        r#"{
  // Multibyte escape "\é" in portal tsconfig (M2)
  "compilerOptions": {
    "baseUrl": ".",
    "paths": {
      "@b/*": ["../portal-b/src/*"],
      "@svc/*": ["../../../services/*"]
    }
  }
}"#,
    );
    tmp.write(
        "web/apps/portal-b/package.json",
        r#"{
  "name": "@sample-web/portal-b",
  "private": true
}"#,
    );
    // Shared package laundering imports from portal-b and services/ (H3)
    tmp.write(
        "web/packages/shared/package.json",
        r#"{
  "name": "@sample-web/shared",
  "private": true,
  "dependencies": {
    "@sample-web/portal-b": "workspace:*"
  }
}"#,
    );
    tmp.write(
        "web/packages/shared/src/launder.ts",
        "import { s } from '../../../../services/internal';\nexport const l = s;\n",
    );

    tmp.write(
        "web/apps/portal-a/index.html",
        "<!doctype html><html><head><style>body { background: #112233; }</style></head><body></body></html>\n",
    );
    tmp.write(
        "web/apps/portal-a/src/Screen.tsx",
        r##"import { ViaAlias } from "@b/nav";
import { SvcAlias } from "@svc/internal";
import { SvcRel } from "../../../../services/internal";
export async function Screen(c: boolean) {
  const escaped = '\é';
  const msg = <p>Don't let an apostrophe blind https://example.com or '/api/*' checks</p>;
  const lazy = await import(
    `../../portal-b/src/${escaped}`
  );
  const files = import.meta.glob(['../../portal-b/src/*.tsx']);
  const asset = new URL('../../portal-b/logo.svg', import.meta.url);
  const RED = "#ff0000";
  return (
    <div
      className="bg-red-500 text-white border-b-[#ff0000] shadow-[0_0_4px_#ff0000] [color:#ff0000] bg-[rgb(1,2,3)] text-[oklab(0.5_0.1_0.1)] border-[red]"
      style={{ color: c ? "#fff" : "#000", borderTopColor: "rgb(4, 5, 6)" }}
    >
      <svg><path fill="#abcdef" stroke="red" /></svg>
      {msg}{String(Boolean(lazy && files && asset && RED && ViaAlias && SvcAlias && SvcRel))}
    </div>
  );
}
"##,
    );
    tmp.write(
        "web/apps/portal-a/src/Legacy.jsx",
        "import { X } from '../../portal-b/src/x';\nexport const L = () => <span className=\"bg-slate-200\">{X}</span>;\n",
    );
    tmp.write(
        "web/apps/portal-a/src/e2e/helper.ts",
        "export const E2E_COLOR = '#fedcba';\n",
    );
    tmp.write(
        "web/apps/portal-a/src/app.css",
        "@import \"../../portal-b/src/other.css\";\n.hero {\n  background: url(https://example.com/bg.png) #abcdef;\n  background-image: linear-gradient(\n    #111111,\n    #222222\n  );\n  color: rgb(10, 20, 30);\n  border-color: crimson;\n}\n",
    );
    tmp.write(
        "web/apps/portal-a/src/theme.scss",
        ".panel { color: hsl(120, 50%, 50%); }\n",
    );

    let errs = specctl::invariants::check_invariants(&ws).expect("check web invariants");
    let has = |needle: &str| errs.iter().any(|e| e.contains(needle));

    assert!(
        has("outside 'apps/' and 'packages/' must not contain packages or source code"),
        "got: {errs:?}"
    );
    assert!(
        has(
            "portal-a/package.json (dependency 'svc-dep': 'file:../../../services'): web portal 'portal-a' must not reference services_root"
        ),
        "got: {errs:?}"
    );
    assert!(
        has(
            "portal-a/package.json (dependency 'sib-file': 'link:../portal-b'): web portal 'portal-a' must not reference portal 'portal-b'"
        ),
        "got: {errs:?}"
    );
    assert!(
        has("must not depend on portal package '@sample-web/portal-b' (via 'sib-alias'"),
        "got: {errs:?}"
    );
    assert!(
        has("tsconfig.bad-escape.json: invalid escape"),
        "got: {errs:?}"
    );
    assert!(
        has("portal-a/tsconfig.json (`compilerOptions.paths`: '../portal-b/src/*')"),
        "got: {errs:?}"
    );
    assert!(
        has("portal-a/tsconfig.json (`compilerOptions.paths`: '../../../services/*')"),
        "got: {errs:?}"
    );
    assert!(
        has("web shared package 'shared' must not depend on portal package '@sample-web/portal-b'"),
        "got: {errs:?}"
    );
    assert!(
        has(
            "launder.ts:1 ('../../../../services/internal'): web shared package 'shared' must not reference services_root"
        ),
        "got: {errs:?}"
    );
    assert!(
        has("index.html:1: portal stylesheet property 'background'") && has("#112233"),
        "got: {errs:?}"
    );
    assert!(
        has("Screen.tsx:1 ('@b/nav'): web portal 'portal-a' must not reference portal 'portal-b'"),
        "got: {errs:?}"
    );
    assert!(
        has(
            "Screen.tsx:2 ('@svc/internal'): web portal 'portal-a' must not reference services_root"
        ),
        "got: {errs:?}"
    );
    assert!(
        has(
            "Screen.tsx:3 ('../../../../services/internal'): web portal 'portal-a' must not reference services_root"
        ),
        "got: {errs:?}"
    );
    assert!(
        has(
            "Screen.tsx:8 ('../../portal-b/src/'): web portal 'portal-a' must not reference portal 'portal-b'"
        ),
        "got: {errs:?}"
    );
    assert!(
        has(
            "Screen.tsx:10 ('../../portal-b/src/*.tsx'): web portal 'portal-a' must not reference portal 'portal-b'"
        ),
        "got: {errs:?}"
    );
    assert!(
        has(
            "Screen.tsx:11 ('../../portal-b/logo.svg'): web portal 'portal-a' must not reference portal 'portal-b'"
        ),
        "got: {errs:?}"
    );
    assert!(
        has("Screen.tsx:12:") && has("hardcoded hex color '#ff0000'"),
        "got: {errs:?}"
    );
    assert!(
        has("default Tailwind palette class 'bg-red-500'"),
        "got: {errs:?}"
    );
    assert!(
        has("arbitrary color utility 'border-b-[#ff0000]'"),
        "got: {errs:?}"
    );
    assert!(
        has("arbitrary color utility 'shadow-[0_0_4px_#ff0000]'"),
        "got: {errs:?}"
    );
    assert!(
        has("arbitrary color utility '[color:#ff0000]'"),
        "got: {errs:?}"
    );
    assert!(
        has("arbitrary color utility 'bg-[rgb(1,2,3)]'"),
        "got: {errs:?}"
    );
    assert!(
        has("arbitrary color utility 'text-[oklab(0.5_0.1_0.1)]'"),
        "got: {errs:?}"
    );
    assert!(
        has("arbitrary color utility 'border-[red]'"),
        "got: {errs:?}"
    );
    assert!(
        has("Screen.tsx:16:") && has("raw color function 'rgb(...)'"),
        "got: {errs:?}"
    );
    assert!(
        has("Screen.tsx:18:") && has("named color 'red'"),
        "got: {errs:?}"
    );
    assert!(
        has("Legacy.jsx:1 ('../../portal-b/src/x')"),
        "got: {errs:?}"
    );
    assert!(has("Legacy.jsx:2:") && has("bg-slate-200"), "got: {errs:?}");
    assert!(
        has("src/e2e/helper.ts:1:") && has("#fedcba"),
        "got: {errs:?}"
    );
    assert!(
        has("app.css:1 ('../../portal-b/src/other.css')"),
        "got: {errs:?}"
    );
    assert!(has("app.css:3:") && has("#abcdef"), "got: {errs:?}");
    assert!(has("app.css:4:") && has("#111111"), "got: {errs:?}");
    assert!(has("app.css:8:") && has("rgb(...)"), "got: {errs:?}");
    assert!(
        has("app.css:9:") && has("named color 'crimson'"),
        "got: {errs:?}"
    );
    assert!(has("theme.scss:1:") && has("hsl(...)"), "got: {errs:?}");

    // 3. Clean portal files pass with zero errors — including CSS `#feed` selector (L1),
    //    `<a href="#feed">`, `<svg fill="none" stroke="currentColor">`, `oklch(var(--surface))`,
    //    and test file exemption `Screen.steps.tsx` containing `#112233` (kills M4!)
    fs::remove_dir_all(tmp.path().join("web")).expect("reset web");
    tmp.write(
        "web/apps/portal-a/package.json",
        r#"{"name": "@sample-web/portal-a", "private": true}"#,
    );
    tmp.write(
        "web/apps/portal-a/src/Screen.tsx",
        "export function Screen() {\n  return (\n    <a href=\"#feed\" className=\"bg-primary text-primary-foreground\">\n      <svg fill=\"none\" stroke=\"currentColor\"><path d=\"M0 0\" /></svg>\n      Don't panic\n    </a>\n  );\n}\n",
    );
    tmp.write(
        "web/apps/portal-a/src/Screen.steps.tsx",
        "// Test/step files are exempted from token-literal scan (kills M4)\nexport const EXPECTED_HEX = '#112233';\n",
    );
    tmp.write(
        "web/apps/portal-a/src/app.css",
        "a:hover #feed {\n  background: oklch(var(--surface));\n  color: var(--foreground);\n}\n",
    );

    let clean_errs = specctl::invariants::check_invariants(&ws).expect("clean web invariants");
    assert!(
        clean_errs.is_empty(),
        "expected clean web invariants, got: {clean_errs:?}"
    );
}
