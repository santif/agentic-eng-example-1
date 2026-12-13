//! Self-explaining machine-readable CLI catalog (`the-shop describe [command] --json`) for humans and AI agents.
//! @implements ADR-0017, UC-001, UC-002, UC-003, UC-005, UC-006, UC-007, UC-008, UC-009, UC-010, UC-011, UC-012, UC-013, UC-014, UC-015, UC-016, UC-017

use serde::Serialize;
use serde_json::{Value, json};

#[derive(Debug, Clone, Serialize)]
pub struct ExitCodeSpec {
    pub code: u8,
    pub meaning: &'static str,
}

#[derive(Debug, Clone, Serialize)]
pub struct CommandSpec {
    pub command: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub use_case: Option<&'static str>,
    pub summary: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub required_role: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub http_route: Option<&'static str>,
    pub idempotency_key_required: bool,
    pub supports_dry_run: bool,
    pub input_schema: Value,
    pub output_schema: Value,
    pub possible_refusals: &'static [&'static str],
    pub examples: &'static [&'static str],
}

#[derive(Debug, Clone, Serialize)]
pub struct CliCatalog {
    pub binary: &'static str,
    pub version: &'static str,
    pub description: &'static str,
    pub shop_time_zone: &'static str,
    pub global_flags: Vec<&'static str>,
    pub exit_codes: Vec<ExitCodeSpec>,
    pub roles: Vec<&'static str>,
    pub commands: Vec<CommandSpec>,
}

