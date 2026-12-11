---
type: Architecture Decision
title: "ADR-0014 Multi-design-system TypeScript UI kit and Gherkin-driven BFF frontends"
description: "Provide an extractable, domain-neutral TypeScript component and multi-design-system library under kit/typescript/ and develop one Gherkin-specified, golden-sample-tested SPA per BFF under web/."
tags: [ordering, billing, shipping, decision, edge, architecture]
status: draft
generated: { by: "antigravity/gemini-4-carbon", at: "2026-12-11T18:16:00Z" }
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
   - Maintain a self-contained pnpm workspace under `kit/typescript/` containing zero project domain vocabulary and zero dependencies outside `kit/`.
   - Define a strict semantic CSS custom-property token contract across palette (OKLCH), typography, border geometry, spatial density, and elevation, implemented by three domain-neutral design systems in both `light` and `dark` modes: `atelier` (spacious consumer/editorial), `ledger` (compact high-density backoffice), and `tactile` (high-contrast touch/field).
   - Build accessible `shadcn/ui` (Radix UI + Tailwind CSS v4 + CVA) primitives and domain-neutral composite blocks (`AppShell`, data tables, forms, structured refusal banners) inside `kit/typescript/`, co-locating Vitest + Testing Library + `vitest-axe` unit tests that verify keyboard/ARIA behavior and token completeness across every registered design system.
2. **Isolated per-BFF React SPAs (`web/apps/<portal>/`):**
   - Build one standalone Vite + React + TanStack Router/Query application per BFF (`storefront` using `atelier`, `merchandising` using `ledger`, `picking` and `carrier` using `tactile`).
   - Enforce portal isolation and token discipline via `specctl invariants`: no portal may import another portal or `services/`, and portal components must consume semantic design-system tokens rather than arbitrary hardcoded hex color classes.
3. **Gherkin-first macro-components and dual-speed anti-drift verification:**
   - Specify every macro-component (navigation shell, screen, multi-step workflow) in a co-located Gherkin `.feature` file beginning with `# Design: UC-..., BR-...`, paired with `// @implements ...` annotations on the implementing TypeScript modules and verified by `specctl trace`.
   - Execute inner-loop Gherkin feature tests in milliseconds via Vitest + Testing Library + Mock Service Worker (MSW) driven directly by OpenAPI-generated types and validated payloads from `contracts/samples/` and `contracts/refusals.yaml` (forbidding hand-invented drifting mock payloads), complemented by live-stack Playwright verification against the containerized Rust BFFs.

# Consequences

- UI primitives, accessibility guarantees, and multi-design-system tokens are reusable across projects and verified in isolation by `specctl extract-check`.
- Every frontend screen and navigation flow is traceable to authoritative `kb/` use cases and business rules (`specctl trace`) and fails fast during inner-loop checks whenever wire schemas, refusal codes, or golden samples evolve.
- AI and human contributors follow dedicated skills (`build-ui-kit` for `kit/typescript/` and `implement-ui-feature` for Gherkin-first portal features) integrated into the repository's `flow` router.
