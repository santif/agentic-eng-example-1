---
type: Requirement Set
title: "Shipping requirements"
description: "This requirement set specifies the functional requirements for shipment creation, picking list, picking validation, dispatch, delivery outcomes, and cancellation."
tags: [shipping, requirement]
status: draft
generated: { by: "antigravity/gemini-4-carbon", at: "2026-12-12T09:45:00Z" }
---

# Requirements

| Id | The system must | Use cases / Reactions | Rules |
| :---- | :---- | :---- | :---- |
| FR-SHP-001 | create one shipment per confirmed order retaining any optional delivery note, with one shipment line per order line | [SHP-R001](../reactions/shipping.md#shp-r001-create-shipment) | [BR-SHP-001](../rules/br-shp-001-one-shipment-per-confirmed-order.md) |
| FR-SHP-002 | display to pickers every awaiting-picking shipment whose cut-off has passed, ordered by earliest delivery date, including any delivery note and upper weight limit per weighed line | [UC-005](../use-cases/uc-005-view-the-picking-list.md) | [BR-SHP-002](../rules/br-shp-002-picking-after-cut-off.md), [BR-SHP-003](../rules/br-shp-003-weight-tolerance.md) |
| FR-SHP-003 | accept one complete picking result per shipment and refuse partial, duplicated, extra-code, or boundary-violating results while naming every offending line | [UC-006](../use-cases/uc-006-pick-a-shipment.md) | [BR-SHP-004](../rules/br-shp-004-picked-weight.md) to [BR-SHP-006](../rules/br-shp-006-complete-picking-result.md) |
| FR-SHP-004 | classify all-zero picking results as `unfulfillable` and restrict dispatch exclusively to stage `picked` | [UC-006](../use-cases/uc-006-pick-a-shipment.md), [UC-007](../use-cases/uc-007-dispatch-a-shipment.md) | [BR-SHP-007](../rules/br-shp-007-unfulfillable-shipment.md), [BR-SHP-008](../rules/br-shp-008-dispatch-of-picked-shipments.md) |
| FR-SHP-005 | record carrier collection of a picked shipment under a valid, permanent, globally unique tracking number and physical handover timestamp | [UC-007](../use-cases/uc-007-dispatch-a-shipment.md) | [BR-SHP-008](../rules/br-shp-008-dispatch-of-picked-shipments.md) to [BR-SHP-010](../rules/br-shp-010-tracking-number-permanence.md), [BR-SHP-015](../rules/br-shp-015-dispatch-handover-timestamp.md) |
| FR-SHP-006 | verify dispatching carrier identity, validate delivery timestamp bounds against physical handover and current Shop time, and record at most one final delivery outcome per dispatched shipment | [UC-008](../use-cases/uc-008-report-a-delivery-outcome.md) | [BR-SHP-011](../rules/br-shp-011-one-delivery-outcome.md), [BR-SHP-013](../rules/br-shp-013-delivery-outcome-timestamp.md), [BR-SHP-014](../rules/br-shp-014-dispatching-carrier-authority.md) |
| FR-SHP-007 | cancel awaiting-picking and picked shipments upon order cancellation while preserving and escalating post-handover shipments | [SHP-R002](../reactions/shipping.md#shp-r002-cancel-shipment-before-handover) | [BR-SHP-012](../rules/br-shp-012-shipment-of-a-cancelled-order.md) |
| FR-SHP-008 | execute all Shipping operations strictly from physical fulfillment data (product codes, product names, selling methods, quantities, addresses, delivery notes, dates, carriers, tracking numbers, timestamps, outcomes) | All Shipping operations | |
| FR-SHP-009 | provide each authenticated carrier a filtered, deterministically sorted, cursor-paginated summary list of `picked` shipments eligible for collection together with `dispatched`, `delivered`, and `delivery failed` shipments dispatched by that same carrier | [UC-017](../use-cases/uc-017-list-carrier-shipments.md) | [BR-SHP-016](../rules/br-shp-016-carrier-shipment-list-visibility.md), [BR-SHP-017](../rules/br-shp-017-carrier-shipment-list-filtering-and-sort-order.md), [BR-GEN-003](../rules/br-gen-003-list-page-size-bounds.md), [BR-GEN-004](../rules/br-gen-004-list-cursor-continuation.md) |
