use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use specctl::attest::{AttestFilter, VerifyOptions};
use specctl::config::WorkspacePaths;
use specctl::evidence::VerifyEvidenceOptions;
use specctl::{attest, contracts, evidence, extract, invariants, okf, profile, trace};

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

fn has_all(errs: &[String], needles: &[&str]) -> bool {
    errs.iter().any(|e| needles.iter().all(|n| e.contains(n)))
}

#[test]
fn extract_check_validates_typescript_manifests_tsconfig_escapes_and_standalone_check() {
    // 0a. Out-of-repo extraction base resolution must ignore in-repo overrides (`R3-E10`)
    {
        let fake_repo = Path::new("/workspace/sample-repo");
        let resolved_in_repo = specctl::web_common::resolve_out_of_repo_extract_base_with_env(
            fake_repo,
            Some("/workspace/sample-repo/target/inside"),
            Some("/workspace/sample-repo/.xdg"),
            Some("/home/tester"),
        );
        assert_eq!(
            resolved_in_repo,
            PathBuf::from("/home/tester/.cache/specctl-extract")
        );
        let resolved_external = specctl::web_common::resolve_out_of_repo_extract_base_with_env(
            fake_repo,
            Some("/var/cache/custom-specctl-extract"),
            Some("/home/tester/.cache"),
            Some("/home/tester"),
        );
        assert_eq!(
            resolved_external,
            PathBuf::from("/var/cache/custom-specctl-extract")
        );
    }

    // 0b. Missing root kit/typescript/package.json when subpackage exists (kills M12)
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
            has_all(
                &errs,
                &[
                    "kit/typescript/package.json",
                    "missing root package.json for kit/typescript workspace"
                ]
            ),
            "expected missing root package.json error, got: {errs:?}"
        );
    }

    // 1. Exhaustive manifest, packageManager, lockfile schema, workspace, tsconfig (`\"` + `${configDir}`),
    //    symlink ban, `.npmrc`/`.pnpmfile.cjs` ban, entrypoints, UTF-8, purity-scope, and import escape checks
    //    (kills M7..M15, M21, Round-2 H1, M3, L3, W-M26, E-M7, E-M12)
    let tmp = TempWorkspace::new("extract-ts");
    seed_valid_workspace(&tmp);

    #[cfg(unix)]
    {
        let outside_dir = tmp.path().join("outside-target");
        fs::create_dir_all(&outside_dir).expect("create outside dir");
        fs::write(
            outside_dir.join("mod.mjs"),
            "export const x = 'secret_widget';\n",
        )
        .expect("write outside");
        let link_parent = tmp.path().join("kit/typescript/packages/ui/src");
        fs::create_dir_all(&link_parent).expect("create link parent");
        std::os::unix::fs::symlink(&outside_dir, link_parent.join("escaped_link"))
            .expect("create symlink");
        std::os::unix::fs::symlink(&outside_dir, tmp.path().join("kit/typescript/fixtures"))
            .expect("create fixtures symlink");
    }

    tmp.write("kit/typescript/.npmrc", "registry=https://evil.example/\n");
    tmp.write(
        "kit/typescript/.pnpmfile.cjs",
        "module.exports = { hooks: {} };\n",
    );
    tmp.write(
        "kit/typescript/.pnpmfile.mts",
        "export default { hooks: {} };\n",
    );

    // Missing `packageManager` (H1), top-level `pnpmfile` (`R4-E2`), top-level `overrides` (E-M7),
    // `pnpm.overrides`, `pnpm.pnpmfile`, `pnpm.patchedDependencies` (Round-3 M2), `resolutions`, `workspaces`
    tmp.write(
        "kit/typescript/package.json",
        r#"{
  "name": "@kit/ts-root",
  "private": true,
  "pnpmfile": "hooks/top-hook.cjs",
  "workspaces": ["../../../outside-ws/*"],
  "overrides": {
    "top-ov": "file:../../../outside-top-ov"
  },
  "pnpm": {
    "pnpmfile": "hooks/pkg-hook.cjs",
    "patchedDependencies": {
      "pkg-patch@1.0.0": "../../../outside-patches/pkg.patch"
    },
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
        "packages:\n  - \"packages/*\"\n  - \"../../outside-yaml/*\"\npnpmfile: hooks/install.cjs\nglobalPnpmfile: ../../global-hook.cjs\npatchedDependencies:\n  yaml-patch@1.0.0: \"../../outside-patches/yaml.patch\"\noverrides:\n  yaml-ov: \"link:../../outside-yaml-ov\"\n",
    );
    // Missing `version` on non-private package (M13) + missing `scripts.check` (L4)
    tmp.write(
        "kit/typescript/packages/tokens/package.json",
        r#"{
  "name": "@kit/tokens"
}"#,
    );
    // Entrypoint escapes (`main`, `bin`, `exports`, `imports`, L3) + `workspace:@pkg@*` valid vs escaped (E-M12)
    tmp.write(
        "kit/typescript/packages/ui/package.json",
        r##"{
  "name": "@kit/ui",
  "version": "0.1.0",
  "main": "../../../../outside-main.js",
  "bin": {
    "ui-cli": "../../../../outside-bin.js"
  },
  "exports": {
    ".": {
      "import": "../../../../outside-exp.mjs"
    }
  },
  "imports": {
    "#internal": "../../../../outside-imp.mjs"
  },
  "scripts": {
    "check": "node -e \"0\""
  },
  "dependencies": {
    "@kit/tokens": "workspace:*",
    "valid-ws-alias": "workspace:@kit/tokens@*",
    "bad-ws-alias": "workspace:@outside/aliased@*",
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
}"##,
    );
    // Multibyte backslash `\é` inside JSONC string must return a clean JSON error instead of panicking (M2)
    tmp.write(
        "kit/typescript/packages/ui/tsconfig.bad-escape.json",
        "{\"a\":\"\\é\"}\n",
    );
    // Valid JSONC tsconfig exercising escaped quote `\"` before `//` inside string (kills W-M26!),
    // `${configDir}` escape (L3), non-dot `src/../../../../../` + M7/M8/M9 fields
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
    "typeRoots": [
      "../../../../typeroots-outside",
      "${configDir}/../../../../typeroots-cfgdir-outside"
    ],
    "paths": {
      "@leaked/*": ["../../../../paths-outside/*"],
      "@escaped-quote/*": ["prefix-\"//not-a-comment\"/../../../../../paths-quote-outside/*"],
    },
  },
}"#,
    );
    // `${configDir}` inside `extends` without leading dot (`R3-E11`)
    tmp.write(
        "kit/typescript/packages/ui/tsconfig.cfgdir.json",
        r#"{"extends": "${configDir}/../../../../tsconfig.cfgdir-ext.json"}"#,
    );
    // Relative source import, bare `join(__dirname, ...)`, namespace `p.join(...)`, default `nodePath.resolve(...)`,
    // aliased `import { join as j }`, CJS destructured `require('node:path')`, and nested-call `p.join(process.cwd(), ...)`
    // escaping kit/ (M1 + Round-3 L1 + Round-5 M3)
    tmp.write(
        "kit/typescript/packages/ui/src/index.ts",
        "import { x } from '../../../../../outside/x';\nexport const y = x;\n",
    );
    tmp.write(
        "kit/typescript/packages/ui/src/read-escape.ts",
        "import { join } from 'node:path';\nimport { readFileSync } from 'node:fs';\nexport const leaked = readFileSync(join(__dirname, '../../../../../contracts/samples/a.json'));\n",
    );
    tmp.write(
        "kit/typescript/packages/ui/src/ns-path-escape.ts",
        "import * as p from 'node:path';\nexport const ns = p.join(__dirname, '../../../../../contracts/samples/ns.json');\n",
    );
    tmp.write(
        "kit/typescript/packages/ui/src/default-path-escape.ts",
        "import nodePath from 'node:path';\nexport const def = nodePath.resolve(__dirname, '../../../../../contracts/samples/def.json');\n",
    );
    tmp.write(
        "kit/typescript/packages/ui/src/aliased-join-escape.ts",
        "import { join as j } from 'node:path';\nexport const al = j(__dirname, '../../../../../contracts/samples/aliased.json');\n",
    );
    tmp.write(
        "kit/typescript/packages/ui/src/cjs-destruct-escape.ts",
        "const { resolve: r } = require('node:path');\nexport const cj = r(__dirname, '../../../../../contracts/samples/cjs.json');\n",
    );
    tmp.write(
        "kit/typescript/packages/ui/src/cjs-obj-and-plain-escape.ts",
        "const cjsPath = require('node:path');\nconst { join } = require('path');\nexport const a = cjsPath.resolve(__dirname, '../../../../../contracts/samples/cjs-obj.json');\nexport const b = join(__dirname, '../../../../../contracts/samples/cjs-plain.json');\n",
    );
    tmp.write(
        "kit/typescript/packages/ui/src/nested-paren-escape.ts",
        "import * as p from 'node:path';\nexport const np = p.join(process.cwd(), '../../../../../contracts/samples/nested.json');\n",
    );
    // Direct `readFileSync('../../../...')` without `join(...)` (`R4-W4`)
    tmp.write(
        "kit/typescript/packages/ui/src/direct-fs-read.ts",
        "import { readFileSync } from 'node:fs';\nexport const direct = readFileSync('../../../../../contracts/samples/direct.json', 'utf8');\n",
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

    #[cfg(unix)]
    {
        assert!(
            has_all(
                &errs,
                &[
                    "kit/typescript/fixtures",
                    "symlinks inside kit/ are forbidden"
                ]
            ),
            "got: {errs:?}"
        );
        assert!(
            has_all(
                &errs,
                &[
                    "kit/typescript/packages/ui/src/escaped_link",
                    "symlinks inside kit/ are forbidden"
                ]
            ),
            "got: {errs:?}"
        );
        assert!(
            has_all(
                &errs,
                &[
                    "packages/ui/package.json",
                    "dependency 'symlink-escape'",
                    "escapes kit/"
                ]
            ),
            "got: {errs:?}"
        );
    }
    assert!(
        has_all(
            &errs,
            &[
                "kit/typescript/.npmrc",
                "`.npmrc` registry/hook configuration files are forbidden"
            ]
        ),
        "got: {errs:?}"
    );
    assert!(
        has_all(
            &errs,
            &[
                "kit/typescript/.pnpmfile.cjs",
                "`.pnpmfile.cjs` registry/hook configuration files are forbidden"
            ]
        ),
        "got: {errs:?}"
    );
    assert!(
        has_all(
            &errs,
            &[
                "kit/typescript/.pnpmfile.mts",
                "`.pnpmfile.mts` registry/hook configuration files are forbidden"
            ]
        ),
        "got: {errs:?}"
    );
    assert!(
        has_all(
            &errs,
            &[
                "kit/typescript/package.json",
                "`pnpmfile` hook configuration is forbidden inside kit/"
            ]
        ),
        "got: {errs:?}"
    );
    assert!(
        has_all(
            &errs,
            &[
                "kit/typescript/package.json",
                "`pnpm.pnpmfile` hook configuration is forbidden"
            ]
        ),
        "got: {errs:?}"
    );
    assert!(
        has_all(
            &errs,
            &[
                "kit/typescript/package.json",
                "`pnpm.patchedDependencies.pkg-patch@1.0.0` patch path '../../../outside-patches/pkg.patch' escapes kit/"
            ]
        ),
        "got: {errs:?}"
    );
    assert!(
        has_all(
            &errs,
            &[
                "pnpm-workspace.yaml",
                "`pnpmfile` hook configuration is forbidden in pnpm-workspace.yaml"
            ]
        ),
        "got: {errs:?}"
    );
    assert!(
        has_all(
            &errs,
            &[
                "pnpm-workspace.yaml",
                "`globalPnpmfile` hook configuration is forbidden in pnpm-workspace.yaml"
            ]
        ),
        "got: {errs:?}"
    );
    assert!(
        has_all(
            &errs,
            &[
                "pnpm-workspace.yaml",
                "`patchedDependencies.yaml-patch@1.0.0` patch path '../../outside-patches/yaml.patch' escapes kit/"
            ]
        ),
        "got: {errs:?}"
    );
    assert!(
        has_all(
            &errs,
            &[
                "kit/typescript/package.json",
                "must pin an exact `packageManager`"
            ]
        ),
        "got: {errs:?}"
    );
    assert!(
        has_all(
            &errs,
            &[
                "kit/typescript/package.json",
                "`workspaces` entry '../../../outside-ws/*' escapes kit/"
            ]
        ),
        "got: {errs:?}"
    );
    assert!(
        has_all(
            &errs,
            &[
                "kit/typescript/package.json",
                "overrides.top-ov",
                "escapes kit/"
            ]
        ),
        "got: {errs:?}"
    );
    assert!(
        has_all(
            &errs,
            &[
                "kit/typescript/package.json",
                "pnpm.overrides.escaped-ov",
                "escapes kit/"
            ]
        ),
        "got: {errs:?}"
    );
    assert!(
        has_all(
            &errs,
            &[
                "kit/typescript/package.json",
                "resolutions.escaped-res",
                "escapes kit/"
            ]
        ),
        "got: {errs:?}"
    );
    assert!(
        has_all(
            &errs,
            &[
                "pnpm-workspace.yaml",
                "pnpm-workspace `packages` entry '../../outside-yaml/*' escapes kit/"
            ]
        ),
        "got: {errs:?}"
    );
    assert!(
        has_all(
            &errs,
            &["pnpm-workspace.yaml", "overrides.yaml-ov", "escapes kit/"]
        ),
        "got: {errs:?}"
    );
    assert!(
        has_all(
            &errs,
            &[
                "packages/tokens/package.json",
                "non-private package.json must declare a non-empty string `version`"
            ]
        ),
        "got: {errs:?}"
    );
    assert!(
        has_all(
            &errs,
            &[
                "kit/typescript/package.json",
                "package.json must define a non-empty `scripts.check`"
            ]
        ),
        "got: {errs:?}"
    );
    assert!(
        has_all(
            &errs,
            &[
                "packages/tokens/package.json",
                "package.json must define a non-empty `scripts.check`"
            ]
        ),
        "got: {errs:?}"
    );
    assert!(
        has_all(
            &errs,
            &[
                "packages/ui/package.json",
                "`main` path",
                "outside-main.js",
                "escapes kit/"
            ]
        ),
        "got: {errs:?}"
    );
    assert!(
        has_all(
            &errs,
            &[
                "packages/ui/package.json",
                "`bin` path",
                "outside-bin.js",
                "escapes kit/"
            ]
        ),
        "got: {errs:?}"
    );
    assert!(
        has_all(
            &errs,
            &[
                "packages/ui/package.json",
                "`exports` path",
                "outside-exp.mjs",
                "escapes kit/"
            ]
        ),
        "got: {errs:?}"
    );
    assert!(
        has_all(
            &errs,
            &[
                "packages/ui/package.json",
                "`imports` path",
                "outside-imp.mjs",
                "escapes kit/"
            ]
        ),
        "got: {errs:?}"
    );
    assert!(
        !errs.iter().any(|e| e.contains("valid-ws-alias")),
        "valid internal workspace alias should pass, got: {errs:?}"
    );
    assert!(
        has_all(
            &errs,
            &[
                "packages/ui/package.json",
                "workspace dependency 'bad-ws-alias' ('workspace:@outside/aliased@*') is not defined inside kit/"
            ]
        ),
        "got: {errs:?}"
    );
    assert!(
        has_all(
            &errs,
            &[
                "packages/ui/package.json",
                "workspace dependency '@outside/pkg'",
                "not defined inside kit/"
            ]
        ),
        "got: {errs:?}"
    );
    for (dep_key, needle) in [
        ("ws-path-escape", "workspace dependency 'ws-path-escape'"),
        ("file-escape", "dependency 'file-escape'"),
        ("link-escape", "dependency 'link-escape'"),
        ("portal-escape", "dependency 'portal-escape'"),
        ("git-file-escape", "dependency 'git-file-escape'"),
        ("bare-rel-escape", "dependency 'bare-rel-escape'"),
    ] {
        assert!(
            has_all(&errs, &["packages/ui/package.json", needle, "escapes kit/"]),
            "missing error for {dep_key}, got: {errs:?}"
        );
    }
    assert!(
        has_all(
            &errs,
            &[
                "kit/typescript/pnpm-lock.yaml",
                "missing lockfile while package.json declares external npm dependencies"
            ]
        ),
        "got: {errs:?}"
    );
    assert!(
        has_all(
            &errs,
            &[
                "packages/ui/tsconfig.bad-escape.json",
                "invalid JSON/JSONC in tsconfig"
            ]
        ),
        "got: {errs:?}"
    );
    assert!(
        !errs
            .iter()
            .any(|e| e.contains("packages/ui/tsconfig.json: invalid JSON/JSONC")),
        "valid JSONC with escaped `\\\"` before `//` must parse cleanly (W-M26), got: {errs:?}"
    );
    for (field, target_sub) in [
        ("tsconfig `extends`", "tsconfig.base.json"),
        ("tsconfig `references`", "ref-outside"),
        ("tsconfig `include`", "inc-outside"),
        ("tsconfig `files`", "file-outside"),
        ("tsconfig `compilerOptions.baseUrl`", "base-outside"),
        ("tsconfig `compilerOptions.rootDir`", "rootdir-outside"),
        ("tsconfig `compilerOptions.outDir`", "outdir-outside"),
        ("tsconfig `compilerOptions.rootDirs`", "rootdirs-outside"),
        ("tsconfig `compilerOptions.typeRoots`", "typeroots-outside"),
        (
            "tsconfig `compilerOptions.typeRoots`",
            "typeroots-cfgdir-outside",
        ),
        ("tsconfig `compilerOptions.paths`", "paths-outside"),
        ("tsconfig `compilerOptions.paths`", "paths-quote-outside"),
    ] {
        assert!(
            has_all(
                &errs,
                &[
                    "packages/ui/tsconfig.json",
                    field,
                    target_sub,
                    "escapes kit/"
                ]
            ),
            "missing {field} -> {target_sub}, got: {errs:?}"
        );
    }
    assert!(
        has_all(
            &errs,
            &[
                "packages/ui/tsconfig.cfgdir.json",
                "tsconfig `extends`",
                "${configDir}/../../../../tsconfig.cfgdir-ext.json",
                "escapes kit/"
            ]
        ),
        "got: {errs:?}"
    );
    assert!(
        has_all(
            &errs,
            &["packages/ui/src/index.ts:1: module import '../../../../../outside/x' escapes kit/"]
        ),
        "got: {errs:?}"
    );
    assert!(
        has_all(
            &errs,
            &[
                "packages/ui/src/read-escape.ts:3:",
                "../../../../../contracts/samples/a.json",
                "escapes kit/"
            ]
        ),
        "got: {errs:?}"
    );
    for (file_needle, sample_needle) in [
        (
            "packages/ui/src/ns-path-escape.ts:2:",
            "../../../../../contracts/samples/ns.json",
        ),
        (
            "packages/ui/src/default-path-escape.ts:2:",
            "../../../../../contracts/samples/def.json",
        ),
        (
            "packages/ui/src/aliased-join-escape.ts:2:",
            "../../../../../contracts/samples/aliased.json",
        ),
        (
            "packages/ui/src/cjs-destruct-escape.ts:2:",
            "../../../../../contracts/samples/cjs.json",
        ),
        (
            "packages/ui/src/cjs-obj-and-plain-escape.ts:3:",
            "../../../../../contracts/samples/cjs-obj.json",
        ),
        (
            "packages/ui/src/cjs-obj-and-plain-escape.ts:4:",
            "../../../../../contracts/samples/cjs-plain.json",
        ),
        (
            "packages/ui/src/nested-paren-escape.ts:2:",
            "../../../../../contracts/samples/nested.json",
        ),
    ] {
        assert!(
            has_all(&errs, &[file_needle, sample_needle, "escapes kit/"]),
            "missing Round-5 M3 error for {file_needle}, got: {errs:?}"
        );
    }
    assert!(
        has_all(
            &errs,
            &[
                "packages/ui/src/direct-fs-read.ts:2:",
                "../../../../../contracts/samples/direct.json",
                "escapes kit/"
            ]
        ),
        "got: {errs:?}"
    );
    assert!(
        !errs.iter().any(|e| e.contains("node_modules")),
        "got: {errs:?}"
    );
    for leaked in [
        "packages/ui/src/dist/leaked.ts:1: forbidden project term",
        "packages/ui/src/coverage/leaked.ts:1: forbidden project term",
        "rust/aux/build/leaked.rs:1: forbidden project term",
    ] {
        assert!(has_all(&errs, &[leaked]), "missing {leaked}, got: {errs:?}");
    }

    // 1b. Pre-validate corrupt and incompatible `pnpm-lock.yaml` deterministically inside specctl (H1)
    tmp.write(
        "kit/typescript/pnpm-lock.yaml",
        "lockfileVersion: [unclosed\n",
    );
    let corrupt_lock_errs = extract::check_extraction(&ws).expect("corrupt lock check");
    assert!(
        has_all(
            &corrupt_lock_errs,
            &[
                "kit/typescript/pnpm-lock.yaml",
                "invalid YAML in pnpm-lock.yaml"
            ]
        ),
        "got: {corrupt_lock_errs:?}"
    );

    tmp.write(
        "kit/typescript/pnpm-lock.yaml",
        "lockfileVersion: '6.0'\nimporters:\n  .:\n    {}\n",
    );
    let schema_lock_errs = extract::check_extraction(&ws).expect("schema lock check");
    assert!(
        has_all(
            &schema_lock_errs,
            &[
                "kit/typescript/pnpm-lock.yaml",
                "missing or unsupported `lockfileVersion`"
            ]
        ),
        "got: {schema_lock_errs:?}"
    );
    assert!(
        has_all(
            &schema_lock_errs,
            &[
                "kit/typescript/pnpm-lock.yaml",
                "missing subpackage importer `packages/tokens`"
            ]
        ),
        "got: {schema_lock_errs:?}"
    );

    tmp.write(
        "kit/typescript/pnpm-lock.yaml",
        "lockfileVersion: '9.0'\nimporters:\n  packages/tokens:\n    {}\n",
    );
    let no_root_imp_errs = extract::check_extraction(&ws).expect("missing root importer check");
    assert!(
        has_all(
            &no_root_imp_errs,
            &[
                "kit/typescript/pnpm-lock.yaml",
                "missing root importer `.` in `importers`"
            ]
        ),
        "got: {no_root_imp_errs:?}"
    );
    //    deterministic `ERR_PNPM_OUTDATED_LOCKFILE` failure on `pnpm install --frozen-lockfile` (H1 + M11),
    //    subpackage check failure (L4), and clean pass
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
  "packageManager": "pnpm@10.34.10",
  "scripts": {
    "check": "node -e \"require('ghost-from-repo-root')\""
  }
}"#,
    );
    let exec_ws = WorkspacePaths::load(clean_tmp.path()).expect("load exec ws");
    let ghost_errs = extract::check_extraction(&exec_ws).expect("ghost check");
    assert!(
        has_all(
            &ghost_errs,
            &["standalone extraction `pnpm run check` failed in kit/typescript"]
        ),
        "expected out-of-repo extraction to fail resolving repo-root ghost package, got: {ghost_errs:?}"
    );

    // Valid v9.0 lockfile that is out-of-date with package.json triggers `ERR_PNPM_OUTDATED_LOCKFILE`
    // offline across pnpm 10.x and 12.x alike (H1 + kills M11)
    clean_tmp.write(
        "kit/typescript/package.json",
        r#"{
  "name": "@kit/ts-root",
  "private": true,
  "packageManager": "pnpm@10.34.10",
  "dependencies": {
    "unlisted-offline-pkg": "1.0.0"
  },
  "scripts": {
    "check": "node -e \"0\""
  }
}"#,
    );
    clean_tmp.write(
        "kit/typescript/pnpm-lock.yaml",
        "lockfileVersion: '9.0'\nimporters:\n  .:\n    {}\n",
    );
    let outdated_lock_errs = extract::check_extraction(&exec_ws).expect("outdated lockfile check");
    assert!(
        has_all(
            &outdated_lock_errs,
            &["standalone extraction `pnpm install --frozen-lockfile` failed in kit/typescript"]
        ),
        "expected pnpm install --frozen-lockfile to fail on outdated lockfile, got: {outdated_lock_errs:?}"
    );

    // Valid offline lockfile covering root + subpackage, with failing subpackage check (L4)
    clean_tmp.write(
        "kit/typescript/package.json",
        r#"{
  "name": "@kit/ts-root",
  "private": true,
  "packageManager": "pnpm@10.34.10",
  "scripts": {
    "check": "node -e \"0\""
  }
}"#,
    );
    clean_tmp.write(
        "kit/typescript/pnpm-workspace.yaml",
        "packages:\n  - \"packages/*\"\n",
    );
    clean_tmp.write(
        "kit/typescript/pnpm-lock.yaml",
        "lockfileVersion: '9.0'\nimporters:\n  .:\n    {}\n  packages/tokens:\n    {}\n",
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
        has_all(
            &sub_fail_errs,
            &[
                "standalone extraction `pnpm run check` failed in subpackage kit/typescript/packages/tokens"
            ]
        ),
        "expected subpackage check failure to fail extract-check, got: {sub_fail_errs:?}"
    );

    // Fix subpackage check -> clean pass (including `pnpm install --frozen-lockfile --prefer-offline`)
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
    // `segments.join('/')` WITH `import { join } from 'node:path'` (`R5-W3`), `Promise.resolve('/')` (`Round-4 M2`),
    // and a local `function resolve(p: string)` WITHOUT `node:path` import (`R5-W2`) must NOT trigger `escapes kit/`!
    clean_tmp.write(
        "kit/typescript/packages/tokens/src/breadcrumbs.ts",
        "import { join } from 'node:path';\nexport const joinCrumb = (segments: string[]) => segments.join('/');\nexport const internalPath = () => join('.', 'sub');\nexport const rootHref = () => Promise.resolve('/');\n",
    );
    clean_tmp.write(
        "kit/typescript/packages/tokens/src/local-resolve.ts",
        "function resolve(p: string) { return p; }\nexport const custom = resolve('../../../../../not-node-path');\n",
    );
    clean_tmp.write(
        "kit/typescript/packages/tokens/tokens.test.mjs",
        "import test from 'node:test';\nimport assert from 'node:assert/strict';\ntest('ok', () => assert.equal(['a', 'b'].join('/'), 'a/b'));\n",
    );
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
        has_all(
            &missing_report.errors,
            &["configured web_root 'web' does not exist"]
        ),
        "got: {:?}",
        missing_report.errors
    );

    fs::create_dir_all(tmp.path().join("web")).expect("mkdir empty web");
    let no_apps_report = trace::check_traceability(&ws).expect("trace no apps");
    assert!(
        has_all(
            &no_apps_report.errors,
            &["must define an 'apps/' directory"]
        ),
        "got: {:?}",
        no_apps_report.errors
    );

    fs::create_dir_all(tmp.path().join("web/apps/no-src-portal")).expect("mkdir no-src portal");
    tmp.write(
        "web/apps/empty-portal/src/main.tsx",
        "export const app = 1;\n",
    );

    // 2. Adversarial H1 + Round-2 H2 + T-M4 + T-M12 + L1 + L2 + M16 + M17 + M18 negative probes:
    //    - root `src/all.feature` outside `src/features/<slice>/`
    //    - misplaced `# Design:` after `Feature:`, `@wip`/`@manual`/`@disabled` tags, and 0-step `Scenario:`
    //    - wrong step filename (`zzz.test.ts`), nested step file (`sub/misplaced.steps.tsx`)
    //    - comment-only spoof `// loadFeature('./spoof.feature') @kit/testing` + `export const steps = true;` (H2)
    //    - canonical non-test `src/mocks/handlers.ts` importing `msw` and returning `HttpResponse.json(body)` / `Response.json({})` (H2)
    //    - `vi.mock('../../api/client', ...)` and `vi.spyOn(globalThis, 'fetch')` bypassing MSW (H2)
    //    - skipped test modifiers `it.skipIf`, `test.concurrent.skip`, `xit` (T-M4, L2)
    //    - child subdirectory `features/spoof/nested/ChildImpl.tsx` NOT satisfying `spoof.feature` (kills T-M12!)
    //    - remote module `src/shared/RemoteImpl.ts` outside feature slice (M18)
    //    - ungoverned `features/unfeatured/BScreen.tsx`, `routes/secret.tsx`, `views/OrphanView.tsx`,
    //      `widgets/RogueWidget.tsx`, and non-delegating `src/App.tsx` (L2)
    tmp.write(
        "web/apps/intake-portal/src/all.feature",
        "# Design: UC-001\nFeature: Root feature not allowed\n  Scenario: S\n    Given x\n",
    );
    tmp.write(
        "web/apps/intake-portal/src/App.tsx",
        "import { SpoofScreen } from './features/spoof/SpoofScreen';\nfunction SmuggledExtraScreen() { return <div>extra</div>; }\nexport function App() { return <><SpoofScreen /><SmuggledExtraScreen /></>; }\n",
    );
    // Single component rendering inline `<form>` markup in `main.tsx` (`R4-T25`)
    tmp.write(
        "web/apps/intake-portal/src/main.tsx",
        "import { SpoofScreen } from './features/spoof/SpoofScreen';\ncreateRoot(document.body).render(<form><SpoofScreen /></form>);\n",
    );
    // Side-effect `import './features/...'` in `index.tsx` rendering an inline PascalCase component with kit widgets (`Round-4 L2` FN)
    tmp.write(
        "web/apps/intake-portal/src/index.tsx",
        "import './features/spoof/SpoofScreen';\nfunction InlineKitScreen() { return <Card><Input /></Card>; }\ncreateRoot(document.body).render(<InlineKitScreen />);\n",
    );
    tmp.write(
        "web/apps/intake-portal/src/router.tsx",
        "export function RouterInline() { return <section><h1>Inline router screen</h1></section>; }\n",
    );
    tmp.write(
        "web/apps/intake-portal/src/features/misplaced/misplaced.feature",
        "Feature: Misplaced header\n  # Design: UC-001\n  @wip @manual @disabled\n  Scenario: Empty scenario without steps\n",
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

    // Canonical non-test MSW handlers file (`src/mocks/handlers.ts`) with variable body & `msw` import (H2)
    tmp.write(
        "web/apps/intake-portal/src/mocks/handlers.ts",
        "import { http, HttpResponse } from 'msw';\nconst body = { drifted: true };\nexport const handlers = [\n  http.get('/api/x', () => HttpResponse.json(body)),\n  http.post('/api/y', () => Response.json({})),\n];\n",
    );

    // Separate test exercising `vi.spyOn(globalThis, 'fetch')` + `test.concurrent.skip` / `xit` (H2, T-M4, L2)
    tmp.write(
        "web/apps/intake-portal/src/shared/fetch-spy.test.ts",
        "vi.spyOn(globalThis, 'fetch');\ntest.concurrent.skip('skipped concurrent', () => {});\nxit('disabled xit', () => {});\n",
    );
    // Dedicated single-purpose probes for Round-3 H1, R3-T16, R3-T17, and L2:
    tmp.write(
        "web/apps/intake-portal/src/shared/client-spy.test.ts",
        "const api = { listItems: async () => [] };\nvi.spyOn(api, 'listItems').mockResolvedValue([]);\n",
    );
    tmp.write(
        "web/apps/intake-portal/src/shared/stub-global.test.ts",
        "vi.stubGlobal('fetch', async () => ({}));\n",
    );
    tmp.write(
        "web/apps/intake-portal/src/shared/assign-fetch.ts",
        "globalThis.fetch = (async () => ({})) as unknown as typeof fetch;\n",
    );
    tmp.write(
        "web/apps/intake-portal/src/shared/bracket-fetch.ts",
        "globalThis['fetch'] = (async () => ({})) as unknown as typeof fetch;\n",
    );
    tmp.write(
        "web/apps/intake-portal/src/shared/define-prop-fetch.ts",
        "Object.defineProperty(globalThis, 'fetch', { value: async () => ({}) });\n",
    );
    tmp.write(
        "web/apps/intake-portal/src/setupTests.ts",
        "Object.assign(globalThis, { fetch: async () => ({}) });\n",
    );
    // Round-4 M3 + R4-T6 dedicated anti-drift probes:
    tmp.write(
        "web/apps/intake-portal/src/shared/cast-fetch.test.ts",
        "(globalThis as unknown as { fetch: unknown }).fetch = vi.fn();\n",
    );
    tmp.write(
        "web/apps/intake-portal/src/shared/alias-fetch.ts",
        "const g: Record<string, unknown> = globalThis as never;\ng.fetch = async () => ({});\n",
    );
    tmp.write(
        "web/apps/intake-portal/src/shared/seed-cache.test.ts",
        "const queryClient = { setQueryData: (_k: unknown, _v: unknown) => {} };\nqueryClient.setQueryData(['items'], [{ id: 1, name: 'invented' }]);\n",
    );
    tmp.write(
        "web/apps/intake-portal/src/shared/di-fake.test.ts",
        "export const fakeApi = { list: vi.fn().mockResolvedValue([{ id: 1 }]) };\n",
    );
    tmp.write(
        "web/apps/intake-portal/src/shared/dynamic-spy.test.ts",
        "const methodName = 'warn';\nvi.spyOn(console, methodName as never);\n",
    );
    // Round-5 M1, M4 (R5-T7, R5-T8, R5-T13, R5-W5), and L2 dedicated negative probes:
    tmp.write(
        "web/apps/intake-portal/src/shared/mock-impl.test.ts",
        "const fn = vi.fn();\nfn.mockImplementation(() => ({ id: 1 }));\n",
    );
    tmp.write(
        "web/apps/intake-portal/src/shared/fn-arrow-lit.test.ts",
        "export const f = vi.fn(async () => ({ id: 1 }));\n",
    );
    tmp.write(
        "web/apps/intake-portal/src/shared/fn-sync-lit.test.ts",
        "export const f = vi.fn(() => ({ id: 1 }));\n",
    );
    tmp.write(
        "web/apps/intake-portal/src/shared/mock-ret-var.test.ts",
        "const items = [{ id: 1 }];\nconst f = vi.fn();\nf.mockReturnValue(items);\n",
    );
    tmp.write(
        "web/apps/intake-portal/src/shared/bare-fetch-assign.test.ts",
        "fetch = (async () => ({})) as unknown as typeof fetch;\n",
    );
    tmp.write(
        "web/apps/intake-portal/src/shared/fn-var-payload.test.ts",
        "const items = [{ id: 1 }];\nexport const f = vi.fn().mockResolvedValue(items);\n",
    );
    tmp.write(
        "web/apps/intake-portal/src/shared/fn-async-var.test.ts",
        "const items = [{ id: 1 }];\nexport const f = vi.fn(async () => items);\n",
    );
    tmp.write(
        "web/apps/intake-portal/src/shared/plain-di-fake.test.ts",
        "export const fake = { list: async () => [{ id: 1, status: 'invented' }] };\n",
    );
    tmp.write(
        "web/apps/intake-portal/src/test-support/seed.ts",
        "export const seed = (qc: { setQueryData: (k: unknown, v: unknown) => void }) => qc.setQueryData(['cart'], []);\n",
    );
    tmp.write(
        "web/apps/intake-portal/src/shared/nullish-fetch.ts",
        "fetch ??= (async () => ({})) as unknown as typeof fetch;\n",
    );
    tmp.write(
        "web/apps/intake-portal/src/shared/dyn-key-fetch.ts",
        "const k = 'fetch';\n(globalThis as Record<string, unknown>)[k] = async () => ({});\n",
    );
    tmp.write(
        "web/apps/intake-portal/src/shared/dyn-stub-global.test.ts",
        "const n = 'fetch';\nvi.stubGlobal(n, async () => ({}));\n",
    );
    // `R5-T13`: imports `loadFeature` from `@kit/testing` but passes `.feature` literal to `readFile` instead of `loadFeature`
    tmp.write(
        "web/apps/intake-portal/src/features/wrong-callee/wrong-callee.feature",
        "# Design: UC-001\nFeature: Wrong callee\n  @no-http\n  Scenario: Unjustified no-http tag\n    Given step one\n",
    );
    tmp.write(
        "web/apps/intake-portal/src/features/wrong-callee/WrongCallee.tsx",
        "// @implements UC-001\nexport function WrongCallee() { return null; }\n",
    );
    tmp.write(
        "web/apps/intake-portal/src/features/wrong-callee/wrong-callee.steps.tsx",
        "import { loadFeature } from '@kit/testing';\nconst readFile = (_p: string) => {};\nreadFile('./wrong-callee.feature');\nvoid loadFeature;\n",
    );
    // `R5-W5`: inline `{ type loadFeature }` must NOT count as a runtime value binding
    tmp.write(
        "web/apps/intake-portal/src/features/type-binding/type-binding.feature",
        "# Design: UC-001\nFeature: Type-only binding\n  Scenario: S\n    Given step one\n",
    );
    tmp.write(
        "web/apps/intake-portal/src/features/type-binding/TypeBinding.tsx",
        "// @implements UC-001\nexport function TypeBinding() { return null; }\n",
    );
    tmp.write(
        "web/apps/intake-portal/src/features/type-binding/type-binding.steps.tsx",
        "import { type loadFeature } from '@kit/testing';\nexport type Loader = typeof loadFeature;\n",
    );
    // `Round-5 L2`: `@kit/testing/../../stub` subpath traversal must be rejected as non-testing stub
    tmp.write(
        "web/apps/intake-portal/src/features/trav-loader/trav-loader.feature",
        "# Design: UC-001\nFeature: Traversal loader\n  Scenario: S\n    Given step one\n",
    );
    tmp.write(
        "web/apps/intake-portal/src/features/trav-loader/TravLoader.tsx",
        "// @implements UC-001\nexport function TravLoader() { return null; }\n",
    );
    tmp.write(
        "web/apps/intake-portal/src/features/trav-loader/trav-loader.steps.tsx",
        "import { loadFeature } from '@kit/testing/../../stub';\nloadFeature('./trav-loader.feature');\n",
    );
    // Slice importing `loadFeature` from a local stub alongside side-effect `import '@kit/testing'` (`Round-4 M3.5`)
    tmp.write(
        "web/apps/intake-portal/src/features/local-loader/local-loader.feature",
        "# Design: UC-001\nFeature: Local loader spoof\n  Scenario: S\n    Given step one\n",
    );
    tmp.write(
        "web/apps/intake-portal/src/features/local-loader/LocalLoader.tsx",
        "// @implements UC-001\nexport function LocalLoader() { return null; }\n",
    );
    tmp.write(
        "web/apps/intake-portal/src/features/local-loader/local-loader.steps.tsx",
        "import '@kit/testing';\nimport { loadFeature } from './stub';\nloadFeature('./local-loader.feature');\n",
    );
    // Non-test, non-`mocks/` file constructing `Response.json(...)` (`src/test-support/handlers.ts`, Round-3 H1)
    tmp.write(
        "web/apps/intake-portal/src/test-support/handlers.ts",
        "export const makeFake = () => Response.json({ drifted: 1 });\n",
    );
    tmp.write(
        "web/apps/intake-portal/src/shared/runif-false.test.ts",
        "test.runIf(false)('never runs', () => {});\n",
    );
    tmp.write(
        "web/apps/intake-portal/src/shared/ctx-skip.test.ts",
        "test('sneaky', (ctx) => { ctx.skip(); });\n",
    );
    tmp.write(
        "web/apps/intake-portal/src/shared/alias-skip.test.ts",
        "const later = it.skip;\nvoid later;\n",
    );
    tmp.write(
        "web/apps/intake-portal/src/shared/sneaky-create-el.ts",
        "import React from 'react';\nexport const v = () => React.createElement('div', null, 'ungoverned');\n",
    );
    // Slice testing `import type` from `@kit/testing`, local `loadFeature` stub, string-literal spoof, and suffix-matching wrong feature (`./other-bad-step.feature`) (Round-3 L2)
    tmp.write(
        "web/apps/intake-portal/src/features/bad-step/bad-step.feature",
        "# Design: UC-001\nFeature: Bad step checks\n  Scenario: S\n    Given step one\n",
    );
    tmp.write(
        "web/apps/intake-portal/src/features/bad-step/BadStep.tsx",
        "// @implements UC-001\nexport function BadStep() { return null; }\n",
    );
    tmp.write(
        "web/apps/intake-portal/src/features/bad-step/bad-step.steps.tsx",
        "import type { SampleHelper } from '@kit/testing';\nconst loadFeature = (_p: string) => {};\nconst strSpoof = \"loadFeature('./bad-step.feature')\";\nloadFeature('./other-bad-step.feature');\nexport type { SampleHelper };\nvoid strSpoof;\n",
    );

    // Slice testing comment-only spoof `// loadFeature('./spoof.feature') @kit/testing` + `vi.mock` + `it.skipIf`
    // + child subdirectory `nested/ChildImpl.tsx` (H2, T-M4, T-M12, M16, M17)
    tmp.write(
        "web/apps/intake-portal/src/features/spoof/spoof.feature",
        "# Design: UC-001, BR-ALP-001\nFeature: Spoof check\n  Scenario: Has step\n    Given form is open\n",
    );
    tmp.write(
        "web/apps/intake-portal/src/features/spoof/SpoofScreen.tsx",
        "// @implements UC-001\nexport function SpoofScreen() { return null; }\n",
    );
    tmp.write(
        "web/apps/intake-portal/src/features/spoof/nested/ChildImpl.tsx",
        "// @implements BR-ALP-001\nexport function ChildImpl() { return null; }\n",
    );
    tmp.write(
        "web/apps/intake-portal/src/features/spoof/spoof.steps.tsx",
        "// @implements UC-001, BR-ALP-001\n// loadFeature('./spoof.feature'); import { x } from '@kit/testing';\nexport const steps = true;\nvi.mock('../../api/client', () => ({ get: () => ({}) }));\nconst raw = new HttpResponse(JSON.stringify({ fake: 1 }));\nit.skipIf(true)('skipped conditional', () => {});\nvoid raw;\n",
    );
    // Remote module in another folder declaring BR-ALP-001 must NOT satisfy `spoof` AND fails reverse check (M18)
    tmp.write(
        "web/apps/intake-portal/src/shared/RemoteImpl.ts",
        "// @implements BR-ALP-001\nexport const remote = 1;\n",
    );
    // Ungoverned slice, route, view, and free-floating TSX component (L2)
    tmp.write(
        "web/apps/intake-portal/src/features/unfeatured/BScreen.tsx",
        "export function BScreen() { return null; }\n",
    );
    tmp.write(
        "web/apps/intake-portal/src/routes/secret.tsx",
        "export function SecretRoute() { return null; }\n",
    );
    tmp.write(
        "web/apps/intake-portal/src/views/OrphanView.tsx",
        "export function OrphanView() { return null; }\n",
    );
    tmp.write(
        "web/apps/intake-portal/src/widgets/RogueWidget.tsx",
        "export function RogueWidget() { return <div />; }\n",
    );

    let broken = trace::check_traceability(&ws).expect("trace broken web");

    for needles in [
        &["web portal 'web/apps/no-src-portal' is missing a 'src/' directory"][..],
        &["web portal 'web/apps/empty-portal' defines no Gherkin .feature"],
        &[
            "all.feature",
            "must reside inside 'web/apps/<portal>/src/features/<slice>/'",
        ],
        &[
            "web/apps/intake-portal/src/App.tsx",
            "must delegate UI slices to 'src/features/<slice>/'",
        ],
        &[
            "web/apps/intake-portal/src/main.tsx",
            "must delegate UI slices to 'src/features/<slice>/'",
        ],
        &[
            "web/apps/intake-portal/src/index.tsx",
            "must delegate UI slices to 'src/features/<slice>/'",
        ],
        &[
            "web/apps/intake-portal/src/router.tsx",
            "must delegate UI slices to 'src/features/<slice>/'",
        ],
        &[
            "misplaced.feature",
            "# Design: header must appear in leading comments before Feature:",
        ],
        &["misplaced.feature", "forbidden tag '@wip'"],
        &["misplaced.feature", "forbidden tag '@manual'"],
        &["misplaced.feature", "forbidden tag '@disabled'"],
        &[
            "misplaced.feature",
            "scenario 'Empty scenario without steps' defines no Gherkin steps",
        ],
        &["Misplaced.tsx", "unknown spec ID 'UC-999'"],
        &[
            "src/mocks/handlers.ts:1:",
            "direct 'msw' import is forbidden under web_root",
        ],
        &[
            "src/mocks/handlers.ts:",
            "raw `HttpResponse` / `Response` mock payload constructors are forbidden",
        ],
        &[
            "src/test-support/handlers.ts:",
            "raw `HttpResponse` / `Response` mock payload constructors are forbidden",
        ],
        &[
            "fetch-spy.test.ts:",
            "module mocking, non-UI `spyOn`, query-cache seeding, data-returning test fakes, and `fetch`/`XMLHttpRequest` overrides",
        ],
        &[
            "client-spy.test.ts:",
            "module mocking, non-UI `spyOn`, query-cache seeding, data-returning test fakes, and `fetch`/`XMLHttpRequest` overrides",
        ],
        &[
            "stub-global.test.ts:",
            "module mocking, non-UI `spyOn`, query-cache seeding, data-returning test fakes, and `fetch`/`XMLHttpRequest` overrides",
        ],
        &[
            "assign-fetch.ts:",
            "module mocking, non-UI `spyOn`, query-cache seeding, data-returning test fakes, and `fetch`/`XMLHttpRequest` overrides",
        ],
        &[
            "bracket-fetch.ts:",
            "module mocking, non-UI `spyOn`, query-cache seeding, data-returning test fakes, and `fetch`/`XMLHttpRequest` overrides",
        ],
        &[
            "define-prop-fetch.ts:",
            "module mocking, non-UI `spyOn`, query-cache seeding, data-returning test fakes, and `fetch`/`XMLHttpRequest` overrides",
        ],
        &[
            "src/setupTests.ts:",
            "module mocking, non-UI `spyOn`, query-cache seeding, data-returning test fakes, and `fetch`/`XMLHttpRequest` overrides",
        ],
        &[
            "cast-fetch.test.ts:",
            "module mocking, non-UI `spyOn`, query-cache seeding, data-returning test fakes, and `fetch`/`XMLHttpRequest` overrides",
        ],
        &[
            "alias-fetch.ts:",
            "module mocking, non-UI `spyOn`, query-cache seeding, data-returning test fakes, and `fetch`/`XMLHttpRequest` overrides",
        ],
        &[
            "seed-cache.test.ts:",
            "module mocking, non-UI `spyOn`, query-cache seeding, data-returning test fakes, and `fetch`/`XMLHttpRequest` overrides",
        ],
        &[
            "di-fake.test.ts:",
            "module mocking, non-UI `spyOn`, query-cache seeding, data-returning test fakes, and `fetch`/`XMLHttpRequest` overrides",
        ],
        &[
            "dynamic-spy.test.ts:",
            "module mocking, non-UI `spyOn`, query-cache seeding, data-returning test fakes, and `fetch`/`XMLHttpRequest` overrides",
        ],
        &[
            "mock-impl.test.ts:",
            "module mocking, non-UI `spyOn`, query-cache seeding, data-returning test fakes, and `fetch`/`XMLHttpRequest` overrides",
        ],
        &[
            "fn-arrow-lit.test.ts:",
            "module mocking, non-UI `spyOn`, query-cache seeding, data-returning test fakes, and `fetch`/`XMLHttpRequest` overrides",
        ],
        &[
            "fn-sync-lit.test.ts:",
            "module mocking, non-UI `spyOn`, query-cache seeding, data-returning test fakes, and `fetch`/`XMLHttpRequest` overrides",
        ],
        &[
            "mock-ret-var.test.ts:",
            "module mocking, non-UI `spyOn`, query-cache seeding, data-returning test fakes, and `fetch`/`XMLHttpRequest` overrides",
        ],
        &[
            "bare-fetch-assign.test.ts:",
            "module mocking, non-UI `spyOn`, query-cache seeding, data-returning test fakes, and `fetch`/`XMLHttpRequest` overrides",
        ],
        &[
            "fn-var-payload.test.ts:",
            "module mocking, non-UI `spyOn`, query-cache seeding, data-returning test fakes, and `fetch`/`XMLHttpRequest` overrides",
        ],
        &[
            "fn-async-var.test.ts:",
            "module mocking, non-UI `spyOn`, query-cache seeding, data-returning test fakes, and `fetch`/`XMLHttpRequest` overrides",
        ],
        &[
            "plain-di-fake.test.ts:",
            "module mocking, non-UI `spyOn`, query-cache seeding, data-returning test fakes, and `fetch`/`XMLHttpRequest` overrides",
        ],
        &[
            "src/test-support/seed.ts:",
            "module mocking, non-UI `spyOn`, query-cache seeding, data-returning test fakes, and `fetch`/`XMLHttpRequest` overrides",
        ],
        &[
            "nullish-fetch.ts:",
            "module mocking, non-UI `spyOn`, query-cache seeding, data-returning test fakes, and `fetch`/`XMLHttpRequest` overrides",
        ],
        &[
            "dyn-key-fetch.ts:",
            "module mocking, non-UI `spyOn`, query-cache seeding, data-returning test fakes, and `fetch`/`XMLHttpRequest` overrides",
        ],
        &[
            "dyn-stub-global.test.ts:",
            "module mocking, non-UI `spyOn`, query-cache seeding, data-returning test fakes, and `fetch`/`XMLHttpRequest` overrides",
        ],
        &[
            "wrong-callee.feature:3:",
            "forbidden tag '@no-http' in Gherkin specification",
        ],
        &[
            "wrong-callee.feature:4:",
            "scenario 'Unjustified no-http tag' must declare at least one observable 'Then' outcome step",
        ],
        &[
            "wrong-callee.steps.tsx:",
            "persistent Gherkin step definition files ('*.steps.*') are forbidden under web_root",
        ],
        &[
            "type-binding.steps.tsx:",
            "persistent Gherkin step definition files ('*.steps.*') are forbidden under web_root",
        ],
        &[
            "trav-loader.steps.tsx:",
            "persistent Gherkin step definition files ('*.steps.*') are forbidden under web_root",
        ],
        &[
            "trav-loader.steps.tsx:",
            "testing harness helper (`loadFeatureSpec`, `createContractTestServer`, `withContractTest`, or legacy `loadFeature`/`defineFeature`/`describeFeature`) must be imported from '@kit/testing'",
        ],
        &[
            "fetch-spy.test.ts:",
            "skipped/todo/only test modifiers are forbidden",
        ],
        &[
            "runif-false.test.ts:",
            "skipped/todo/only test modifiers are forbidden",
        ],
        &[
            "ctx-skip.test.ts:",
            "skipped/todo/only test modifiers are forbidden",
        ],
        &[
            "alias-skip.test.ts:",
            "skipped/todo/only test modifiers are forbidden",
        ],
        &[
            "spoof.steps.tsx:",
            "persistent Gherkin step definition files ('*.steps.*') are forbidden under web_root",
        ],
        &[
            "spoof.steps.tsx:",
            "module mocking, non-UI `spyOn`, query-cache seeding, data-returning test fakes, and `fetch`/`XMLHttpRequest` overrides",
        ],
        &[
            "spoof.steps.tsx:",
            "raw `HttpResponse` / `Response` mock payload constructors are forbidden",
        ],
        &[
            "spoof.steps.tsx:",
            "skipped/todo/only test modifiers are forbidden",
        ],
        &[
            "bad-step.steps.tsx:",
            "persistent Gherkin step definition files ('*.steps.*') are forbidden under web_root",
        ],
        &[
            "bad-step.steps.tsx:",
            "testing harness helper (`loadFeatureSpec`, `createContractTestServer`, `withContractTest`, or legacy `loadFeature`/`defineFeature`/`describeFeature`) must be imported from '@kit/testing'",
        ],
        &[
            "local-loader.steps.tsx:",
            "persistent Gherkin step definition files ('*.steps.*') are forbidden under web_root",
        ],
        &[
            "local-loader.steps.tsx:",
            "testing harness helper (`loadFeatureSpec`, `createContractTestServer`, `withContractTest`, or legacy `loadFeature`/`defineFeature`/`describeFeature`) must be imported from '@kit/testing'",
        ],
        &[
            "web portal 'web/apps/intake-portal' deterministic floor requires at least one '*.test.ts(x)' executing accessibility verification",
        ],
        &[
            "web portal 'web/apps/intake-portal' deterministic floor requires at least one '*.test.ts(x)' binding and invoking `createContractTestServer` from '@kit/testing'",
        ],
        &[
            "web UI component 'web/apps/intake-portal/src/shared/sneaky-create-el.ts' must reside inside a .feature-governed 'src/features/<slice>/' directory",
        ],
        &[
            "spoof.feature declares 'BR-ALP-001' in # Design: without a matching @implements in any implementation module directly inside",
        ],
        &[
            "nested/ChildImpl.tsx declares @implements [\"BR-ALP-001\"] outside any .feature-governed slice directory",
        ],
        &[
            "RemoteImpl.ts declares @implements [\"BR-ALP-001\"] outside any .feature-governed slice directory",
        ],
        &[
            "web feature slice 'web/apps/intake-portal/src/features/unfeatured' is missing a co-located .feature",
        ],
        &[
            "web route/screen module 'web/apps/intake-portal/src/routes/secret.tsx' is not governed by a co-located .feature",
        ],
        &[
            "web route/screen module 'web/apps/intake-portal/src/views/OrphanView.tsx' is not governed by a co-located .feature",
        ],
        &[
            "web UI component 'web/apps/intake-portal/src/widgets/RogueWidget.tsx' must reside inside a .feature-governed 'src/features/<slice>/' directory",
        ],
    ] {
        assert!(
            has_all(&broken.errors, needles),
            "missing trace error matching {needles:?}, got: {:?}",
            broken.errors
        );
    }

    // Reverse direction mismatch inside a valid slice + non-UC/BR `# Design:` check (H1.3, H1.5)
    fs::remove_dir_all(tmp.path().join("web")).expect("reset web");
    tmp.write(
        "web/apps/intake-portal/src/features/rev/rev.feature",
        "# Design: FR-ALP-001\nFeature: Missing UC or BR\n  Scenario: S\n    Given a step\n    Then an outcome is visible\n",
    );
    tmp.write(
        "web/apps/intake-portal/src/features/rev/RevScreen.tsx",
        "// @implements FR-ALP-001, BR-ALP-001\nexport function RevScreen() { return null; }\n",
    );
    tmp.write(
        "web/apps/intake-portal/src/features/rev/rev.test.tsx",
        "import { createContractTestServer, expectNoAxeViolations } from '@kit/testing';\nconst srv = createContractTestServer();\nit('verifies contract and a11y', async () => { await expectNoAxeViolations(document.body); void srv; });\n",
    );
    let rev_report = trace::check_traceability(&ws).expect("trace reverse check");
    assert!(
        has_all(
            &rev_report.errors,
            &["rev.feature", "must reference at least one UC-* or BR-*"]
        ),
        "got: {:?}",
        rev_report.errors
    );
    assert!(
        has_all(
            &rev_report.errors,
            &["RevScreen.tsx declares 'BR-ALP-001' in @implements, which is absent from # Design:"]
        ),
        "got: {:?}",
        rev_report.errors
    );

    // 3. Clean portal slices & dedicated entrypoint mutant probes (`Round-5 M1, M2, M4, L1, L2, L3`):
    fs::remove_dir_all(tmp.path().join("web")).expect("reset web for clean run");
    // `R5-T19` + `R5-W7`: `main.tsx` default-importing `App` from `./App` and rendering `<StrictMode><App /></StrictMode>`
    tmp.write(
        "web/apps/intake-portal/src/main.tsx",
        "import App from './App';\ncreateRoot(document.getElementById('root')!).render(<StrictMode><App /></StrictMode>);\n",
    );
    // `App.tsx` with pure `Providers({ children })` wrapper + `<main>` landmark delegating to `./router`
    tmp.write(
        "web/apps/intake-portal/src/App.tsx",
        "import { router } from './router';\nfunction Providers({ children }: { children: unknown }) { return <QueryClientProvider>{children}</QueryClientProvider>; }\nexport default function App() { return <Providers><main><RouterProvider router={router} /></main></Providers>; }\n",
    );
    // `router.tsx` exercising BOTH static feature imports AND `lazy(() => import('./features/...'))` code-splitting (`Round-5 L1.2`)
    tmp.write(
        "web/apps/intake-portal/src/router.tsx",
        "import { TicketFormScreen } from './features/ticket-form/TicketFormScreen';\nconst NsLoaderScreen = lazy(() => import('./features/ns-loader/NsLoaderScreen'));\nconst SubpathScreen = lazy(() => import('./features/subpath-loader/SubpathScreen'));\nexport const router = [\n  { path: '/', component: TicketFormScreen },\n  { path: '/ns', component: NsLoaderScreen },\n  { path: '/sub', element: <SubpathScreen /> },\n];\n",
    );
    tmp.write(
        "web/apps/intake-portal/src/features/ticket-form/types.d.ts",
        "// @implements UC-999\nexport interface TicketProps { id: string; }\n",
    );
    // `Round-4 M1` (`res.json()`), `R5-T3` (`a.fetch === b.fetch`), `Round-5 L1.1` (`Object.assign(el, s)` without semicolons followed by `{ fetch: ... }`),
    // and multiline parameter destructuring default `{\n  fetch = globalThis.fetch\n}` in production code
    tmp.write(
        "web/apps/intake-portal/src/features/ticket-form/api.ts",
        "// @implements UC-001\nexport const sameFetch = (a: { fetch: unknown }, b: { fetch: unknown }) => a.fetch === b.fetch\nexport function withDefaultFetch({\n  fetch = globalThis.fetch,\n}: { fetch?: typeof globalThis.fetch } = {}) {\n  return fetch\n}\nexport function styleAndClient(el: { style: object }, s: object) {\n  Object.assign(el.style, s)\n  return { baseUrl: '/api', fetch: globalThis.fetch }\n}\nexport async function fetchTicketDraft() {\n  const res = await fetch('/api/tickets/draft');\n  return res.json();\n}\n",
    );
    // `Round-5 M1`: canonical TanStack Query `qc.setQueryData` synchronization in production hook `useSave.ts`
    tmp.write(
        "web/apps/intake-portal/src/features/ticket-form/useSave.ts",
        "// @implements UC-001\nexport function syncTicketCache(qc: { setQueryData: (k: unknown, v: unknown) => void }, data: { qty: number }) {\n  qc.setQueryData(['cart'], data);\n  qc.setQueryData(['cart'], (old: { qty: number }) => ({ ...old, qty: old.qty + 1 }));\n}\n",
    );
    tmp.write(
        "web/apps/intake-portal/src/features/ticket-form/ticket-form.feature",
        "# Design: UC-001, BR-ALP-001\nFeature: Submit intake ticket\n  Example: Valid ticket submission\n    Given the intake form is open\n    When the operator submits code \"T-100\"\n    Then confirmation is shown\n",
    );
    tmp.write(
        "web/apps/intake-portal/src/features/ticket-form/TicketFormScreen.tsx",
        "/* @implements UC-001, BR-ALP-001 */\n/** @implements {TicketViewInterface} */\nimport { FieldRow } from './components/FieldRow';\nexport function TicketFormScreen() {\n  const literal = '@implements UC-999';\n  return <FieldRow label={literal} />;\n}\n",
    );
    tmp.write(
        "web/apps/intake-portal/src/features/ticket-form/components/FieldRow.tsx",
        "export function FieldRow({ label }: { label: string }) { return <div>{label}</div>; }\n",
    );
    // `Round-5 M2`: allowlisted UI spies with `.mockImplementation(...)` and `.mockReturnValue({ matches: true, ... })` + empty & noop `vi.fn()`,
    // plus deterministic portal floor (`createContractTestServer` + `expectNoAxeViolations`) in `*.test.tsx` (zero `*.steps.*` files!)
    tmp.write(
        "web/apps/intake-portal/src/features/ticket-form/ticket-form.test.tsx",
        "// @implements UC-001\n// Note: migrated away from import { http } from 'msw' to @kit/testing\nimport { createContractTestServer, expectNoAxeViolations, withContractTest } from '@kit/testing';\nconst server = createContractTestServer();\nit('renders accessible form against golden contract sample', async () => {\n  await withContractTest(server, 'ticket draft', async () => {\n    const onDismiss = vi.fn();\n    const noopCallback = vi.fn(() => {});\n    const primSpy = vi.fn();\n    primSpy.mockReturnValue('ok');\n    vi.spyOn(console, 'error').mockImplementation(() => {});\n    vi.spyOn(window, 'scrollTo').mockImplementation(() => undefined);\n    vi.spyOn(window, 'matchMedia').mockReturnValue({ matches: true, addEventListener() {}, removeEventListener() {} } as unknown as MediaQueryList);\n    const warnSpy = vi.spyOn(console, 'warn');\n    warnSpy.mockImplementation(() => {});\n    await expectNoAxeViolations(document.body);\n    void onDismiss;\n    void noopCallback;\n  });\n});\n",
    );
    // Pure Gherkin slice WITHOUT any co-located `.test.tsx` or `.steps.tsx` (valid once portal deterministic floor is met!)
    tmp.write(
        "web/apps/intake-portal/src/features/ns-loader/ns-loader.feature",
        "# Design: UC-001\nFeature: Namespace slice\n  Scenario: Displays summary\n    Given the intake summary is open\n    Then the ticket count is displayed\n",
    );
    tmp.write(
        "web/apps/intake-portal/src/features/ns-loader/NsLoaderScreen.tsx",
        "// @implements UC-001\nexport default function NsLoaderScreen() { return <div />; }\n",
    );
    // Pure Gherkin slice with natural business prose including numeric units (`returns 200 grams`) — zero false positives!
    tmp.write(
        "web/apps/intake-portal/src/features/subpath-loader/subpath-loader.feature",
        "# Design: BR-ALP-001\nFeature: Client validation\n  Scenario: Scale weight validation\n    Given empty required input\n    When the calibrated scale returns 200 grams\n    Then inline validation message appears\n",
    );
    tmp.write(
        "web/apps/intake-portal/src/features/subpath-loader/SubpathScreen.tsx",
        "// @implements BR-ALP-001\nexport default function SubpathScreen() { return <div />; }\n",
    );

    let clean_report = trace::check_traceability(&ws).expect("trace clean web");
    assert!(
        clean_report.errors.is_empty(),
        "expected clean web trace, got: {:?}",
        clean_report.errors
    );
    assert_eq!(clean_report.web_feature_files_scanned, 3);
    assert_eq!(clean_report.web_modules_scanned, 10);
    assert_eq!(
        clean_report.coverage["UC-001"].web_features,
        vec![
            "web/apps/intake-portal/src/features/ns-loader/ns-loader.feature",
            "web/apps/intake-portal/src/features/ticket-form/ticket-form.feature",
        ]
    );
    // Only non-test `@implements` modules appear in `web_modules` (kills M20!)
    assert_eq!(
        clean_report.coverage["UC-001"].web_modules,
        vec![
            "web/apps/intake-portal/src/features/ns-loader/NsLoaderScreen.tsx",
            "web/apps/intake-portal/src/features/ticket-form/TicketFormScreen.tsx",
            "web/apps/intake-portal/src/features/ticket-form/api.ts",
            "web/apps/intake-portal/src/features/ticket-form/useSave.ts",
        ]
    );

    // 4. Dedicated entrypoint mutant-killing negative probes (`R5-T16`, `R5-T18`, `R5-T20`, `L3.1`, `L3.2`, `L3.3`):
    for (target_rel, bad_src, label) in [
        (
            "web/apps/intake-portal/src/main.tsx",
            "import './features/ticket-form/TicketFormScreen';\ncreateRoot(document.getElementById('root')!).render(null);\n",
            "R5-T16 side-effect import with render(null)",
        ),
        (
            "web/apps/intake-portal/src/main.tsx",
            "import { TicketFormScreen } from './features/ticket-form/TicketFormScreen';\nconst Shell = () => <div><TicketFormScreen /></div>;\ncreateRoot(document.getElementById('root')!).render(<Shell />);\n",
            "R5-T18 main.tsx declaring local non-wrapper Shell",
        ),
        (
            "web/apps/intake-portal/src/main.tsx",
            "import { TicketFormScreen } from './features/ticket-form/TicketFormScreen';\nvoid TicketFormScreen;\ncreateRoot(document.getElementById('root')!).render(<Card><Input name=\"card\" /></Card>);\n",
            "L3.1 main.tsx void A + render(<Card><Input/></Card>)",
        ),
        (
            "web/apps/intake-portal/src/App.tsx",
            "import { TicketFormScreen } from './features/ticket-form/TicketFormScreen';\nexport default function App() { return <div />; }\n",
            "R5-T20 App.tsx unused feature import",
        ),
        (
            "web/apps/intake-portal/src/App.tsx",
            "import { TicketFormScreen } from './features/ticket-form/TicketFormScreen';\nexport default function App() { return <Card><Input /><DataTable rows={[]} /><TicketFormScreen /></Card>; }\n",
            "L3.2 App.tsx embedding @kit/ui screen widgets",
        ),
        (
            "web/apps/intake-portal/src/App.tsx",
            "import { TicketFormScreen } from './features/ticket-form/TicketFormScreen';\nfunction FakeScreen({ children }: { children?: unknown }) { return <div>hijacked screen</div>; }\nexport default function App() { return <FakeScreen><TicketFormScreen /></FakeScreen>; }\n",
            "L3.3 App.tsx fake { children } parameter without pure children rendering",
        ),
        (
            "web/apps/intake-portal/src/main.tsx",
            "import { EscScreen } from '../other-portal/features/x/EscScreen';\ncreateRoot(document.getElementById('root')!).render(<EscScreen />);\n",
            "parent-traversal `../` features import in main.tsx",
        ),
        (
            "web/apps/intake-portal/src/router.tsx",
            "export const router = [{ path: '/', lazy: () => import('./shared/Ungoverned') }];\n",
            "inline lazy route pointing outside features/",
        ),
    ] {
        let orig = fs::read_to_string(tmp.path().join(target_rel)).expect("read orig entry");
        tmp.write(target_rel, bad_src);
        let probe_rep = trace::check_traceability(&ws).expect("entrypoint probe");
        tmp.write(target_rel, &orig);
        assert!(
            has_all(
                &probe_rep.errors,
                &[
                    target_rel,
                    "must delegate UI slices to 'src/features/<slice>/'"
                ]
            ),
            "expected entrypoint error for {label}, got: {:?}",
            probe_rep.errors
        );
    }

    // Positive inline lazy route probe (`router.tsx` using `{ lazy: () => import('./features/...') }` without static binding)
    {
        let orig_router =
            fs::read_to_string(tmp.path().join("web/apps/intake-portal/src/router.tsx"))
                .expect("read orig router");
        tmp.write(
            "web/apps/intake-portal/src/router.tsx",
            "export const router = [{ path: '/', lazy: () => import('./features/ticket-form/TicketFormScreen') }];\n",
        );
        let inline_lazy_rep = trace::check_traceability(&ws).expect("inline lazy router probe");
        tmp.write("web/apps/intake-portal/src/router.tsx", &orig_router);
        assert!(
            inline_lazy_rep.errors.is_empty(),
            "expected inline lazy route to pass, got: {:?}",
            inline_lazy_rep.errors
        );
    }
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
    tmp.write(
        "kit/typescript/package.json",
        r#"{"name":"@kit/ts-root","private":true,"packageManager":"pnpm@10.34.10","scripts":{"check":"node -e \"0\""}}"#,
    );

    // 0. Missing web_root directory must error (kills M6)
    let ws = WorkspacePaths::load(tmp.path()).expect("load workspace");
    let missing_errs = specctl::invariants::check_invariants(&ws).expect("missing web invariants");
    assert!(
        has_all(&missing_errs, &["configured web_root", "does not exist"]),
        "expected missing web_root error, got: {missing_errs:?}"
    );

    // 0b. Root `web/package.json` missing `packageManager` must error (`R3-I1`)
    fs::create_dir_all(tmp.path().join("web/apps/portal-a")).expect("mkdir web/apps/portal-a");
    tmp.write(
        "web/package.json",
        r#"{"name":"@sample-web/root","private":true}"#,
    );
    let no_pm_errs = specctl::invariants::check_invariants(&ws).expect("no pm web invariants");
    assert!(
        has_all(
            &no_pm_errs,
            &[
                "web/package.json",
                "root web package.json must pin an exact `packageManager`"
            ]
        ),
        "expected missing web packageManager error, got: {no_pm_errs:?}"
    );

    // 1. Root `web/package.json`, `web/pnpm-workspace.yaml`, loose root `web/tailwind.preset.ts` (Round-2 M1, M2, H1, R3-I3, R3-I4),
    //    and rogue directory outside `apps/` and `packages/`
    tmp.write(
        "web/package.json",
        r#"{
  "name": "@sample-web/root",
  "private": true,
  "packageManager": "pnpm@10.0.0",
  "workspaces": ["../services/*", "../../outside-monorepo/*"],
  "pnpm": {
    "overrides": {
      "ov-portal": "link:./apps/portal-b",
      "ov-services": "link:../services"
    }
  }
}"#,
    );
    tmp.write(
        "web/pnpm-workspace.yaml",
        "packages:\n  - \"apps/*\"\n  - \"../services/*\"\n  - \"../../outside-yaml-ws/*\"\n",
    );
    tmp.write(
        "web/tailwind.preset.ts",
        "import './apps/portal-b/src/Empty';\nexport const PRESET_HEX = '#123456';\n",
    );
    tmp.write("web/rogue-portal/src/index.ts", "export const r = 1;\n");

    // 2. Portal A & B: services_root dep, sibling deps, top-level `overrides` (I-M13),
    //    tsconfig `${configDir}` & path aliases (L3), Vite `resolve.alias` (M2),
    //    portal-to-portal symlink with extensionless import (I-M15), HTML `src` to portal-b (I-M17),
    //    ESM `import D, * as NS`, `require.resolve`, `vi.importActual`, SCSS `@use`/`@forward` + top-level `$brand`,
    //    CSS Modules `composes ... from` + `:root { --bad: red }`, JS inline named colors, JSX `={'red'}`,
    //    dynamic ``bg-${tone}-500``, dedicated `OnlyRgbJs.tsx` (I-M6), and missing `@kit/design-systems` on portal-b (M1)
    tmp.write(
        "web/apps/portal-a/package.json",
        r#"{
  "name": "@sample-web/portal-a",
  "private": true,
  "dependencies": {
    "svc-dep": "file:../../../services",
    "sib-file": "link:../portal-b",
    "sib-alias": "workspace:@sample-web/portal-b@*"
  },
  "overrides": {
    "ov-sib": "file:../portal-b"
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
      "@exact-ts-b": ["../portal-b/src/Empty.ts"],
      "@cfgb/*": ["${configDir}/../portal-b/src/*"],
      "@svc/*": ["../../../services/*"]
    }
  }
}"#,
    );
    tmp.write(
        "web/apps/portal-a/vite.config.ts",
        "import path from 'node:path';\nexport default {\n  resolve: {\n    alias: {\n      '@vite-b': path.resolve(__dirname, '../portal-b/src'),\n      '@concat-b': __dirname + '/../portal-b/src',\n      '@tpl-b': `${__dirname}/../portal-b/src`,\n      '@exact-b': '../portal-b/src/Empty.ts',\n    },\n  },\n};\n",
    );
    // Dedicated bundler config plain-literal escape without alias or `path.resolve` (`R3-I10`)
    tmp.write(
        "web/apps/portal-a/vitest.config.ts",
        "export default { test: { setupFiles: ['../portal-b/src/Empty.ts'] } };\n",
    );
    tmp.write(
        "web/apps/portal-b/package.json",
        r#"{
  "name": "@sample-web/portal-b",
  "private": true
}"#,
    );
    // Commented-out named & block imports (`R4-I2`), `import type` (`Round-3 L2`), `{ type Tokens }` (`R4-W6`),
    // and traversal `@kit/design-systems/../../Empty` (`Round-5 L2`) must NOT satisfy `@kit/design-systems`!
    tmp.write(
        "web/apps/portal-b/src/Empty.ts",
        "// import { tokens } from '@kit/design-systems';\n/*\nimport '@kit/design-systems/theme.css';\n*/\nimport '@kit/design-systems/../../portal-b/src/Empty';\nimport '@kit/design-systems/./../../portal-b/src/Empty';\nimport type { DsId } from '@kit/design-systems';\nimport { type Tokens } from '@kit/design-systems';\nexport type { DsId, Tokens };\nexport const b = 1;\n",
    );
    tmp.write(
        "web/apps/portal-b/src/commented.css",
        "/* @import \"@kit/design-systems/theme.css\"; */\n.box { color: var(--fg); }\n",
    );

    #[cfg(unix)]
    {
        let portal_a_src = tmp.path().join("web/apps/portal-a/src");
        fs::create_dir_all(&portal_a_src).expect("mkdir portal-a src");
        let portal_b_src = tmp.path().join("web/apps/portal-b/src");
        std::os::unix::fs::symlink(&portal_b_src, portal_a_src.join("sym_to_b"))
            .expect("create cross-portal symlink");
    }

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
        "<!doctype html><html><head><style>body { background: #112233; }</style><script type=\"module\" src=\"../portal-b/src/Empty.ts\"></script></head><body></body></html>\n",
    );
    tmp.write(
        "web/apps/portal-a/src/Screen.tsx",
        r##"import "@kit/design-systems/theme.css";
import { ViaAlias } from "@b/nav";
import { ViaCfgDir } from "@cfgb/nav";
import { ViaVite } from "@vite-b/Empty";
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
      style={{ color: c ? "#fff" : "#000" }}
    >
      <svg><path fill="#abcdef" stroke="red" /></svg>
      {msg}{String(Boolean(lazy && files && asset && RED && ViaAlias && ViaCfgDir && ViaVite && SvcAlias && SvcRel))}
    </div>
  );
}
"##,
    );
    // Dedicated single-purpose file for `rgb(...)` in JS code outside `[...]` (kills I-M6!)
    tmp.write(
        "web/apps/portal-a/src/OnlyRgbJs.tsx",
        "export const ONLY_RGB = 'rgb(9, 8, 7)';\n",
    );
    // Named colors in JS inline styles, JSX `={'red'}` attributes, and interpolated Tailwind palette (Round-2 M1)
    tmp.write(
        "web/apps/portal-a/src/NamedAndDynamic.tsx",
        r#"export function NamedAndDynamic(tone: string) {
  const cls = `bg-${tone}-500`;
  return (
    <div className={cls} style={{ color: 'red', background: "tomato" }}>
      <svg stroke={'red'}><path fill={"blue"} /></svg>
    </div>
  );
}
"#,
    );
    // ESM `import D, * as NS`, `require.resolve`, `vi.importActual`, and extensionless symlink import (Round-2 M2 + I-M15)
    tmp.write(
        "web/apps/portal-a/src/EsmAndSymlink.ts",
        "import Def, * as NS from '../../portal-b/src/ns';\nimport { Sym } from './sym_to_b/nonexistent_extless';\nconst r1 = require.resolve('../../portal-b/src/req');\nconst r2 = vi.importActual('../../portal-b/src/act');\nexport const all = [Def, NS, Sym, r1, r2];\n",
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
        "web/apps/portal-a/src/card.module.css",
        ":root {\n  --leaked-color: red;\n}\n.card {\n  composes: box from \"../../portal-b/src/box.module.css\";\n  color: var(--leaked-color);\n}\n",
    );
    // Minified single-line HTML combining `<meta name="theme-color" content="#ffffff">` with illegal inline styles (Round-3 M1)
    tmp.write(
        "web/apps/portal-a/minified.html",
        "<!doctype html><html><head><meta name=\"theme-color\" content=\"#ffffff\"><style>.m{color:#223344}</style></head><body style=\"color:#556677\"></body></html>\n",
    );
    // Multiline JSX/SVG tags, arrow-function `=>` before `fill="purple"` (`Round-4 L1`),
    // multiline CSS/styled template literals, trailing CSS declaration without `;` (`css={\`color: coral\`}`, `R4-I8`),
    // and `style={{ '--accent': 'crimson' }}` (Round-3 M1)
    tmp.write(
        "web/apps/portal-a/src/MultilineAndTemplates.tsx",
        r##"export function MultilineAndTemplates() {
  const cssBlock = `
    .x { color: #ff0001; }
  `;
  const styledBox = `
    color: #ff0002;
    background: tomato;
  `;
  return (
    <div css={`color: coral`} style={{ '--accent': 'crimson' }}>
      <style>{`
        .s { color: #00ff03 }
      `}</style>
      <svg
        viewBox="0 0 10 10"
        fill="red"
        stroke={'blue'}
      />
      <svg onClick={() => { void 0; }} fill="purple" />
      <svg onClick={() => { const t = { nested: { id: 1 } }; void t; }} fill="teal" />
      {cssBlock}{styledBox}
    </div>
  );
}
"##,
    );
    // Exact tsconfig alias without `/*` (`@exact-ts-b`, `R3-I12`), Vite exact alias (`@exact-b`),
    // `__dirname + '/...'` alias (`@concat-b`), template `${__dirname}/...` alias (`@tpl-b`),
    // `path.join` in regular `.ts` (`R3-I11`), and bare imported `join` (`Round-3 L1`)
    tmp.write(
        "web/apps/portal-a/src/ExactAndConcatAlias.ts",
        "import ExactTs from '@exact-ts-b';\nimport Exact from '@exact-b';\nimport Concat from '@concat-b/Empty';\nimport Tpl from '@tpl-b/Empty';\nexport const x = [ExactTs, Exact, Concat, Tpl];\n",
    );
    tmp.write(
        "web/apps/portal-a/src/PathJoinCall.ts",
        "import path from 'node:path';\nexport const p = path.join(__dirname, '../../portal-b/src/Empty.ts');\n",
    );
    tmp.write(
        "web/apps/portal-a/src/BareJoinCall.ts",
        "import { join } from 'node:path';\nexport const q = join(__dirname, '../../portal-b/src/Empty.ts');\n",
    );
    tmp.write(
        "web/apps/portal-a/src/theme.scss",
        "@use \"../../portal-b/src/tokens\";\n@forward \"../../portal-b/src/mixins\";\n$brand: #ff0000;\n$named_brand: tomato;\n.panel { color: hsl(120, 50%, 50%); }\n",
    );

    let errs = specctl::invariants::check_invariants(&ws).expect("check web invariants");

    for needles in [
        &[
            "web/package.json",
            "`packageManager` ('pnpm@10.0.0') must match kit/typescript/package.json ('pnpm@10.34.10')",
        ][..],
        &[
            "web/package.json",
            "`workspaces` entry '../services/*' must not reference services_root",
        ],
        &[
            "web/package.json",
            "`workspaces` entry '../../outside-monorepo/*' escapes web_root and kit_root",
        ],
        &[
            "web/package.json ('ov-portal': 'link:./apps/portal-b')",
            "root web manifest must not reference portal 'portal-b'",
        ],
        &[
            "web/package.json ('ov-services': 'link:../services')",
            "root web manifest must not reference services_root",
        ],
        &[
            "web/pnpm-workspace.yaml",
            "`packages` entry '../services/*' must not reference services_root",
        ],
        &[
            "web/pnpm-workspace.yaml",
            "`packages` entry '../../outside-yaml-ws/*' escapes web_root and kit_root",
        ],
        &[
            "web/tailwind.preset.ts:1 ('./apps/portal-b/src/Empty')",
            "root web file must not import from portal 'portal-b'",
        ],
        &["web/tailwind.preset.ts:2:", "hardcoded hex color '#123456'"],
        &["outside 'apps/' and 'packages/' must not contain packages or source code"],
        &[
            "portal-a/package.json (dependency 'svc-dep': 'file:../../../services')",
            "web portal 'portal-a' must not reference services_root",
        ],
        &[
            "portal-a/package.json (dependency 'sib-file': 'link:../portal-b')",
            "web portal 'portal-a' must not reference portal 'portal-b'",
        ],
        &[
            "portal-a/package.json",
            "must not depend on portal package '@sample-web/portal-b' (via 'sib-alias'",
        ],
        &[
            "portal-a/package.json (dependency 'ov-sib': 'file:../portal-b')",
            "web portal 'portal-a' must not reference portal 'portal-b'",
        ],
        &["tsconfig.bad-escape.json", "invalid escape"],
        &[
            "portal-a/tsconfig.json (`compilerOptions.paths`: '../portal-b/src/*')",
            "must not reference portal 'portal-b'",
        ],
        &[
            "portal-a/tsconfig.json (`compilerOptions.paths`: '${configDir}/../portal-b/src/*')",
            "must not reference portal 'portal-b'",
        ],
        &[
            "portal-a/tsconfig.json (`compilerOptions.paths`: '../../../services/*')",
            "must not reference services_root",
        ],
        &[
            "portal-a/vite.config.ts",
            "../portal-b/src",
            "must not reference portal 'portal-b'",
        ],
        &[
            "portal-a/vitest.config.ts:1 ('../portal-b/src/Empty.ts')",
            "must not reference portal 'portal-b'",
        ],
        &[
            "shared/package.json",
            "web shared package 'shared' must not depend on portal package '@sample-web/portal-b'",
        ],
        &[
            "launder.ts:1 ('../../../../services/internal')",
            "web shared package 'shared' must not reference services_root",
        ],
        &[
            "portal-a/index.html:1 ('../portal-b/src/Empty.ts')",
            "web portal 'portal-a' must not reference portal 'portal-b'",
        ],
        &[
            "portal-a/index.html:1:",
            "portal stylesheet property 'background'",
            "#112233",
        ],
        &[
            "Screen.tsx:2 ('@b/nav')",
            "web portal 'portal-a' must not reference portal 'portal-b'",
        ],
        &[
            "Screen.tsx:3 ('@cfgb/nav')",
            "web portal 'portal-a' must not reference portal 'portal-b'",
        ],
        &[
            "Screen.tsx:4 ('@vite-b/Empty')",
            "web portal 'portal-a' must not reference portal 'portal-b'",
        ],
        &[
            "Screen.tsx:5 ('@svc/internal')",
            "web portal 'portal-a' must not reference services_root",
        ],
        &[
            "Screen.tsx:6 ('../../../../services/internal')",
            "web portal 'portal-a' must not reference services_root",
        ],
        &[
            "Screen.tsx:11 ('../../portal-b/src/')",
            "web portal 'portal-a' must not reference portal 'portal-b'",
        ],
        &[
            "Screen.tsx:13 ('../../portal-b/src/*.tsx')",
            "web portal 'portal-a' must not reference portal 'portal-b'",
        ],
        &[
            "Screen.tsx:14 ('../../portal-b/logo.svg')",
            "web portal 'portal-a' must not reference portal 'portal-b'",
        ],
        &["Screen.tsx:15:", "hardcoded hex color '#ff0000'"],
        &[
            "Screen.tsx:18:",
            "default Tailwind palette class 'bg-red-500'",
        ],
        &[
            "Screen.tsx:18:",
            "arbitrary color utility 'border-b-[#ff0000]'",
        ],
        &[
            "Screen.tsx:18:",
            "arbitrary color utility 'shadow-[0_0_4px_#ff0000]'",
        ],
        &[
            "Screen.tsx:18:",
            "arbitrary color utility '[color:#ff0000]'",
        ],
        &[
            "Screen.tsx:18:",
            "arbitrary color utility 'bg-[rgb(1,2,3)]'",
        ],
        &[
            "Screen.tsx:18:",
            "arbitrary color utility 'text-[oklab(0.5_0.1_0.1)]'",
        ],
        &["Screen.tsx:18:", "arbitrary color utility 'border-[red]'"],
        &["Screen.tsx:21:", "named color 'red'"],
        &["OnlyRgbJs.tsx:1:", "raw color function 'rgb(...)'"],
        &[
            "NamedAndDynamic.tsx:2:",
            "interpolated Tailwind palette class 'bg-${tone}-500'",
        ],
        &["NamedAndDynamic.tsx:4:", "inline style named color 'red'"],
        &[
            "NamedAndDynamic.tsx:4:",
            "inline style named color 'tomato'",
        ],
        &["NamedAndDynamic.tsx:5:", "named color 'red'"],
        &["NamedAndDynamic.tsx:5:", "named color 'blue'"],
        &[
            "EsmAndSymlink.ts:1 ('../../portal-b/src/ns')",
            "must not reference portal 'portal-b'",
        ],
        &[
            "EsmAndSymlink.ts:3 ('../../portal-b/src/req')",
            "must not reference portal 'portal-b'",
        ],
        &[
            "EsmAndSymlink.ts:4 ('../../portal-b/src/act')",
            "must not reference portal 'portal-b'",
        ],
        &[
            "Legacy.jsx:1 ('../../portal-b/src/x')",
            "must not reference portal 'portal-b'",
        ],
        &["Legacy.jsx:2:", "bg-slate-200"],
        &["src/e2e/helper.ts:1:", "hardcoded hex color '#fedcba'"],
        &[
            "app.css:1 ('../../portal-b/src/other.css')",
            "must not reference portal 'portal-b'",
        ],
        &["app.css:3:", "property 'background'", "#abcdef"],
        &["app.css:4:", "property 'background-image'", "#111111"],
        &["app.css:8:", "property 'color'", "rgb(...)"],
        &[
            "app.css:9:",
            "property 'border-color'",
            "named color 'crimson'",
        ],
        &[
            "card.module.css:2:",
            "property '--leaked-color'",
            "named color 'red'",
        ],
        &[
            "card.module.css:5 ('../../portal-b/src/box.module.css')",
            "must not reference portal 'portal-b'",
        ],
        &[
            "theme.scss:1 ('../../portal-b/src/tokens')",
            "must not reference portal 'portal-b'",
        ],
        &[
            "theme.scss:2 ('../../portal-b/src/mixins')",
            "must not reference portal 'portal-b'",
        ],
        &[
            "minified.html:1:",
            "portal stylesheet property 'color'",
            "#223344",
        ],
        &["minified.html:1:", "hardcoded hex color '#556677'"],
        &[
            "MultilineAndTemplates.tsx:3:",
            "property 'color'",
            "#ff0001",
        ],
        &[
            "MultilineAndTemplates.tsx:6:",
            "property 'color'",
            "#ff0002",
        ],
        &[
            "MultilineAndTemplates.tsx:7:",
            "property 'background'",
            "named color 'tomato'",
        ],
        &[
            "MultilineAndTemplates.tsx:10:",
            "property 'color'",
            "named color 'coral'",
        ],
        &[
            "MultilineAndTemplates.tsx:10:",
            "inline style named color 'crimson'",
        ],
        &[
            "MultilineAndTemplates.tsx:12:",
            "property 'color'",
            "#00ff03",
        ],
        &["MultilineAndTemplates.tsx:16:", "named color 'red'"],
        &["MultilineAndTemplates.tsx:17:", "named color 'blue'"],
        &["MultilineAndTemplates.tsx:19:", "named color 'purple'"],
        &["MultilineAndTemplates.tsx:20:", "named color 'teal'"],
        &[
            "ExactAndConcatAlias.ts:1 ('@exact-ts-b')",
            "must not reference portal 'portal-b'",
        ],
        &[
            "ExactAndConcatAlias.ts:2 ('@exact-b')",
            "must not reference portal 'portal-b'",
        ],
        &[
            "ExactAndConcatAlias.ts:3 ('@concat-b/Empty')",
            "must not reference portal 'portal-b'",
        ],
        &[
            "ExactAndConcatAlias.ts:4 ('@tpl-b/Empty')",
            "must not reference portal 'portal-b'",
        ],
        &[
            "PathJoinCall.ts:2",
            "portal-b/src/Empty.ts",
            "must not reference portal 'portal-b'",
        ],
        &[
            "BareJoinCall.ts:2",
            "portal-b/src/Empty.ts",
            "must not reference portal 'portal-b'",
        ],
        &["theme.scss:3:", "property '$brand'", "#ff0000"],
        &[
            "theme.scss:4:",
            "property '$named_brand'",
            "named color 'tomato'",
        ],
        &["theme.scss:5:", "property 'color'", "hsl(...)"],
        &["web portal 'portal-b' ('web/apps/portal-b') must import '@kit/design-systems'"],
    ] {
        assert!(
            has_all(&errs, needles),
            "missing invariants error matching {needles:?}, got: {errs:?}"
        );
    }

    assert!(
        !errs
            .iter()
            .any(|e| e.contains("minified.html") && e.contains("#ffffff")),
        "theme-color meta content=#ffffff must NOT false-positive on minified.html, got: {errs:?}"
    );

    #[cfg(unix)]
    assert!(
        has_all(
            &errs,
            &[
                "EsmAndSymlink.ts:2 ('./sym_to_b/nonexistent_extless')",
                "web portal 'portal-a' must not reference portal 'portal-b'"
            ]
        ),
        "expected cross-portal symlink detection on extensionless import (I-M15), got: {errs:?}"
    );

    // 3. Clean portal files pass with zero errors — verifying ALL L1 false-positive guards + I-M19 CSS `url()` exclusion + M4 test exemption:
    //    - issue reference comment `// workaround for #1234 and #deadbeef`
    //    - private JS class fields `#added = 1; this.#added`
    //    - `document.querySelector('#add')` and `data-ref="#dead"`
    //    - `<meta name="theme-color" content="#ffffff">`
    //    - CSS `content: "#123"` and CSS `url("https://example.com/#112233/rgb(1,2,3)/crimson.png")` (kills I-M19!)
    //    - Uppercase React component prop `<Badge color="green">`
    //    - CSS `#feed` selector, `<a href="#feed">`, `<svg fill="none" stroke="currentColor">`, `oklch(var(--surface))`
    //    - test/step file exemption `Screen.steps.tsx` containing `#112233` (kills M4!)
    fs::remove_dir_all(tmp.path().join("web")).expect("reset web");
    tmp.write(
        "web/package.json",
        r#"{"name": "@sample-web/root", "private": true, "packageManager": "pnpm@10.34.10"}"#,
    );
    tmp.write("web/pnpm-workspace.yaml", "packages:\n  - \"apps/*\"\n");
    tmp.write(
        "web/apps/portal-a/package.json",
        r#"{"name": "@sample-web/portal-a", "private": true}"#,
    );
    tmp.write(
        "web/apps/portal-a/index.html",
        "<!doctype html><html><head><!-- <div style=\"color: #ff0000\" data-c=\"#abcdef\"> --><meta name=\"theme-color\" content=\"#ffffff\"></head><body></body></html>\n",
    );
    tmp.write(
        "web/apps/portal-a/src/Screen.tsx",
        r##"// workaround for #1234 and #deadbeef
import "@kit/design-systems/theme.css";
class Counter {
  #added = 1;
  value() {
    return this.#added;
  }
}
function Badge({ color }: { color: string }) {
  return <span>{color}</span>;
}
export function Screen() {
  const c = new Counter().value();
  const breadcrumb = ['home', 'tickets'].join('/');
  const rootPromise = Promise.resolve('/');
  const node = typeof document !== "undefined" ? document.querySelector('#add') : null;
  return (
    <div data-ref="#dead">
      <Badge color="green" />
      <a href="#feed" className="bg-primary text-primary-foreground">
        <svg onClick={() => { const st = { nested: { id: 1 } }; void st; }} fill="none" stroke="currentColor"><path d="M0 0" /></svg>
        Don't panic {c} {breadcrumb} {String(Boolean(node && rootPromise))}
      </a>
    </div>
  );
}
"##,
    );
    tmp.write(
        "web/apps/portal-a/src/Screen.steps.tsx",
        "// Test/step files are exempted from token-literal scan (kills M4)\nexport const EXPECTED_HEX = '#112233';\n",
    );
    tmp.write(
        "web/apps/portal-a/src/app.css",
        "a:hover #feed {\n  content: \"#123\";\n  background-image: url(\"https://example.com/#112233/rgb(1,2,3)/crimson.png\");\n  background-color: oklch(var(--surface));\n  color: var(--foreground);\n}\n",
    );

    let clean_errs = specctl::invariants::check_invariants(&ws).expect("clean web invariants");
    assert!(
        clean_errs.is_empty(),
        "expected clean web invariants with zero false positives, got: {clean_errs:?}"
    );
}

