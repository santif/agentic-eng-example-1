---
okf_version: "0.3"
title: "The Shop — Specification Knowledge Bundle"
description: "Formal OKF v0.3 specification, design guides, architecture decisions, and attested computations for The Shop."
---

# The Shop — Specification Knowledge Bundle

Formal specification of The Shop across four autonomous bounded contexts (`Ordering`, `Billing`, `Shipping`, and `Notifications`). Governance rules live in [CONVENTIONS.md](CONVENTIONS.md) and change history in [log.md](log.md).

## Sections

- [Overview](overview/index.md) - Domain summary, concept model, taxonomy, order journey, and worked example.
- [Bounded Contexts](contexts/index.md) - Autonomous bounded contexts defining vocabulary ownership and decision boundaries.
- [Concepts](concepts/index.md) - Classified domain noun concepts with structure, stage properties, and governing rules.
- [Business Rules](rules/index.md) - Atomic definitional and behavioral rules with boundary examples.
- [Use Cases](use-cases/index.md) - Actor commands, scheduled actions, and read-only queries.
- [Reactions](reactions/index.md) - Per-context asynchronous event reaction catalogs with stage behavior matrices.
- [Events](events/index.md) - Per-context published business event catalogs and common envelope specification.
- [Requirements](requirements/index.md) - System-wide and per-context functional requirement sets traced to operations and rules.
- [Design Guides](design/index.md) - DMMF modeling, reference architecture, translation guide, data model standards, and edge/adapter contracts.
- [Architecture Decisions](decisions/index.md) - Versioned Architecture Decision Records governing technical choices.
- [Attested Computations](computations/index.md) - Deterministic rule, scenario, and race computations verified by non-LLM receipts.
