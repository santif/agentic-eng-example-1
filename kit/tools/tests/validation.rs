use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use specctl::config::WorkspacePaths;
use specctl::{contracts, extract, okf, profile};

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

    // Machine actor cannot promote to stable
    let err = okf::stamp_targets(
        &ws,
        "process:specctl-attester",
        Some("2026-12-10T10:05:00Z"),
        Some("stable"),
        false,
        std::slice::from_ref(&rule_path),
    )
    .expect_err("process actor must not set status stable");
    assert!(err.to_string().contains("human:"));

    // Machine actor stamps verified without promoting status
    okf::stamp_targets(
        &ws,
        "process:specctl-attester",
        Some("2026-12-10T10:05:00Z"),
        None,
        false,
        std::slice::from_ref(&rule_path),
    )
    .expect("machine stamp");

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
verified: { by: "process:attester", at: "2026-12-10T09:59:00Z" }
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
            .any(|e| e.contains("unexpected additional property")),
        "expected additionalProperties error, got: {errs:?}"
    );
}
