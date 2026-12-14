---
name: flow
description: "Default front-door intent router for any non-trivial request in this repository. Classify user intent (new requirement, behavior change, feature deprecation, implementation bugfix, safe refactor, impact spike, CI failure triage, drift or DoD check, real-browser or stakeholder Gherkin acceptance run, pull request creation, adversarial PR review, release, or human KB sign-off), run one read-only impact check when files will change, and delegate to the right track and phase skills without skipping layers or duplicating checkpoints."
---

# Flow — Repository Intent Router

Route non-trivial work to the right execution track and specialist skill chain so
the user can speak in business or engineering intent without memorizing skill
names and without phase specialists firing prematurely.

## When to Bypass `flow`

1. **Simple conceptual Q&A or explicit single command:** Conceptual/rule
   explanations, targeted file lookups, or running an explicit read-only check
   (`make check`, `git status`) — answer or run directly with zero routing
   ceremony and without running `specctl trace`. (For blast-radius impact
   questions such as *"what would changing X break across layers?"*, route to
   `assess-impact` below.)
2. **Explicit skill invocation:** When the user explicitly names a skill (e.g.
   `/write-rule`, `/e2e`, `/okf-verify`), load that skill directly while still
   honoring its layer and governance constraints.

## Step 1 — Classify Intent into One Canonical Track

Read `project.toml` and `AGENTS.md` if not already in context, then classify the
request into **one** primary track:

- **Compound requests (e.g., edit or `okf-verify` sign-off combined with `open-pr` or `release`):** Execute, verify (`review-change`), and commit the mutating or sign-off track **first**; enter `open-pr` or `release` only once the working tree is clean and verified.

| User intent | Selected track | Pre-edit human checkpoint |
| :--- | :--- | :--- |
| New feature, business rule/contract/event change, or retiring/deprecating existing behavior | `assess-impact` (full) -> `add-requirement` (normal or *Deprecation & Retirement Mode*) | **Mandatory Checkpoint 1** (unified: satisfies `add-requirement` Phase 0 so Phase 1 starts immediately after approval) |
| Implementation defect where `<kb_root>/` and `<contracts_root>/` are already accurate | `assess-impact` (focused) -> `fix-bug` | Direct for isolated single-context defects with clear reproduction; confirm first if touching SQL migrations, multiple contexts, or adapter retry/lock semantics |
| Structural refactor, test hardening, or `<kit_root>/` extraction with zero business or wire change | `assess-impact` (focused) -> `safe-refactor` (chains `add-building-block` for `<kit_root>/` promotion, `record-decision` for ADR/guide updates) | **1 Scope & Invariant Checkpoint** (unified: satisfies `safe-refactor` Step 1 so Step 2 starts immediately after approval) |
| Read-only blast-radius spike (*"what would changing X affect across layers?"*) | `assess-impact` (full) | None (read-only output; stop after report) |
| Failing CI check or unexplained gate failure | `triage-ci` -> hands off to owning remediation track/skill | None to diagnose; target track owns its single pre-edit checkpoint if non-trivial |
| Cross-layer alignment audit or local pre-commit DoD verification | `check-drift` (audit + remediate) or `review-change` (local DoD gate) | None for read-only audit; confirm before KB/contract edits |
| Open or update a Pull Request after local verification | `open-pr` | None (hard precondition: `review-change` DoD passed; zero unverified edits) |
| Review a PR or audit a `base...head` branch diff | `review-pr` | None (100% read-only; never merges even if conditionally pre-authorized) |
| Cut or verify a release from clean trunk | `release` | **Mandatory Release Checkpoint** after pre-flight & attestation checks, before tagging or publishing |
| Real-browser portal Gherkin verification (`portal-browser`) or stakeholder cross-actor Gherkin run (`cross-actor-journey`) | `acceptance-test` | None (independent read-only Verifier Agent + `specctl evidence verify`; restores clean stack state; strictly outside OKF §10) |
| Human KB audit and `human:<id>` sign-off / `status: stable` promotion | `okf-verify` | **Mandatory Human Sign-Off Checkpoint** inside `okf-verify` |

## Step 2 — Execute Read-Only Triage & Load the Target Track

1. Activate/read the selected `<track>` skill (`SKILL.md` via the host skill
   exposure path or `<kit_root>/skills/<track>/SKILL.md`) before editing any
   file or running mutating commands.
2. When the track mutates specifications, contracts, or code (`add-requirement`,
   `fix-bug`, `safe-refactor`), run `assess-impact` once (full slice for
   `add-requirement`; focused blast-radius for `fix-bug` / `safe-refactor`) so
   only affected bounded contexts and files enter context.
3. Present a concise routing summary (classified track, affected layers/contexts,
   ordered skills to run, and any open questions) whenever a pre-edit checkpoint
   applies.

## Hard Governance Guardrails

- **No premature specialist jumps:** Never invoke phase specialists
  (`define-context`, `record-decision`, `model-concept`, `write-rule`,
  `model-operation`, `sync-contracts`, `design-domain`, `implement-service`,
  `implement-adapter`, `add-building-block`, `build-ui-kit`,
  `implement-ui-feature`, `attest`, `e2e`) as the first step of an open request
  without selecting and following a track.
- **Zero double-gating:** One pre-edit impact analysis and at most one pre-edit
  human confirmation — never pause twice before the first edit.
- **Escalate instead of patching specs silently:** If `fix-bug`,
  `safe-refactor`, `triage-ci`, `open-pr`, or `release` reveals that a business
  rule, `# Examples` row, refusal priority, OpenAPI spec, event schema, or pure
  Gherkin `.feature` business expectation is wrong or missing, **stop** and
  re-route to `add-requirement`.
- **Preserve verification separation:**
  - `attest` = deterministic non-LLM computations & receipts (`target/receipts/`).
  - `okf-verify` = human review packet & `human:<id>` stamp only (never auto-chained).
  - `acceptance-test` = independent real-browser portal (`portal-browser`) & stakeholder (`cross-actor-journey`) Gherkin verification (`target/evidence/`, verified via `specctl evidence verify`), strictly outside OKF §10.
- **Protect `<kit_root>/` extractability:** Any edit inside `<kit_root>/`
  (including `<kit_root>/skills/`) must keep zero project-specific domain
  vocabulary, single-line double-quoted skill frontmatter descriptions, and pass
  `make extract-check`.
