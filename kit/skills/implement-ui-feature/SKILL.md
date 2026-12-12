---
name: implement-ui-feature
description: "Phase-3 Gherkin-first frontend specialist (invoked via flow -> add-requirement, fix-bug, or safe-refactor, or explicit /implement-ui-feature): specify portal macro-components (navigation, screens, multi-step flows) in Gherkin with # Design: traceability, verify via Vitest + MSW bound to <contracts_root>/samples/ and refusals.yaml, and compose <kit_root>/typescript/ components under <web_root>/apps/<portal>/."
---

# Implement UI Feature

Specify, implement, and verify an actor portal macro-component (navigation
shell, screen, or multi-step user flow) under `<web_root>/apps/<portal>/` using
a strict Gherkin-first, golden-sample-backed workflow.

## Entry Contract

- Phase-3 specialist orchestrated via `flow` (`add-requirement`, `fix-bug`, or
  `safe-refactor`) once `<kb_root>/` operations/rules, `<contracts_root>/` HTTP
  OpenAPI + edge/BFF policy + golden samples, and required
  `<kit_root>/typescript/` primitives (`build-ui-kit`) are settled.
- **Sharp boundary:** never invent reusable base primitives or raw Tailwind
  palette/hex color styles inside `<web_root>/apps/<portal>/`; promote
  domain-neutral primitives to `<kit_root>/typescript/` via `build-ui-kit`
  first.

## Inputs to Read

- `project.toml` (`web_root`, `contracts_root`, `kit_root`) and `<kb_root>/design/translation-guide.md`.
- Governing `Use Case` (`UC-*`), `Business Rule` (`BR-*`), and BFF/UI `ADR-*` documents in `<kb_root>/`.
- `<contracts_root>/edge.yaml` (and `<contracts_root>/bff.yaml` when BFF portal routing is configured), `<contracts_root>/http/*.openapi.yaml`, `<contracts_root>/refusals.yaml`, and `<contracts_root>/samples/manifest.json`.
- Available components, tokens, and Gherkin/MSW test helpers in `<kit_root>/typescript/`.

## Non-Negotiable Frontend Rules

1. **Bidirectional Gherkin specification and slice layout (`specctl trace`):**
   - Every macro-component slice directory `<web_root>/apps/<portal>/src/features/<slice>/`
     MUST contain `<slice>.feature` beginning with leading `# Design: UC-..., BR-...`
     comments (before `Feature:`, citing at least one `UC-*` or `BR-*`), zero
     `@skip`/`@wip`/`@manual`/`@disabled` tags, and at least one `Scenario:` /
     `Example:` / `Scenario Outline:` with concrete `Given`/`When`/`Then` steps.
   - `<slice>.feature`, its sibling `<slice>.steps.ts(x)` (or `<slice>.test.ts(x)`),
     and slice entry modules carrying leading `// @implements UC-..., BR-...`
     headers MUST reside directly in `src/features/<slice>/` and match `# Design:`
     bidirectionally. Presentational helper subcomponents without `@implements`
     may live in subfolders `src/features/<slice>/**` (governed by their nearest
     ancestor `<slice>.feature`), while portal-wide navigation/chrome belongs in
     its own `src/features/<shell-slice>/` or `@kit/ui` (thin bootstrap files
     `src/main.tsx`, `src/App.tsx`, `src/router.tsx`, `src/index.tsx` only mount
     providers/routers and delegate to `src/features/`).
2. **Forbidden-pattern static checks (`specctl trace`) + `@kit/testing` runtime golden-sample verification:**
   - Every `<slice>.steps.ts(x)` / `<slice>.test.ts(x)` MUST import `loadFeature`
     (or `defineFeature` / `describeFeature`) as a runtime value binding directly
     from `@kit/testing` and invoke it on `<slice>.feature` in executable code
     (no local or relative `loadFeature` stubs, no side-effect-only imports, and
     no skipped/disabled tests).
   - `specctl trace` forbids direct `msw` imports, raw `HttpResponse.*` /
     `new HttpResponse(...)` / `Response.json(...)` / `new Response(...)`
     constructors, any `.fetch =` / `['fetch'] =` / `XMLHttpRequest` assignment
     or `defineProperty` / `Object.assign` / `stubGlobal` override,
     `vi.mock` / `jest.mock`, and `vi.spyOn` / `jest.spyOn` (outside narrow UI
     browser APIs like `console`, `window.matchMedia`, or `window.scrollTo`)
     across `<web_root>/`, and in web test and test-support modules
     (`*.test.*`, `*.steps.*`, `setupTests*`, `test-support/`, `mocks/`)
     additionally forbids manual query-cache seeding (`setQueryData` /
     `setQueriesData`) and data-returning test fakes (`mockResolvedValue`,
     non-primitive `mockReturnValue`, `mockImplementation`) outside allowlisted
     UI spies. `@kit/testing` enforces at runtime (`onUnhandledRequest: 'error'`)
     that every scenario consumes at least one registered
     `<contracts_root>/samples/` or `<contracts_root>/refusals.yaml` MSW handler
     (unless explicitly tagged `@no-http` with a `# no-http: <reason>` comment,
     which fails if any HTTP request occurs).
3. **Portal isolation and Design System token discipline (`specctl invariants`):**
   - Mount each portal under its assigned `<DesignSystemProvider>` (`atelier`,
     `ledger`, or `tactile`) and import `@kit/design-systems` theme CSS at runtime.
   - Never import from another `<web_root>/apps/<other-portal>/` or
     `<services_root>/`, and never use default Tailwind named color utilities
     (`bg-red-500`, `text-white`), arbitrary bracket colors (`bg-[#...]`,
     `[color:...]`), SVG/HTML hex attributes, or inline/CSS hex or raw color
     functions.

## Red-to-Green Procedure

1. **Author or update `<slice>.feature`:**
   - Declare leading `# Design: ...` and scenarios covering happy path,
     boundary/empty views, and refusal outcomes from `<contracts_root>/refusals.yaml`.
2. **Bind failing Gherkin test steps (`Red`):**
   - Wire `<slice>.steps.tsx` (or `<slice>.test.tsx`) referencing
     `<slice>.feature`, Testing Library accessible queries, `vitest-axe`, and
     contract-sample-backed MSW handlers. Confirm failure before UI edits.
3. **Implement `<Slice>.tsx` and typed BFF client calls (`Green`):**
   - Add `// @implements ...` at the top of implementing `.ts`/`.tsx` modules.
   - Compose `<kit_root>/typescript/` components, supply `Idempotency-Key` and
     CSRF headers on mutating commands, and render structured refusals via
     `ProblemBanner`.
4. **Verify accessibility, types, traceability, and invariants:**
   - Run the portal test suite, TypeScript typecheck, `specctl trace`, and
     `specctl invariants`.

## Verification Gate

```sh
pnpm --dir <web_root> run check
cargo run --quiet --package specctl -- trace
cargo run --quiet --package specctl -- invariants
```
