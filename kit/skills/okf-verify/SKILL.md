---
name: okf-verify
description: >-
  Prepare an interactive human review packet for OKF v0.3 knowledge bundle
  documents and stamp human:<id> verification (and optional status: stable
  promotion) only after explicit human approval. Use when a human reviewer
  wants to audit and sign off draft or machine-verified KB documents.
---

# OKF Verify

Coordinate interactive human sign-off for documents in `<kb_root>/`.

## Governance Rules

- An AI agent MUST NEVER self-stamp `verified: { by: "human:<id>", ... }` or
  promote a document to `status: stable` without explicit human approval in the
  current session.
- Deterministic machine attestation (`process:specctl-attester`) belongs to the
  `attest` skill and never sets `status: stable`.

## Inputs to Read

1. Inspect current verification coverage:

```sh
cargo run --quiet --package specctl -- okf status --verbose
```

2. Identify candidate documents (`draft`, stale `verified`, or `process:`-verified awaiting human promotion).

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
4. **Update `<kb_root>/log.md`** with the review/promotion record if appropriate.

## Verification Gate

```sh
cargo run --quiet --package specctl -- okf check
cargo run --quiet --package specctl -- profile check
cargo run --quiet --package specctl -- okf status
```