#[test]
fn trace_validates_gherkin_ux_purity_portal_floors_bff_use_cases_and_duplication() {
    let tmp = TempWorkspace::new("trace-hybrid-web");
    seed_valid_workspace(&tmp);
    tmp.write(
        "project.toml",
        r#"[project]
name = "sample-domain"
display_name = "Sample Domain"
description = "Synthetic workspace testing hybrid Gherkin purity and portal floors."
kb_root = "kb"
profile = "kit/kb-profile/profile.toml"
contracts_root = "contracts"
tests_root = "tests"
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

    // Seed OpenAPI + refusals + bff.yaml with synthetic snake_case wire properties (`record_code`, `audit_stage`, `filter_cursor`)
    // and portal BFF route use_case `UC-001`.
    tmp.write(
        "contracts/http/alpha.openapi.yaml",
        r#"openapi: "3.1.0"
info:
  title: "Alpha API"
  version: "1.0.0"
paths:
  /alpha/tickets/{record_code}:
    get:
      operationId: getTicket
      x-spec-use-case: "UC-001"
      parameters:
        - name: "record_code"
          in: "path"
          required: true
          schema: { type: string }
        - name: "filter_cursor"
          in: "query"
          schema: { type: string }
      responses:
        "200":
          description: "Ticket response"
          content:
            application/json:
              schema:
                type: object
                properties:
                  ticket_title: { type: string }
"#,
    );
    tmp.write(
        "contracts/refusals.yaml",
        r#"version: "1.0"
refusals:
  stage-blocked:
    status: 409
    scope: "alpha"
    extra_fields: ["audit_stage"]
    description: "Blocked by stage."
"#,
    );
    tmp.write(
        "contracts/bff.yaml",
        r#"version: "1.0"
portals:
  intake-bff:
    portal: "intake-portal"
    role: "operator"
    routes:
      - context: "alpha"
        method: "GET"
        path: "/alpha/tickets/{record_code}"
        use_case: "UC-001"
"#,
    );

    // Stakeholder acceptance feature sharing `# Design: UC-001` to verify cross-layer duplicate detection + acceptance UX purity lint
    tmp.write(
        "tests/acceptance/features/01-stakeholder-intake.feature",
        "# Design: UC-001\nFeature: Stakeholder intake journey\n  Scenario: Operator reviews submitted intake ticket\n    Given a submitted intake ticket exists\n    When the operator opens the intake workspace\n    Then the submitted intake ticket details are shown\n",
    );

    // Negative portal setup exercising:
    // 1. Forbidden `.steps.ts` and `.steps.mts` files
    // 2. Browser network interception (`page.route`, `route.fulfill`, `context.routeFromHAR`)
    // 3. Non-`@kit/testing` local stub of `createContractTestServer` and `loadFeatureSpec`
    // 4.Unused `createContractTestServer` import spoof (not called in executable Vitest test)
    // 5. Missing `UC-001` BFF route coverage (portal only covers `BR-ALP-001`)
    // 6. Every Gherkin UX purity leak: `# no-http:`, `@no-http`, missing `Then`, empty step body,
    //    `data-testid`, `getByRole`, `//button`, `"#submit-btn"`, `POST /alpha/tickets`, `/api/tickets`,
    //    `/auth/session`, `HTTP 200`, `status 422`, `returns 409`, `X-CSRF-Token`, `application/json`,
    //    `Playwright`, `useSample`, and OpenAPI/refusal snake_case `record_code`, `ticket_title`, `audit_stage`!
    // 7. Duplicate scenario title overlapping `# Design: UC-001` against `tests/acceptance/`!
    tmp.write(
        "web/apps/intake-portal/src/main.tsx",
        "import { LeakyScreen } from './features/leaky/LeakyScreen';\ncreateRoot(document.body).render(<LeakyScreen />);\n",
    );
    tmp.write(
        "web/apps/intake-portal/src/features/leaky/LeakyScreen.tsx",
        "// @implements BR-ALP-001\nexport function LeakyScreen() { return <div />; }\n",
    );
    tmp.write(
        "web/apps/intake-portal/src/features/leaky/leaky.steps.mts",
        "export const legacySteps = 1;\n",
    );
    tmp.write(
        "web/apps/intake-portal/src/features/leaky/route-intercept.test.ts",
        "import { createContractTestServer } from '@kit/testing';\nvoid createContractTestServer;\nconst strOnly = 'expectNoAxeViolations(body) createContractTestServer()';\nexport async function badBrowserMock(page: { route: (u: string, h: (r: { fulfill: (x: unknown) => void }) => void) => Promise<void> }) {\n  void strOnly;\n  await page.route('**/api/**', (route) => route.fulfill({ status: 200 }));\n}\n",
    );
    tmp.write(
        "web/apps/intake-portal/src/features/leaky/local-harness-stub.test.ts",
        "const createContractTestServer = () => ({});\nconst axe = () => {};\nfunction loadFeatureSpec() { return {}; }\nit('spoof', () => { createContractTestServer(); axe(); loadFeatureSpec(); });\n",
    );
    tmp.write(
        "web/apps/intake-portal/src/features/leaky/leaky.feature",
        "# Design: BR-ALP-001\nFeature: Missing Then check\n  Scenario: Missing Then step\n    Given the intake form is open\n    When the operator types a title\n",
    );

    let ws = WorkspacePaths::load(tmp.path()).expect("load workspace");
    let bad_rep = trace::check_traceability(&ws).expect("trace leaky web");

    for needles in [
        &[
            "leaky.steps.mts:",
            "persistent Gherkin step definition files ('*.steps.*') are forbidden under web_root",
        ][..],
        &[
            "route-intercept.test.ts:",
            "browser network interception (`page.route`, `context.route`, `routeFromHAR`, `route.fulfill`) is forbidden",
        ],
        &[
            "local-harness-stub.test.ts:",
            "testing harness helper (`loadFeatureSpec`, `createContractTestServer`, `withContractTest`",
        ],
        &[
            "leaky.feature:3:",
            "scenario 'Missing Then step' must declare at least one observable 'Then' outcome step",
        ],
        &[
            "web portal 'web/apps/intake-portal' deterministic floor requires at least one '*.test.ts(x)' executing accessibility verification",
        ],
        &[
            "web portal 'web/apps/intake-portal' deterministic floor requires at least one '*.test.ts(x)' binding and invoking `createContractTestServer`",
        ],
        &[
            "web portal 'web/apps/intake-portal' is missing coverage for BFF route use_case 'UC-001'",
        ],
    ] {
        assert!(
            has_all(&bad_rep.errors, needles),
            "expected error matching {needles:?}, got: {:?}",
            bad_rep.errors
        );
    }

    // M4: Separate single-rule Gherkin lexical & structural negative probes (one violation per probe!)
    fs::remove_dir_all(tmp.path().join("web")).expect("reset web for isolated lexical probes");
    tmp.write(
        "web/apps/intake-portal/src/main.tsx",
        "import { IntakeScreen } from './features/intake/IntakeScreen';\ncreateRoot(document.body).render(<IntakeScreen />);\n",
    );
    tmp.write(
        "web/apps/intake-portal/src/features/intake/IntakeScreen.tsx",
        "// @implements UC-001\nexport function IntakeScreen() { return <div />; }\n",
    );
    tmp.write(
        "web/apps/intake-portal/src/features/intake/intake.test.tsx",
        "import axe from 'vitest-axe';\nimport * as T from '@kit/testing';\nconst server = T.createContractTestServer();\ntest('floor', async () => { await axe(document.body); void server; });\n",
    );

    for (probe_name, feature_body, expected_needle) in [
        (
            "no-http comment directive",
            "# Design: UC-001\nFeature: F\n  # no-http: legacy\n  Scenario: S\n    Given a\n    Then b\n",
            "'# no-http:' directive is forbidden",
        ),
        (
            "@no-http tag",
            "# Design: UC-001\nFeature: F\n  @no-http\n  Scenario: S\n    Given a\n    Then b\n",
            "forbidden tag '@no-http'",
        ),
        (
            "empty step body",
            "# Design: UC-001\nFeature: F\n  Scenario: S\n    Given   \n    Then b\n",
            "Gherkin step 'Given' must have a non-empty body",
        ),
        (
            "data-testid selector",
            "# Design: UC-001\nFeature: F\n  Scenario: S\n    Given user clicks [data-testid=\"save\"]\n    Then saved\n",
            "DOM/CSS/XPath/test selector '[data-testid'",
        ),
        (
            "Testing Library getByRole",
            "# Design: UC-001\nFeature: F\n  Scenario: S\n    Given user queries getByRole\n    Then saved\n",
            "DOM/CSS/XPath/test selector 'getByRole'",
        ),
        (
            "XPath //button",
            "# Design: UC-001\nFeature: F\n  Scenario: S\n    Given user clicks //button\n    Then saved\n",
            "DOM/CSS/XPath/test selector '//button'",
        ),
        (
            "lowercase CSS #id selector",
            "# Design: UC-001\nFeature: F\n  Scenario: S\n    Given user clicks \"#submit-btn\"\n    Then saved\n",
            "DOM/CSS/XPath/test selector '\"#submit-btn\"'",
        ),
        (
            "HTTP verb + path",
            "# Design: UC-001\nFeature: F\n  Scenario: S\n    When client calls POST /alpha/tickets\n    Then saved\n",
            "HTTP route/endpoint 'POST /alpha/tickets'",
        ),
        (
            "/api endpoint path",
            "# Design: UC-001\nFeature: F\n  Scenario: S\n    When client requests /api/tickets\n    Then saved\n",
            "HTTP route/endpoint '/api/tickets'",
        ),
        (
            "/auth endpoint path",
            "# Design: UC-001\nFeature: F\n  Scenario: S\n    Given session from /auth/session\n    Then active\n",
            "HTTP route/endpoint '/auth/session'",
        ),
        (
            "HTTP 200 status phrase",
            "# Design: UC-001\nFeature: F\n  Scenario: S\n    Then response is HTTP 200\n",
            "HTTP status phrase 'HTTP 200'",
        ),
        (
            "status 422 phrase",
            "# Design: UC-001\nFeature: F\n  Scenario: S\n    Then server reports status 422\n",
            "HTTP status phrase 'status 422'",
        ),
        (
            "returns 409 end-of-clause",
            "# Design: UC-001\nFeature: F\n  Scenario: S\n    Then the gateway returns 409\n",
            "HTTP status phrase 'returns 409'",
        ),
        (
            "returns 422 Unprocessable Entity",
            "# Design: UC-001\nFeature: F\n  Scenario: S\n    Then the endpoint returns 422 Unprocessable Entity\n",
            "HTTP status phrase 'returns 422'",
        ),
        (
            "X-CSRF-Token header",
            "# Design: UC-001\nFeature: F\n  Scenario: S\n    When sent with X-CSRF-Token\n    Then accepted\n",
            "wire header or media-type 'X-CSRF-Token'",
        ),
        (
            "application/json media-type",
            "# Design: UC-001\nFeature: F\n  Scenario: S\n    When encoded as application/json\n    Then accepted\n",
            "wire header or media-type 'application/json'",
        ),
        (
            "Playwright framework identifier",
            "# Design: UC-001\nFeature: F\n  Scenario: S\n    When driven by Playwright\n    Then accepted\n",
            "framework or mock identifier 'Playwright'",
        ),
        (
            "useSample mock helper identifier",
            "# Design: UC-001\nFeature: F\n  Scenario: S\n    Given fixture bound via useSample\n    Then accepted\n",
            "framework or mock identifier 'useSample'",
        ),
        (
            "OpenAPI path parameter snake_case record_code",
            "# Design: UC-001\nFeature: F\n  Scenario: S\n    When filtering by record_code\n    Then listed\n",
            "wire schema snake_case property 'record_code'",
        ),
        (
            "OpenAPI response property snake_case ticket_title",
            "# Design: UC-001\nFeature: F\n  Scenario: S\n    Then column ticket_title is shown\n",
            "wire schema snake_case property 'ticket_title'",
        ),
        (
            "refusals.yaml extra_fields snake_case audit_stage",
            "# Design: UC-001\nFeature: F\n  Scenario: S\n    Then refusal includes audit_stage\n",
            "wire schema snake_case property 'audit_stage'",
        ),
        (
            "M2.a cross-Rule duplicate scenario title",
            "# Design: UC-001\nFeature: F\n  Rule: First rule\n    Scenario: Shared scenario title\n      Given a\n      Then b\n  Rule: Second rule\n    Scenario: Shared scenario title\n      Given c\n      Then d\n",
            "duplicate Scenario title 'Shared scenario title'",
        ),
        (
            "L4 returns 422 with explicit HTTP refusal lexicon",
            "# Design: UC-001\nFeature: F\n  Scenario: S\n    When submitting\n    Then the server returns 422 with a refusal\n",
            "HTTP status phrase 'returns 422'",
        ),
        (
            "LC responds with 422 because ... is always flagged",
            "# Design: UC-001\nFeature: F\n  Scenario: S\n    When submitting\n    Then the server responds with 422 because the amount is invalid\n",
            "HTTP status phrase 'responds with 422'",
        ),
        (
            "LC returns 503 with an outage banner is always flagged",
            "# Design: UC-001\nFeature: F\n  Scenario: S\n    When submitting\n    Then the gateway returns 503 with an outage banner\n",
            "HTTP status phrase 'returns 503 with'",
        ),
        (
            "L2 answers 422 phrase is flagged",
            "# Design: UC-001\nFeature: F\n  Scenario: S\n    When submitting\n    Then the service answers 422 for the malformed field\n",
            "HTTP status phrase 'answers 422'",
        ),
        (
            "L2 fails with 409 phrase is flagged",
            "# Design: UC-001\nFeature: F\n  Scenario: S\n    When submitting\n    Then the submission fails with 409 on duplicate code\n",
            "HTTP status phrase 'fails with 409'",
        ),
        (
            "L2 a 422 refusal noun phrase is flagged",
            "# Design: UC-001\nFeature: F\n  Scenario: S\n    When submitting\n    Then the workspace displays a 422 refusal message\n",
            "HTTP status phrase '422 refusal'",
        ),
        (
            "L4 rejects it with 422 phrase is flagged",
            "# Design: UC-001\nFeature: F\n  Scenario: S\n    When submitting\n    Then the service rejects it with 422\n",
            "HTTP status phrase 'rejects it with 422'",
        ),
        (
            "L4 receives 422 phrase is flagged",
            "# Design: UC-001\nFeature: F\n  Scenario: S\n    When submitting\n    Then the operator receives 422\n",
            "HTTP status phrase 'receives 422'",
        ),
        (
            "L4 gets 404 phrase is flagged",
            "# Design: UC-001\nFeature: F\n  Scenario: S\n    When opening\n    Then the visitor gets 404\n",
            "HTTP status phrase 'gets 404'",
        ),
        (
            "L4 401 Unauthorized reason phrase is flagged",
            "# Design: UC-001\nFeature: F\n  Scenario: S\n    When opening\n    Then an alert indicates 401 Unauthorized\n",
            "HTTP status phrase '401 Unauthorized'",
        ),
        (
            "L4 409 Conflict reason phrase is flagged",
            "# Design: UC-001\nFeature: F\n  Scenario: S\n    When submitting\n    Then an alert indicates 409 Conflict\n",
            "HTTP status phrase '409 Conflict'",
        ),
        (
            "L4 503 Service Unavailable reason phrase is flagged",
            "# Design: UC-001\nFeature: F\n  Scenario: S\n    When submitting\n    Then an alert indicates 503 Service Unavailable\n",
            "HTTP status phrase '503 Service Unavailable'",
        ),
        (
            "L6 is refused with 403 phrase is flagged",
            "# Design: UC-001\nFeature: F\n  Scenario: S\n    When submitting\n    Then the request is refused with 403\n",
            "HTTP status phrase 'is refused with 403'",
        ),
        (
            "L6 refuses it with 422 phrase is flagged",
            "# Design: UC-001\nFeature: F\n  Scenario: S\n    When submitting\n    Then the service refuses it with 422\n",
            "HTTP status phrase 'refuses it with 422'",
        ),
        (
            "L6 refused 409 phrase is flagged",
            "# Design: UC-001\nFeature: F\n  Scenario: S\n    When submitting\n    Then the duplicate entry refused 409\n",
            "HTTP status phrase 'refused 409'",
        ),
        (
            "L6 replies 503 and replied with 404 phrases are flagged",
            "# Design: UC-001\nFeature: F\n  Scenario: S\n    When submitting\n    Then the gateway replies 503 after upstream replied with 404\n",
            "HTTP status phrase 'replies 503'",
        ),
        (
            "L6 error 422 phrase is flagged",
            "# Design: UC-001\nFeature: F\n  Scenario: S\n    When submitting\n    Then an error 422 banner appears\n",
            "HTTP status phrase 'error 422'",
        ),
        (
            "L6 status code is 404 phrase is flagged",
            "# Design: UC-001\nFeature: F\n  Scenario: S\n    When opening\n    Then the indicator shows status code is 404\n",
            "HTTP status phrase 'status code is 404'",
        ),
        (
            "R2-L1 is refused with a 422 phrase is flagged",
            "# Design: UC-001\nFeature: F\n  Scenario: S\n    When submitting\n    Then the request is refused with a 422\n",
            "HTTP status phrase 'is refused with a 422'",
        ),
        (
            "R2-L1 refuses it with a 409 phrase is flagged",
            "# Design: UC-001\nFeature: F\n  Scenario: S\n    When submitting\n    Then the service refuses it with a 409\n",
            "HTTP status phrase 'refuses it with a 409'",
        ),
        (
            "R3-L4 is refused with code 422 phrase is flagged",
            "# Design: UC-001\nFeature: F\n  Scenario: S\n    When submitting\n    Then the submission is refused with code 422\n",
            "HTTP status phrase 'is refused with code 422'",
        ),
        (
            "R3-L4 a 422 is returned phrase is flagged",
            "# Design: UC-001\nFeature: F\n  Scenario: S\n    When submitting\n    Then a 422 is returned by the gateway\n",
            "HTTP status phrase 'a 422 is returned'",
        ),
        (
            "R3-L4 error 422 blocks submission phrase is flagged",
            "# Design: UC-001\nFeature: F\n  Scenario: S\n    When submitting\n    Then error 422 blocks the submission\n",
            "HTTP status phrase 'error 422'",
        ),
        (
            "R3-L4 the refusal code is 409 phrase is flagged",
            "# Design: UC-001\nFeature: F\n  Scenario: S\n    When submitting\n    Then the refusal code is 409\n",
            "HTTP status phrase 'refusal code is 409'",
        ),
        (
            "R3-L4 the returned code is 404 phrase is flagged",
            "# Design: UC-001\nFeature: F\n  Scenario: S\n    When opening\n    Then the returned code is 404\n",
            "HTTP status phrase 'returned code is 404'",
        ),
        (
            "R4-L2 error 422 with a message appears phrase is flagged",
            "# Design: UC-001\nFeature: F\n  Scenario: S\n    When submitting\n    Then error 422 with a message appears\n",
            "HTTP status phrase 'error 422'",
        ),
        (
            "R4-L2 the server says 503 phrase is flagged",
            "# Design: UC-001\nFeature: F\n  Scenario: S\n    When submitting\n    Then the server says 503\n",
            "HTTP status phrase 'says 503'",
        ),
        (
            "R4-L2 service unavailable 503 appears phrase is flagged",
            "# Design: UC-001\nFeature: F\n  Scenario: S\n    When submitting\n    Then service unavailable 503 appears\n",
            "HTTP status phrase 'service unavailable 503'",
        ),
    ] {
        tmp.write(
            "web/apps/intake-portal/src/features/intake/intake.feature",
            feature_body,
        );
        let rep = trace::check_traceability(&ws).expect("isolated lexical probe");
        assert!(
            has_all(&rep.errors, &[expected_needle]),
            "probe '{probe_name}' expected '{expected_needle}', got: {:?}",
            rep.errors
        );
    }

    // Check cross-layer web-vs-acceptance duplicate scenario detection (overlapping `UC-001` + normalized title match)
    tmp.write(
        "web/apps/intake-portal/src/features/intake/intake.feature",
        "# Design: UC-001\nFeature: Portal intake\n  Scenario: Operator reviews submitted intake ticket!\n    Given the intake portal is open\n    Then the ticket summary appears\n",
    );
    let dup_rep = trace::check_traceability(&ws).expect("trace duplicate scenario");
    assert!(
        has_all(
            &dup_rep.errors,
            &[
                "duplicate Gherkin scenario 'Operator reviews submitted intake ticket!'",
                "01-stakeholder-intake.feature"
            ]
        ),
        "expected duplicate scenario error, got: {:?}",
        dup_rep.errors
    );

    // M3 + L4 `should-pass` business prose suite:
    // - Multi-line Feature: and Rule: descriptions starting with lowercase `and ...`
    // - `"Then the directory search returns 200 records"` and `"When the requester returns 300 units"`
    // - `"When the requester returns 300 with a receipt"` and `"And the coordinator returns 200 because of a recall"`
    // - Uppercase business identifiers in quotes `"#O-1001"` and `"#ALP-2026-01"`
    // - Natural words `"branch locator"` and `"operators react promptly"`
    tmp.write(
        "web/apps/intake-portal/src/features/intake/intake.feature",
        r##"# Design: UC-001
Feature: Portal intake search and returns
  As an intake coordinator reviewing daily submissions
  and auditing high-volume catalog batches across regions

  Rule: Search results and item returns
     Coordinators can inspect batch references
    and filter records without exposing wire details.

    Scenario: Operator searches batches and inspects reference "#O-1001"
      Given the intake portal branch locator view is open for ticket "#O-1001"
      When the requester returns 300 units from batch "#ALP-2026-01"
      And the requester returns 300 with a receipt
      And the coordinator returns 200 because of a recall
      Then the directory search returns 200 records
      And the legacy import summary lists 500 errors across 401 codes
      And the reward balance credits 500 loyalty points to the member
      And the voucher code is 412 for the seasonal promotion
      And the transfer is refused with 400 damaged items
      And the operator reports error 404 crates missing
      And the supervisor refuses the substitution with 409 reasons
      And the audit fails 401 records across the batch
      And the line fails 500 to 550 grams tolerance
      And the coordinator answers 500 to the supplier
      And operators react promptly to the updated count
"##,
    );
    let ok_rep = trace::check_traceability(&ws).expect("trace clean hybrid portal");
    assert!(
        ok_rep.errors.is_empty(),
        "expected zero errors on realistic M3 business prose suite, got: {:?}",
        ok_rep.errors
    );
}

#[test]
fn evidence_verify_enforces_hashes_step_coverage_mechanical_then_assertions_and_secret_redaction() {
    let tmp = TempWorkspace::new("evidence-verify");
    seed_valid_workspace(&tmp);
    tmp.write(
        "project.toml",
        r#"[project]
name = "sample-domain"
display_name = "Sample Domain"
description = "Synthetic workspace testing specctl evidence verify."
kb_root = "kb"
profile = "kit/kb-profile/profile.toml"
contracts_root = "contracts"
tests_root = "tests"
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

    let feature_rel = "web/apps/intake-portal/src/features/tickets/tickets.feature";
    let feature_src = r#"# Design: UC-001
Feature: Intake ticket verification
  Background:
    Given the operator is signed in to the intake portal

  Rule: Filtering tickets
    Background:
      Given the intake queue contains two tickets

    Scenario Outline: Filter queue by <filter_label>
      When the operator selects filter "<filter_label>"
      Then the queue header displays "<expected_heading>"
      And the visible ticket count is 1

      Examples:
        | filter_label | expected_heading |
        | Pending      | Pending tickets  |
        | Closed       | Closed tickets   |
"#;
    tmp.write(feature_rel, feature_src);
    tmp.write(
        "contracts/http/alpha.openapi.yaml",
        "openapi: \"3.1.0\"\ninfo:\n  title: \"Alpha\"\n  version: \"1.0.0\"\npaths: {}\n",
    );

    let ws = WorkspacePaths::load(tmp.path()).expect("load workspace");
    let feature_sha = evidence::sha256_hex(feature_src.as_bytes());
    let tree_sha = evidence::compute_workspace_tree_sha256(&ws).expect("compute tree sha256");

    let ev_dir = tmp.path().join("target/evidence/intake");
    fs::create_dir_all(ev_dir.join("screenshots")).expect("mkdir screenshots");
    let valid_png: &[u8] = b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR";
    for name in ["step-3.png", "step-4.png", "s2-step-3.png", "s2-step-4.png"] {
        fs::write(ev_dir.join("screenshots").join(name), valid_png).expect("write png");
    }

    let make_scenario_json = |label: &str, heading: &str, line: usize, p1: &str, p2: &str| {
        serde_json::json!({
            "title": format!("Filter queue by <filter_label> [filter_label={label}, expected_heading={heading}]"),
            "line": line,
            "rule": "Filtering tickets",
            "status": "PASS",
            "steps": [
                {
                    "scope": "feature-background",
                    "keyword": "Given",
                    "phase": "Given",
                    "text": "the operator is signed in to the intake portal",
                    "line": 4,
                    "status": "PASS",
                    "actions": ["capability:authenticateAs(operator)"],
                    "assertions": [],
                    "screenshots": [],
                    "aria_snapshot": null
                },
                {
                    "scope": "rule-background",
                    "keyword": "Given",
                    "phase": "Given",
                    "text": "the intake queue contains two tickets",
                    "line": 8,
                    "status": "PASS",
                    "actions": ["capability:seedIntakeTickets(2)"],
                    "assertions": [],
                    "screenshots": [],
                    "aria_snapshot": null
                },
                {
                    "scope": "scenario",
                    "keyword": "When",
                    "phase": "When",
                    "text": format!("the operator selects filter \"{label}\""),
                    "line": 11,
                    "status": "PASS",
                    "actions": [format!("clickByRole(tab, '{label}')")],
                    "assertions": [],
                    "screenshots": [],
                    "aria_snapshot": null
                },
                {
                    "scope": "scenario",
                    "keyword": "Then",
                    "phase": "Then",
                    "text": format!("the queue header displays \"{heading}\""),
                    "line": 12,
                    "status": "PASS",
                    "actions": [],
                    "assertions": [
                        {
                            "kind": "expectVisibleByRole",
                            "expected": { "role": "heading", "name": heading },
                            "observed": { "visible": true, "text": heading },
                            "passed": true
                        }
                    ],
                    "screenshots": [p1],
                    "aria_snapshot": format!("- main:\n  - heading \"{heading}\" [level=1]")
                },
                {
                    "scope": "scenario",
                    "keyword": "And",
                    "phase": "Then",
                    "text": "the visible ticket count is 1",
                    "line": 13,
                    "status": "PASS",
                    "actions": [],
                    "assertions": [
                        {
                            "kind": "expectFocusedByRole",
                            "expected": { "role": "button", "name": "Filter", "focused": true },
                            "observed": { "count": 1, "focused": true, "activeTag": "button", "activeAriaLabel": null },
                            "passed": true
                        },
                        {
                            "kind": "expectElementCount",
                            "expected": { "role": "listitem", "name": null, "exact": false, "count": 1 },
                            "observed": 1,
                            "passed": true
                        }
                    ],
                    "screenshots": [p2],
                    "aria_snapshot": "- main:\n  - list:\n    - listitem \"T-101\""
                }
            ],
            "axe": {
                "ran": true,
                "serious_or_critical_violations": 0,
                "total_violations": 0,
                "violations": []
            },
            "console_errors": [],
            "page_errors": [],
            "unexpected_http_statuses": [],
            "failed_requests": [],
            "dangling_requests": [],
            "network_trace": [
                {
                    "method": "GET",
                    "url": "http://127.0.0.1:4173/api/alpha/tickets?token=[REDACTED]",
                    "status": 200,
                    "request_headers": {
                        "cookie": "[REDACTED]",
                        "x-csrf-token": "[REDACTED]"
                    },
                    "response_headers": {
                        "content-type": "application/json"
                    }
                }
            ],
            "diagnostic": null
        })
    };

    let build_valid_evidence = |f_sha: &str, t_sha: &str| -> serde_json::Value {
        serde_json::json!({
            "schema_version": "1.0",
            "mode": "portal-browser",
            "portal": "intake-portal",
            "base_url": "http://127.0.0.1:4173",
            "feature_file": feature_rel,
            "feature_sha256": f_sha,
            "tree_sha256": t_sha,
            "started_at": "2026-12-12T10:00:00Z",
            "finished_at": "2026-12-12T10:00:05Z",
            "status": "PASS",
            "scenarios": [
                make_scenario_json("Pending", "Pending tickets", 17, "screenshots/step-3.png", "screenshots/step-4.png"),
                make_scenario_json("Closed", "Closed tickets", 18, "screenshots/s2-step-3.png", "screenshots/s2-step-4.png")
            ]
        })
    };

    let ev_json_path = ev_dir.join("evidence.json");
    let restore_clean_files = || {
        fs::write(
            &ev_json_path,
            serde_json::to_string_pretty(&build_valid_evidence(&feature_sha, &tree_sha)).unwrap(),
        )
        .expect("write valid evidence.json");
        fs::write(
            ev_dir.join("report.md"),
            "# Verification Report\n\n- Cookie: [REDACTED]\n- Authorization: Bearer [REDACTED]\n",
        )
        .expect("write clean report.md");
        let _ = fs::remove_file(ev_dir.join("trace.har"));
    };
    restore_clean_files();

    // 1. Happy path passes both directory & file target with `--check-tree`
    let clean_errs = evidence::verify_evidence(
        &ws,
        &ev_dir,
        VerifyEvidenceOptions {
            check_tree: true,
            allow_non_pass: false,
        },
    )
    .expect("verify clean evidence");
    assert!(
        clean_errs.is_empty(),
        "expected clean evidence verify, got: {clean_errs:?}"
    );

    // 2. Mutating `.feature` on disk breaks `feature_sha256` AND `tree_sha256` (`--check-tree`)
    tmp.write(feature_rel, &format!("{feature_src}\n# trailing edit\n"));
    let mutated_errs = evidence::verify_evidence(
        &ws,
        &ev_json_path,
        VerifyEvidenceOptions {
            check_tree: true,
            allow_non_pass: false,
        },
    )
    .expect("verify mutated feature");
    tmp.write(feature_rel, feature_src);
    assert!(
        has_all(&mutated_errs, &["feature_sha256 mismatch"])
            && has_all(&mutated_errs, &["tree_sha256 mismatch"]),
        "expected feature & tree sha256 mismatch, got: {mutated_errs:?}"
    );

    // 3. M4 + L8: Isolated single-mutation negative probes (killing boolean/field mutants one by one!)
    type DocMutator = Box<dyn Fn(&mut serde_json::Value)>;
    let isolated_cases: Vec<(&str, DocMutator, &[&str])> = vec![
        (
            "missing scenario",
            Box::new(|d| {
                d["scenarios"].as_array_mut().unwrap().pop();
            }),
            &["scenario count mismatch"],
        ),
        (
            "reordered scenarios",
            Box::new(|d| {
                d["scenarios"].as_array_mut().unwrap().swap(0, 1);
            }),
            &["scenario #1 header mismatch"],
        ),
        (
            "scenario title mismatch",
            Box::new(|d| {
                d["scenarios"][0]["title"] = serde_json::json!("Tampered scenario title");
            }),
            &["scenario #1 header mismatch"],
        ),
        (
            "scenario line mismatch",
            Box::new(|d| {
                d["scenarios"][0]["line"] = serde_json::json!(999);
            }),
            &["scenario #1 header mismatch"],
        ),
        (
            "scenario rule mismatch",
            Box::new(|d| {
                d["scenarios"][0]["rule"] = serde_json::json!("Wrong rule");
            }),
            &["scenario #1 header mismatch"],
        ),
        (
            "step text mismatch",
            Box::new(|d| {
                d["scenarios"][0]["steps"][2]["text"] = serde_json::json!("tampered step text");
            }),
            &["step #3 mismatch"],
        ),
        (
            "step keyword mismatch",
            Box::new(|d| {
                d["scenarios"][0]["steps"][4]["keyword"] = serde_json::json!("Then");
            }),
            &["step #5 mismatch"],
        ),
        (
            "step phase mismatch",
            Box::new(|d| {
                d["scenarios"][0]["steps"][2]["phase"] = serde_json::json!("Given");
            }),
            &["step #3 mismatch"],
        ),
        (
            "step scope mismatch",
            Box::new(|d| {
                d["scenarios"][0]["steps"][1]["scope"] = serde_json::json!("scenario");
            }),
            &["step #2 mismatch"],
        ),
        (
            "Then PASS without any mechanical assertion",
            Box::new(|d| {
                d["scenarios"][0]["steps"][3]["assertions"] = serde_json::json!([]);
            }),
            &["marked PASS without any mechanical assertion"],
        ),
        (
            "Then PASS with failed assertion",
            Box::new(|d| {
                d["scenarios"][0]["steps"][4]["assertions"][0]["passed"] = serde_json::json!(false);
            }),
            &["marked PASS despite failed assertion"],
        ),
        (
            "unsupported assertion kind (L8)",
            Box::new(|d| {
                d["scenarios"][0]["steps"][3]["assertions"][0]["kind"] =
                    serde_json::json!("inventedAssertion");
            }),
            &["has unsupported kind 'inventedAssertion'"],
        ),
        (
            "Then step with non-empty actions (reload() forbidden in Then)",
            Box::new(|d| {
                d["scenarios"][0]["steps"][3]["actions"] = serde_json::json!(["reload()"]);
            }),
            &[
                "Then-phase step #4",
                "records forbidden browser/setup action(s)",
                "Then steps must be strictly observational with empty 'actions'",
            ],
        ),
        (
            "T34 degenerate started_at 'Z' rejected",
            Box::new(|d| {
                d["started_at"] = serde_json::json!("Z");
            }),
            &["must be valid UTC RFC 3339 timestamps ending with 'Z'"],
        ),
        (
            "T34 impossible calendar date in finished_at rejected",
            Box::new(|d| {
                d["finished_at"] = serde_json::json!("2026-02-30T10:00:05Z");
            }),
            &["must be valid UTC RFC 3339 timestamps ending with 'Z'"],
        ),
        (
            "T34 finished_at preceding started_at rejected",
            Box::new(|d| {
                d["started_at"] = serde_json::json!("2026-12-12T10:00:10Z");
                d["finished_at"] = serde_json::json!("2026-12-12T10:00:05Z");
            }),
            &[
                "'finished_at' ('2026-12-12T10:00:05Z') must not precede 'started_at' ('2026-12-12T10:00:10Z')",
            ],
        ),
        (
            "When PASS without browser action in portal-browser mode (L8)",
            Box::new(|d| {
                d["scenarios"][0]["steps"][2]["actions"] = serde_json::json!([]);
            }),
            &[
                "When-phase step #3",
                "marked PASS without recording any browser UI action",
            ],
        ),
        (
            "When PASS with only allowHttpStatus in actions (M5/L8)",
            Box::new(|d| {
                d["scenarios"][0]["steps"][2]["actions"] =
                    serde_json::json!(["allowHttpStatus(403)"]);
            }),
            &[
                "When-phase step #3",
                "marked PASS without recording any browser UI action",
            ],
        ),
        (
            "Then PASS without PNG screenshot",
            Box::new(|d| {
                d["scenarios"][0]["steps"][3]["screenshots"] = serde_json::json!([]);
            }),
            &["marked PASS without a PNG screenshot"],
        ),
        (
            "screenshot path traversal",
            Box::new(|d| {
                d["scenarios"][0]["steps"][3]["screenshots"] =
                    serde_json::json!(["../outside.png"]);
            }),
            &["must be a relative '.png' path inside the evidence directory"],
        ),
        (
            "feature_file path traversal",
            Box::new(|d| {
                d["feature_file"] = serde_json::json!("../escape.feature");
            }),
            &["must be a safe relative '.feature' path inside workspace root"],
        ),
        (
            "feature_file outside declared portal (L8)",
            Box::new(|d| {
                d["portal"] = serde_json::json!("other-portal");
            }),
            &[
                "mode 'portal-browser' feature_file",
                "must reside under 'web/apps/other-portal/src/features/'",
            ],
        ),
        (
            "blank aria_snapshot on Then PASS",
            Box::new(|d| {
                d["scenarios"][0]["steps"][3]["aria_snapshot"] = serde_json::json!("   ");
            }),
            &["marked PASS without a non-empty 'aria_snapshot'"],
        ),
        (
            "axe not ran on PASS",
            Box::new(|d| {
                d["scenarios"][0]["axe"]["ran"] = serde_json::json!(false);
            }),
            &["marked PASS without running real-browser axe"],
        ),
        (
            "axe serious_or_critical_violations forged to 0 while violations[] has serious entry (L8)",
            Box::new(|d| {
                d["scenarios"][0]["axe"]["total_violations"] = serde_json::json!(1);
                d["scenarios"][0]["axe"]["serious_or_critical_violations"] = serde_json::json!(0);
                d["scenarios"][0]["axe"]["violations"] =
                    serde_json::json!([{ "id": "color-contrast", "impact": "serious" }]);
            }),
            &[
                "axe.serious_or_critical_violations (0) does not match serious/critical entries in axe.violations (1)",
            ],
        ),
        (
            "axe serious violation on PASS",
            Box::new(|d| {
                d["scenarios"][0]["axe"]["total_violations"] = serde_json::json!(1);
                d["scenarios"][0]["axe"]["serious_or_critical_violations"] = serde_json::json!(1);
                d["scenarios"][0]["axe"]["violations"] =
                    serde_json::json!([{ "id": "button-name", "impact": "critical" }]);
            }),
            &["marked PASS despite 1 serious/critical axe"],
        ),
        (
            "console_errors non-empty on PASS",
            Box::new(|d| {
                d["scenarios"][0]["console_errors"] = serde_json::json!(["React error"]);
            }),
            &["marked PASS despite 1 console.error"],
        ),
        (
            "page_errors non-empty on PASS",
            Box::new(|d| {
                d["scenarios"][0]["page_errors"] = serde_json::json!(["TypeError: boom"]);
            }),
            &["marked PASS despite 1 uncaught pageerror"],
        ),
        (
            "unexpected_http_statuses non-empty on PASS",
            Box::new(|d| {
                d["scenarios"][0]["unexpected_http_statuses"] = serde_json::json!([{ "method": "GET", "url": "http://127.0.0.1:4173/api/x", "status": 403 }]);
            }),
            &["marked PASS despite 1 unexpected HTTP error"],
        ),
        (
            "failed_requests non-empty on PASS (H1.3)",
            Box::new(|d| {
                d["scenarios"][0]["failed_requests"] =
                    serde_json::json!(["POST http://127.0.0.1:4173/api/x (ERR_FAILED)"]);
            }),
            &["marked PASS despite 1 failed network request"],
        ),
        (
            "dangling_requests non-empty on PASS (H1.3)",
            Box::new(|d| {
                d["scenarios"][0]["dangling_requests"] =
                    serde_json::json!(["POST http://127.0.0.1:4173/api/slow"]);
            }),
            &["marked PASS despite 1 dangling in-flight network request"],
        ),
        (
            "HTTP 503 in network_trace on PASS",
            Box::new(|d| {
                d["scenarios"][0]["network_trace"][0]["status"] = serde_json::json!(503);
            }),
            &["marked PASS despite HTTP 503"],
        ),
        (
            "LA unallowlisted HTTP 422 in network_trace on PASS",
            Box::new(|d| {
                d["scenarios"][0]["network_trace"][0]["status"] = serde_json::json!(422);
            }),
            &[
                "marked PASS despite unallowlisted HTTP 422",
                "authorized via allowHttpStatus in Given or When",
            ],
        ),
        (
            "top-level status PASS while scenario #2 is FAIL",
            Box::new(|d| {
                d["scenarios"][1]["status"] = serde_json::json!("FAIL");
                d["scenarios"][1]["steps"][3]["status"] = serde_json::json!("FAIL");
                d["scenarios"][1]["steps"][3]["assertions"][0]["passed"] = serde_json::json!(false);
                d["scenarios"][1]["steps"][4]["status"] = serde_json::json!("SKIPPED");
                d["scenarios"][1]["steps"][4]["assertions"] = serde_json::json!([]);
            }),
            &["top-level status is PASS while one or more scenarios did not PASS"],
        ),
    ];

    for (case_label, mutate_fn, expected_needles) in isolated_cases {
        let mut doc = build_valid_evidence(&feature_sha, &tree_sha);
        mutate_fn(&mut doc);
        fs::write(&ev_json_path, serde_json::to_string_pretty(&doc).unwrap())
            .expect("write mutated doc");
        let errs = evidence::verify_evidence(&ws, &ev_json_path, VerifyEvidenceOptions::default())
            .expect("verify mutated doc");
        assert!(
            has_all(&errs, expected_needles),
            "case '{case_label}' expected {expected_needles:?}, got: {errs:?}"
        );
    }

    // Corrupt PNG bytes probe
    {
        restore_clean_files();
        fs::write(ev_dir.join("screenshots/step-3.png"), b"NOT_A_PNG").expect("corrupt png");
        let errs = evidence::verify_evidence(&ws, &ev_json_path, VerifyEvidenceOptions::default())
            .expect("verify corrupt png");
        fs::write(ev_dir.join("screenshots/step-3.png"), valid_png).expect("restore png");
        assert!(
            has_all(&errs, &["is not a valid PNG file"]),
            "got: {errs:?}"
        );
    }

    // 4. Invalid `SKIPPED` ordering & missing step detection
    {
        let mut doc = build_valid_evidence(&feature_sha, &tree_sha);
        doc["status"] = serde_json::json!("INCONCLUSIVE");
        doc["scenarios"][0]["status"] = serde_json::json!("INCONCLUSIVE");
        doc["scenarios"][0]["steps"][0]["status"] = serde_json::json!("SKIPPED");
        doc["scenarios"][0]["steps"].as_array_mut().unwrap().pop();
        fs::write(&ev_json_path, serde_json::to_string_pretty(&doc).unwrap()).unwrap();
        let errs = evidence::verify_evidence(
            &ws,
            &ev_json_path,
            VerifyEvidenceOptions {
                check_tree: false,
                allow_non_pass: true,
            },
        )
        .expect("verify skipped & step count");
        assert!(
            has_all(&errs, &["step count mismatch"])
                && has_all(
                    &errs,
                    &["is marked SKIPPED without a preceding FAIL/BLOCKED/INCONCLUSIVE step"]
                ),
            "got: {errs:?}"
        );
    }

    // 5. Well-formed `INCONCLUSIVE` fails default gate (`PASS required`) but succeeds with `allow_non_pass: true`
    {
        restore_clean_files();
        let mut doc = build_valid_evidence(&feature_sha, &tree_sha);
        doc["status"] = serde_json::json!("INCONCLUSIVE");
        doc["scenarios"][0]["status"] = serde_json::json!("INCONCLUSIVE");
        doc["scenarios"][0]["steps"][3]["status"] = serde_json::json!("INCONCLUSIVE");
        doc["scenarios"][0]["steps"][3]["assertions"] = serde_json::json!([]);
        doc["scenarios"][0]["steps"][4]["status"] = serde_json::json!("SKIPPED");
        doc["scenarios"][0]["steps"][4]["assertions"] = serde_json::json!([]);
        fs::write(&ev_json_path, serde_json::to_string_pretty(&doc).unwrap()).unwrap();

        let default_errs =
            evidence::verify_evidence(&ws, &ev_json_path, VerifyEvidenceOptions::default())
                .expect("default gate on inconclusive");
        assert!(
            has_all(&default_errs, &["did not pass (status 'INCONCLUSIVE')"]),
            "got: {default_errs:?}"
        );

        let allowed_errs = evidence::verify_evidence(
            &ws,
            &ev_json_path,
            VerifyEvidenceOptions {
                check_tree: true,
                allow_non_pass: true,
            },
        )
        .expect("allow_non_pass on inconclusive");
        assert!(
            allowed_errs.is_empty(),
            "well-formed INCONCLUSIVE must pass with allow_non_pass=true, got: {allowed_errs:?}"
        );
    }

    // 6. L1: Secret-leak detection across `evidence.json`, `report.md`, and `trace.har`
    //    (including mid-line multi-cookie `Cookie: [REDACTED]; bff_session=leaked` and HAR queryString/URL tokens!)
    {
        restore_clean_files();
        let mut doc = build_valid_evidence(&feature_sha, &tree_sha);
        doc["scenarios"][0]["network_trace"][0]["request_headers"]["x-csrf-token"] =
            serde_json::json!("raw-csrf-secret-value");
        fs::write(&ev_json_path, serde_json::to_string_pretty(&doc).unwrap()).unwrap();
        fs::write(
            ev_dir.join("report.md"),
            "Leaked token eyJhbGciOiJFZERTQSJ9.eyJzdWIiOiJvcGVyYXRvci0xIn0.c2lnbmF0dXJlX2J5dGVz\nMidline dump (Cookie: [REDACTED]; bff_session=second_cookie_leaked)\n",
        )
        .unwrap();
        fs::write(
            ev_dir.join("trace.har"),
            r#"{"log":{"entries":[{"request":{"url":"http://127.0.0.1:4173/cb?token=raw_url_tok","queryString":[{"name":"code","value":"raw_oauth_code"}],"headers":[{"name":"Authorization","value":"Bearer top_secret_token"}],"cookies":[{"name":"bff_session","value":"raw_har_cookie"}]}}]}}"#,
        )
        .unwrap();

        let secret_errs = evidence::verify_evidence(&ws, &ev_dir, VerifyEvidenceOptions::default())
            .expect("verify leaked secrets");
        for needles in [
            &["network_trace contains unredacted 'x-csrf-token'"][..],
            &["report.md", "unredacted JWT token ('eyJ...')"],
            &["report.md", "unredacted 'Cookie' header value"],
            &["trace.har", "unredacted 'token' URL query parameter"],
            &[
                "trace.har",
                "unredacted HAR request queryString parameter 'code'",
            ],
            &["trace.har", "unredacted HAR request header 'Authorization'"],
            &["trace.har", "unredacted HAR request cookie 'bff_session'"],
        ] {
            assert!(
                has_all(&secret_errs, needles),
                "missing secret leak error {needles:?}, got: {secret_errs:?}"
            );
        }
        let _ = fs::remove_file(ev_dir.join("trace.har"));
    }

    // 7. Additional T5 boundary probes: JSON-escaped newline/tab/unicode and non-word-boundary secrets
    {
        // (7a) JWT immediately after `\n` inside serialized JSON string (`\neyJ...` in raw file bytes)
        restore_clean_files();
        let mut doc = build_valid_evidence(&feature_sha, &tree_sha);
        doc["scenarios"][0]["steps"][3]["aria_snapshot"] = serde_json::json!(
            "- text:\neyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0NTY3OCJ9.signature12345"
        );
        fs::write(&ev_json_path, serde_json::to_string_pretty(&doc).unwrap()).unwrap();
        let errs_newline_jwt =
            evidence::verify_evidence(&ws, &ev_dir, VerifyEvidenceOptions::default())
                .expect("verify newline jwt in aria_snapshot");
        assert!(
            has_all(
                &errs_newline_jwt,
                &["evidence.json", "unredacted JWT token ('eyJ...')"]
            ),
            "expected JWT immediately after \\n in JSON string to fail, got: {errs_newline_jwt:?}"
        );

        // (7b) Unicode-escaped JWT (`\u0065yJ...` in raw JSON / HAR bytes)
        restore_clean_files();
        let mut unicode_doc = build_valid_evidence(&feature_sha, &tree_sha);
        unicode_doc["scenarios"][0]["steps"][3]["aria_snapshot"] =
            serde_json::json!("- text: __UNICODE_JWT_PROBE__");
        let unicode_jwt_raw = serde_json::to_string_pretty(&unicode_doc).unwrap().replace(
            "__UNICODE_JWT_PROBE__",
            "\\u0065yJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0NTY3OCJ9.signature12345",
        );
        assert!(
            unicode_jwt_raw.contains("\\u0065yJhbGci") && !unicode_jwt_raw.contains("eyJhbGci"),
            "raw JSON on disk must contain \\u0065yJ escape, not literal eyJ"
        );
        fs::write(&ev_json_path, unicode_jwt_raw).unwrap();
        let errs_unicode_jwt =
            evidence::verify_evidence(&ws, &ev_dir, VerifyEvidenceOptions::default())
                .expect("verify unicode-escaped jwt");
        assert!(
            has_all(
                &errs_unicode_jwt,
                &["evidence.json", "unredacted JWT token ('eyJ...')"]
            ),
            "expected Unicode-escaped JWT (\\u0065yJ...) to fail, got: {errs_unicode_jwt:?}"
        );

        // (7c) Concatenated JWT without leading word boundary (`prefix_eyJ...`)
        restore_clean_files();
        let mut doc = build_valid_evidence(&feature_sha, &tree_sha);
        doc["scenarios"][0]["steps"][3]["aria_snapshot"] = serde_json::json!(
            "- text: prefix_eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0NTY3OCJ9.signature12345"
        );
        fs::write(&ev_json_path, serde_json::to_string_pretty(&doc).unwrap()).unwrap();
        let errs_concat_jwt =
            evidence::verify_evidence(&ws, &ev_dir, VerifyEvidenceOptions::default())
                .expect("verify concatenated jwt");
        assert!(
            has_all(
                &errs_concat_jwt,
                &["evidence.json", "unredacted JWT token ('eyJ...')"]
            ),
            "expected concatenated JWT (prefix_eyJ...) to fail, got: {errs_concat_jwt:?}"
        );

        // (7d) Sensitive headers (`Cookie:` and `Authorization: Bearer ...`) immediately after `\n` in a JSON string
        restore_clean_files();
        let mut doc = build_valid_evidence(&feature_sha, &tree_sha);
        doc["scenarios"][0]["diagnostic"] = serde_json::json!(
            "trace:\nCookie: bff_session=rawsecret123\nAuthorization: Bearer rawbearer456"
        );
        fs::write(&ev_json_path, serde_json::to_string_pretty(&doc).unwrap()).unwrap();
        let errs_newline_header =
            evidence::verify_evidence(&ws, &ev_dir, VerifyEvidenceOptions::default())
                .expect("verify newline Cookie/Authorization in diagnostic");
        assert!(
            has_all(
                &errs_newline_header,
                &["evidence.json", "unredacted 'Cookie' header value"]
            ) && has_all(
                &errs_newline_header,
                &["evidence.json", "unredacted 'Authorization' credential"]
            ),
            "expected sensitive headers after \\n in JSON string to fail, got: {errs_newline_header:?}"
        );
        // Deduplication check: Cookie finding should appear once for evidence.json, not duplicated across raw + decoded passes
        let cookie_err_count = errs_newline_header
            .iter()
            .filter(|e| {
                e.contains("unredacted 'Cookie' header value")
                    || e.contains("unredacted 'cookie' header value")
            })
            .count();
        assert_eq!(
            cookie_err_count, 1,
            "expected deduplicated Cookie secret diagnostic, got: {errs_newline_header:?}"
        );

        // (7e) Malformed `.har` JSON with raw `\n`-escaped Cookie/JWT + recursive nested `.json` object/array sensitive keys
        restore_clean_files();
        fs::write(
            ev_dir.join("broken.har"),
            "{ malformed har \"dump\": \"trace:\\nCookie: bff_session=raw_in_broken\\neyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0NTY3OCJ9.signature12345\"",
        )
        .unwrap();
        fs::write(
            ev_dir.join("nested.json"),
            r#"{"meta":{"nested":{"X-CSRF-Token":"\u0072aw_csrf","Set-Cookie":["bff_session=raw_arr_cookie"]}}}"#,
        )
        .unwrap();
        let errs_broken_har =
            evidence::verify_evidence(&ws, &ev_dir, VerifyEvidenceOptions::default())
                .expect("verify malformed har and nested json");
        let _ = fs::remove_file(ev_dir.join("broken.har"));
        let _ = fs::remove_file(ev_dir.join("nested.json"));
        for needles in [
            &["broken.har", "malformed JSON"][..],
            &["broken.har", "unredacted 'Cookie' header value"],
            &["broken.har", "unredacted JWT token ('eyJ...')"],
            &["nested.json", "unredacted 'X-CSRF-Token' field"],
            &["nested.json", "unredacted 'Set-Cookie' field"],
        ] {
            assert!(
                has_all(&errs_broken_har, needles),
                "expected {needles:?}, got: {errs_broken_har:?}"
            );
        }

        // (7f) L5 fail-closed checks: unlisted extension + non-UTF-8 bytes, fake `.png` hiding secret,
        //      symlink rejection, `"csrf_token"` / `"csrf"` JSON body fields, `session_state` query param,
        //      and literal `\u0065yJ` / `%65yJ` in plain `.md` / `.txt` files
        restore_clean_files();
        let mut non_utf8_payload = vec![0xffu8, 0xfeu8, b' '];
        non_utf8_payload
            .extend_from_slice(b"http://127.0.0.1:4173/cb?session_state=raw_oidc_session_state\n");
        fs::write(ev_dir.join("raw-capture.bin"), &non_utf8_payload).unwrap();
        fs::write(
            ev_dir.join("screenshots/steganography.png"),
            b"FAKE_PNG\nCookie: bff_session=hidden_in_fake_png\n",
        )
        .unwrap();
        fs::write(
            ev_dir.join("csrf-body.har"),
            r#"{"log":{"entries":[{"response":{"content":{"text":"{\"authenticated\":true,\"csrf_token\":\"raw_har_csrf_tok\",\"csrf\":\"raw_csrf_short\"}"}}}]}}"#,
        )
        .unwrap();
        fs::write(
            ev_dir.join("encoded-jwt.txt"),
            "escaped: \\u0065yJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0NTY3OCJ9.signature12345\n",
        )
        .unwrap();
        fs::write(
            ev_dir.join("percent-jwt.log"),
            "url: %65yJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0NTY3OCJ9.signature12345\n",
        )
        .unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(ev_dir.join("report.md"), ev_dir.join("linked-report.md"))
            .unwrap();

        let errs_l5 = evidence::verify_evidence(&ws, &ev_dir, VerifyEvidenceOptions::default())
            .expect("verify L5 fail-closed probes");
        let _ = fs::remove_file(ev_dir.join("raw-capture.bin"));
        let _ = fs::remove_file(ev_dir.join("screenshots/steganography.png"));
        let _ = fs::remove_file(ev_dir.join("csrf-body.har"));
        let _ = fs::remove_file(ev_dir.join("encoded-jwt.txt"));
        let _ = fs::remove_file(ev_dir.join("percent-jwt.log"));
        let _ = fs::remove_file(ev_dir.join("linked-report.md"));

        for needles in [
            &[
                "raw-capture.bin",
                "unredacted 'session_state' URL query parameter",
            ][..],
            &["steganography.png", "is not a valid PNG file"],
            &["steganography.png", "unredacted 'Cookie' header value"],
            &["csrf-body.har", "unredacted 'csrf_token' field"],
            &["csrf-body.har", "unredacted 'csrf' field"],
            &["encoded-jwt.txt", "unredacted JWT token ('eyJ...')"],
            &["percent-jwt.log", "unredacted JWT token ('eyJ...')"],
        ] {
            assert!(
                has_all(&errs_l5, needles),
                "expected L5 fail-closed error {needles:?}, got: {errs_l5:?}"
            );
        }
        #[cfg(unix)]
        assert!(
            has_all(
                &errs_l5,
                &["linked-report.md", "symbolic links are forbidden"]
            ),
            "expected symlink inside evidence dir to be rejected, got: {errs_l5:?}"
        );

        // (7f-bis) R2-L2 HAR postData.params and form-encoded postData.text at index 0
        restore_clean_files();
        fs::write(
            ev_dir.join("post-params.har"),
            r#"{"log":{"entries":[{"request":{"postData":{"mimeType":"application/x-www-form-urlencoded","params":[{"name":"csrf_token","value":"raw_param_csrf"},{"name":"password","value":"raw_param_pw"}],"text":"token=raw_form_tok&session_state=raw_form_state"}}}]}}"#,
        )
        .unwrap();
        fs::write(
            ev_dir.join("leading-form.txt"),
            "access_token=raw_leading_access_tok\ncode=raw_leading_code&state=raw_leading_state\n",
        )
        .unwrap();
        let errs_r2_l2 = evidence::verify_evidence(&ws, &ev_dir, VerifyEvidenceOptions::default())
            .expect("verify R2-L2 HAR postData.params and form postData.text");
        let _ = fs::remove_file(ev_dir.join("post-params.har"));
        let _ = fs::remove_file(ev_dir.join("leading-form.txt"));
        for needles in [
            &[
                "post-params.har",
                "unredacted HAR request postData parameter 'csrf_token'",
            ][..],
            &[
                "post-params.har",
                "unredacted HAR request postData parameter 'password'",
            ],
            &[
                "post-params.har",
                "unredacted HAR request postData.text parameter 'token'",
            ],
            &[
                "post-params.har",
                "unredacted HAR request postData.text parameter 'session_state'",
            ],
            &["leading-form.txt", "'access_token'"],
            &["leading-form.txt", "'code'"],
            &["leading-form.txt", "'state'"],
        ] {
            assert!(
                has_all(&errs_r2_l2, needles),
                "expected R2-L2 secret error {needles:?}, got: {errs_r2_l2:?}"
            );
        }

        // (7f-ter) R3-L5 multipart/form-data sensitive fields in HAR and raw logs
        restore_clean_files();
        fs::write(
            ev_dir.join("multipart-leak.har"),
            r#"{"log":{"entries":[{"request":{"postData":{"mimeType":"multipart/form-data; boundary=----B1","text":"------B1\r\nContent-Disposition: form-data; name=\"csrf_token\"\r\n\r\nraw_mp_har_csrf\r\n------B1\r\nContent-Disposition: form-data; name=\"note\"\r\n\r\npublic_note\r\n------B1--"}}}]}}"#,
        )
        .unwrap();
        fs::write(
            ev_dir.join("multipart-escaped.log"),
            "dump: \"------B1\\r\\nContent-Disposition: form-data; name=\\\"password\\\"\\r\\nContent-Type: text/plain\\r\\n\\r\\nraw_mp_log_pw\\r\\n------B1--\"\n",
        )
        .unwrap();
        let errs_r3_l5 = evidence::verify_evidence(&ws, &ev_dir, VerifyEvidenceOptions::default())
            .expect("verify R3-L5 multipart secret detection");
        let _ = fs::remove_file(ev_dir.join("multipart-leak.har"));
        let _ = fs::remove_file(ev_dir.join("multipart-escaped.log"));
        for needles in [
            &[
                "multipart-leak.har",
                "unredacted 'csrf_token' multipart form-data field",
            ][..],
            &[
                "multipart-escaped.log",
                "unredacted 'password' multipart form-data field",
            ],
        ] {
            assert!(
                has_all(&errs_r3_l5, needles),
                "expected R3-L5 multipart secret error {needles:?}, got: {errs_r3_l5:?}"
            );
        }

        // (7g) Positive control: valid receipt with `[REDACTED]` (including multi-line `\nCookie: [REDACTED]\nAuthorization: Bearer [REDACTED]`) passes cleanly
        restore_clean_files();
        let mut doc = build_valid_evidence(&feature_sha, &tree_sha);
        doc["scenarios"][0]["steps"][3]["aria_snapshot"] =
            serde_json::json!("- heading \"Catalogue\" [level=1]\n- text:\n[REDACTED]");
        doc["scenarios"][0]["diagnostic"] = serde_json::json!(
            "trace:\nCookie: [REDACTED]\nAuthorization: Bearer [REDACTED]\nnext: ok"
        );
        fs::write(&ev_json_path, serde_json::to_string_pretty(&doc).unwrap()).unwrap();
        let errs_redacted_control =
            evidence::verify_evidence(&ws, &ev_dir, VerifyEvidenceOptions::default())
                .expect("verify redacted positive control");
        assert!(
            errs_redacted_control.is_empty(),
            "expected clean [REDACTED] receipt to pass [OK] evidence verify, got: {errs_redacted_control:?}"
        );
    }
}

#[test]
fn cross_language_ts_rust_tree_sha256_parity_with_and_without_sibling_manifests() {
    let tmp = TempWorkspace::new("tree-sha-parity");
    seed_valid_workspace(&tmp);
    tmp.write(
        "project.toml",
        r#"[project]
name = "sample-domain"
display_name = "Sample Domain"
description = "Cross-language tree_sha256 parity test."
kb_root = "kb"
profile = "kit/kb-profile/profile.toml"
contracts_root = "contracts"
web_root = "web"
kit_root = "kit"

[contexts.alpha]
code = "ALP"
display_name = "Alpha"
has_http = true
publishes_events = true

[taxonomy]
shared_owner = "shared"
general_code = "GEN"
topic_tags = ["intake"]
"#,
    );

    // Populate regular files plus artifact directories BOTH with and without sibling package.json
    tmp.write(
        "contracts/refusals.yaml",
        "version: \"1.0\"\nrefusals: {}\n",
    );
    tmp.write("contracts/http/alpha.openapi.yaml", "openapi: \"3.1.0\"\n");
    tmp.write(
        "web/apps/portal-a/src/App.tsx",
        "export function App() { return null; }\n",
    );
    tmp.write("web/apps/portal-a/src/a-file.ts", "export const a = 1;\n");
    tmp.write(
        "web/apps/portal-a/src/_underscore.ts",
        "export const u = 1;\n",
    );
    tmp.write(
        "web/nested-no-pkg/dist/ignored.js",
        "must be skipped without package.json",
    );
    tmp.write(
        "web/nested-no-pkg/node_modules/pkg/index.js",
        "must be skipped without package.json",
    );
    tmp.write(
        "web/nested-no-pkg/coverage/lcov.info",
        "must be skipped without package.json",
    );
    tmp.write("web/nested-no-pkg/.DS_Store", "ignored ds_store");

    let ws = WorkspacePaths::load(tmp.path()).expect("load workspace");
    let rust_sha = evidence::compute_workspace_tree_sha256(&ws).expect("rust tree sha256");

    let runner_mjs = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../typescript/packages/testing/bin/run-verifier.mjs");
    let probe_script = tmp.path().join("compute-sha-probe.ts");
    fs::write(
        &probe_script,
        format!(
            "import {{ computeTreeSha256 }} from '@kit/testing/gherkin-spec';\nprocess.stdout.write(computeTreeSha256({{ workspaceRoot: {} }}));\n",
            serde_json::to_string(&tmp.path().to_string_lossy()).unwrap()
        ),
    )
    .expect("write ts probe");

    let output = Command::new("node")
        .arg(&runner_mjs)
        .arg(&probe_script)
        .output()
        .expect("execute node run-verifier.mjs");
    assert!(
        output.status.success(),
        "node probe failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let ts_sha = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    assert_eq!(
        ts_sha, rust_sha,
        "TS computeTreeSha256 and Rust compute_workspace_tree_sha256 diverged!"
    );
}

#[test]
fn live_chromium_expected_422_and_anonymous_401_pass_specctl_evidence_verify() {
    let ts_testing_nm = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../typescript/packages/testing/node_modules/playwright-core");
    let ts_root_nm = Path::new(env!("CARGO_MANIFEST_DIR")).join("../typescript/node_modules");
    if !ts_testing_nm.exists() && !ts_root_nm.exists() {
        // Inside standalone extract-check before pnpm install runs in kit/typescript
        return;
    }

    let tmp = TempWorkspace::new("live-chromium-evidence-verify");
    seed_valid_workspace(&tmp);
    tmp.write(
        "project.toml",
        r#"[project]
name = "sample-domain"
display_name = "Sample Domain"
description = "Live Chromium to specctl evidence verify test."
kb_root = "kb"
profile = "kit/kb-profile/profile.toml"
contracts_root = "contracts"
web_root = "web"
kit_root = "kit"

[contexts.alpha]
code = "ALP"
display_name = "Alpha"
has_http = true
publishes_events = true

[taxonomy]
shared_owner = "shared"
general_code = "GEN"
topic_tags = ["intake"]
"#,
    );
    tmp.write(
        "contracts/refusals.yaml",
        "version: \"1.0\"\nrefusals: {}\n",
    );
    tmp.write(
        "web/apps/ops-portal/src/features/live/refusal-and-auth.feature",
        r#"# Design: UC-001
Feature: Expected refusal and anonymous session gate
  Scenario: Invalid submission displays accessible refusal alert
    Given the live queue page is open
    When the operator clicks submit invalid
    Then the refusal notice is displayed accessibly

  Scenario: Unauthenticated visitor sees workspace sign-in prompt
    Given the visitor opens the protected workspace
    When the sign-in screen finishes loading
    Then the workspace sign-in prompt is visible
"#,
    );

    let ws_root_json = serde_json::to_string(&tmp.path().to_string_lossy()).unwrap();
    let runner_script = tmp.path().join("run-live-m5-probe.ts");
    fs::write(
        &runner_script,
        format!(
            r#"import {{ createServer }} from 'node:http';
import {{ join }} from 'node:path';
import {{
  createBrowserVerificationSession,
  loadFeatureSpec,
  resolveChromiumExecutablePath,
}} from '@kit/testing/browser';

let chromiumPath = null;
try {{
  chromiumPath = resolveChromiumExecutablePath();
}} catch {{
  process.stdout.write('SKIP_NO_CHROMIUM');
  process.exit(0);
}}

const wsRoot = {ws_root_json};
const server = createServer((req, res) => {{
  const url = new URL(req.url ?? '/', 'http://127.0.0.1');
  if (req.method === 'GET' && url.pathname === '/app') {{
    res.writeHead(200, {{ 'Content-Type': 'text/html; charset=utf-8' }});
    res.end(`<!doctype html><html lang="en"><head><meta charset="utf-8" /><link rel="icon" href="data:," /><title>Queue</title><style>:root,[data-mode="light"]{{background:#fff;color:#111}}[data-mode="dark"]{{background:#121212;color:#f5f5f5}}button{{background:#1d4ed8;color:#fff;border:0;padding:8px 12px}}</style></head><body data-mode="light"><main><h1>Queue</h1><button type="button" id="b">Submit Invalid</button><div id="s"></div></main><script>document.getElementById('b').onclick=async()=>{{const r=await fetch('/api/submit',{{method:'POST'}});if(r.status===422){{const j=await r.json();const d=document.createElement('div');d.setAttribute('role','alert');d.textContent=j.message;document.getElementById('s').appendChild(d);}}}};</script></body></html>`);
    return;
  }}
  if (req.method === 'POST' && url.pathname === '/api/submit') {{
    setTimeout(() => {{
      res.writeHead(422, {{ 'Content-Type': 'application/problem+json' }});
      res.end(JSON.stringify({{ message: 'Submission refused: invalid amount' }}));
    }}, 120);
    return;
  }}
  if (req.method === 'GET' && url.pathname === '/login-gate') {{
    res.writeHead(200, {{ 'Content-Type': 'text/html; charset=utf-8' }});
    res.end(`<!doctype html><html lang="en"><head><meta charset="utf-8" /><link rel="icon" href="data:," /><title>Sign In</title><style>:root,[data-mode="light"]{{background:#fff;color:#111}}[data-mode="dark"]{{background:#121212;color:#f5f5f5}}button{{background:#1d4ed8;color:#fff;border:0;padding:8px 12px}}</style></head><body data-mode="light"><main id="g"><p>Checking...</p></main><script>(async()=>{{const r=await fetch('/auth/session');if(r.status===401){{document.getElementById('g').innerHTML='<h1>Sign in to Workspace</h1><button type="button">Continue with SSO</button>';}}}})();</script></body></html>`);
    return;
  }}
  if (req.method === 'GET' && url.pathname === '/auth/session') {{
    setTimeout(() => {{
      res.writeHead(401, {{ 'Content-Type': 'application/problem+json' }});
      res.end(JSON.stringify({{ status: 401 }}));
    }}, 80);
    return;
  }}
  res.writeHead(404);
  res.end('not found');
}});

await new Promise((r) => server.listen(0, '127.0.0.1', r));
const addr = server.address();
const baseUrl = `http://127.0.0.1:${{addr.port}}`;
try {{
  const spec = loadFeatureSpec(join(wsRoot, 'web/apps/ops-portal/src/features/live/refusal-and-auth.feature'));
  const session = createBrowserVerificationSession({{
    spec,
    mode: 'portal-browser',
    portal: 'ops-portal',
    baseUrl,
    workspaceRoot: wsRoot,
    outputDir: join(wsRoot, 'target/evidence/live-m5'),
    playwright: {{ executablePath: chromiumPath, headless: true }},
  }});
  await session.run(async (ctx) => {{
    if (ctx.step.text === 'the live queue page is open') {{
      await ctx.navigate('/app');
    }} else if (ctx.step.text === 'the operator clicks submit invalid') {{
      ctx.allowHttpStatus(422, '/api/submit');
      await ctx.clickByRole('button', {{ name: 'Submit Invalid' }});
    }} else if (ctx.step.text === 'the refusal notice is displayed accessibly') {{
      await ctx.expectVisibleByRole('alert');
      await ctx.expectTextVisible('Submission refused: invalid amount');
      await ctx.expectAxeClean();
    }} else if (ctx.step.text === 'the visitor opens the protected workspace') {{
      ctx.allowHttpStatus(401, '/auth/session');
      await ctx.navigate('/login-gate');
    }} else if (ctx.step.text === 'the sign-in screen finishes loading') {{
      await ctx.pressKey('Tab');
    }} else if (ctx.step.text === 'the workspace sign-in prompt is visible') {{
      await ctx.expectVisibleByRole('heading', {{ name: 'Sign in to Workspace' }});
      await ctx.expectVisibleByRole('button', {{ name: 'Continue with SSO' }});
      await ctx.expectAxeClean();
    }}
  }});
  process.stdout.write('RAN_LIVE_OK');
}} finally {{
  await new Promise((r) => server.close(r));
}}
"#
        ),
    )
    .expect("write live m5 probe");

    let runner_mjs = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../typescript/packages/testing/bin/run-verifier.mjs");
    let output = Command::new("node")
        .arg(&runner_mjs)
        .arg(&runner_script)
        .output()
        .expect("run live m5 probe");
    assert!(
        output.status.success(),
        "live m5 probe failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    if stdout.contains("SKIP_NO_CHROMIUM") {
        return;
    }
    assert!(
        stdout.contains("RAN_LIVE_OK"),
        "unexpected stdout: {stdout}"
    );

    let ws = WorkspacePaths::load(tmp.path()).expect("load workspace");
    let errs = evidence::verify_evidence(
        &ws,
        &tmp.path().join("target/evidence/live-m5"),
        VerifyEvidenceOptions {
            check_tree: true,
            allow_non_pass: false,
        },
    )
    .expect("verify live m5 evidence");
    assert!(
        errs.is_empty(),
        "expected live Chromium 422 + 401 PASS receipt to pass specctl evidence verify --check-tree, got: {errs:?}"
    );
}

#[test]
fn tui_root_enforces_traceability_and_service_isolation() {
    let tmp = TempWorkspace::new("tui-governance");
    seed_valid_workspace(&tmp);

    // Register tui_root alongside services_root in synthetic project.toml
    let proj_path = tmp.path().join("project.toml");
    let proj_src = fs::read_to_string(&proj_path).unwrap();
    let updated = proj_src.replace(
        "kit_root = \"kit\"",
        "tui_root = \"tui\"\nservices_root = \"services\"\nkit_root = \"kit\"",
    );
    fs::write(&proj_path, updated).unwrap();

    // Minimal services/crates layout for alpha and beta so invariants passes
    for ctx in ["alpha", "beta"] {
        for layer in ["domain", "application", "infra"] {
            tmp.write(
                &format!("services/crates/{ctx}-{layer}/Cargo.toml"),
                &format!(
                    "[package]\nname = \"{ctx}-{layer}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n"
                ),
            );
        }
        if ctx == "alpha" {
            tmp.write(
                "services/crates/alpha-presentation/Cargo.toml",
                "[package]\nname = \"alpha-presentation\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
            );
        }
    }
    tmp.write(
        "services/crates/alpha-domain/src/lib.rs",
        "//! @implements BR-ALP-001, UC-001\n#[test] fn t1() {}\n#[test] fn t2() {}\n",
    );
    tmp.write(
        "services/crates/beta-application/src/lib.rs",
        "//! @implements BET-R001\n",
    );

    // 1. Valid TUI module referencing UC-001 and zero service dependencies
    tmp.write(
        "tui/Cargo.toml",
        "[package]\nname = \"demo-tui\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
    );
    tmp.write(
        "tui/src/lib.rs",
        "//! @implements UC-001\npub fn run() {}\n",
    );

    let ws = WorkspacePaths::load(tmp.path()).expect("load workspace");
    let report = trace::check_traceability(&ws).expect("trace");
    assert!(
        report.errors.is_empty(),
        "trace errors: {:?}",
        report.errors
    );
    assert_eq!(report.tui_modules_scanned, 1);
    assert_eq!(
        report.coverage["UC-001"].tui_modules,
        vec!["tui/src/lib.rs"]
    );

    let inv_ok = invariants::check_invariants(&ws).expect("invariants");
    assert!(inv_ok.is_empty(), "invariants errors: {inv_ok:?}");

    // 2. Unknown spec ID in tui/ caught by trace, and service dependency caught by invariants
    tmp.write(
        "tui/src/bad.rs",
        "//! @implements UC-999\npub fn bad() {}\n",
    );
    tmp.write(
        "tui/Cargo.toml",
        "[package]\nname = \"demo-tui\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[dependencies]\nalpha-domain = { path = \"../services/crates/alpha-domain\" }\n",
    );

    let report_bad = trace::check_traceability(&ws).expect("trace bad");
    assert!(
        report_bad
            .errors
            .iter()
            .any(|e| e.contains("tui/src/bad.rs") && e.contains("UC-999")),
        "expected unknown ID error, got: {:?}",
        report_bad.errors
    );

    let inv_bad = invariants::check_invariants(&ws).expect("invariants bad");
    assert!(
        inv_bad
            .iter()
            .any(|e| e.contains("must not depend on service context crate 'alpha-domain'")),
        "expected context crate error, got: {inv_bad:?}"
    );
    assert!(
        inv_bad
            .iter()
            .any(|e| e.contains("must not reference services path dependency")),
        "expected services path dep error, got: {inv_bad:?}"
    );
}
