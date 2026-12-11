---
type: Architecture Decision
title: "ADR-0013 Declarative Rust BFF gateways coexisting with context edge gateways"
description: "Introduce lightweight, YAML-configured Rust Backend-for-Frontend gateways per actor portal alongside existing context edge gateways, handling browser sessions, CSRF, rate limiting, header injection, and static SPA serving with zero domain logic."
tags: [ordering, billing, shipping, decision, edge, architecture]
status: draft
generated: { by: "antigravity/gemini-4-carbon", at: "2026-12-11T18:16:00Z" }
x-spec-id: ADR-0013
---

# Context

[ADR-0005](adr-0005-gateway-edge-authentication.md) places a dedicated stateless edge gateway (`ordering-gateway`, `billing-gateway`, `shipping-gateway`) in front of each HTTP-facing bounded context to enforce JWT signatures, role claims, Redis sliding-window rate limits, and trusted identity header injection for API clients and deterministic Hurl/race computations ([ADR-0010](adr-0010-deterministic-attested-computations.md)).

Interactive web applications, however, align by human actor role rather than by internal bounded context:

- A [customer](../concepts/customer.md) shopping journey spans [Ordering](../contexts/ordering.md) (catalogue browsing, order placement, tracking, cancellation, line refunds) and [Billing](../contexts/billing.md) (payment authorization attempts).
- [Ordering](../contexts/ordering.md) serves two distinct experiences: consumer shopping ([customer](../concepts/customer.md)) and catalogue administration ([merchandiser](../concepts/merchandiser.md)).
- [Shipping](../contexts/shipping.md) serves two distinct operational roles: warehouse picking ([picker](../concepts/picker.md)) and parcel collection/delivery ([carrier](../concepts/carrier.md)).

Exposing raw per-context gateways directly to browser SPAs would require cross-origin requests across multiple ports, expose JWT storage to browser JavaScript rather than `HttpOnly` cookies, and couple client routing to internal context topology. Conversely, introducing custom stateful orchestration or Node.js servers per portal would violate bounded-context autonomy ([FR-GEN-005](../requirements/general.md#contexts-and-announcements)) and split production operations across multiple server runtimes.

# Decision

Deploy four lightweight, declarative Rust Backend-for-Frontend (BFF) gateways — `storefront-bff` (`customer`), `merchandising-bff` (`merchandiser`), `picking-bff` (`picker`), and `carrier-bff` (`carrier`) — **coexisting** with the existing per-context edge gateways:

1. **Pure pass-through with zero business logic:** BFFs perform zero domain validation, payload reshaping, or multi-request aggregation. Every single-context read list or detail view required by an actor portal is modeled as a read-only query use case inside its owning bounded context (`Ordering` or `Shipping`).
2. **Configuration-driven multi-upstream routing over `kit/rust/edgekit`:** Each BFF is defined declaratively in `contracts/bff.yaml` (validated against `contracts/edge.yaml`), binding one portal and actor role to an explicit allowlist of context routes and an upstream context-to-URL map (for example, `storefront-bff` proxies `/api/ordering/*` to `ordering-api` and `/api/billing/*` to `billing-api`), stripping caller-supplied identity headers and injecting verified `x-<role>-id` (and `x-customer-email`) headers.
3. **Browser session security, rate limiting, and same-origin SPA hosting:** BFFs manage cookie-backed browser sessions (`HttpOnly; SameSite=Lax`, backed by signed session state or Redis, while retaining `Authorization: Bearer` support for automated harnesses), enforce CSRF token checks on state-mutating cookie-authenticated requests, apply per-portal Redis sliding-window rate limiting (`kit/rust/rediskit`), and optionally serve their portal's compiled static SPA assets with `index.html` fallback from the same distroless Rust container image.

# Consequences

- Existing `ordering-gateway`, `billing-gateway`, and `shipping-gateway` deployments, API contracts, and deterministic Hurl/race attestations continue operating without modification.
- Adding or exposing an endpoint to a browser portal requires only declarative YAML configuration and contract verification (`specctl contracts check`) rather than bespoke Rust proxy handlers.
- Browser clients communicate over a single origin per portal with `HttpOnly` session cookies and CSRF protection, and production images remain 100% distroless Rust binaries without a Node.js runtime.
