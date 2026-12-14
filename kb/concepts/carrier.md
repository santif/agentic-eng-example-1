---
type: Noun Concept
title: "carrier"
description: "A carrier is an external company that collects dispatched shipments and reports delivery outcomes."
tags: [shipping, ordering, role, dispatch, delivery]
status: draft
generated: { by: "antigravity/gemini-4-carbon", at: "2026-12-12T09:45:00Z" }
x-spec-concept-kind: role
x-spec-owner-context: shipping
---

# Definition

An external company contracted by the Shop to collect [shipments](shipment.md) and deliver them to their [delivery addresses](delivery-address.md).

# Classification

- Concept kind: `role`
- Owner context: [Shipping](../contexts/shipping.md) (carrier identifier is shared with [Ordering](../contexts/ordering.md) on dispatch)

# Structure

- External counterparty interacting through automated system messages.
- Identified by a carrier identifier on dispatch confirmations and delivery outcome reports ([FR-GEN-001](../requirements/general.md#requesters)).

# Verb concepts

- a carrier *lists* `picked` [shipments](shipment.md) available for collection and post-dispatch shipments assigned to that carrier
- a carrier *dispatches* a [shipment](shipment.md) under a [tracking number](tracking-number.md)
- a carrier *reports* a [delivery outcome](delivery-outcome.md) for a shipment it dispatched

# Governing rules

[BR-SHP-008](../rules/br-shp-008-dispatch-of-picked-shipments.md) · [BR-SHP-009](../rules/br-shp-009-tracking-number-form.md) · [BR-SHP-010](../rules/br-shp-010-tracking-number-permanence.md) · [BR-SHP-011](../rules/br-shp-011-one-delivery-outcome.md) · [BR-SHP-013](../rules/br-shp-013-delivery-outcome-timestamp.md) · [BR-SHP-014](../rules/br-shp-014-dispatching-carrier-authority.md) · [BR-SHP-015](../rules/br-shp-015-dispatch-handover-timestamp.md) · [BR-SHP-016](../rules/br-shp-016-carrier-shipment-list-visibility.md) · [BR-SHP-017](../rules/br-shp-017-carrier-shipment-list-filtering-and-sort-order.md)
