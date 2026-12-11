---
type: Architecture Decision
title: "ADR-0005 Dedicated API gateways for edge authentication and authorization"
description: "Place a dedicated JWT-verifying, rate-limiting gateway in front of each HTTP context API while keeping backend APIs internal and uniform in malformed-input refusals."
tags: [ordering, billing, shipping, decision, edge]
status: draft
generated: { by: "antigravity/gemini-4-carbon", at: "2026-12-11T12:10:00Z" }
x-spec-id: ADR-0005
---

# Context

[FR-GEN-001](../requirements/general.md#requesters) requires authenticating every actor-triggered use case (`customer`, `merchandiser`, `picker`, `carrier`), while domain services should remain free of JWT cryptography, JWKS polling, and Redis rate-limiting concerns.

# Decision

Deploy one stateless `<context>-gateway` binary (built on `kit/rust/edgekit` and `kit/rust/rediskit`) in front of each HTTP context (`ordering-gateway`, `billing-gateway`, `shipping-gateway`). Gateways enforce `contracts/edge.yaml`: verify JWT signatures and claims, strip client-supplied identity headers, inject trusted `x-<role>-id` (and `x-customer-email`) headers, enforce sliding-window rate limits, and proxy exclusively to internal-only backend APIs. Standardize malformed JSON handling to `400 {"refusal":"request-unreadable"}` and non-JSON payloads to `415 {"refusal":"unsupported-media-type"}` across all HTTP routers in `services/`.

# Consequences

- Context presentation crates remain clean, testable HTTP adapters focused strictly on domain contracts.
- Backend APIs still reject unauthenticated internal calls with `401 requester-not-identified` as defense in depth.
- Edge security behavior is fully specified in `contracts/edge.yaml` and verified by dedicated E2E tests.
