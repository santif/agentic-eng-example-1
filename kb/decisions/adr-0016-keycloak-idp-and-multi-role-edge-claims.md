---
type: Architecture Decision
title: "ADR-0016 Keycloak OIDC identity provider and multi-role JWT claims at edge gateways"
description: "Standardize local and integration OIDC authentication on a declarative Keycloak realm while extending edge gateway and BFF role matching to accept single-string or string-array claims via flat or dot-delimited claim paths without disturbing deterministic HS256 attestations."
tags: [ordering, billing, shipping, decision, edge, architecture]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-12T23:59:00Z" }
x-spec-id: ADR-0016
---

# Context

[ADR-0005](adr-0005-gateway-edge-authentication.md) places stateless JWT-verifying edge gateways (`ordering-gateway`, `billing-gateway`, `shipping-gateway`) in front of each HTTP-facing bounded context, and [ADR-0013](adr-0013-declarative-rust-bff-gateways.md) adds four declarative actor-portal BFF gateways (`storefront-bff`, `merchandising-bff`, `picking-bff`, `carrier-bff`), all backed by `kit/rust/edgekit`. While `edgekit` already supports asymmetric `RS256`/`ES256` signatures fetched from a remote `JWKS_URL`, two gaps block real interactive authentication for both web BFF portals and a multi-role terminal client (TUI/CLI):

1. **Single-string role assumption:** `edgekit` previously inspected `JWT_ROLE_CLAIM` only as a top-level JSON string (`"role": "customer"`). Standard OIDC identity providers such as Keycloak represent user roles as JSON arrays of strings — either projected into a top-level `roles` claim (`["customer", "merchandiser"]`) or nested under `realm_access.roles` — and real users may hold multiple actor roles simultaneously (`customer`, `merchandiser`, `picker`, `carrier`).
2. **No local OIDC Identity Provider:** The default local Docker stack (`compose.yaml`) relies solely on `ops` `POST /tokens` minting `HS256` tokens against a static `JWT_KEY` to keep the deterministic OKF §10 attestation suite ([ADR-0010](adr-0010-deterministic-attested-computations.md)) fast and self-contained. Developing and verifying OIDC flows (confidential Authorization Code + PKCE for web BFF gateways, public native PKCE loopback and OAuth 2.0 Device Authorization Grant for terminal clients) requires a real, version-controlled OIDC Identity Provider in local development and integration testing.

# Decision

Adopt Keycloak as the shared local and integration OIDC Identity Provider and extend edge gateway and BFF role claim resolution without breaking existing `HS256` verification or deterministic attestations:

1. **Multi-role and dot-path claim matching in `kit/rust/edgekit`:**
   - Treat `JWT_ROLE_CLAIM` (defaulting to `contracts/edge.yaml`'s `default_role_claim`, `role`) as a claim selector supporting both flat top-level claim names (for example `role` or `roles`) and dot-delimited nested JSON object paths (for example `realm_access.roles`).
   - Match a route's or BFF portal's required `role` when the resolved JSON value is **either** a single string equal to the required role **or** a JSON array containing at least one string element equal to the required role. Non-string values, empty strings, missing paths, or arrays lacking the required role continue returning `403 {"refusal":"not-authorised"}`.
   - Preserve all existing [ADR-0005](adr-0005-gateway-edge-authentication.md) and [ADR-0013](adr-0013-declarative-rust-bff-gateways.md) invariants unchanged: single configured signature algorithm (`JWT_ALG`), real-system-time `exp`/`nbf` validation, optional `iss`/`aud` enforcement, required per-route claims (such as `email` on [UC-001](../use-cases/uc-001-place-an-order.md)), incoming identity header stripping, and verified `x-<role>-id` / `x-customer-email` header injection.
2. **Declarative Keycloak realm (`infra/keycloak/realm-the-shop.json`):**
   - Commit a deterministic Keycloak realm import (`the-shop`) declaring:
     - The four domain actor realm roles: `customer`, `merchandiser`, `picker`, and `carrier`.
     - A realm-roles protocol mapper projecting assigned realm roles into a flat top-level `roles` string-array claim in access and ID tokens, alongside standard `sub` and `email` claims.
     - Confidential OIDC clients (`storefront-bff`, `merchandising-bff`, `picking-bff`, `carrier-bff`) configured for Authorization Code + PKCE (`S256`) matching the local BFF ports (`8084`–`8087`) and Vite dev origins (`5173`–`5176`).
     - A public native OIDC client (`shop-cli`) enforcing PKCE (`S256`), permitting loopback redirects (`http://127.0.0.1:*`, `http://localhost:*` per RFC 8252), and enabling OAuth 2.0 Device Authorization Grant (RFC 8628) for headless/SSH terminal logins.
     - Deterministic development seed users: one single-role user per actor role plus one multi-role user holding all four roles to exercise multi-role workspace selection and cross-context authorization.
3. **Additive local Keycloak Compose overlay (`compose.keycloak.yaml` + `make up-keycloak`):**
   - Keep `compose.yaml` (`make up`) and all deterministic OKF §10 attestations (`make attest-all` via `ops` `HS256` tokens) unchanged so CI attestation latency and determinism are preserved.
   - Provide an additive Docker Compose override (`compose.keycloak.yaml`) wired to `make up-keycloak` / `make down-keycloak` that launches Keycloak bound to `127.0.0.1` (`KEYCLOAK_PORT`, default `8088`, avoiding ports `8081`–`8087` used by context gateways and BFFs), auto-imports `infra/keycloak/realm-the-shop.json`, and configures all three context gateways and all four BFF portals with `JWT_ALG=RS256`, `JWKS_URL`, `JWT_ISSUER`, `JWT_ROLE_CLAIM=roles`, and BFF OIDC PKCE client settings.

# Consequences

- Existing `HS256` single-string tokens minted by `ops` and all OKF §10 attested computations continue working with zero regressions.
- Multi-role users authenticated through Keycloak can obtain one `RS256` access token and exercise authorized operations across `Ordering`, `Billing`, and `Shipping` gateways as well as any authorized web BFF portal while unauthorized routes remain blocked with `403 not-authorised`.
- Both web BFF portals and the terminal TUI/CLI client share one authoritative local Keycloak realm, client configuration, and JWKS verification path.
- `kit/rust/edgekit` remains 100% project-agnostic and standalone-extractable under `make extract-check`.