pub fn build_catalog() -> CliCatalog {
    CliCatalog {
        binary: "the-shop",
        version: env!("CARGO_PKG_VERSION"),
        description: "Self-explaining terminal UI and scriptable --json CLI for The Shop over context edge gateways.",
        shop_time_zone: "Europe/London (wire timestamps use RFC 3339 whole-second UTC)",
        global_flags: vec![
            "--json (or THE_SHOP_OUTPUT=json): emit deterministic JSON on stdout; diagnostics go to stderr",
            "--profile <name> (or THE_SHOP_PROFILE): select named profile from config.toml",
            "--role <role>: pre-select workspace role in TUI for multi-role accounts",
            "--token <jwt> (or THE_SHOP_TOKEN): explicit bearer token override for automation",
            "--config <path> (or THE_SHOP_CONFIG): custom config.toml file path",
        ],
        exit_codes: vec![
            ExitCodeSpec {
                code: 0,
                meaning: "Success (or dry-run validated)",
            },
            ExitCodeSpec {
                code: 2,
                meaning: "Invalid CLI arguments or input payload syntax",
            },
            ExitCodeSpec {
                code: 3,
                meaning: "Unauthenticated (missing, invalid, or expired token)",
            },
            ExitCodeSpec {
                code: 4,
                meaning: "Unauthorised (authenticated user lacks required role/claims)",
            },
            ExitCodeSpec {
                code: 5,
                meaning: "Domain refusal (4xx business refusal; verbatim JSON refusal emitted on stdout)",
            },
            ExitCodeSpec {
                code: 6,
                meaning: "Transport, discovery, or upstream 5xx error",
            },
        ],
        roles: vec!["customer", "merchandiser", "picker", "carrier"],
        commands: vec![
            CommandSpec {
                command: "login",
                use_case: None,
                summary: "Authenticate with Keycloak OIDC (PKCE loopback default, --device-flow for SSH/headless, or dev password grant).",
                required_role: None,
                http_route: None,
                idempotency_key_required: false,
                supports_dry_run: false,
                input_schema: json!({"flags": ["--device-flow", "--username <u > --password <p>"]}),
                output_schema: json!({"type": "SessionInfo"}),
                possible_refusals: &[],
                examples: &[
                    "the-shop login",
                    "the-shop login --device-flow",
                    "the-shop login --username alice --password alice-dev --json",
                ],
            },
            CommandSpec {
                command: "whoami",
                use_case: None,
                summary: "Inspect active session identity, roles, authorized command groups, and configured gateway URLs.",
                required_role: None,
                http_route: None,
                idempotency_key_required: false,
                supports_dry_run: false,
                input_schema: json!({}),
                output_schema: json!({"type": "SessionInfo"}),
                possible_refusals: &[],
                examples: &["the-shop whoami --json"],
            },
            CommandSpec {
                command: "doctor",
                use_case: None,
                summary: "Verify OIDC discovery reachability, context gateway /healthz endpoints, and token status.",
                required_role: None,
                http_route: Some("GET /healthz + OIDC discovery"),
                idempotency_key_required: false,
                supports_dry_run: false,
                input_schema: json!({}),
                output_schema: json!({"type": "DoctorReport"}),
                possible_refusals: &[],
                examples: &["the-shop doctor --json"],
            },
            CommandSpec {
                command: "describe",
                use_case: None,
                summary: "Emit self-explaining command catalog, schemas, exit codes, and examples for humans and AI agents.",
                required_role: None,
                http_route: None,
                idempotency_key_required: false,
                supports_dry_run: false,
                input_schema: json!({"positional": "[command]"}),
                output_schema: json!({"type": "CliCatalog | CommandSpec"}),
                possible_refusals: &[],
                examples: &[
                    "the-shop describe --json",
                    "the-shop describe \"orders place\" --json",
                ],
            },
            CommandSpec {
                command: "orders place",
                use_case: Some("UC-001"),
                summary: "Place a new customer order with weighed (grams) and/or unit (pieces) product lines.",
                required_role: Some("customer"),
                http_route: Some("POST /ordering/orders"),
                idempotency_key_required: true,
                supports_dry_run: true,
                input_schema: json!({
                    "delivery_date": "YYYY-MM-DD",
                    "delivery_address": {"recipient_name": "string", "street_and_number": "string", "city": "string", "postcode": "string"},
                    "delivery_note": "optional string (1..=200 chars)",
                    "lines": [{"product_code": "string", "requested_quantity": {"grams": 1500}}]
                }),
                output_schema: json!({"type": "PlacedOrderResponse"}),
                possible_refusals: &[
                    "order-request-invalid",
                    "below-minimum-order-value",
                    "request-identifier-conflict",
                    "request-unreadable",
                ],
                examples: &[
                    "the-shop orders place --delivery-date 2026-06-11 --recipient 'Alice' --street '10 Market St' --city London --postcode 'E1 6AN' --line PEAR-CONF:1500g --json",
                    "the-shop orders place --input @order.json --dry-run --json",
                ],
            },
            CommandSpec {
                command: "orders track",
                use_case: Some("UC-010"),
                summary: "Retrieve the consolidated order view (stage, lines, totals, payment, shipment, refunds, history).",
                required_role: Some("customer"),
                http_route: Some("GET /ordering/orders/{order_number}"),
                idempotency_key_required: false,
                supports_dry_run: false,
                input_schema: json!({"order_number": "string"}),
                output_schema: json!({"type": "OrderViewResponse"}),
                possible_refusals: &["order-not-found"],
                examples: &["the-shop orders track ORD-20260609-0001 --json"],
            },
            CommandSpec {
                command: "orders pay",
                use_case: Some("UC-002"),
                summary: "Authorize payment for an order; use --wait to retry 404 payment-pending and 202 processing safely with the same Idempotency-Key.",
                required_role: Some("customer"),
                http_route: Some("POST /billing/payments/{order_number}/attempts"),
                idempotency_key_required: true,
                supports_dry_run: true,
                input_schema: json!({"order_number": "string", "payment_method": "string", "wait": "bool"}),
                output_schema: json!({"type": "AttemptStatusResponse"}),
                possible_refusals: &[
                    "payment-method-blank",
                    "payment-pending",
                    "payment-closed-to-attempts",
                    "earlier-attempt-awaiting-reply",
                    "order-cut-off-reached",
                    "request-identifier-conflict",
                ],
                examples: &[
                    "the-shop orders pay ORD-20260609-0001 --payment-method card-visa-4242 --wait --json",
                ],
            },
            CommandSpec {
                command: "orders cancel",
                use_case: Some("UC-003"),
                summary: "Cancel a customer order strictly prior to its cut-off at 0.00 charge.",
                required_role: Some("customer"),
                http_route: Some("PUT /ordering/orders/{order_number}/cancellation"),
                idempotency_key_required: true,
                supports_dry_run: true,
                input_schema: json!({"order_number": "string"}),
                output_schema: json!({"type": "CancellationResponse"}),
                possible_refusals: &[
                    "order-not-found",
                    "order-stage-too-late",
                    "order-cut-off-reached",
                    "request-identifier-conflict",
                ],
                examples: &["the-shop orders cancel ORD-20260609-0001 --json"],
            },
            CommandSpec {
                command: "orders refund-line",
                use_case: Some("UC-009"),
                summary: "Request an automated line refund on a delivered order within the 48-hour post-delivery window.",
                required_role: Some("customer"),
                http_route: Some("POST /ordering/orders/{order_number}/line-refunds"),
                idempotency_key_required: true,
                supports_dry_run: true,
                input_schema: json!({
                    "order_number": "string",
                    "product_code": "string",
                    "reason": "damaged | poor-quality | wrong-product"
                }),
                output_schema: json!({"type": "RefundResponse"}),
                possible_refusals: &[
                    "refund-reason-unknown",
                    "order-not-found",
                    "order-not-delivered",
                    "outside-refund-window",
                    "product-not-on-order",
                    "nothing-charged",
                    "line-already-refunded",
                ],
                examples: &[
                    "the-shop orders refund-line ORD-20260609-0001 --product-code PEAR-CONF --reason damaged --json",
                ],
            },
            CommandSpec {
                command: "orders list",
                use_case: Some("UC-016"),
                summary: "List own customer orders with search, stage filter, sort, and keyset pagination.",
                required_role: Some("customer"),
                http_route: Some("GET /ordering/orders"),
                idempotency_key_required: false,
                supports_dry_run: false,
                input_schema: json!({"q": "optional string", "stage": "optional string", "sort": "optional string", "limit": "optional 1..=100", "cursor": "optional string"}),
                output_schema: json!({"type": "CustomerOrderListResponse"}),
                possible_refusals: &[
                    "page-limit-out-of-bounds",
                    "order-stage-unknown",
                    "sort-order-unknown",
                    "cursor-invalid",
                ],
                examples: &["the-shop orders list --stage confirmed --limit 20 --json"],
            },
            CommandSpec {
                command: "catalogue list",
                use_case: Some("UC-014"),
                summary: "Browse the offered customer catalogue (`on-offer` products only) with search, filter, sort, and pagination.",
                required_role: Some("customer"),
                http_route: Some("GET /ordering/catalogue"),
                idempotency_key_required: false,
                supports_dry_run: false,
                input_schema: json!({"q": "optional string", "selling_method": "optional weighed|unit", "sort": "optional string", "limit": "optional 1..=100", "cursor": "optional string"}),
                output_schema: json!({"type": "OfferedCatalogueResponse"}),
                possible_refusals: &[
                    "page-limit-out-of-bounds",
                    "selling-method-unknown",
                    "sort-order-unknown",
                    "cursor-invalid",
                ],
                examples: &["the-shop catalogue list --selling-method weighed --json"],
            },
            CommandSpec {
                command: "products add",
                use_case: Some("UC-011"),
                summary: "Add a new product to the catalogue with permanent selling method and initial price in cents.",
                required_role: Some("merchandiser"),
                http_route: Some("POST /ordering/products"),
                idempotency_key_required: true,
                supports_dry_run: true,
                input_schema: json!({
                    "code": "string",
                    "name": "string",
                    "selling_method": "weighed | unit",
                    "price_cents": 450
                }),
                output_schema: json!({"type": "ProductConfirmationResponse"}),
                possible_refusals: &[
                    "product-code-blank",
                    "product-name-blank",
                    "selling-method-unknown",
                    "product-price-below-one-cent",
                    "product-code-taken",
                ],
                examples: &[
                    "the-shop products add --code PEAR-CONF --name 'Conference Pear' --selling-method weighed --price-cents 450 --json",
                ],
            },
            CommandSpec {
                command: "products set-price",
                use_case: Some("UC-012"),
                summary: "Update the current price (in cents) of an existing product for future orders.",
                required_role: Some("merchandiser"),
                http_route: Some("PUT /ordering/products/{code}/price"),
                idempotency_key_required: true,
                supports_dry_run: true,
                input_schema: json!({"code": "string", "price_cents": 500}),
                output_schema: json!({"type": "ProductConfirmationResponse"}),
                possible_refusals: &["product-price-below-one-cent", "product-not-found"],
                examples: &["the-shop products set-price PEAR-CONF --price-cents 500 --json"],
            },
            CommandSpec {
                command: "products set-status",
                use_case: Some("UC-013"),
                summary: "Change a product's offer status to on-offer or withdrawn.",
                required_role: Some("merchandiser"),
                http_route: Some("PUT /ordering/products/{code}/offer-status"),
                idempotency_key_required: true,
                supports_dry_run: true,
                input_schema: json!({"code": "string", "offer_status": "on-offer | withdrawn"}),
                output_schema: json!({"type": "ProductConfirmationResponse"}),
                possible_refusals: &["offer-status-unknown", "product-not-found"],
                examples: &["the-shop products set-status PEAR-CONF --status withdrawn --json"],
            },
            CommandSpec {
                command: "products list",
                use_case: Some("UC-015"),
                summary: "List all catalogue products for merchandising with search, offer-status/selling-method filters, sort, and pagination.",
                required_role: Some("merchandiser"),
                http_route: Some("GET /ordering/products"),
                idempotency_key_required: false,
                supports_dry_run: false,
                input_schema: json!({"q": "optional string", "offer_status": "optional on-offer|withdrawn", "selling_method": "optional weighed|unit", "sort": "optional string", "limit": "optional 1..=100", "cursor": "optional string"}),
                output_schema: json!({"type": "CatalogueProductListResponse"}),
                possible_refusals: &[
                    "page-limit-out-of-bounds",
                    "offer-status-unknown",
                    "selling-method-unknown",
                    "sort-order-unknown",
                    "cursor-invalid",
                ],
                examples: &["the-shop products list --offer-status on-offer --json"],
            },
            CommandSpec {
                command: "picking list",
                use_case: Some("UC-005"),
                summary: "Retrieve eligible shipments awaiting picking past cut-off, sorted by earliest delivery date.",
                required_role: Some("picker"),
                http_route: Some("GET /shipping/picking-list"),
                idempotency_key_required: false,
                supports_dry_run: false,
                input_schema: json!({}),
                output_schema: json!({"type": "PickingListResponse"}),
                possible_refusals: &["shipping-unavailable"],
                examples: &["the-shop picking list --json"],
            },
            CommandSpec {
                command: "picking submit",
                use_case: Some("UC-006"),
                summary: "Submit picked quantities (grams or pieces, including 0 for unavailable items) for a shipment.",
                required_role: Some("picker"),
                http_route: Some("PUT /shipping/shipments/{order_number}/picking-result"),
                idempotency_key_required: true,
                supports_dry_run: true,
                input_schema: json!({
                    "order_number": "string",
                    "lines": [{"product_code": "string", "picked_quantity": {"grams": 1520}}]
                }),
                output_schema: json!({"type": "PickingConfirmationResponse"}),
                possible_refusals: &[
                    "picking-result-unreadable",
                    "shipment-not-found",
                    "picking-conflict",
                    "shipment-not-awaiting-picking",
                    "order-cut-off-not-reached",
                    "picking-result-invalid",
                ],
                examples: &[
                    "the-shop picking submit ORD-20260609-0001 --line PEAR-CONF:1520g --line OIL-OLIV:2p --json",
                    "the-shop picking submit ORD-20260609-0001 --input @picking.json --json",
                ],
            },
            CommandSpec {
                command: "shipments dispatch",
                use_case: Some("UC-007"),
                summary: "Confirm carrier collection of a picked shipment under a permanent tracking number and handover timestamp.",
                required_role: Some("carrier"),
                http_route: Some("PUT /shipping/shipments/{order_number}/dispatch"),
                idempotency_key_required: false,
                supports_dry_run: true,
                input_schema: json!({
                    "order_number": "string",
                    "tracking_number": "string (1..=64)",
                    "handed_over_at": "RFC3339 whole-second UTC (defaults to now)"
                }),
                output_schema: json!({"type": "DispatchConfirmationResponse"}),
                possible_refusals: &[
                    "tracking-number-malformed",
                    "shipment-not-found",
                    "dispatch-conflict",
                    "shipment-cancelled",
                    "shipment-not-picked",
                    "handover-timestamp-out-of-bounds",
                    "tracking-number-taken",
                ],
                examples: &[
                    "the-shop shipments dispatch ORD-20260609-0001 --tracking-number TRK-2026-001 --json",
                ],
            },
            CommandSpec {
                command: "shipments deliver",
                use_case: Some("UC-008"),
                summary: "Record delivery or permanent delivery failure for a dispatched shipment.",
                required_role: Some("carrier"),
                http_route: Some("PUT /shipping/shipments/{order_number}/delivery-outcome"),
                idempotency_key_required: false,
                supports_dry_run: true,
                input_schema: json!({
                    "order_number": "string",
                    "outcome": "delivered | failed",
                    "delivered_at": "RFC3339 UTC (when outcome=delivered, defaults to now)",
                    "failure_reason": "recipient-absent | parcel-damaged | parcel-lost (when outcome=failed)"
                }),
                output_schema: json!({"type": "DeliveryConfirmationResponse"}),
                possible_refusals: &[
                    "delivery-outcome-unknown",
                    "delivery-timestamp-missing",
                    "failure-reason-unknown",
                    "shipment-not-found",
                    "not-the-dispatching-carrier",
                    "delivery-outcome-conflict",
                    "shipment-not-dispatched",
                    "delivery-timestamp-out-of-bounds",
                ],
                examples: &[
                    "the-shop shipments deliver ORD-20260609-0001 --outcome delivered --json",
                    "the-shop shipments deliver ORD-20260609-0001 --outcome failed --failure-reason recipient-absent --json",
                ],
            },
            CommandSpec {
                command: "shipments list",
                use_case: Some("UC-017"),
                summary: "List carrier-eligible shipments (`picked` and own post-dispatch stages) with search, stage/date filters, sort, and pagination.",
                required_role: Some("carrier"),
                http_route: Some("GET /shipping/shipments"),
                idempotency_key_required: false,
                supports_dry_run: false,
                input_schema: json!({"q": "optional string", "stage": "optional string", "delivery_date": "optional YYYY-MM-DD", "sort": "optional string", "limit": "optional 1..=100", "cursor": "optional string"}),
                output_schema: json!({"type": "CarrierShipmentListResponse"}),
                possible_refusals: &[
                    "page-limit-out-of-bounds",
                    "shipment-stage-unknown",
                    "delivery-date-invalid",
                    "sort-order-unknown",
                    "cursor-invalid",
                ],
                examples: &["the-shop shipments list --stage picked --json"],
            },
        ],
    }
}

