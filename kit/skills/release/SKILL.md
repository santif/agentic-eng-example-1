---
name: release
description: "Clean-trunk release verification and tagging workflow orchestrated via flow (or explicit /release): verify clean synced trunk, green CI, full DoD, distroless production builds without dev-only features/binaries, and clean-tree OKF §10 attestation receipts; assemble traceable release notes from <kb_root>/log.md and git history; and require explicit human approval before creating or pushing a SemVer vX.Y.Z tag. Never sneaks KB or code edits into a release."
---

# Release

Execute a reproducible, audited release from a clean trunk commit without
ad-hoc specification or code edits.

## Entry Contract

- Selected by `flow` (or explicit `/release`) when cutting or verifying a
  release from trunk (`main`, unless the user specifies another release branch).
- **Zero-mutation rule on code and KB:** Never fix domain bugs, edit
  `<kb_root>/` documents, regenerate contracts, or patch tests inside `release`.
  If any pre-flight, build, or attestation gate fails, **abort the release** and
  route through `triage-ci`, `fix-bug`, or `add-requirement` via normal PR flow.
- **Governance separation:** Uses `attest` (`--strict-commit`) for machine
  receipts only; never self-stamps `human:<id>` (`okf-verify`). If human
  `status: stable` promotion is desired before releasing, pause and run
  `okf-verify` (followed by clean commit and receipt refresh) prior to `release`.

## Procedure

1. **Pre-flight trunk and CI audit (read-only):**
   - Verify current checkout is on the release trunk, synced with `origin`
     (`git fetch origin --tags` and zero commits behind/ahead), and completely
     clean (`git status --porcelain` empty -> `git_dirty = false`).
   - Confirm remote CI passed on the exact `HEAD` commit SHA.
   - Inspect existing tags (`git tag --list --sort=-v:refname`),
     `git log <prev-tag>..HEAD` (or initial history if first release), and
     `<kb_root>/log.md` to propose the next SemVer tag `vX.Y.Z`:
     - `MAJOR`: incompatible wire contract removals or breaking schema changes.
     - `MINOR`: backward-compatible capabilities, operations, events, or rules.
     - `PATCH`: implementation bugfixes, refactors, or tooling hardening with
       unchanged external behavior.
2. **Execute full DoD, production build, and clean-tree attestation gates:**
   - Run local static, workspace, locked-manifest, and toolkit purity gates:

```sh
make check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo check --workspace --all-targets --locked
make extract-check
```

   - Verify production artifact / container image compilation (excluding
     `[invariants].dev_only_features` and `[invariants].dev_only_binaries`
     declared in `project.toml`) and clean-tree OKF §10 deterministic
     attestation against `HEAD`:
     - **When Docker is available locally:**
       - Build production images via `make images` (or
         `docker build --target <prod_stage_name> .` for the production stage
         configured in `project.toml`).
       - Run `rm -rf target/receipts && make up && make attest-all && make down`,
         confirming `specctl attest verify --strict-commit` passes against live
         local images and `HEAD` with `git_dirty = false`.
     - **When Docker is unavailable locally:**
       - Verify rule attestations locally on the clean commit:
         `make attest-rules && cargo run --quiet --package specctl -- attest verify --kind rule --strict-commit`.
       - Confirm that remote CI jobs `checks` (including the `<prod_stage_name>`
         production Docker build) and `attestations` (`make attest-all` with
         `--strict-commit`) both succeeded on the exact `HEAD` commit SHA.
       - Download the CI-verified receipt bundle via
         `gh run download <run-id> -n attestation-receipts -D target/receipts`
         and inspect each receipt JSON (`git_commit == HEAD`,
         `git_dirty == false`, `verification_passed == true`, `exit_code == 0`).
         Do **not** run `specctl attest verify` locally over `scenario`/`race`
         receipts (`Runtime images: compose`) without Docker, because image
         digest inspection queries the local Docker daemon.
   - Re-check `git status --porcelain` is empty (receipts stay in gitignored
     `target/receipts/`).
3. **Assemble release packet & MANDATORY HUMAN RELEASE CHECKPOINT:**
   - Present a concise release packet:
     - Proposed tag `vX.Y.Z` and exact `HEAD` commit SHA.
     - Verification summary (local gates, production build target(s), clean-tree
       attestation status, and `specctl okf status` summary).
     - Structured release notes synthesized from `<kb_root>/log.md` and
       `git log <prev-tag>..HEAD`, citing relevant specification IDs (`ADR-*`,
       `UC-*`, `BR-*`, `FR-*`, `AC-*`).
   - **STOP AND WAIT FOR EXPLICIT HUMAN APPROVAL** before creating any git tag,
     pushing to `origin`, or publishing a remote release.
4. **Tag and publish (only after explicit human confirmation):**
   - Create an annotated tag on the verified `HEAD` commit:

```sh
git tag -a vX.Y.Z -m "Release vX.Y.Z"
```

   - Push the tag (and publish a GitHub Release with the approved notes and
     `target/receipts/` artifact bundle only if explicitly confirmed by the
     human).
