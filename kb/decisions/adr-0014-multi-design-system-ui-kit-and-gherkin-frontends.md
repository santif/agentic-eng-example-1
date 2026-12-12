---
type: Architecture Decision
title: "ADR-0014 Multi-design-system TypeScript UI kit and Gherkin-driven BFF frontends"
description: "Provide an extractable, domain-neutral TypeScript component and multi-design-system library under kit/typescript/ and develop one Gherkin-specified, golden-sample-tested SPA per BFF under web/."
tags: [ordering, billing, shipping, decision, edge, architecture]
status: draft
generated: { by: "antigravity/gemini-4-carbon", at: "2026-12-11T23:30:00Z" }
x-spec-id: ADR-0014
---

# Context

The four actor portals served by the BFF gateways ([ADR-0013](adr-0013-declarative-rust-bff-gateways.md)) operate under contrasting ergonomic constraints:

- Consumer shopping (`storefront-bff`) benefits from spacious editorial hierarchy and approachable feedback.
- Catalogue administration (`merchandising-bff`) requires compact tabular density, keyboard efficiency, and aligned numeric columns.
- Warehouse and parcel field operations (`picking-bff`, `carrier-bff`) require large touch targets, maximum contrast, and unmistakable status cues.

At the same time, the repository enforces two non-negotiable architectural invariants: every asset under `kit/` must remain 100% project-agnostic and standalone-extractable (`specctl extract-check`), and every production artifact must maintain mechanical traceability and contract parity with `kb/` and `contracts/` ([ADR-0004](adr-0004-machine-readable-interface-contracts.md)).

# Decision

Adopt a two-tier TypeScript frontend architecture separating extractable UI building blocks in `kit/typescript/` from Gherkin-specified portal applications in `web/`:

1. **Extractable Multi-Design-System toolkit (`kit/typescript/`):**
   - Maintain a self-contained pnpm workspace under `kit/typescript/` (with pinned `packageManager` and validated `pnpm-lock.yaml`, zero symlinks, zero `.npmrc`/`.pnpmfile.*` or `pnpmfile`/`globalPnpmfile` hooks, zero project domain vocabulary, and zero dependencies or patch paths outside `kit/`), verified in an out-of-repository directory by `specctl extract-check`.
   - Define a strict semantic CSS custom-property token contract across palette (OKLCH), typography, border geometry, spatial density, and elevation, resetting Tailwind's default named color palette (`@theme { --color-*: initial; }`) so only semantic tokens exist, and implement three domain-neutral design systems in both `light` and `dark` modes: `atelier` (spacious editorial), `ledger` (compact high-density), and `tactile` (high-contrast touch/field).
   - Build accessible `shadcn/ui` (Radix UI + Tailwind CSS v4 + CVA) primitives, domain-neutral composite blocks (`AppShell`, data tables, forms, structured refusal banners), and a contract-sample MSW/Gherkin test harness (`@kit/testing`) inside `kit/typescript/`, co-locating Vitest + Testing Library + `vitest-axe` unit tests across every registered design system. `@kit/testing` runs MSW with `onUnhandledRequest: 'error'` and fails **every** scenario that does not consume at least one registered contract sample or refusal handler via MSW, unless the scenario carries an explicit `@no-http` tag with a `# no-http: <reason>` justification comment (in which case `@kit/testing` fails if any HTTP request is attempted).
2. **Isolated per-BFF React SPAs (`web/apps/<portal>/`):**
   - Build one standalone Vite + React + TanStack Router/Query application per BFF (`storefront` using `atelier`, `merchandising` using `ledger`, `picking` and `carrier` using `tactile`), each importing `@kit/design-systems` at runtime so Tailwind's default palette reset is active.
   - Enforce portal isolation and token discipline via `specctl invariants`: no portal, `web/packages/*` workspace, or root `web/` config may cross-import sibling portals or `services/` (across tsconfig, bundler configs, CSS/SCSS `@import`/`@use`/`@forward`/`composes`, or JS/TS imports), and portal sources/stylesheets/HTML/templates must consume semantic design-system tokens rather than default/interpolated Tailwind palette classes, arbitrary bracket colors, or hardcoded hex/RGB/HSL/OKLCH/named color values.
3. **Gherkin-first macro-components and two-layer golden-sample anti-drift verification:**
   - Specify every macro-component slice (`web/apps/<portal>/src/features/<slice>/`) with a co-located `<slice>.feature` file carrying a leading `# Design: UC-..., BR-...` header and step-populated scenarios, paired in that exact directory with `<slice>.steps.ts(x)` (or `<slice>.test.ts(x)`) importing `loadFeature` directly from `@kit/testing` and invoking it on `<slice>.feature` in executable code, plus `// @implements ...` slice entry modules bidirectionally matching `# Design:` (enforced by `specctl trace`). Presentational helper subcomponents without `@implements` may live in subfolders `src/features/<slice>/**` governed by their nearest ancestor `<slice>.feature`, while portal-wide navigation/chrome lives in its own `src/features/<shell-slice>/` or `@kit/ui` (thin root bootstrap files `src/main.tsx`, `src/App.tsx`, `src/router.tsx`, `src/index.tsx` only mount providers/routers and render imported or lazy-loaded `src/features/` bindings).
   - Combine static forbidden-pattern checks in `specctl trace` with runtime enforcement in `@kit/testing`: `specctl trace` requires `loadFeature` (`defineFeature`/`describeFeature`) to be bound directly from `@kit/testing` on every slice step/test file, rejects direct `msw` imports, raw `HttpResponse` / `Response` constructors, any `.fetch =` / `['fetch'] =` / `XMLHttpRequest` assignment or `defineProperty`/`Object.assign`/`stubGlobal` override, `vi.mock` / `jest.mock`, and non-UI `vi.spyOn` / `jest.spyOn` across `web/`, and in web test and test-support modules additionally forbids manual query-cache seeding (`setQueryData`/`setQueriesData`) and data-returning test fakes (`mockResolvedValue`, `mockReturnValue` on non-primitives, `mockImplementation`) outside allowlisted browser UI spies (`console`, `window.matchMedia`, `window.scrollTo`), while `@kit/testing` enforces at runtime (`onUnhandledRequest: 'error'`) that every non-`@no-http` scenario consumes at least one registered `contracts/samples/` or `contracts/refusals.yaml` MSW handler. Complement inner-loop checks with live-stack Playwright verification through the containerized Rust BFFs.

# Consequences

- UI primitives, accessibility guarantees, and multi-design-system tokens are reusable across projects and verified outside the repository tree by `specctl extract-check`.
- Every frontend screen and navigation flow is bidirectionally traced to authoritative `kb/` use cases and business rules (`specctl trace`) and cannot bypass contract golden samples with ad-hoc MSW handlers or `fetch` stubs.
- AI and human contributors follow dedicated skills (`build-ui-kit` for `kit/typescript/` and `implement-ui-feature` for Gherkin-first portal features) integrated into the repository's `flow` router.
