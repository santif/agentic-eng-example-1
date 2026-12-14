---
name: implement-ui-feature
description: "Phase-3 Gherkin-first hybrid frontend specialist (invoked via flow -> add-requirement, fix-bug, or safe-refactor, or explicit /implement-ui-feature): author pure business/UX Gherkin <slice>.feature specs with # Design: traceability (zero persistent *.steps.* files), verify fast deterministic contract + vitest-axe portal suites bound to <contracts_root>/samples/ and refusals.yaml via @kit/testing, compose <kit_root>/typescript/ components under <web_root>/apps/<portal>/, and hand off to independent real-browser verification (acceptance-test portal-browser)."
---

# Implement UI Feature

Specify, implement, and deterministically verify an actor portal macro-component
(navigation shell, screen, or multi-step user flow) under `<web_root>/apps/<portal>/`
under the three-layer hybrid frontend model:
1. **Pure durable business/UX Gherkin specifications (`<slice>.feature`)** with zero persistent `*.steps.*` files.
2. **Fast deterministic contract-sample & accessibility tests (`*.test.ts(x)`)** via `@kit/testing` (`createContractTestServer` + `withContractTest` + `expectNoAxeViolations`).
3. **Independent real-browser verification (`acceptance-test` in `portal-browser` mode)** verified with `specctl evidence verify --check-tree`.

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
- Governing `Use Case` (`UC-*`), `Business Rule` (`BR-*`), and BFF/UI/verification `ADR-*` documents in `<kb_root>/`.
- `<contracts_root>/edge.yaml`, `<contracts_root>/bff.yaml` (when BFF portal routing is configured), `<contracts_root>/external/*.openapi.yaml`, `<contracts_root>/http/*.openapi.yaml`, `<contracts_root>/refusals.yaml`, and `<contracts_root>/samples/manifest.json`.
- Available components, tokens, and contract/a11y test helpers in `<kit_root>/typescript/`.

## Non-Negotiable Frontend Rules

1. **Pure business/UX Gherkin specifications & bidirectional slice layout (`specctl trace`):**
   - Every macro-component slice directory `<web_root>/apps/<portal>/src/features/<slice>/`
     MUST contain `<slice>.feature` beginning with leading `# Design: UC-..., BR-...`
     comments (before `Feature:`, citing at least one `UC-*` or `BR-*`), zero
     `@skip`/`@wip`/`@manual`/`@disabled`/`@no-http` tags, zero `# no-http:` directives,
     and scenarios declaring non-empty `Given`/`When`/`Then` steps with **at least one
     observable `Then` outcome step per scenario**.
   - **Strict UX lexical purity:** `<slice>.feature` MUST stay in pure business and UX prose.
     `specctl trace` rejects DOM/CSS/XPath/test selectors (`data-testid`, `querySelector`,
     `getByRole`, `xpath=`, `css=`, `[data-...]`, `//button`, `"#id"`), HTTP verbs/paths
     (`GET /...`, `/api/...`, `/auth/...`), HTTP status phrases (`HTTP 200`, `status 422`,
     `returns 409`), wire headers/media-types (`X-CSRF-Token`, `Idempotency-Key`,
     `application/json`), `snake_case` wire property names from OpenAPI/`refusals.yaml`,
     framework/mock identifiers (`React`, `Vitest`, `Playwright`, `MSW`, `useSample`), and
     duplicate scenario titles overlapping `# Design:` IDs with `<tests_root>/acceptance/`
     or another slice.
   - **Zero persistent step files:** `*.steps.{ts,tsx,js,jsx,mts,mjs,cts,cjs}` files are
     forbidden anywhere under `<web_root>/`.
   - Slice entry modules carrying leading `// @implements UC-..., BR-...` headers MUST
     reside directly in `src/features/<slice>/` and match `# Design:` bidirectionally, and
     every `use_case` declared for `<portal>` in `<contracts_root>/bff.yaml` MUST be covered
     in both `# Design:` and non-test `@implements` inside `src/features/`. Thin bootstrap
     files (`src/main.tsx`, `src/App.tsx`, `src/router.tsx`, `src/index.tsx`) only mount
     providers/routers and delegate to `src/features/`.
2. **Deterministic contract & accessibility portal floor (`specctl trace` + `@kit/testing`):**
   - Every active portal `<web_root>/apps/<portal>/` MUST include non-skipped `*.test.ts(x)`
     Vitest suites that (a) bind and invoke `createContractTestServer` + `withContractTest`
     (`useSample`, `useRefusal`, `useNoContent`) from `@kit/testing` against real
     `<contracts_root>/samples/` and `<contracts_root>/refusals.yaml`, and (b) execute
     accessibility checks (`expectNoAxeViolations`, `runAxe`, or `axe`).
   - `specctl trace` forbids direct `msw` imports, raw `HttpResponse.*` / `Response.json(...)`
     / `new Response(...)` constructors, browser network interception (`page.route`,
     `context.route`, `routeFromHAR`, `route.fulfill`), local/non-`@kit/testing` harness
     stubs, `.fetch =` / `XMLHttpRequest` overrides, `stubGlobal`, `vi.mock` / `jest.mock`,
     non-UI `vi.spyOn`, test query-cache seeding (`setQueryData`), data-returning test fakes
     (`mockResolvedValue`, non-primitive `mockReturnValue`), and skipped/todo/only test
     modifiers.
3. **Portal isolation and Design System token discipline (`specctl invariants`):**
   - Mount each portal under its assigned `<DesignSystemProvider>` (`atelier`, `ledger`, or
     `tactile`) and import `@kit/design-systems` theme CSS at runtime.
   - Never import from another `<web_root>/apps/<other-portal>/` or `<services_root>/`, and
     never use default Tailwind named color utilities, arbitrary bracket colors, SVG/HTML
     hex attributes, or inline/CSS hex or raw color functions.

## Red-to-Green Procedure

1. **Author or update pure `<slice>.feature`:**
   - Declare leading `# Design: ...` and pure business/UX scenarios covering happy paths,
     empty/boundary states, and user-visible refusal outcomes.
2. **Write failing deterministic contract & accessibility tests (`Red`):**
   - Author or extend `<slice>.test.tsx` (never `*.steps.tsx`) using `createContractTestServer`,
     `withContractTest`, `renderWithDesignSystem`, accessible Testing Library queries, and
     `expectNoAxeViolations`. Confirm failure before UI edits.
3. **Implement `<Slice>.tsx` and typed BFF client calls (`Green`):**
   - Add `// @implements ...` at the top of implementing `.ts`/`.tsx` modules.
   - Compose `<kit_root>/typescript/` components, supply `Idempotency-Key` and CSRF headers
     on mutating BFF commands, and render structured refusals via `ProblemBanner`.
4. **Verify deterministic gates, then hand off to independent real-browser verification:**
   - Run `pnpm --dir <web_root> run check`, `specctl trace`, and `specctl invariants`.
   - Hand off to an independent fresh-context Verifier Agent running `acceptance-test`
     (`portal-browser` mode) against `make up`, verified with
     `specctl evidence verify <evidence-dir> --check-tree`.

## Verification Gate

```sh
pnpm --dir <web_root> run check
cargo run --quiet --package specctl -- trace
cargo run --quiet --package specctl -- invariants
```
