# The Shop engineering guide

The Shop is an online greengrocer that sells produce by weight and packaged goods by the unit for scheduled delivery. A customer can order 500 g of pears, but the picker might pack 540 g. The system has to agree on a price, reserve enough money to cover the extra weight, and charge only for what the picker packs.

This guide follows [order `O-1001`](../../kb/overview/worked-example.md) from checkout through payment, delivery, and a refund. It then traces the delivery fee from the business rule to the Rust service, the React storefront, and the tests that check both.

| If you want to… | Start here |
| --- | --- |
| Understand who makes each decision | [Business model](#business-model) |
| Follow a request across services | [Runtime architecture](#runtime-architecture) |
| Find the relevant specification and code | [Repository and implementation](#repository-and-implementation) |
| Explain an unexpected amount or repeated request | [Order calculations and diagnostics](#order-calculations-and-diagnostics) |
| Plan a change and choose tests | [Change workflow and verification](#change-workflow-and-verification) |
| Run the portals or try a focused exercise | [Local development](#local-development) |

## Business model

### Why an order has three totals

The [worked example](../../kb/overview/worked-example.md) contains pears, apples, and two bottles of olive oil. The customer sees three amounts at different points in the order.

| Amount | When it becomes known | How the system uses it |
| --- | --- | --- |
| **Estimated total · €24.71** | At checkout, using the requested quantities | Ordering shows what the customer can expect to pay. |
| **Maximum total · €24.91** | At checkout, using the upper weight limit of each weighed line | Billing asks the payment provider to reserve this amount. |
| **Final total · €23.79** | After picking, using the quantities actually packed | Billing captures this amount and releases the unused €1.12. |

The [weight tolerance](../../kb/rules/br-shp-003-weight-tolerance.md) is 10% per weighed line. A request for 500 g permits up to 550 g. The picker records zero for an unavailable item. The [current model](../../kb/overview/business-overview.md) excludes advance stock reservations, substitutions, and multiple parcels per order.

Ordering fixes the [agreed unit prices](../../kb/rules/br-ord-009-agreed-price.md) and delivery fee at placement. A later catalogue price change affects future purchases. The existing order keeps its original prices.

### Ownership across the four contexts

Each [bounded context](../../kb/contexts/index.md) owns its records and makes decisions from local state and events it receives. Use the order number to correlate records across contexts.

| Context | Responsibility | Example from `O-1001` |
| --- | --- | --- |
| [Ordering](../../kb/contexts/ordering.md) | Catalogue, order agreement, prices, lifecycle, refund eligibility, and customer tracking | Grants a €1.09 refund for the pears. |
| [Billing](../../kb/contexts/billing.md) | Authorization, capture, release, refund payout, and provider reconciliation | Pays the €1.09 and publishes the result. |
| [Shipping](../../kb/contexts/shipping.md) | Picking eligibility, quantity validation, dispatch, and delivery outcomes | Records 540 g of pears and 0 g of apples. |
| [Notifications](../../kb/contexts/notifications.md) | Recipient details, email eligibility, composition, and delivery | Sends a confirmation email when the order is confirmed. |

This distinction matters during diagnosis. If the customer sees an approved refund but has yet to receive the money, follow `Refund Granted` from Ordering to Billing, then check the provider response and the return event `Payment Refunded`.

### The order cut-off

The [cut-off](../../kb/rules/br-ord-007-order-cut-off.md) is **20:00 in Europe/London on the calendar day before delivery**. Each context evaluates it against its own clock.

| Context | Before the cut-off | At or after the cut-off |
| --- | --- | --- |
| Ordering | Customers can place or cancel eligible orders. | Both operations close for that delivery date. |
| Billing | Customers can initiate attempts while payment is open. | New attempts close. An attempt started in time can still settle. |
| Shipping | The shipment stays off the picking list. | Eligible shipments appear on the list and pickers can record quantities. |

An open payment still awaiting payment [lapses](../../kb/rules/br-bil-003-lapse-of-unpaid-payments.md) once the cut-off has passed and all previous attempts have settled as declined. A pending authorization can still succeed after 20:00.

The API and event envelopes use UTC timestamps. The cut-off for delivery on March 4, 2026 is March 3 at `20:00Z`. For delivery on July 16, 2026 it is July 15 at `19:00Z`. [ADR-0011](../../kb/decisions/adr-0011-shop-time-zone-and-wire-timestamps.md) explains the daylight saving rule.

## Runtime architecture

### From placement to capture

The diagram follows the successful authorization and partial picking path. The arrows between contexts represent [asynchronous business events](../../kb/events/index.md). The customer initiates payment and the picker records quantities through their respective portals.

```mermaid
sequenceDiagram
    participant O as Ordering
    participant B as Billing
    participant S as Shipping
    participant N as Notifications
    O-->>B: Order Placed
    Note over B: Open payment for €24.91
    Note over B: Provider approves the second attempt
    B-->>O: Payment Authorized
    O-->>S: Order Confirmed
    O-->>N: Order Confirmed
    Note over S: Create shipment and wait for cut-off
    Note over S: Picker records actual quantities
    S-->>O: Shipment Picked
    O-->>B: Order Total Finalized
    Note over B: Capture €23.79 and release €1.12
    B-->>O: Payment Captured
```

The diagram shows selected subscribers. For example, Notifications also receives `Order Placed` to record the recipient. After picking, the carrier records handover with a tracking number and reports the delivery outcome. The [order journey](../../kb/overview/order-journey.md) covers cancellation, failed delivery, and other paths.

### Portals and API access

Each React and TypeScript portal has a Rust backend for frontend (BFF). The browser uses a single origin. The BFF checks the caller's role and forwards allowed routes to the relevant business API.

| Portal | Local port | Role | Business APIs | Main tasks |
| --- | ---: | --- | --- | --- |
| [Storefront](../../web/apps/storefront/src/features/) | 8084 | `customer` | Ordering, Billing | Browse, place, pay, track, cancel, and request refunds |
| [Merchandising](../../web/apps/merchandising/src/features/) | 8085 | `merchandiser` | Ordering | Manage products, prices, and availability |
| [Picking](../../web/apps/picking/src/features/) | 8086 | `picker` | Shipping | List eligible shipments and record quantities |
| [Carrier](../../web/apps/carrier/src/features/) | 8087 | `carrier` | Shipping | Confirm handover and report delivery outcomes |

The BFF stores sessions in Redis and gives the browser an `HttpOnly` cookie. Requests that change state using that cookie require origin checks and an `x-csrf-token` header. Development token exchange through `POST /auth/session` has separate login protections.

For a rejected request, check the role and route in [the BFF contract](../../contracts/bff.yaml), the session, and the [edge policy](../../contracts/edge.yaml). The context gateways on ports 8081–8083 also support direct API clients such as Hurl. [ADR-0013](../../kb/decisions/adr-0013-declarative-rust-bff-gateways.md) describes both entry points.

### Terminal access and identity

The [Rust terminal client](../../tui/crates/shop-cli/) offers an interactive TUI and a scriptable CLI. Both use the [API client](../../tui/crates/shop-api-client/) to call the three context gateways directly with a bearer token. If an operation works in the terminal but fails in a portal, compare the gateway request with the BFF route and browser session.

The default development stack issues test tokens through the operations service. The optional [Keycloak overlay](../../compose.keycloak.yaml) uses OpenID Connect and supports accounts with multiple roles. The terminal lets the user select a workspace. Each portal still enforces its own role. [ADR-0016](../../kb/decisions/adr-0016-keycloak-idp-and-multi-role-edge-claims.md) describes identity and [ADR-0017](../../kb/decisions/adr-0017-rust-tui-cli-and-kit-primitives.md) describes the terminal client.

### Persistence and event delivery

Ordering commits the order and an outgoing event in the same PostgreSQL transaction. The storefront can receive a successful response before Billing has opened the payment.

```mermaid
flowchart LR
    A["Ordering transaction<br/>Order + outbox event"] --> B["outbox-relay"]
    B --> C["NATS JetStream<br/>SHOP stream"]
    C --> D["billing-worker"]
    D --> E["Billing transaction<br/>Payment + handled event"]
```

- **Redelivery.** Consumers can receive the same event more than once. They use the [event identifier](../../contracts/events/envelope.schema.json) to prevent duplicate effects.
- **Ordering.** Consumers preserve emission order for a given emitter and order. Events from different emitters can interleave.
- **Recovery.** A transient failure triggers a retry. A contract violation sends a copy to `rejected.<context>.<topic>` for investigation.

If a payment is missing, trace the order number through the Ordering outbox, the `SHOP` stream, and the Billing consumer. [ADR-0006](../../kb/decisions/adr-0006-single-stream-ordered-event-delivery.md) defines the guarantees. The [worker crash and redelivery test](../../tests/races/02-worker-crash-redelivery.sh) exercises recovery.

## Repository and implementation

### Repository map

[project.toml](../../project.toml) declares the repository roots, context codes, topic tags, and restrictions on shared code.

| Location | What to look for |
| --- | --- |
| [kb/](../../kb/index.md) | The OKF v0.3 knowledge base. Start with the business rules, their boundary examples, use cases, reactions, and architecture decisions. |
| [contracts/](../../contracts/README.md) | OpenAPI documents, event schemas, refusal codes, data constraints, and sample payloads. |
| [services/](../../services/) | Rust crates, executable services, and database migrations by context. |
| [web/](../../web/) | Portal applications, feature specifications, and frontend tests. |
| [tui/](../../tui/) | Separate Cargo workspace for the terminal UI, CLI, and gateway client. |
| [tests/](../../tests/) | Shared fixtures, HTTP journeys, race tests, and cross-actor acceptance scenarios. |
| [kit/](../../kit/) | Reusable Rust and TypeScript libraries, agent skills, the knowledge base profile, and the `specctl` tool. |

The toolkit must work outside this repository. Keep Shop-specific vocabulary, pricing rules, and dependencies on project files out of `kit/`. Run `make extract-check` when changing shared components.

### Tracing a delivery fee from requirement to screen

Suppose a customer sees a delivery charge on a €40.00 basket. Start by identifying which subtotal the rule uses.

1. [FR-ORD-005](../../kb/requirements/ordering.md) requires the customer to receive the delivery fee and totals at placement, before payment.
2. [UC-001](../../kb/use-cases/uc-001-place-an-order.md) describes the placement inputs and the order breakdown returned to the customer.
3. [BR-ORD-014](../../kb/rules/br-ord-014-delivery-fee.md) sets the fee from the **estimated merchandise total**, excluding delivery.
4. [The Ordering API](../../contracts/http/ordering.openapi.yaml) requires `delivery_fee_cents` in the placement response as a nonnegative integer.
5. [The checkout feature](../../web/apps/storefront/src/features/place-order/place-order.feature) describes how the customer sees free delivery.

Search for the rule ID in `@implements` annotations and Gherkin `# Design` lines. From the repository root, run the following command.

```sh
git grep -n 'BR-ORD-014' -- kb services web tests
```

### How Rust handles order placement

The storefront sends `POST /api/ordering/orders` to its BFF. The business API receives `POST /ordering/orders`. The [Rust architecture decision](../../kb/decisions/adr-0012-unified-rust-dmmf-and-in-memory-verification.md) separates the domain calculation from transport and persistence.

| Layer | Entry point | Responsibility |
| --- | --- | --- |
| Presentation | [ordering-presentation/src/router.rs](../../services/crates/ordering-presentation/src/router.rs) | Decode the request and map the outcome to an HTTP response. |
| Application | [ordering-application/src/use_cases.rs](../../services/crates/ordering-application/src/use_cases.rs) | `place_order` checks the request journal, loads products, calls the domain, and coordinates the transaction. |
| Domain | [order.rs](../../services/crates/ordering-domain/src/order.rs) and [pricing.rs](../../services/crates/ordering-domain/src/pricing.rs) | `order::place` validates quantities and calculates amounts without database or network access. |
| Infrastructure | [ordering-infra/src/persistence/store.rs](../../services/crates/ordering-infra/src/persistence/store.rs) | Implement the storage operations that commit the order, outgoing event, and request record together. |

The binaries in [services/bins/](../../services/bins/) connect these components. The [in-memory integration tests](../../services/crates/shop-runtime/tests/in_memory_shop_test.rs) use controlled adapters to exercise the same domain and application code without containers.

## Order calculations and diagnostics

### Reconciling the amounts in O-1001

Both kinds of fruit cost €2.01/kg. Each bottle of oil costs €8.90. The apples are unavailable at picking time.

| Item | Requested | Picked | Estimated | Final |
| --- | ---: | ---: | ---: | ---: |
| Conference pears | 500 g | 540 g | €1.01 | €1.09 |
| Gala apples | 500 g | 0 g | €1.00 | €0.00 |
| Olive oil | 2 bottles | 2 bottles | €17.80 | €17.80 |
| **Merchandise** | | | **€19.81** | **€18.89** |
| Delivery | | | €4.90 | €4.90 |
| **Order total** | | | **€24.71** | **€23.79** |

**Why do the two fruit lines differ by one cent?** Each requested line costs exactly 100.5 cents. Ordering rounds the merchandise total once, then distributes the remaining cents to lines with the largest fractional remainders. The pears come first, so they win the tie under [BR-ORD-012](../../kb/rules/br-ord-012-line-amounts.md). Rounding each line up independently would overstate the subtotal by one cent.

**How much does Billing reserve?** At 550 g per fruit line, the maximum merchandise total rounds to €20.01. Adding €4.90 for delivery gives €24.91. Billing captures €23.79 after picking and releases €1.12.

**What happens after delivery?** The customer requests a refund for the pears within 48 hours. Ordering grants the final line amount of €1.09. After Billing pays it, the net charge is €22.70. The [worked-example Hurl scenario](../../tests/e2e/01-worked-example-happy-path.hurl) checks the journey against live services.

### Checking the free delivery boundary

The [delivery fee rule](../../kb/rules/br-ord-014-delivery-fee.md) uses the estimated merchandise subtotal at placement. The original fee remains fixed even if the actual weight or an unavailable item moves the final subtotal across the threshold.

| Estimated merchandise | Input in cents | Expected fee in cents | Displayed fee |
| ---: | ---: | ---: | ---: |
| €39.99 | 3999 | 490 | €4.90 |
| €40.00 | 4000 | 0 | €0.00 |

Compare [`computeDeliveryFeeCents` in TypeScript](../../web/apps/storefront/src/lib/pricing.ts), which previews the fee, with [`delivery_fee_cents` in Rust](../../services/crates/ordering-domain/src/pricing.rs), which determines the fee at placement. If they disagree, first compare the integer subtotals passed to the two functions. A discrepancy in the basket quantities can look like an incorrect threshold.

### Retries, conflicts, and pending payments

| Symptom | What to inspect | Expected behavior |
| --- | --- | --- |
| A customer resubmits an order after losing the response. | Customer ID, `Idempotency-Key`, and [request fingerprint](../../services/crates/ordering-application/src/fingerprints.rs) | An identical retry returns the original order with its agreed prices. |
| The customer changes a quantity and reuses the key. | The details recorded for the earlier request | The API returns HTTP 409 with `request-identifier-conflict`. |
| The payment provider times out. | The permanent instruction ID and status queries from `billing-scheduler` | Billing keeps the attempt pending while reconciling the result. A timeout alone does not establish a decline. |

[ADR-0003](../../kb/decisions/adr-0003-canonical-request-fingerprint.md) covers request identity. [ADR-0007](../../kb/decisions/adr-0007-external-adapter-failure-semantics.md) defines when the scheduler may retry an instruction under its original identifier. See the [idempotency](../../tests/e2e/04-edge-security-idempotence-and-refusals.hurl) and [provider reconciliation](../../tests/e2e/05-provider-timeout-reconciliation.hurl) scenarios for concrete requests and responses.

## Change workflow and verification

### Classifying a proposed change

When working with a coding agent, start with [AGENTS.md](../../AGENTS.md) and the [flow skill](../../kit/skills/flow/SKILL.md). The [impact assessment](../../kit/skills/assess-impact/SKILL.md) identifies affected files and contexts before edits. Compare the request with the current rule to choose the workflow.

| Hypothetical request | Workflow | First step |
| --- | --- | --- |
| The storefront charges delivery at exactly €40.00. | [fix-bug](../../kit/skills/fix-bug/SKILL.md) | Reproduce the same basket in the UI and API. Identify which layer violates the rule and add a regression test. |
| Raise the free delivery threshold to €45.00. | [add-requirement](../../kit/skills/add-requirement/SKILL.md) | Agree on the new boundary and examples before changing the specification, affected contracts, calculations, and tests. |
| Reorganize pricing code while preserving the result. | [safe-refactor](../../kit/skills/safe-refactor/SKILL.md) | Confirm scope and invariants, then compare boundary results before and after the refactor. |

### Browser acceptance

The [checkout feature](../../web/apps/storefront/src/features/place-order/place-order.feature) sits beside [PlaceOrderPanel.tsx](../../web/apps/storefront/src/features/place-order/PlaceOrderPanel.tsx). One scenario uses five bottles of oil to exercise free delivery. At €8.90 each, the customer should see €44.50 for both the estimated and maximum totals and €0.00 for delivery. This case exercises a basket **above** the threshold. The focused tests below cover equality.

The [independent verifier](../../kb/decisions/adr-0015-agentic-portal-behavior-verification-and-evidence-model.md) starts from the feature and the live browser's accessibility tree. It chooses controls at runtime without reading the React implementation or previous runner scripts.

| Phase | Allowed behavior |
| --- | --- |
| `Given` | Establish the session, catalogue, and initial basket. |
| `When` | Interact with the real portal as the customer. |
| `Then` | Observe the result. The harness blocks clicks, navigation, reloads, and setup operations. |

The verifier records expected and observed values, screenshots, and accessibility snapshots. An ambiguous expectation or a `Then` without a mechanical assertion yields `INCONCLUSIVE`. Use [cross-actor acceptance scenarios](../../tests/acceptance/README.md) for journeys spanning several roles.

### Choosing a verification method

| Command or mode | What it checks |
| --- | --- |
| `make trace` | Links between specifications, implementation annotations, and tests. |
| `make check` | Rust formatting, linting, workspace tests, web and terminal checks, and `specctl check`. |
| `make tui-check` | Formatting, Clippy, API contract tests, CLI tests, and headless terminal UI tests in the separate workspace. |
| `make test-e2e` | HTTP responses and business outcomes against running services. |
| `make test-races` | Recovery, duplicates, and concurrent operations under controlled failures. |
| `make attest-all` | Deterministic computations and receipts for the exact clean commit in `target/receipts/`. |
| [`portal-browser`](../../kit/skills/acceptance-test/SKILL.md) | Observable behavior in the running portal. Evidence goes to `target/evidence/` for validation with `specctl evidence verify`. |

Browser evidence is separate from [deterministic OKF attestations](../../kb/decisions/adr-0010-deterministic-attested-computations.md). The [Makefile](../../Makefile) defines the command targets.

## Local development

### Starting the services and signing in

Use Rust stable 1.90 or later with `rustfmt` and `clippy`, Node.js 22 or later, pnpm 10.34.10, and Docker with Compose v2. Run commands from the repository root.

```sh
make up
docker compose ps
```

Request a development token from the local [operations service](../../services/bins/ops/src/main.rs).

```sh
curl -fsS http://127.0.0.1:8090/tokens \
  -H 'Content-Type: application/json' \
  -d '{"sub":"CUST-1","role":"customer","email":"ada@example.com"}'
```

Open [Storefront](http://127.0.0.1:8084/), copy only the JSON `token` value into **Customer access token**, and select **Sign in with customer token**. Keep development tokens out of version control.

If the catalogue is empty, repeat the token request with `{"sub":"M-1","role":"merchandiser"}` as the body. Sign in to [Merchandising](http://localhost:8085/) and add the products from the worked example. Use a separate hostname or browser profile for each role because cookies are shared across ports on the same host.

To try the purchase, add 500 g of each fruit and two bottles of oil, select a future delivery date, enter a complete address, and use `pm-ok` with the local payment simulator. Check the estimated and maximum totals before paying. The example order number depends on existing data.

> **Local data safety.** The E2E and race suites can reset data and change the development clock. Use a disposable stack for those suites and for full attestation runs. Both `make down` and `make down-keycloak` remove volumes. Use `docker compose stop` to pause the default services and keep the data.

### Exploring the terminal client

Inspect the available commands and required roles without signing in or starting a server.

```sh
cargo run --locked --manifest-path tui/Cargo.toml --bin the-shop -- describe --json
```

For interactive sign-in, start a disposable environment with `make up-keycloak` instead of `make up`. The default issuer is `http://127.0.0.1:8088/realms/the-shop`. Use an account from the [development realm](../../infra/keycloak/realm-the-shop.json). The gateways in this mode reject tokens from the default development token service.

Run the following command in an interactive terminal and choose browser or device login.

```sh
cargo run --locked --manifest-path tui/Cargo.toml --bin the-shop
```

The [Keycloak integration test](../../tests/e2e/verify-keycloak.sh) runs with `make test-keycloak-e2e`. It resets the stack and freezes the clock, so keep it separate from a working demo.

### Verifying the free delivery threshold locally

The following checks run without the live stack. On a fresh checkout, install the frontend dependencies first.

```sh
pnpm --dir kit/typescript install --frozen-lockfile
pnpm --dir web install --frozen-lockfile
```

Run the pricing tests and the traceability check.

```sh
cargo test --locked -p ordering-domain worked_example_pricing_allocation_and_dst_cutoff
pnpm --dir web/apps/storefront exec vitest run src/__tests__/storefront-helpers.test.ts
make trace
```

Compare the [Rust assertions](../../services/crates/ordering-domain/src/pricing.rs) with the [storefront assertions](../../web/apps/storefront/src/__tests__/storefront-helpers.test.ts). Both should return **490 cents for 3999 cents of merchandise** and **zero for 4000**. The traceability check should report `[OK] trace`.

For a final check, find the three [rule examples](../../kb/rules/br-ord-014-delivery-fee.md) in the [Rust parity tests](../../services/crates/ordering-domain/tests/domain_parity_test.rs). The third example catches a change from `>=` to `>` that the five-bottle browser scenario would miss.
