# OKF v0.3 DMMF Specification Profile

Reusable Open Knowledge Format (OKF) v0.3 profile for modeling complex distributed domains aligned with *Domain Modeling Made Functional* (DMMF) and deterministic *Attested Computations* (OKF §10).

## Structure

- **Extension prefix:** `x-spec-*` (project-agnostic; projects declare their bounded contexts, codes, and topic tags in `project.toml`).
- **Canonical frontmatter order:** `type`, `title`, `description`, `tags`, `status`, `generated`, `verified`, `superseded_by`, followed by `x-spec-*` keys.
- **Verification tiers:**
  - `draft` — newly authored or edited (`generated.at` refreshed).
  - `draft` + `verified: { by: "human:<id>", at: "..." }` — signed off by a human reviewer, awaiting promotion.
  - `stable` + `verified: { by: "human:<id>", at: "..." }` — reviewed and signed off by a human reviewer.
  - `deprecated` + `superseded_by: "<relative-path>"` — replaced by a successor document.
- **Machine verification:** attestation receipts and CI report it. `verified` accepts only `human:` actors, so concurrent branches never conflict over machine results.

## Machine Validation

`profile.toml` is consumed directly by `specctl profile check`.
