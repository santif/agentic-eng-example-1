---
name: build-ui-kit
description: "Phase-3 frontend toolkit specialist (invoked via flow -> add-requirement, fix-bug, or safe-refactor, or explicit /build-ui-kit): author or evolve project-agnostic multi-design-system tokens, shadcn/ui accessible primitives, composite layout/data/refusal blocks, Gherkin/MSW test harnesses, and co-located unit + vitest-axe tests inside <kit_root>/typescript/ with standalone specctl extract-check verification."
---

# Build UI Kit

Author or extend reusable, project-agnostic TypeScript UI primitives, semantic
design-system presets, and frontend test harnesses inside `<kit_root>/typescript/`.

## Entry Contract

- Invoked via `flow` (`add-requirement`, `fix-bug`, or `safe-refactor`) or
  explicit `/build-ui-kit` whenever a multi-design-system token, `shadcn/ui`
  primitive, reusable composite UI block, or frontend test helper is created or
  updated under `<kit_root>/typescript/`.
- **Sharp boundary:** `<kit_root>/typescript/` owns domain-neutral visual
  building blocks and their unit/accessibility tests. Actor-specific portal
  navigation, screens, and business Gherkin `.feature` flows belong in
  `<web_root>/apps/<portal>/` via `implement-ui-feature`.

## Inputs to Read

- `AGENTS.md` and `project.toml` (specifically `[purity]` forbidden terms and ID prefixes).
- Governing architecture decisions and design guides in `<kb_root>/decisions/` and `<kb_root>/design/`.
- `<kit_root>/tools/src/extract.rs` — exact TypeScript manifest, path-escape, purity, and standalone `check` rules enforced by `specctl extract-check`.
- Existing workspace packages under `<kit_root>/typescript/`.

## Strict Extractability & Design-System Rules

1. **Zero domain vocabulary:** Never reference any project name, bounded context
   name, actor role noun, business concept, sample SKU, or project-specific spec
   ID prefix anywhere inside `<kit_root>/typescript/` (code, CSS, stories,
   comments, fixtures, or tests).
2. **Self-contained TypeScript workspace:** Every `package.json`,
   `pnpm-workspace.yaml`, and `tsconfig*.json` under `<kit_root>/typescript/`
   must stay strictly inside `<kit_root>/` (with zero symlinks, zero `.npmrc` /
   `.pnpmfile.*` files, zero `pnpmfile` / `globalPnpmfile` hooks, and zero
   `patchedDependencies` escaping `<kit_root>/`), `<kit_root>/typescript/package.json`
   must pin `"packageManager": "pnpm@<exact-version>"`, every `package.json`
   (root and each subpackage) must expose a deterministic `"check"` script
   running typecheck and unit tests, and a valid v9
   `<kit_root>/typescript/pnpm-lock.yaml` covering all workspace importers is
   mandatory whenever any external npm dependency is declared.
3. **Complete semantic token contract across every Design System:**
   - Reset Tailwind's default named palette (`@theme { --color-*: initial; }`) so
     only semantic token utilities are generated.
   - Every registered design system (e.g. `atelier`, `ledger`, `tactile`) must
     define 100% of the semantic CSS custom properties across palette (OKLCH),
     typography (`sans`, `display`, `mono`, `tabular-nums`), border/radius
     geometry, spatial density, and elevation in both `light` and `dark` modes.
   - Components consume **only** semantic tokens and `cva` variants through
     `<DesignSystemProvider>` — never hardcoded hex/RGB palette literals.
4. **Unit, keyboard, and `axe` accessibility tests in the library:**
   - Every primitive and composite block in `<kit_root>/typescript/` ships with
     co-located Vitest + Testing Library + `vitest-axe` unit tests covering:
     - Semantic ARIA roles, labels, focus management, and keyboard interaction.
     - Zero `axe` accessibility violations.
     - Parameterized rendering and token-completeness/WCAG contrast checks across
       every registered design system (`light` and `dark`).

## Procedure

1. **Select the target package under `<kit_root>/typescript/`:**
   - Semantic token contract, CSS variables, theme presets, and `<DesignSystemProvider>` -> `packages/design-systems`.
   - Accessible `shadcn/ui` (Radix + Tailwind CSS + CVA) primitives and domain-neutral composite blocks (`AppShell`, `PageHeader`, `DataTable`, `ProblemBanner`, `EmptyState`, form controls) -> `packages/ui`.
   - Pure Gherkin specification loaders (`loadFeatureSpec`, `parseFeatureSource`), phase-guarded real-browser verification harnesses (`@kit/testing/browser` -> `createBrowserVerificationSession` powered by `playwright-core` + `axe-core` emitting `evidence.json` + `report.md` compatible with `specctl evidence verify`), accessible Testing Library queries, deterministic contract-sample MSW test servers (`createContractTestServer` + `withContractTest` configured with `onUnhandledRequest: 'error'` and asserting at runtime that every contract test consumes at least one registered golden sample, refusal, or `204` no-content handler), and idempotent HTTP/problem client primitives -> `packages/testing` / `packages/http`.
2. **Write or update unit and accessibility tests first (or alongside new primitives):**
   - Assert real behavioral outcomes (keyboard dismissal, focus trap, disabled/loading refusal states, ARIA announcements) rather than snapshot-only or tautological render checks.
3. **Verify standalone extraction before wiring consumers in `<web_root>/`:**
   - Run the toolkit check both in-place and through `specctl extract-check`.

## Verification Gate

```sh
pnpm --dir kit/typescript run check
cargo run --quiet --package specctl -- extract-check
```
