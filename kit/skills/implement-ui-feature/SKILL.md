---
name: implement-ui-feature
description: "Phase-3 Gherkin-first frontend specialist (invoked via flow -> add-requirement, fix-bug, or safe-refactor, or explicit /implement-ui-feature): specify portal macro-components (navigation, screens, multi-step flows) in Gherkin with # Design: traceability, verify via Vitest + MSW bound to contracts/samples/ and refusals.yaml, and compose <kit_root>/typescript/ components under <web_root>/apps/<portal>/."
---

# Implement UI Feature

Specify, implement, and verify an actor portal macro-component (navigation
shell, screen, or multi-step user flow) under `<web_root>/apps/<portal>/` using
a strict Gherkin-first, golden-sample-backed workflow.

## Entry Contract

- Phase-3 specialist orchestrated via `flow` (`add-requirement`, `fix-bug`, or
  `safe-refactor`) once `<kb_root>/` operations/rules, `<contracts_root>/` HTTP
  OpenAPI + BFF policy + golden samples, and required `<kit_root>/typescript/`
  primitives (`build-ui-kit`) are settled.
- **Sharp boundary:** never invent reusable base primitives or raw Tailwind hex
  palette styles inside `<web_root>/apps/<portal>/`; promote domain-neutral
  primitives to `<kit_root>/typescript/` via `build-ui-kit` first.

## Inputs to Read

- `project.toml` (`web_root`, `contracts_root`, `kit_root`) and `<kb_root>/design/translation-guide.md`.
- Governing `Use Case` (`UC-*`), `Business Rule` (`BR-*`), and BFF/UI `ADR-*` documents in `<kb_root>/`.
- `<contracts_root>/bff.yaml` (or portal BFF route config), `<contracts_root>/http/*.openapi.yaml`, `<contracts_root>/refusals.yaml`, and `<contracts_root>/samples/manifest.json`.
- Available components, tokens, and Gherkin/MSW test helpers in `<kit_root>/typescript/`.

## Non-Negotiable Frontend Rules

1. **Gherkin specification first (`specctl trace`):**
   - Every macro-component slice under `<web_root>/apps/<portal>/src/features/<slice>/`
     MUST include a `<slice>.feature` file whose header declares
     `# Design: UC-..., BR-...` citing valid KB IDs and at least one concrete
     `Scenario:` or `Scenario Outline:`.
   - Implementing `.ts`/`.tsx` modules in that slice MUST declare matching
     `// @implements UC-..., BR-...` headers covering every ID in `# Design:`.
   - Write Gherkin steps in accessible user-perceivable terms (roles, accessible
     labels, visible status banners, form inputs) — never CSS class selectors or
     test-only DOM hacks.
2. **Golden-sample MSW anti-drift (zero hand-invented wire mocks):**
   - Inner-loop Gherkin step definitions (`*.steps.tsx` / `*.test.tsx`) MUST drive
     Mock Service Worker (MSW) responses and error refusals from OpenAPI-generated
     TypeScript types and validated JSON files in `<contracts_root>/samples/` and
     `<contracts_root>/refusals.yaml` so contract changes fail tests immediately.
   - Cover loading/empty states, happy paths, asynchronous `202` pending states
     where applicable, and deterministic domain/edge refusal rendering.
3. **Portal isolation and Design System token discipline (`specctl invariants`):**
   - Mount each portal under its assigned `<DesignSystemProvider>` (`atelier`,
     `ledger`, or `tactile`) and compose strictly `<kit_root>/typescript/`
     components and semantic tokens.
   - Never import from another `<web_root>/apps/<other-portal>/` or
     `<services_root>/`, and never use arbitrary hex color classes
     (e.g. `bg-[#...]`, `text-[#...]`) or raw hex literals in portal components.

## Red-to-Green Procedure

1. **Author or update `<slice>.feature`:**
   - Declare `# Design: ...` and scenarios covering happy path, boundary/empty
     views, and refusal outcomes from `<contracts_root>/refusals.yaml`.
2. **Bind failing Gherkin test steps (`Red`):**
   - Wire `<slice>.steps.tsx` (or `<slice>.test.tsx`) using the Gherkin runner,
     Testing Library accessible queries, `vitest-axe`, and MSW handlers backed by
     `<contracts_root>/samples/`. Confirm the new/updated scenario fails before
     implementing UI changes.
3. **Implement `<Slice>.tsx` and typed BFF client calls (`Green`):**
   - Add `// @implements ...` at the top of implementing `.ts`/`.tsx` modules.
   - Compose `<kit_root>/typescript/ui` components, supply `Idempotency-Key` on
     idempotent mutating commands, and map structured refusals through
     `ProblemBanner` / field error slots.
4. **Verify accessibility, types, traceability, and invariants:**
   - Run the portal test suite (including `vitest-axe` checks on rendered states),
     TypeScript typecheck, `specctl trace`, and `specctl invariants`.

## Verification Gate

```sh
pnpm --dir web run check
cargo run --quiet --package specctl -- trace
cargo run --quiet --package specctl -- invariants
```
