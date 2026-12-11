---
name: open-pr
description: "Post-verification Pull Request creation and update workflow orchestrated via flow (or explicit /open-pr) AFTER local review-change Definition of Done has passed: audit git index hygiene (committing only verified changes if not yet committed), summarize the actual base...HEAD diff with specification traceability IDs and verification evidence, and open or update the PR without sneaking in domain or KB edits."
---

# Open Pull Request

Open or update a Pull Request cleanly once implementation and local
pre-commit verification (`review-change`) are complete.

## Entry Contract

- Selected by `flow` (or explicit `/open-pr`) **only after** local
  `review-change` verification has passed on the branch.
- **Strict freeze on scope:** Never edit `<kb_root>/`, `<contracts_root>/`,
  `<services_root>/`, `<tests_root>/`, or `<kit_root>/` "in passing" while
  opening a PR. If diff inspection or a compound user prompt requests an
  additional edit or `okf-verify` sign-off, exit `open-pr` and complete that
  track through `review-change` first.

## Procedure

1. **Audit git branch, staging index, and commit hygiene:**
   - Confirm current branch is a non-trunk branch (never commit directly to
     `main`) and check divergence against base (`git fetch origin <base>` and
     `git status --branch --short`).
   - **Prevent half-staged commits and stray files:** Inspect `git status --short`,
     `git diff --stat`, and `git diff --cached --stat`.
     - If verified edits from `fix-bug` or `safe-refactor` are not yet committed,
       stage **every** intended new, modified, and deleted file for the change
       while keeping unrelated local files, stashes, receipts (`target/receipts/`),
       and secrets unstaged and untouched, then create a clean commit.
     - Re-verify `git status --short` confirms zero half-staged or unintended
       modified tracked files on `HEAD`.
2. **Verify local Definition of Done evidence:**
   - Confirm `review-change` gates (`make check`, `clippy --all-features`,
     `cargo check --locked`) passed on the exact committed tree (`HEAD`).
   - Note explicitly if container-dependent checks (`make up`, `make attest-all`)
     ran locally or are delegated to remote CI (when no local Docker daemon is
     running).
3. **Draft a diff-faithful PR title and body:**
   - Derive every claim strictly from `git log <base>..HEAD` and
     `git diff <base>...HEAD --stat` (never describe unimplemented plans).
   - Structure the PR body concisely:
     - **Summary:** Intent and high-level outcome across touched layers.
     - **Specification Traceability:** Affected IDs (`ADR-*`, `UC-*`, `BR-*`,
       `<CTX>-R*`, `FR-*`, `AC-*`) when applicable.
     - **Key Changes by Layer:** `<kb_root>/`, `<contracts_root>/`,
       `<services_root>/`, `<tests_root>/`, `<kit_root>/`.
     - **Verification:** Exact commands executed locally and their results.
4. **Push and create/update the PR:**
   - Prefer the host environment's native PR creation/linking tools when
     available; otherwise push the branch (`git push -u origin HEAD`) and use
     `gh pr create` (or `gh pr edit` if a PR already exists for the branch).
   - Note: pushing edits under `.github/workflows/` over HTTPS requires a token
     with `workflow` scope or an authenticated SSH remote.
   - If the user asked to ensure CI passes, monitor checks reactively (never via
     `sleep` polling loops) and route any failure through `triage-ci`.
