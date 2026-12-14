---
type: Architecture Decision
title: "ADR-0017 Standalone Rust TUI and self-explaining JSON CLI over context edge gateways"
description: "Deliver a single native Rust terminal client (TUI + scriptable --json CLI) in an isolated tui/ workspace backed by extractable kit/rust/oidckit and kit/rust/tuikit libraries, authenticating via OIDC PKCE/Device Flow against Keycloak and consuming context edge gateways with multi-role workspace selection and cargo-dist distribution."
tags: [ordering, billing, shipping, decision, edge, architecture]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-12T23:59:00Z" }
x-spec-id: ADR-0017
---

# Context

Operators and customers need a first-class terminal interface covering the full operational surface of The Shop (`customer`, `merchandiser`, `picker`, and `carrier` use cases across [Ordering](../contexts/ordering.md), [Billing](../contexts/billing.md), and [Shipping](../contexts/shipping.md)) as an alternative to browser-based portals, alongside a deterministic, machine-readable CLI suitable for shell automation and AI agents.

Several architectural constraints govern how this terminal client must integrate into the monorepo:

1. **Direct API gateway boundary ([ADR-0005](adr-0005-gateway-edge-authentication.md), [ADR-0016](adr-0016-keycloak-idp-and-multi-role-edge-claims.md)):** The terminal client communicates exclusively with the stateless context edge gateways (`ordering-gateway`, `billing-gateway`, `shipping-gateway`) using `Authorization: Bearer <JWT>` tokens issued by an OIDC Identity Provider (Keycloak in local/integration stacks), never coupling to internal backend crates (`services/crates/*`) or internal databases.
2. **Multi-role identity and adaptive UI:** A single authenticated user may hold one or several actor roles (`customer`, `merchandiser`, `picker`, `carrier`). The TUI must render only authorized operational workspaces — entering directly when the user holds exactly one valid role, or presenting a workspace selector (with live in-session switching) when the user holds multiple roles.
3. **Kit purity and build isolation:** Reusable OIDC native-client and `ratatui` shell primitives belong in `kit/rust/` with zero domain vocabulary (`make extract-check`), while the project-specific terminal workspace must not bloat or invalidate server production container builds (`build-prod` in `Dockerfile`).
4. **Deferred Gherkin evaluation:** Adopting Gherkin/Cucumber specifications for terminal screens is deferred until the team evaluates the Gherkin workflow in the web frontend; in the meantime, terminal screens and CLI commands must remain strictly contract-tested against `contracts/samples/` and `contracts/refusals.yaml` with `specctl trace` coverage.

# Decision

Adopt a two-tier Rust terminal architecture separating domain-neutral toolkit crates under `kit/rust/` from an isolated client workspace under `tui/`:

1. **Extractable Rust building blocks (`kit/rust/oidckit` and `kit/rust/tuikit`):**
   - `kit/rust/oidckit`: Self-contained, domain-neutral OIDC native-client library implementing OIDC discovery (`/.well-known/openid-configuration`), OAuth 2.0 Authorization Code + PKCE with ephemeral loopback callback (`127.0.0.1:<port>`, RFC 8252), OAuth 2.0 Device Authorization Grant (RFC 8628) for headless/SSH terminals, JWT claim/role extraction (flat or dot-delimited paths, string or string array), silent token refresh, and a pluggable `TokenStore` trait (OS keyring primary, `0600` file opt-in fallback, in-memory store for tests).
   - `kit/rust/tuikit`: Self-contained, domain-neutral `ratatui` UI kit providing three semantic terminal themes (`atelier`, `ledger`, `tactile`) with `NO_COLOR` fallback, reusable primitives (`AppShell`, `DataTable`, `FormModal`, `ConfirmDialog`, `RefusalPanel`, `ToastBar`, `HelpOverlay`), and a deterministic `TestBackend` test harness.
   - Both crates keep self-contained `Cargo.toml` manifests (zero `.workspace = true`), zero project vocabulary, and pass `specctl extract-check`.
2. **Isolated terminal client workspace (`tui/`, configured via `tui_root = "tui"` in `project.toml`):**
   - Maintain a standalone Cargo workspace under `tui/` (`shop-api-client` + `shop-cli` producing the `the-shop` binary), completely isolated from `services/crates/*` (enforced by `specctl invariants`) and excluded from `Dockerfile` server `build-prod` stages.
   - **Dual interactive TUI + scriptable `--json` CLI:** Invoking `the-shop` on an interactive TTY launches the `ratatui` TUI (TEA/Elm `State -> Action -> update -> view` loop); invoking subcommands runs non-interactive CLI operations with global `--json`, semantic exit codes (`0` success, `2` usage, `3` unauthenticated, `4` unauthorised, `5` domain refusal with verbatim refusal JSON on stdout, `6` transport/upstream error), `--idempotency-key`, `--dry-run`, and stdin/file payload inputs.
   - **Self-explaining agent-ready CLI:** Provide `the-shop describe [command] --json` emitting a machine-readable schema of commands, flags, required roles, idempotency rules, input/output shapes, and possible refusal codes, alongside `the-shop whoami --json` (reporting active roles and authorized command groups) and `the-shop doctor [--json]`. Reserve a future `the-shop skill` namespace for installing agent harness skills.
   - **Domain fidelity and paginated read-query integration:** Preserve `Idempotency-Key` reuse across `202 processing` retries in [UC-002](../use-cases/uc-002-pay-for-an-order.md), retryable `404 payment-pending`, structured rendering of `contracts/refusals.yaml` payloads, `Europe/London` civil display with RFC 3339 UTC wire serialization ([ADR-0011](adr-0011-shop-time-zone-and-wire-timestamps.md)), and live paginated collection queries across [UC-014](../use-cases/uc-014-browse-the-offered-catalogue.md), [UC-015](../use-cases/uc-015-list-catalogue-products.md), [UC-016](../use-cases/uc-016-list-customer-orders.md), and [UC-017](../use-cases/uc-017-list-carrier-shipments.md).
3. **Governance (`specctl`) and distribution (`cargo-dist`):**
   - Extend `specctl` to recognize optional `tui_root` in `project.toml`, verify `//! @implements` specification IDs across `tui/`, and enforce zero dependency from `tui/` onto `services/`.
   - Verify TUI screens (`TestBackend`) and CLI `--json` commands against local mock servers fed directly by `contracts/samples/` and `contracts/refusals.yaml`, complemented by live E2E runs against `make up-keycloak`.
   - Distribute native cross-platform binaries and SHA-256-verified shell/PowerShell installers for Linux (`x86_64`, `aarch64`), macOS (`x86_64`, `aarch64`), and Windows (`x86_64`) via `cargo-dist` and GitHub Releases, alongside a local source-install target (`make install-tui`).

# Consequences

- End users and AI agents share a single zero-runtime-dependency native binary supporting interactive multi-role operation and deterministic `--json` automation directly over context edge gateways.
- `kit/rust/oidckit` and `kit/rust/tuikit` remain cleanly extractable for reuse in other projects under `make extract-check`.
- Server Docker builds (`build-prod`) remain unaffected by TUI dependencies or edits, while `specctl invariants` and `specctl trace` guard isolation and specification alignment.
- Gherkin/Cucumber adoption for the TUI remains cleanly optional and reversible once the web frontend's Gherkin workflow is evaluated.
