---
type: Architecture Decision
title: "ADR-0006 Single NATS JetStream stream with ordered per-context consumers"
description: "Deliver all business events through one NATS JetStream stream using transactional outbox relays and one durable pull consumer per bounded context with single-message in-flight ordering."
tags: [ordering, billing, shipping, notifications, decision, architecture]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T11:30:00-03:00" }
x-spec-id: ADR-0006
---

# Context

[FR-GEN-006](../requirements/general.md#contexts-and-announcements), [FR-GEN-007](../requirements/general.md#contexts-and-announcements), [FR-GEN-008](../requirements/general.md#contexts-and-announcements), and [FR-GEN-011](../requirements/general.md#contexts-and-announcements) require asynchronous, durable, at-least-once event delivery that preserves per-emitter emission order for every order across context boundaries.

# Decision

Publish all context events (`ordering.>`, `billing.>`, `shipping.>`) onto one NATS JetStream stream (`SHOP`) via official `async-nats` (`kit/rust/msgbus-jetstream`):

- Each emitting context commits events to its local `outbox` table in the same PostgreSQL transaction as its state change; one `outbox-relay` per schema (under PostgreSQL advisory lock) publishes rows in `position` order setting `Nats-Msg-Id` to the event identifier.
- Each consuming context runs one durable pull consumer (`ordering`, `billing`, `shipping`, `notifications`) configured with `max_ack_pending = 1` and explicit acknowledgement.
- Transient failures return `nak` with retry delay without reordering; contract violations publish a dead-letter copy to `rejected.<context>.<topic>` and acknowledge the original so unrelated orders are never head-of-line blocked. A rejected event represents a serialization or contract defect requiring operational alerting and manual remediation; [FR-GEN-011](../requirements/general.md#contexts-and-announcements) emission-order guarantees apply to contract-valid events.

# Consequences

- Strict publication order is preserved per emitting context across crashes and restarts for all valid events.
- A malformed payload on one order never stalls unrelated orders, while surfacing visibly on `rejected.>` for operator intervention.
- Worker replicas improve availability while preserving single-message serialization per context.
- Contexts remain completely decoupled from each other's uptime.