pub fn format_catalog_human(catalog: &CliCatalog) -> String {
    let mut out = String::new();
    out.push_str(&format!(
        "{} v{} — {}\n",
        catalog.binary, catalog.version, catalog.description
    ));
    out.push_str(&format!("Shop time zone: {}\n\n", catalog.shop_time_zone));
    out.push_str("Exit codes:\n");
    for ec in &catalog.exit_codes {
        out.push_str(&format!("  {}  {}\n", ec.code, ec.meaning));
    }
    out.push_str("\nCommands:\n");
    for cmd in &catalog.commands {
        let role = cmd.required_role.unwrap_or("public/any");
        let uc = cmd.use_case.unwrap_or("-");
        out.push_str(&format!(
            "  {:<22} [{:<12}] ({:<6}) {}\n",
            cmd.command, role, uc, cmd.summary
        ));
    }
    out.push_str("\nTip: run `the-shop describe --json` or `the-shop describe \"<command>\" --json` for full machine-readable schemas.\n");
    out
}

pub fn format_command_human(cmd: &CommandSpec) -> String {
    let mut out = String::new();
    out.push_str(&format!("Command: the-shop {}\n", cmd.command));
    out.push_str(&format!("Summary: {}\n", cmd.summary));
    if let Some(uc) = cmd.use_case {
        out.push_str(&format!("Use case: {uc}\n"));
    }
    if let Some(role) = cmd.required_role {
        out.push_str(&format!("Required role: {role}\n"));
    }
    if let Some(route) = cmd.http_route {
        out.push_str(&format!("HTTP route: {route}\n"));
    }
    out.push_str(&format!(
        "Idempotency-Key required: {} | Supports --dry-run: {}\n",
        cmd.idempotency_key_required, cmd.supports_dry_run
    ));
    if !cmd.possible_refusals.is_empty() {
        out.push_str(&format!(
            "Possible refusals: {}\n",
            cmd.possible_refusals.join(", ")
        ));
    }
    out.push_str("\nExamples:\n");
    for ex in cmd.examples {
        out.push_str(&format!("  {ex}\n"));
    }
    out
}
