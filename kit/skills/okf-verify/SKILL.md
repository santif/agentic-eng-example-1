---
name: okf-verify
description: "Human sign-off coordinator (invoked ONLY when a human reviewer explicitly asks via flow or /okf-verify to audit and sign off <kb_root>/ documents): assemble a review packet and stamp human:<id> verification (and optional status: stable promotion) strictly after explicit human approval. Never auto-invoked by automated tracks."
---

# OKF Verify

Coordinate interactive human sign-off for documents in `<kb_root>/`.

## Entry Contract

- **Human-initiated only:** Never auto-chain `okf-verify` inside `fix-bug`,
  `safe-refactor`, `open-pr`, `triage-ci`, or `release`, and only run it after
  `add-requirement` when a human reviewer explicitly asks to review and stamp
  documents.

## Governance Rules

- An AI agent MUST NEVER self-stamp `verified: { by: "human:<id>", ... }` or
  promote a document to `status: stable` without explicit human approval in the
  current session.
- Machine attestation belongs to the `attest` skill and CI. It never appears in
  `verified:` entries and never sets `status: stable`.

## Inputs to Read

1. Inspect current verification coverage:

```sh
cargo run --quiet --package specctl -- okf status --verbose
```

2. Identify candidate documents (`draft`, or stale `verified`).

## Procedure

1. **Assemble a concise review packet** for the requested document(s) or group:
   - File path, document type, current `status`, `generated`, and existing `verified` entry (if any).
   - Summary of key statements, boundary `# Examples`, traceability links, and whether deterministic attestation receipts pass (`specctl attest verify`).
   - Exact diff since last verification (if modifying an existing document).
2. **Present the packet and wait for explicit confirmation:**
   - Ask the human reviewer to confirm:
     - Their reviewer identifier (`human:<id>`).
     - Which exact files are approved.
     - Whether approved files should remain `status: draft` or be promoted to `status: stable`.
3. **Preview with `--dry-run`, then stamp approved targets only:**
   - Ensure no target carries a stale `verified:` entry (`verified.at <= generated.at`); strip stale entries first or `okf stamp` will reject the file.

```sh
cargo run --quiet --package specctl -- okf stamp \
  --by "human:<id>" \
  --status stable \
  --dry-run \
  <approved-paths...>
```

Run without `--dry-run` only for the paths explicitly approved by the human.
4. **Update `<kb_root>/log.md`, commit, and refresh receipts if `status:` or `HEAD` changed:**
   - Record the review/promotion in `<kb_root>/log.md` if appropriate.
   - Promoting `status: draft` -> `status: stable` updates SHA-256 hashes on any
     document referenced in `# Specification` of an `Attested Computation`
     (`Business Rule`, `Use Case`, `Reaction Catalog`, `Requirement Set`,
     `Architecture Decision`, `Overview`, or `Attested Computation` itself), and
     creating a new commit advances `HEAD` (invalidating
     `specctl attest verify --strict-commit` on prior receipts). Commit the
     approved stamps cleanly and refresh clean-tree receipts afterwards:
     - With local Docker: `rm -rf target/receipts && make up && make attest-all && make down`.
     - Without local Docker: `make attest-rules && cargo run --quiet --package specctl -- attest verify --kind rule --strict-commit` locally, and verify the full `attestations` job in remote CI after pushing.

## Verification Gate

```sh
cargo run --quiet --package specctl -- okf check
cargo run --quiet --package specctl -- profile check
cargo run --quiet --package specctl -- okf status
```
