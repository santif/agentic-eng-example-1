---
type: Architecture Decision
title: "ADR-0013 Declarative Rust BFF gateways coexisting with context edge gateways"
description: "Introduce lightweight, YAML-configured Rust Backend-for-Frontend gateways per actor portal alongside existing context edge gateways, handling Redis-backed browser sessions, CSRF protection, rate limiting, header injection, and static SPA serving with zero domain logic."
tags: [ordering, billing, shipping, decision, edge, architecture]
status: draft
generated: { by: "antigravity/gemini-4-carbon", at: "2026-12-11T19:05:00Z" }
x-spec-id: ADR-0013
---

# Context

[ADR-0005](adr-0005-gateway-edge-authentication.md) places a dedicated stateless edge gateway (`ordering-gateway`, `billing-gateway`, `shipping-gateway`) in front of each HTTP-facing bounded context to enforce JWT signatures, role claims, Redis sliding-window rate limits, and trusted identity header injection for API clients and deterministic Hurl/race computations ([ADR-0010](adr-0010-deterministic-attested-computations.md)).

Interactive web applications, however, align by human actor role rather than by internal bounded context:

- A [customer](../concepts/customer.md) shopping journey spans [Ordering](../contexts/ordering.md) (catalogue browsing, order placement, tracking, cancellation, line refunds) and [Billing](../contexts/billing.md) (payment authorization attempts).
- [Ordering](../contexts/ordering.md) serves two distinct experiences: consumer shopping ([customer](../concepts/customer.md)) and catalogue administration ([merchandiser](../concepts/merchandiser.md)).
- [Shipping](../contexts/shipping.md) serves two distinct operational roles: warehouse picking ([picker](../concepts/picker.md)) and parcel collection/delivery ([carrier](../concepts/carrier.md)).

Exposing raw per-context gateways directly to browser SPAs would require cross-origin requests across multiple ports, expose bearer tokens to browser JavaScript rather than `HttpOnly` cookies, and couple client routing to internal context topology. Conversely, introducing custom stateful orchestration or Node.js servers per portal would violate bounded-context autonomy ([FR-GEN-005](../requirements/general.md#contexts-and-announcements)) and split production operations across multiple server runtimes.

# Decision

Extend [ADR-0005](adr-0005-gateway-edge-authentication.md) by deploying four lightweight, declarative Rust Backend-for-Frontend (BFF) gateways — `storefront-bff` (`customer`), `merchandising-bff` (`merchandiser`), `picking-bff` (`picker`), and `carrier-bff` (`carrier`) — **coexisting** with the existing per-context edge gateways:

1. **Pure pass-through with zero business logic:** BFFs perform zero domain validation, payload reshaping, or multi-request aggregation. Every single-context read list or detail view required by an actor portal is modeled as a read-only query use case inside its owning bounded context (`Ordering` or `Shipping`).
2. **Configuration-driven multi-upstream routing and shared [ADR-0005](adr-0005-gateway-edge-authentication.md) identity injection:**
   - Each BFF is defined declaratively in `contracts/bff.yaml` and **reuses the authoritative `roles`, `required_claims`, and `strip_incoming_headers` definitions from `contracts/edge.yaml` via `kit/rust/edgekit`**.
   - Each BFF binds one portal and actor role to an explicit allowlist of context routes and a context-to-upstream URL map (for example, `storefront-bff` proxies `/api/ordering/*` to `ordering-api` and `/api/billing/*` to `billing-api`), stripping caller-supplied identity headers and injecting verified `x-<role>-id` (and `x-customer-email`) headers identically to context gateways.
3. **Session, CSRF, rate limiting, and same-origin SPA hosting:**
   - **Session creation and server-side Redis store:** Browser sign-in posts a JWT (issued by the external OIDC/JWT provider in production or `ops` `POST /tokens` in local development) to `POST /auth/session`. The BFF verifies the JWT against its `JwtVerifierConfig` (`JWT_KEY` or `JWKS_URL`), required portal `role`, and required claims (`email` for `customer`), generates a cryptographically random 256-bit `session_id` and 256-bit `csrf_token`, and persists `{ sub, role, email, csrf_token, expires_at }` in Redis under `bff:sess:<portal>:<session_id>` with `TTL = min(jwt.exp - now, SESSION_MAX_TTL_SECONDS)`. `GET /auth/session` returns `{ authenticated, sub, role, email, csrf_token, expires_at }` without exposing any bearer token; `DELETE /auth/session` deletes the Redis record immediately for deterministic server-side logout/revocation and clears the session cookie.
   - **Cookie attributes:** In production (`COOKIE_SECURE=true`, default), the session cookie is named `__Host-bff_session` with attributes `HttpOnly; Secure; SameSite=Lax; Path=/` (and no `Domain` attribute, satisfying RFC 6265bis `__Host-` prefix invariants). For plain-HTTP local `127.0.0.1` development (`COOKIE_SECURE=false`), the cookie falls back to `bff_session` with `HttpOnly; SameSite=Lax; Path=/`.
   - **CSRF protection (Synchronizer Token + Fetch Metadata / Origin):** Every state-mutating request (`POST`, `PUT`, `PATCH`, `DELETE`, excluding `POST /auth/session` initial token exchange) authenticated via session cookie must: (a) carry `Sec-Fetch-Site` in `{same-origin, none}` when the header is present and a matching `Origin` when `Origin` is present, and (b) supply header `x-csrf-token` matching the Redis session's `csrf_token` in constant time; mismatches are rejected with `403 {"refusal":"csrf-rejected"}` before proxying upstream. Non-cookie callers supplying `Authorization: Bearer <JWT>` (automated CLI/Hurl harnesses) bypass cookie/CSRF lookup and authenticate directly via `edgekit` JWT verification.
   - **Rate limiting and static SPA assets:** BFFs enforce per-caller (`sub`) sliding-window rate limits in Redis (`rl:bff:<portal>`) via `kit/rust/rediskit` and optionally serve their portal's compiled static SPA bundle (`STATIC_DIR`) with `index.html` SPA fallback from the same distroless Rust image.

# Consequences

- Existing `ordering-gateway`, `billing-gateway`, and `shipping-gateway` deployments, API contracts, and deterministic Hurl/race attestations continue operating without modification.
- Both edge surfaces (per-context gateways and actor BFFs) enforce one shared `contracts/edge.yaml` header-stripping and role-claim policy through `kit/rust/edgekit`, preventing identity-injection drift.
- Browser clients communicate over a single origin per portal with revocable server-side Redis sessions, `__Host-` `HttpOnly` cookies in production, and Synchronizer-Token + Fetch-Metadata CSRF protection, while production images remain 100% distroless Rust binaries.
