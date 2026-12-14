//! Centralized contract golden-sample round-trip coverage test enforcing 100% coverage of
//! `contracts/samples/manifest.json`, domain-to-DTO response projections, full consumer field
//! assertions, shared fixture parity (`tests/fixtures/*.json`), and HTTP structural boundary checks.
//! @implements UC-014, UC-015, UC-016, UC-017, ADR-0003, ADR-0004, ADR-0005, ADR-0006, ADR-0007, ADR-0011, ADR-0013

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use axum::Router;
use axum::body::{Body, to_bytes};
use axum::http::{Method, Request, StatusCode};
use axum::response::Response;
use billing_application::ports::{
    BillingStore, BillingTx, IncomingEvent as BilIncomingEvent, PaymentProviderPort,
    RequestRecord as BilRequestRecord,
};
use billing_application::use_cases::{BillingService, PayFailureRefusal};
use billing_domain::payment::{
    AttemptRefusal, AttemptSummary, BillingEvent, Escalation as BilEscalation, Payment,
    ProviderInstruction, ProviderReply,
};
use billing_infra::messaging::events_dto as bil_events;
use billing_infra::provider::http_client::{WireInstructionReply, WireInstructionRequest};
use billing_presentation::dto::{AttemptStatusResponse, PaymentAttemptRequest};
use billing_presentation::refusals as bil_refusals;
use chrono::{DateTime, NaiveDate, Utc};
use clock::FixedClock;
use notifications_application::ports::IncomingEvent as NtfIncomingEvent;
use notifications_domain::recipient::{FinalizedLineSummary, FinalizedQuantity};
use notifications_infra::messaging::events_dto as ntf_events;
use ordering_application::ports::{
    IncomingEvent as OrdIncomingEvent, OrderingStore, OrderingTx, RequestRecord as OrdRequestRecord,
};
use ordering_application::use_cases::{
    CancelFailureRefusal, CatalogueFailureRefusal, LineRefundFailureRefusal, OrderingService,
    PlaceFailureRefusal, TrackRefusal,
};
use ordering_domain::catalogue::{self, CatalogueRefusal};
use ordering_domain::order::{
    self as ord_order, CancelRefusal, LineRefundRefusal, Order, OrderLine, OrderStage,
    OrderingEvent, PlacementRefusal, PlacementViolation,
};
use ordering_domain::queries::{
    CatalogueProductView, CatalogueProductsQuery, CustomerOrdersQuery, OfferedCatalogueQuery,
    OfferedProductView, OrderSummary, PageResult as OrdPageResult, browse_offered_catalogue,
    list_catalogue_products, list_customer_orders,
};
use ordering_domain::types::{
    CancellationReason, DeliveryAddress, FailureReason as OrdFailureReason, HistoryEntry,
    OfferStatus, PaymentDisplayStatus, PaymentFacts, PickedQuantity, Product, RefundCause,
    RefundReason, RefundRecord, RefundStage, RequestedQuantity, SellingMethod,
};
use ordering_infra::messaging::events_dto as ord_events;
use ordering_presentation::dto::{
    AddProductRequest, CancellationResponse, CatalogueProductsResponse, CustomerOrdersResponse,
    LineRefundRequest, OfferStatusRequest, OfferedCatalogueResponse, OrderViewResponse,
    PlaceOrderRequest, PlacedOrderResponse, ProductConfirmationResponse, ProductPriceRequest,
    RefundResponse,
};
use ordering_presentation::refusals as ord_refusals;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use shipping_application::ports::{
    IncomingEvent as ShpIncomingEvent, RequestRecord as ShpRequestRecord, ShippingStore, ShippingTx,
};
use shipping_application::use_cases::{PickFailureRefusal, ShippingService};
use shipping_domain::queries::{
    CarrierShipmentSummary, CarrierShipmentsQuery, PageResult as ShpPageResult,
    list_carrier_shipments,
};
use shipping_domain::shipment::{
    self, DeliveryAddress as ShpAddress, DeliveryOutcomeRefusal, DispatchRefusal,
    FailureReason as ShpFailureReason, PickRefusal, PickingProblem, PickingViolation, Quantity,
    SellingMethod as ShpSellingMethod, ShipmentLine, ShipmentStage, ShippingEscalation,
    ShippingEvent,
};
use shipping_infra::messaging::events_dto as shp_events;
use shipping_presentation::dto::{
    CarrierShipmentsResponse, DeliveryConfirmationResponse, DeliveryOutcomeRequest,
    DispatchConfirmationResponse, DispatchRequest, PickingConfirmationResponse,
    PickingListResponse, PickingResultRequest,
};
use shipping_presentation::refusals as shp_refusals;
use tower::ServiceExt;
use workflow::{CommitError, Failure};

#[derive(Debug, Deserialize)]
struct Manifest {
    samples: Vec<ManifestEntry>,
}

#[derive(Debug, Deserialize)]
struct ManifestEntry {
    file: String,
}

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

fn read_sample(rel: &str) -> (String, Value) {
    let path = repo_root().join("contracts/samples").join(rel);
    let raw = fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("failed reading {}: {e}", path.display()));
    let val: Value = serde_json::from_str(&raw)
        .unwrap_or_else(|e| panic!("invalid JSON in {}: {e}", path.display()));
    (raw, val)
}

fn assert_dto_roundtrip<T>(rel: &str)
where
    T: DeserializeOwned + serde::Serialize,
{
    let (raw, expected) = read_sample(rel);
    let decoded: T =
        serde_json::from_str(&raw).unwrap_or_else(|e| panic!("decode failed on {rel}: {e}"));
    let actual =
        serde_json::to_value(&decoded).unwrap_or_else(|e| panic!("encode failed on {rel}: {e}"));
    assert_eq!(actual, expected, "JSON roundtrip mismatch on {rel}");
}

async fn response_json(resp: Response) -> (StatusCode, Value) {
    let status = resp.status();
    let bytes = to_bytes(resp.into_body(), 64 * 1024).await.unwrap();
    let val: Value = serde_json::from_slice(&bytes).unwrap();
    (status, val)
}

#[tokio::test]
async fn all_manifest_samples_decode_project_from_domain_and_reencode_without_diff() {
    let manifest_raw =
        fs::read_to_string(repo_root().join("contracts/samples/manifest.json")).unwrap();
    let manifest: Manifest = serde_json::from_str(&manifest_raw).unwrap();
    assert!(!manifest.samples.is_empty());

    let mut verified = BTreeSet::new();
    for f in verify_event_samples() {
        verified.insert(f);
    }
    for f in verify_internal_http_samples() {
        verified.insert(f);
    }
    for f in verify_provider_http_samples() {
        verified.insert(f);
    }
    for f in verify_bff_session_http_samples().await {
        verified.insert(f);
    }
    for f in verify_refusal_samples().await {
        verified.insert(f);
    }

    let declared: BTreeSet<String> = manifest.samples.into_iter().map(|s| s.file).collect();
    let uncovered: Vec<&String> = declared.difference(&verified).collect();
    assert!(
        uncovered.is_empty(),
        "manifest.json samples missing Rust DTO roundtrip verification: {uncovered:?}"
    );
}

#[test]
fn shared_fixtures_match_contract_request_samples() {
    let fixtures_dir = repo_root().join("tests/fixtures");
    let wx: Value = serde_json::from_str(
        &fs::read_to_string(fixtures_dir.join("worked-example-order.json")).unwrap(),
    )
    .unwrap();
    let addr: Value = serde_json::from_str(
        &fs::read_to_string(fixtures_dir.join("delivery-address.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(wx["order_request"]["delivery_address"], addr);

    let place_req: PlaceOrderRequest =
        serde_json::from_value(wx["order_request"].clone()).expect("decode fixture order_request");
    let (_, expected_place) = read_sample("http/ordering-place-order-request.json");
    assert_eq!(serde_json::to_value(&place_req).unwrap(), expected_place);

    let pick_req: PickingResultRequest = serde_json::from_value(wx["picking_result"].clone())
        .expect("decode fixture picking_result");
    let (_, expected_pick) = read_sample("http/shipping-picking-result-request.json");
    assert_eq!(serde_json::to_value(&pick_req).unwrap(), expected_pick);
}

fn verify_event_samples() -> Vec<String> {
    let ts = |s: &str| clock::parse_rfc3339_utc(s).unwrap();
    let delivery_date = NaiveDate::parse_from_str("2026-03-04", "%Y-%m-%d").unwrap();
    let addr = DeliveryAddress {
        recipient_name: "Ada Lovelace".to_owned(),
        street_and_number: "12 High St".to_owned(),
        city: "London".to_owned(),
        postcode: "SW1A 1AA".to_owned(),
    };
    let lines = vec![
        OrderLine {
            product_code: "PEAR-CONF".to_owned(),
            product_name: "Conference pears".to_owned(),
            selling_method: SellingMethod::Weighed,
            requested_quantity: RequestedQuantity::Grams(500),
            agreed_price_cents: 201,
            estimated_amount_cents: 101,
            picked_quantity: Some(PickedQuantity::Grams(540)),
            final_amount_cents: Some(109),
        },
        OrderLine {
            product_code: "APPL-GALA".to_owned(),
            product_name: "Gala apples".to_owned(),
            selling_method: SellingMethod::Weighed,
            requested_quantity: RequestedQuantity::Grams(500),
            agreed_price_cents: 201,
            estimated_amount_cents: 100,
            picked_quantity: Some(PickedQuantity::Grams(0)),
            final_amount_cents: Some(0),
        },
        OrderLine {
            product_code: "OIL-OLIV-1L".to_owned(),
            product_name: "Olive oil, 1 litre".to_owned(),
            selling_method: SellingMethod::Unit,
            requested_quantity: RequestedQuantity::Pieces(2),
            agreed_price_cents: 890,
            estimated_amount_cents: 1780,
            picked_quantity: Some(PickedQuantity::Pieces(2)),
            final_amount_cents: Some(1780),
        },
    ];
    let base_order = Order {
        order_number: "O-1001".to_owned(),
        version: 1,
        stage: OrderStage::AwaitingPayment,
        customer_id: "CUST-1".to_owned(),
        placed_at: ts("2026-03-02T10:15:00Z"),
        delivery_date,
        delivery_address: addr,
        delivery_note: None,
        order_cut_off: ts("2026-03-03T20:00:00Z"),
        lines,
        delivery_fee_cents: 490,
        estimated_merchandise_total_cents: 1981,
        estimated_total_cents: 2471,
        maximum_merchandise_total_cents: 2001,
        maximum_total_cents: 2491,
        payment: PaymentFacts {
            status: PaymentDisplayStatus::Open,
            latest_decline_reason: None,
            authorized_cents: None,
            captured_cents: None,
            released_cents: None,
        },
        refunds: Vec::new(),
        history: Vec::new(),
    };

    // 1. ordering.order-placed — assert ALL decoded consumer fields!
    let f1 = "events/ordering.order-placed.json";
    let (raw1, exp1) = read_sample(f1);
    assert_eq!(
        bil_events::decode_incoming("ordering.order-placed", raw1.as_bytes()).unwrap(),
        BilIncomingEvent::OrderPlaced {
            event_id: "evt-0001".to_owned(),
            order_number: "O-1001".to_owned(),
            customer_id: "CUST-1".to_owned(),
            maximum_total_cents: 2491,
            order_cut_off: ts("2026-03-03T20:00:00Z"),
        }
    );
    assert_eq!(
        ntf_events::decode_incoming("ordering.order-placed", raw1.as_bytes()).unwrap(),
        NtfIncomingEvent::OrderPlaced {
            event_id: "evt-0001".to_owned(),
            order_number: "O-1001".to_owned(),
            customer_email: "ada@example.com".to_owned(),
            estimated_total_cents: 2471,
            maximum_total_cents: 2491,
            order_cut_off: ts("2026-03-03T20:00:00Z"),
            occurred_at: ts("2026-03-02T10:15:00Z"),
        }
    );
    let enc1 = ord_events::encode_outgoing(
        &OrderingEvent::OrderPlaced {
            order: base_order.clone(),
            customer_email: "ada@example.com".to_owned(),
        },
        "evt-0001".to_owned(),
    )
    .unwrap();
    assert_eq!(serde_json::from_str::<Value>(&enc1.payload).unwrap(), exp1);

    // 2. ordering.order-confirmed & ordering.order-confirmed-with-note
    let f2 = "events/ordering.order-confirmed.json";
    let (raw2, exp2) = read_sample(f2);
    let shp_conf =
        shp_events::decode_incoming("ordering.order-confirmed", raw2.as_bytes()).unwrap();
    let ShpIncomingEvent::OrderConfirmed {
        event_id: ref sc_id,
        order_number: ref sc_ord,
        delivery_date: sc_dd,
        order_cut_off: sc_co,
        ref delivery_note,
        lines: ref sc_lines,
        ..
    } = shp_conf
    else {
        panic!("expected OrderConfirmed");
    };
    assert_eq!(sc_id, "evt-0004");
    assert_eq!(sc_ord, "O-1001");
    assert_eq!(sc_dd, delivery_date);
    assert_eq!(sc_co, ts("2026-03-03T20:00:00Z"));
    assert_eq!(*delivery_note, None);
    assert_eq!(sc_lines.len(), 3);
    assert_eq!(
        ntf_events::decode_incoming("ordering.order-confirmed", raw2.as_bytes()).unwrap(),
        NtfIncomingEvent::OrderConfirmed {
            event_id: "evt-0004".to_owned(),
            order_number: "O-1001".to_owned(),
            occurred_at: ts("2026-03-02T10:17:01Z"),
        }
    );
    let mut confirmed = base_order.clone();
    confirmed.stage = OrderStage::Confirmed {
        confirmed_at: ts("2026-03-02T10:17:01Z"),
    };
    let enc2 = ord_events::encode_outgoing(
        &OrderingEvent::OrderConfirmed {
            order: confirmed.clone(),
        },
        "evt-0004".to_owned(),
    )
    .unwrap();
    assert_eq!(serde_json::from_str::<Value>(&enc2.payload).unwrap(), exp2);

    let f2b = "events/ordering.order-confirmed-with-note.json";
    let (raw2b, exp2b) = read_sample(f2b);
    let ShpIncomingEvent::OrderConfirmed {
        delivery_note: dn2b,
        ..
    } = shp_events::decode_incoming("ordering.order-confirmed", raw2b.as_bytes()).unwrap()
    else {
        panic!("expected OrderConfirmed");
    };
    assert_eq!(dn2b.as_deref(), Some("Leave by the back gate"));
    assert_eq!(
        ntf_events::decode_incoming("ordering.order-confirmed", raw2b.as_bytes()).unwrap(),
        NtfIncomingEvent::OrderConfirmed {
            event_id: "evt-0004-note".to_owned(),
            order_number: "O-1001".to_owned(),
            occurred_at: ts("2026-03-02T10:17:01Z"),
        }
    );
    let mut confirmed_note = confirmed;
    confirmed_note.delivery_note = Some("Leave by the back gate".to_owned());
    let enc2b = ord_events::encode_outgoing(
        &OrderingEvent::OrderConfirmed {
            order: confirmed_note,
        },
        "evt-0004-note".to_owned(),
    )
    .unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(&enc2b.payload).unwrap(),
        exp2b
    );

    // 3. ordering.order-cancelled
    let f3 = "events/ordering.order-cancelled.json";
    let (raw3, exp3) = read_sample(f3);
    assert_eq!(
        bil_events::decode_incoming("ordering.order-cancelled", raw3.as_bytes()).unwrap(),
        BilIncomingEvent::OrderCancelled {
            event_id: "evt-0100".to_owned(),
            order_number: "O-1002".to_owned(),
        }
    );
    assert_eq!(
        shp_events::decode_incoming("ordering.order-cancelled", raw3.as_bytes()).unwrap(),
        ShpIncomingEvent::OrderCancelled {
            event_id: "evt-0100".to_owned(),
            order_number: "O-1002".to_owned(),
        }
    );
    assert_eq!(
        ntf_events::decode_incoming("ordering.order-cancelled", raw3.as_bytes()).unwrap(),
        NtfIncomingEvent::OrderCancelled {
            event_id: "evt-0100".to_owned(),
            order_number: "O-1002".to_owned(),
            cancellation_reason: "customer-request".to_owned(),
            occurred_at: ts("2026-03-03T19:00:00Z"),
        }
    );
    let enc3 = ord_events::encode_outgoing(
        &OrderingEvent::OrderCancelled {
            order_number: "O-1002".to_owned(),
            reason: CancellationReason::CustomerRequest,
            occurred_at: ts("2026-03-03T19:00:00Z"),
        },
        "evt-0100".to_owned(),
    )
    .unwrap();
    assert_eq!(serde_json::from_str::<Value>(&enc3.payload).unwrap(), exp3);

    // 4. ordering.order-total-finalized
    let f4 = "events/ordering.order-total-finalized.json";
    let (raw4, exp4) = read_sample(f4);
    assert_eq!(
        bil_events::decode_incoming("ordering.order-total-finalized", raw4.as_bytes()).unwrap(),
        BilIncomingEvent::OrderTotalFinalized {
            event_id: "evt-0006".to_owned(),
            order_number: "O-1001".to_owned(),
            final_total_cents: 2379,
        }
    );
    assert_eq!(
        ntf_events::decode_incoming("ordering.order-total-finalized", raw4.as_bytes()).unwrap(),
        NtfIncomingEvent::OrderTotalFinalized {
            event_id: "evt-0006".to_owned(),
            order_number: "O-1001".to_owned(),
            lines: vec![
                FinalizedLineSummary {
                    product_code: "PEAR-CONF".to_owned(),
                    picked_quantity: FinalizedQuantity::Grams(540),
                    final_amount_cents: 109,
                },
                FinalizedLineSummary {
                    product_code: "APPL-GALA".to_owned(),
                    picked_quantity: FinalizedQuantity::Grams(0),
                    final_amount_cents: 0,
                },
                FinalizedLineSummary {
                    product_code: "OIL-OLIV-1L".to_owned(),
                    picked_quantity: FinalizedQuantity::Pieces(2),
                    final_amount_cents: 1780,
                },
            ],
            final_total_cents: 2379,
            occurred_at: ts("2026-03-04T07:40:01Z"),
        }
    );
    let mut finalized = base_order;
    finalized.stage = OrderStage::Finalized {
        confirmed_at: ts("2026-03-02T10:17:01Z"),
        final_merchandise_total_cents: 1889,
        final_total_cents: 2379,
    };
    let enc4 = ord_events::encode_outgoing(
        &OrderingEvent::OrderTotalFinalized {
            order: finalized,
            occurred_at: ts("2026-03-04T07:40:01Z"),
        },
        "evt-0006".to_owned(),
    )
    .unwrap();
    assert_eq!(serde_json::from_str::<Value>(&enc4.payload).unwrap(), exp4);

    // 5. ordering.order-undelivered
    let f5 = "events/ordering.order-undelivered.json";
    let (raw5, exp5) = read_sample(f5);
    assert_eq!(
        ntf_events::decode_incoming("ordering.order-undelivered", raw5.as_bytes()).unwrap(),
        NtfIncomingEvent::OrderUndelivered {
            event_id: "evt-0200".to_owned(),
            order_number: "O-1003".to_owned(),
            failure_reason: "parcel-lost".to_owned(),
            refund_amount_cents: Some(2379),
            occurred_at: ts("2026-03-04T11:20:01Z"),
        }
    );
    let enc5 = ord_events::encode_outgoing(
        &OrderingEvent::OrderUndelivered {
            order_number: "O-1003".to_owned(),
            failure_reason: OrdFailureReason::ParcelLost,
            delivery_refund: Some(("REF-2".to_owned(), 2379)),
            occurred_at: ts("2026-03-04T11:20:01Z"),
        },
        "evt-0200".to_owned(),
    )
    .unwrap();
    assert_eq!(serde_json::from_str::<Value>(&enc5.payload).unwrap(), exp5);

    // 6. ordering.refund-granted
    let f6 = "events/ordering.refund-granted.json";
    let (raw6, exp6) = read_sample(f6);
    assert_eq!(
        bil_events::decode_incoming("ordering.refund-granted", raw6.as_bytes()).unwrap(),
        BilIncomingEvent::RefundGranted {
            event_id: "evt-0010".to_owned(),
            order_number: "O-1001".to_owned(),
            refund_reference: "REF-1".to_owned(),
            amount_cents: 109,
        }
    );
    let enc6 = ord_events::encode_outgoing(
        &OrderingEvent::RefundGranted {
            order_number: "O-1001".to_owned(),
            refund: RefundRecord {
                reference: "REF-1".to_owned(),
                amount_cents: 109,
                cause: RefundCause::LineRefund {
                    product_code: "PEAR-CONF".to_owned(),
                    reason: RefundReason::PoorQuality,
                },
                granted_at: ts("2026-03-05T09:00:00Z"),
                stage: RefundStage::Granted,
            },
            occurred_at: ts("2026-03-05T09:00:00Z"),
        },
        "evt-0010".to_owned(),
    )
    .unwrap();
    assert_eq!(serde_json::from_str::<Value>(&enc6.payload).unwrap(), exp6);

    // 7..12. billing.* events
    let f7 = "events/billing.payment-authorized.json";
    let (raw7, exp7) = read_sample(f7);
    let OrdIncomingEvent::PaymentAuthorized {
        event_id: id7,
        order_number: onum7,
        authorized_cents: amt7,
        occurred_at: occ7,
    } = ord_events::decode_incoming("billing.payment-authorized", raw7.as_bytes()).unwrap()
    else {
        panic!("expected PaymentAuthorized");
    };
    let enc7 = bil_events::encode_outgoing(
        &BillingEvent::PaymentAuthorized {
            order_number: onum7,
            authorized_amount_cents: amt7,
            occurred_at: occ7,
        },
        id7,
    )
    .unwrap();
    assert_eq!(serde_json::from_str::<Value>(&enc7.payload).unwrap(), exp7);

    let f8 = "events/billing.payment-declined.json";
    let (raw8, exp8) = read_sample(f8);
    let OrdIncomingEvent::PaymentDeclined {
        event_id: id8,
        order_number: onum8,
        reason: r8,
        occurred_at: occ8,
    } = ord_events::decode_incoming("billing.payment-declined", raw8.as_bytes()).unwrap()
    else {
        panic!("expected PaymentDeclined");
    };
    assert_eq!(
        ntf_events::decode_incoming("billing.payment-declined", raw8.as_bytes()).unwrap(),
        NtfIncomingEvent::PaymentDeclined {
            event_id: id8.clone(),
            order_number: onum8.clone(),
            decline_reason: r8.clone(),
            occurred_at: occ8,
        }
    );
    let enc8 = bil_events::encode_outgoing(
        &BillingEvent::PaymentDeclined {
            order_number: onum8,
            decline_reason: r8,
            occurred_at: occ8,
        },
        id8,
    )
    .unwrap();
    assert_eq!(serde_json::from_str::<Value>(&enc8.payload).unwrap(), exp8);

    let f9 = "events/billing.payment-lapsed.json";
    let (raw9, exp9) = read_sample(f9);
    let OrdIncomingEvent::PaymentLapsed {
        event_id: id9,
        order_number: onum9,
        occurred_at: occ9,
    } = ord_events::decode_incoming("billing.payment-lapsed", raw9.as_bytes()).unwrap()
    else {
        panic!("expected PaymentLapsed");
    };
    let enc9 = bil_events::encode_outgoing(
        &BillingEvent::PaymentLapsed {
            order_number: onum9,
            occurred_at: occ9,
        },
        id9,
    )
    .unwrap();
    assert_eq!(serde_json::from_str::<Value>(&enc9.payload).unwrap(), exp9);

    let f10 = "events/billing.payment-captured.json";
    let (raw10, exp10) = read_sample(f10);
    let OrdIncomingEvent::PaymentCaptured {
        event_id: id10,
        order_number: onum10,
        captured_cents: cap10,
        released_cents: rel10,
        occurred_at: occ10,
    } = ord_events::decode_incoming("billing.payment-captured", raw10.as_bytes()).unwrap()
    else {
        panic!("expected PaymentCaptured");
    };
    let enc10 = bil_events::encode_outgoing(
        &BillingEvent::PaymentCaptured {
            order_number: onum10,
            captured_amount_cents: cap10,
            released_amount_cents: rel10,
            occurred_at: occ10,
        },
        id10,
    )
    .unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(&enc10.payload).unwrap(),
        exp10
    );

    let f11 = "events/billing.payment-voided.json";
    let (raw11, exp11) = read_sample(f11);
    let OrdIncomingEvent::PaymentVoided {
        event_id: id11,
        order_number: onum11,
        released_cents: rel11,
        occurred_at: occ11,
    } = ord_events::decode_incoming("billing.payment-voided", raw11.as_bytes()).unwrap()
    else {
        panic!("expected PaymentVoided");
    };
    let enc11 = bil_events::encode_outgoing(
        &BillingEvent::PaymentVoided {
            order_number: onum11,
            released_amount_cents: rel11,
            occurred_at: occ11,
        },
        id11,
    )
    .unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(&enc11.payload).unwrap(),
        exp11
    );

    let f12 = "events/billing.payment-refunded.json";
    let (raw12, exp12) = read_sample(f12);
    let OrdIncomingEvent::PaymentRefunded {
        event_id: id12,
        order_number: onum12,
        refund_reference: ref12,
        occurred_at: occ12,
    } = ord_events::decode_incoming("billing.payment-refunded", raw12.as_bytes()).unwrap()
    else {
        panic!("expected PaymentRefunded");
    };
    let amt12 = exp12["data"]["amount_cents"].as_i64().unwrap();
    let cum12 = exp12["data"]["cumulative_refunded_cents"].as_i64().unwrap();
    assert_eq!(
        ntf_events::decode_incoming("billing.payment-refunded", raw12.as_bytes()).unwrap(),
        NtfIncomingEvent::PaymentRefunded {
            event_id: id12.clone(),
            order_number: onum12.clone(),
            amount_cents: amt12,
            occurred_at: occ12,
        }
    );
    let enc12 = bil_events::encode_outgoing(
        &BillingEvent::PaymentRefunded {
            order_number: onum12,
            refund_reference: ref12,
            amount_cents: amt12,
            cumulative_refunded_cents: cum12,
            occurred_at: occ12,
        },
        id12,
    )
    .unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(&enc12.payload).unwrap(),
        exp12
    );

    // 13..17. shipping.* events
    let f13 = "events/shipping.shipment-picked.json";
    let (raw13, exp13) = read_sample(f13);
    let OrdIncomingEvent::ShipmentPicked {
        event_id: id13,
        order_number: onum13,
        lines: picked_lines13,
        occurred_at: occ13,
    } = ord_events::decode_incoming("shipping.shipment-picked", raw13.as_bytes()).unwrap()
    else {
        panic!("expected ShipmentPicked");
    };
    let shp_lines13 = picked_lines13
        .into_iter()
        .map(|(code, q)| {
            let qty = match q {
                PickedQuantity::Grams(g) => Quantity::Grams(i32::try_from(g).unwrap()),
                PickedQuantity::Pieces(p) => Quantity::Pieces(i32::try_from(p).unwrap()),
            };
            (code, qty)
        })
        .collect();
    let enc13 = shp_events::encode_outgoing(
        &ShippingEvent::ShipmentPicked {
            order_number: onum13,
            lines: shp_lines13,
            occurred_at: occ13,
        },
        id13,
    )
    .unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(&enc13.payload).unwrap(),
        exp13
    );

    let f14 = "events/shipping.shipment-unfulfillable.json";
    let (raw14, exp14) = read_sample(f14);
    let OrdIncomingEvent::ShipmentUnfulfillable {
        event_id: id14,
        order_number: onum14,
        occurred_at: occ14,
    } = ord_events::decode_incoming("shipping.shipment-unfulfillable", raw14.as_bytes()).unwrap()
    else {
        panic!("expected ShipmentUnfulfillable");
    };
    let enc14 = shp_events::encode_outgoing(
        &ShippingEvent::ShipmentUnfulfillable {
            order_number: onum14,
            occurred_at: occ14,
        },
        id14,
    )
    .unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(&enc14.payload).unwrap(),
        exp14
    );

    let f15 = "events/shipping.shipment-dispatched.json";
    let (raw15, exp15) = read_sample(f15);
    let OrdIncomingEvent::ShipmentDispatched {
        event_id: id15,
        order_number: onum15,
        carrier_id: cid15,
        tracking_number: tn15,
        handed_over_at: ho15,
        occurred_at: occ15,
    } = ord_events::decode_incoming("shipping.shipment-dispatched", raw15.as_bytes()).unwrap()
    else {
        panic!("expected ShipmentDispatched");
    };
    assert_eq!(
        ntf_events::decode_incoming("shipping.shipment-dispatched", raw15.as_bytes()).unwrap(),
        NtfIncomingEvent::ShipmentDispatched {
            event_id: id15.clone(),
            order_number: onum15.clone(),
            carrier_id: cid15.clone(),
            tracking_number: tn15.clone(),
            occurred_at: occ15,
        }
    );
    let enc15 = shp_events::encode_outgoing(
        &ShippingEvent::ShipmentDispatched {
            order_number: onum15,
            carrier_id: cid15,
            tracking_number: tn15,
            handed_over_at: ho15,
            occurred_at: occ15,
        },
        id15,
    )
    .unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(&enc15.payload).unwrap(),
        exp15
    );

    let f16 = "events/shipping.shipment-delivered.json";
    let (raw16, exp16) = read_sample(f16);
    let OrdIncomingEvent::ShipmentDelivered {
        event_id: id16,
        order_number: onum16,
        delivered_at: del16,
        occurred_at: occ16,
    } = ord_events::decode_incoming("shipping.shipment-delivered", raw16.as_bytes()).unwrap()
    else {
        panic!("expected ShipmentDelivered");
    };
    assert_eq!(
        ntf_events::decode_incoming("shipping.shipment-delivered", raw16.as_bytes()).unwrap(),
        NtfIncomingEvent::ShipmentDelivered {
            event_id: id16.clone(),
            order_number: onum16.clone(),
            delivered_at: del16,
            occurred_at: occ16,
        }
    );
    let enc16 = shp_events::encode_outgoing(
        &ShippingEvent::ShipmentDelivered {
            order_number: onum16,
            delivered_at: del16,
            occurred_at: occ16,
        },
        id16,
    )
    .unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(&enc16.payload).unwrap(),
        exp16
    );

    let f17 = "events/shipping.delivery-failed.json";
    let (raw17, exp17) = read_sample(f17);
    let OrdIncomingEvent::DeliveryFailed {
        event_id: id17,
        order_number: onum17,
        failure_reason: fr17,
        occurred_at: occ17,
    } = ord_events::decode_incoming("shipping.delivery-failed", raw17.as_bytes()).unwrap()
    else {
        panic!("expected DeliveryFailed");
    };
    let shp_fr17 = match fr17 {
        OrdFailureReason::RecipientAbsent => ShpFailureReason::RecipientAbsent,
        OrdFailureReason::ParcelDamaged => ShpFailureReason::ParcelDamaged,
        OrdFailureReason::ParcelLost => ShpFailureReason::ParcelLost,
    };
    let enc17 = shp_events::encode_outgoing(
        &ShippingEvent::DeliveryFailed {
            order_number: onum17,
            failure_reason: shp_fr17,
            occurred_at: occ17,
        },
        id17,
    )
    .unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(&enc17.payload).unwrap(),
        exp17
    );

    vec![
        f1, f2, f2b, f3, f4, f5, f6, f7, f8, f9, f10, f11, f12, f13, f14, f15, f16, f17,
    ]
    .into_iter()
    .map(ToOwned::to_owned)
    .collect()
}

fn verify_internal_http_samples() -> Vec<String> {
    let ts = |s: &str| clock::parse_rfc3339_utc(s).unwrap();
    let delivery_date = NaiveDate::parse_from_str("2026-03-04", "%Y-%m-%d").unwrap();

    let f_place = "http/ordering-place-order-request.json";
    let f_place_note = "http/ordering-place-order-request-with-note.json";
    let f_place_null = "http/ordering-place-order-request-null-note.json";

    assert_dto_roundtrip::<PlaceOrderRequest>(f_place);
    assert_dto_roundtrip::<PlaceOrderRequest>(f_place_note);

    let (raw_absent, exp_absent) = read_sample(f_place);
    let (raw_null, _) = read_sample(f_place_null);
    let req_absent: PlaceOrderRequest = serde_json::from_str(&raw_absent).unwrap();
    let req_null: PlaceOrderRequest = serde_json::from_str(&raw_null).unwrap();
    assert_eq!(req_null, req_absent);
    assert_eq!(serde_json::to_value(&req_null).unwrap(), exp_absent);

    let dd = req_absent.parse_delivery_date().unwrap();
    let addr: DeliveryAddress = req_absent.delivery_address.clone().into();
    assert_eq!(
        ordering_application::fingerprints::place_order(
            dd,
            &addr,
            req_absent.delivery_note.as_deref(),
            &req_absent.to_domain_lines(),
        ),
        ordering_application::fingerprints::place_order(
            dd,
            &addr,
            req_null.delivery_note.as_deref(),
            &req_null.to_domain_lines(),
        )
    );

    // Build real domain values and verify domain -> DTO projections (not just serde self-roundtrip!)
    let placed_lines = vec![
        OrderLine {
            product_code: "PEAR-CONF".to_owned(),
            product_name: "Conference pears".to_owned(),
            selling_method: SellingMethod::Weighed,
            requested_quantity: RequestedQuantity::Grams(500),
            agreed_price_cents: 201,
            estimated_amount_cents: 101,
            picked_quantity: None,
            final_amount_cents: None,
        },
        OrderLine {
            product_code: "APPL-GALA".to_owned(),
            product_name: "Gala apples".to_owned(),
            selling_method: SellingMethod::Weighed,
            requested_quantity: RequestedQuantity::Grams(500),
            agreed_price_cents: 201,
            estimated_amount_cents: 100,
            picked_quantity: None,
            final_amount_cents: None,
        },
        OrderLine {
            product_code: "OIL-OLIV-1L".to_owned(),
            product_name: "Olive oil, 1 litre".to_owned(),
            selling_method: SellingMethod::Unit,
            requested_quantity: RequestedQuantity::Pieces(2),
            agreed_price_cents: 890,
            estimated_amount_cents: 1780,
            picked_quantity: None,
            final_amount_cents: None,
        },
    ];
    let mut domain_placed = Order {
        order_number: "O-1001".to_owned(),
        version: 1,
        customer_id: "CUST-1".to_owned(),
        placed_at: ts("2026-03-02T10:15:00Z"),
        delivery_date,
        delivery_address: addr.clone(),
        delivery_note: None,
        order_cut_off: ts("2026-03-03T20:00:00Z"),
        lines: placed_lines,
        delivery_fee_cents: 490,
        estimated_merchandise_total_cents: 1981,
        estimated_total_cents: 2471,
        maximum_merchandise_total_cents: 2001,
        maximum_total_cents: 2491,
        stage: OrderStage::AwaitingPayment,
        payment: PaymentFacts {
            status: PaymentDisplayStatus::Open,
            latest_decline_reason: None,
            authorized_cents: None,
            captured_cents: None,
            released_cents: None,
        },
        refunds: Vec::new(),
        history: vec![HistoryEntry {
            event: "Order Placed".to_owned(),
            occurred_at: ts("2026-03-02T10:15:00Z"),
        }],
    };

    let f_placed = "http/ordering-placed-order-response.json";
    let f_placed_note = "http/ordering-placed-order-response-with-note.json";
    assert_eq!(
        serde_json::to_value(PlacedOrderResponse::from(&domain_placed)).unwrap(),
        read_sample(f_placed).1
    );
    domain_placed.delivery_note = Some("Leave by the back gate".to_owned());
    assert_eq!(
        serde_json::to_value(PlacedOrderResponse::from(&domain_placed)).unwrap(),
        read_sample(f_placed_note).1
    );

    // Delivered order view domain projection (with and without delivery_note)
    let mut domain_o1001_awaiting = domain_placed.clone();
    domain_o1001_awaiting.delivery_note = None;
    let mut domain_delivered = domain_placed;
    domain_delivered.delivery_note = None;
    domain_delivered.lines[0].picked_quantity = Some(PickedQuantity::Grams(540));
    domain_delivered.lines[0].final_amount_cents = Some(109);
    domain_delivered.lines[1].picked_quantity = Some(PickedQuantity::Grams(0));
    domain_delivered.lines[1].final_amount_cents = Some(0);
    domain_delivered.lines[2].picked_quantity = Some(PickedQuantity::Pieces(2));
    domain_delivered.lines[2].final_amount_cents = Some(1780);
    domain_delivered.stage = OrderStage::Delivered {
        confirmed_at: ts("2026-03-02T10:17:01Z"),
        final_merchandise_total_cents: 1889,
        final_total_cents: 2379,
        carrier_id: "C-1".to_owned(),
        tracking_number: "TRACK-22".to_owned(),
        handed_over_at: ts("2026-03-04T08:30:00Z"),
        delivered_at: ts("2026-03-04T11:20:00Z"),
    };
    domain_delivered.payment = PaymentFacts {
        status: PaymentDisplayStatus::Captured,
        latest_decline_reason: Some("insufficient funds".to_owned()),
        authorized_cents: Some(2491),
        captured_cents: Some(2379),
        released_cents: Some(112),
    };
    domain_delivered.refunds = vec![RefundRecord {
        reference: "REF-1".to_owned(),
        amount_cents: 109,
        cause: RefundCause::LineRefund {
            product_code: "PEAR-CONF".to_owned(),
            reason: RefundReason::PoorQuality,
        },
        granted_at: ts("2026-03-05T09:00:00Z"),
        stage: RefundStage::Paid(ts("2026-03-05T09:00:01Z")),
    }];
    domain_delivered.history = vec![
        HistoryEntry {
            event: "Order Placed".to_owned(),
            occurred_at: ts("2026-03-02T10:15:00Z"),
        },
        HistoryEntry {
            event: "Shipment Delivered".to_owned(),
            occurred_at: ts("2026-03-04T11:20:00Z"),
        },
        HistoryEntry {
            event: "Payment Refunded".to_owned(),
            occurred_at: ts("2026-03-05T09:00:01Z"),
        },
    ];

    let f_view = "http/ordering-order-view-delivered.json";
    let f_view_note = "http/ordering-order-view-with-note.json";
    let now_track = ts("2026-03-05T09:05:00Z");
    assert_eq!(
        serde_json::to_value(OrderViewResponse::from_order(&domain_delivered, now_track)).unwrap(),
        read_sample(f_view).1
    );
    domain_delivered.delivery_note = Some("Leave by the back gate".to_owned());
    assert_eq!(
        serde_json::to_value(OrderViewResponse::from_order(&domain_delivered, now_track)).unwrap(),
        read_sample(f_view_note).1
    );
    domain_delivered.delivery_note = None;

    // Billing AttemptSummary -> AttemptStatusResponse domain projection (+ request DTOs)
    let f_attempt_req = "http/billing-attempt-request.json";
    let f_attempt_decline_req = "http/billing-attempt-decline-request.json";
    assert_dto_roundtrip::<PaymentAttemptRequest>(f_attempt_req);
    assert_dto_roundtrip::<PaymentAttemptRequest>(f_attempt_decline_req);

    let f_attempt = "http/billing-attempt-authorized.json";
    let domain_summary = AttemptSummary {
        order_number: "O-1001".to_owned(),
        attempt_status: "authorized".to_owned(),
        authorized_cents: Some(2491),
        decline_reason: None,
    };
    assert_eq!(
        serde_json::to_value(AttemptStatusResponse::from(domain_summary)).unwrap(),
        read_sample(f_attempt).1
    );
    let f_attempt_declined = "http/billing-attempt-declined.json";
    assert_eq!(
        serde_json::to_value(AttemptStatusResponse::from(AttemptSummary {
            order_number: "O-1001".to_owned(),
            attempt_status: "declined".to_owned(),
            authorized_cents: None,
            decline_reason: Some("insufficient funds".to_owned()),
        }))
        .unwrap(),
        read_sample(f_attempt_declined).1
    );
    let f_attempt_processing = "http/billing-attempt-processing.json";
    assert_eq!(
        serde_json::to_value(AttemptStatusResponse::from(AttemptSummary {
            order_number: "O-1001".to_owned(),
            attempt_status: "processing".to_owned(),
            authorized_cents: None,
            decline_reason: None,
        }))
        .unwrap(),
        read_sample(f_attempt_processing).1
    );
    let f_attempt_o1003 = "http/billing-attempt-authorized-o1003.json";
    assert_eq!(
        serde_json::to_value(AttemptStatusResponse::from(AttemptSummary {
            order_number: "O-1003".to_owned(),
            attempt_status: "authorized".to_owned(),
            authorized_cents: Some(2270),
            decline_reason: None,
        }))
        .unwrap(),
        read_sample(f_attempt_o1003).1
    );
    let f_attempt_special = "http/billing-attempt-authorized-special-order.json";
    assert_eq!(
        serde_json::to_value(AttemptStatusResponse::from(AttemptSummary {
            order_number: "O-1001/B".to_owned(),
            attempt_status: "authorized".to_owned(),
            authorized_cents: Some(2270),
            decline_reason: None,
        }))
        .unwrap(),
        read_sample(f_attempt_special).1
    );

    // Shipping Shipment -> PickingListResponse domain projection (+ upper_weight_limit_grams check)
    let shp_lines = vec![
        ShipmentLine {
            product_code: "PEAR-CONF".to_owned(),
            product_name: "Conference pears".to_owned(),
            selling_method: ShpSellingMethod::Weighed,
            requested_quantity: Quantity::Grams(500),
            picked_quantity: None,
        },
        ShipmentLine {
            product_code: "APPL-GALA".to_owned(),
            product_name: "Gala apples".to_owned(),
            selling_method: ShpSellingMethod::Weighed,
            requested_quantity: Quantity::Grams(500),
            picked_quantity: None,
        },
        ShipmentLine {
            product_code: "OIL-OLIV-1L".to_owned(),
            product_name: "Olive oil, 1 litre".to_owned(),
            selling_method: ShpSellingMethod::Unit,
            requested_quantity: Quantity::Pieces(2),
            picked_quantity: None,
        },
    ];
    assert_eq!(shp_lines[0].upper_weight_limit_grams(), Some(550));
    assert_eq!(shp_lines[2].upper_weight_limit_grams(), None);

    let mut domain_shipment = shipment::create_shipment(
        "O-1001".to_owned(),
        delivery_date,
        ts("2026-03-03T20:00:00Z"),
        ShpAddress {
            recipient_name: "Ada Lovelace".to_owned(),
            street_and_number: "12 High St".to_owned(),
            city: "London".to_owned(),
            postcode: "SW1A 1AA".to_owned(),
        },
        None,
        shp_lines,
    );
    let f_pick_list = "http/shipping-picking-list.json";
    let f_pick_list_note = "http/shipping-picking-list-with-note.json";
    assert_eq!(
        serde_json::to_value(PickingListResponse::from_shipments(std::slice::from_ref(
            &domain_shipment
        )))
        .unwrap(),
        read_sample(f_pick_list).1
    );
    domain_shipment.delivery_note = Some("Leave by the back gate".to_owned());
    assert_eq!(
        serde_json::to_value(PickingListResponse::from_shipments(std::slice::from_ref(
            &domain_shipment
        )))
        .unwrap(),
        read_sample(f_pick_list_note).1
    );

    let f_pick_list_empty = "http/shipping-picking-list-empty.json";
    assert_eq!(
        serde_json::to_value(PickingListResponse::from_shipments(&[])).unwrap(),
        read_sample(f_pick_list_empty).1
    );

    let mut domain_shipment_o1002 = domain_shipment.clone();
    domain_shipment_o1002.order_number = "O-1002".to_owned();
    domain_shipment_o1002.delivery_date =
        NaiveDate::parse_from_str("2026-03-05", "%Y-%m-%d").unwrap();
    domain_shipment_o1002.order_cut_off = ts("2026-03-04T20:00:00Z");
    domain_shipment_o1002.delivery_note = None;
    domain_shipment_o1002.lines.truncate(2);

    let f_pick_list_multi = "http/shipping-picking-list-multi.json";
    assert_eq!(
        serde_json::to_value(PickingListResponse::from_shipments(&[
            domain_shipment.clone(),
            domain_shipment_o1002.clone(),
        ]))
        .unwrap(),
        read_sample(f_pick_list_multi).1
    );

    let f_pick_list_after = "http/shipping-picking-list-after-o1001.json";
    assert_eq!(
        serde_json::to_value(PickingListResponse::from_shipments(std::slice::from_ref(
            &domain_shipment_o1002
        )))
        .unwrap(),
        read_sample(f_pick_list_after).1
    );

    let mut domain_shipment_special = domain_shipment.clone();
    domain_shipment_special.order_number = "O-1001/B".to_owned();
    domain_shipment_special.delivery_note = None;
    domain_shipment_special.lines = vec![domain_shipment.lines[2].clone()];
    let f_pick_list_special = "http/shipping-picking-list-special-order.json";
    assert_eq!(
        serde_json::to_value(PickingListResponse::from_shipments(std::slice::from_ref(
            &domain_shipment_special
        )))
        .unwrap(),
        read_sample(f_pick_list_special).1
    );

    let f_pick_req = "http/shipping-picking-result-request.json";
    assert_dto_roundtrip::<PickingResultRequest>(f_pick_req);
    let pick_req_dto: PickingResultRequest =
        serde_json::from_str(&read_sample(f_pick_req).0).unwrap();
    let (picked_ship, _) = shipment::pick(
        Some(&domain_shipment),
        &pick_req_dto.to_domain_lines(),
        ts("2026-03-04T06:00:00Z"),
    )
    .unwrap();
    let f_pick_conf_picked = "http/shipping-picking-confirmation-picked.json";
    assert_eq!(
        serde_json::to_value(PickingConfirmationResponse {
            order_number: picked_ship.order_number.clone(),
            shipment_stage: picked_ship.stage.as_str().to_owned(),
        })
        .unwrap(),
        read_sample(f_pick_conf_picked).1
    );

    let f_pick_unfulfillable_req = "http/shipping-picking-result-unfulfillable-request.json";
    assert_dto_roundtrip::<PickingResultRequest>(f_pick_unfulfillable_req);
    let unfulf_req_dto: PickingResultRequest =
        serde_json::from_str(&read_sample(f_pick_unfulfillable_req).0).unwrap();
    let (unfulf_ship, _) = shipment::pick(
        Some(&domain_shipment),
        &unfulf_req_dto.to_domain_lines(),
        ts("2026-03-04T06:00:00Z"),
    )
    .unwrap();
    let f_pick_conf_unfulfillable = "http/shipping-picking-confirmation-unfulfillable.json";
    assert_eq!(
        serde_json::to_value(PickingConfirmationResponse {
            order_number: unfulf_ship.order_number.clone(),
            shipment_stage: unfulf_ship.stage.as_str().to_owned(),
        })
        .unwrap(),
        read_sample(f_pick_conf_unfulfillable).1
    );

    let f_pick_conf_special = "http/shipping-picking-confirmation-special-order.json";
    assert_dto_roundtrip::<PickingConfirmationResponse>(f_pick_conf_special);

    // UC-014, UC-015 (full + page 1 with deterministic cursor), UC-016, UC-017 domain -> DTO projections
    let f_cat_offered = "http/ordering-offered-catalogue.json";
    let offered_catalogue_products = vec![
        Product {
            code: "PEAR-CONF".to_owned(),
            version: 1,
            name: "Conference pears".to_owned(),
            selling_method: SellingMethod::Weighed,
            price_cents: 201,
            offer_status: OfferStatus::OnOffer,
        },
        Product {
            code: "APPL-GALA".to_owned(),
            version: 1,
            name: "Gala apples".to_owned(),
            selling_method: SellingMethod::Weighed,
            price_cents: 201,
            offer_status: OfferStatus::OnOffer,
        },
        Product {
            code: "OIL-OLIV-1L".to_owned(),
            version: 1,
            name: "Olive oil, 1 litre".to_owned(),
            selling_method: SellingMethod::Unit,
            price_cents: 890,
            offer_status: OfferStatus::OnOffer,
        },
        Product {
            code: "BERRY-WDRN".to_owned(),
            version: 1,
            name: "Withdrawn berries".to_owned(),
            selling_method: SellingMethod::Unit,
            price_cents: 550,
            offer_status: OfferStatus::Withdrawn,
        },
    ];
    let q_uc014 = OfferedCatalogueQuery::validate(None, None, None, None, None).unwrap();
    let res_uc014 = OfferedCatalogueResponse::from(browse_offered_catalogue(
        &offered_catalogue_products,
        &q_uc014,
    ));
    assert_eq!(
        serde_json::to_value(res_uc014).unwrap(),
        read_sample(f_cat_offered).1
    );

    let f_cat_off_p1 = "http/ordering-offered-catalogue-page-1.json";
    let q_uc014_p1 = OfferedCatalogueQuery::validate(None, None, None, Some("2"), None).unwrap();
    let res_uc014_p1 = OfferedCatalogueResponse::from(browse_offered_catalogue(
        &offered_catalogue_products,
        &q_uc014_p1,
    ));
    assert_eq!(
        serde_json::to_value(&res_uc014_p1).unwrap(),
        read_sample(f_cat_off_p1).1
    );

    let f_cat_off_p2 = "http/ordering-offered-catalogue-page-2.json";
    let q_uc014_p2 = OfferedCatalogueQuery::validate(
        None,
        None,
        None,
        Some("2"),
        res_uc014_p1.next_cursor.as_deref(),
    )
    .unwrap();
    assert_eq!(
        serde_json::to_value(OfferedCatalogueResponse::from(browse_offered_catalogue(
            &offered_catalogue_products,
            &q_uc014_p2
        )))
        .unwrap(),
        read_sample(f_cat_off_p2).1
    );

    let f_cat_off_empty = "http/ordering-offered-catalogue-empty.json";
    let q_uc014_empty =
        OfferedCatalogueQuery::validate(Some("nomatch"), None, None, None, None).unwrap();
    assert_eq!(
        serde_json::to_value(OfferedCatalogueResponse::from(browse_offered_catalogue(
            &offered_catalogue_products,
            &q_uc014_empty
        )))
        .unwrap(),
        read_sample(f_cat_off_empty).1
    );

    let f_cat_off_weighed = "http/ordering-offered-catalogue-weighed.json";
    let q_uc014_weighed =
        OfferedCatalogueQuery::validate(None, Some("weighed"), None, None, None).unwrap();
    assert_eq!(
        serde_json::to_value(OfferedCatalogueResponse::from(browse_offered_catalogue(
            &offered_catalogue_products,
            &q_uc014_weighed
        )))
        .unwrap(),
        read_sample(f_cat_off_weighed).1
    );

    let f_cat_off_unit = "http/ordering-offered-catalogue-unit.json";
    let q_uc014_unit =
        OfferedCatalogueQuery::validate(None, Some("unit"), None, None, None).unwrap();
    assert_eq!(
        serde_json::to_value(OfferedCatalogueResponse::from(browse_offered_catalogue(
            &offered_catalogue_products,
            &q_uc014_unit
        )))
        .unwrap(),
        read_sample(f_cat_off_unit).1
    );

    let f_cat_off_price_asc = "http/ordering-offered-catalogue-price-asc.json";
    let q_uc014_price_asc =
        OfferedCatalogueQuery::validate(None, None, Some("price_asc"), None, None).unwrap();
    assert_eq!(
        serde_json::to_value(OfferedCatalogueResponse::from(browse_offered_catalogue(
            &offered_catalogue_products,
            &q_uc014_price_asc
        )))
        .unwrap(),
        read_sample(f_cat_off_price_asc).1
    );

    let f_cat_off_price_desc = "http/ordering-offered-catalogue-price-desc.json";
    let q_uc014_price_desc =
        OfferedCatalogueQuery::validate(None, None, Some("price_desc"), None, None).unwrap();
    assert_eq!(
        serde_json::to_value(OfferedCatalogueResponse::from(browse_offered_catalogue(
            &offered_catalogue_products,
            &q_uc014_price_desc
        )))
        .unwrap(),
        read_sample(f_cat_off_price_desc).1
    );

    let f_cat_off_code_asc = "http/ordering-offered-catalogue-code-asc.json";
    let q_uc014_code_asc =
        OfferedCatalogueQuery::validate(None, None, Some("code_asc"), None, None).unwrap();
    assert_eq!(
        serde_json::to_value(OfferedCatalogueResponse::from(browse_offered_catalogue(
            &offered_catalogue_products,
            &q_uc014_code_asc
        )))
        .unwrap(),
        read_sample(f_cat_off_code_asc).1
    );

    let f_cat_off_search_pear = "http/ordering-offered-catalogue-search-pear.json";
    let q_uc014_search_pear =
        OfferedCatalogueQuery::validate(Some("pear"), None, None, None, None).unwrap();
    assert_eq!(
        serde_json::to_value(OfferedCatalogueResponse::from(browse_offered_catalogue(
            &offered_catalogue_products,
            &q_uc014_search_pear
        )))
        .unwrap(),
        read_sample(f_cat_off_search_pear).1
    );

    // UC-001 free-delivery threshold (>= 4000 cents -> 0 delivery fee) via pure ord_order::place
    let f_place_free = "http/ordering-place-order-free-delivery-request.json";
    let f_placed_free = "http/ordering-placed-order-free-delivery-response.json";
    assert_dto_roundtrip::<PlaceOrderRequest>(f_place_free);
    let req_free: PlaceOrderRequest = serde_json::from_str(&read_sample(f_place_free).0).unwrap();
    let cat_map: HashMap<String, Product> = offered_catalogue_products
        .iter()
        .cloned()
        .map(|p| (p.code.clone(), p))
        .collect();
    let (placed_free_order, _) = ord_order::place(
        "O-1005".to_owned(),
        "CUST-1".to_owned(),
        "ada@example.com".to_owned(),
        req_free.parse_delivery_date().unwrap(),
        req_free.delivery_address.clone().into(),
        req_free.delivery_note.clone(),
        &req_free.to_domain_lines(),
        &cat_map,
        ts("2026-03-04T09:00:00Z"),
    )
    .unwrap();
    assert_eq!(
        serde_json::to_value(PlacedOrderResponse::from(&placed_free_order)).unwrap(),
        read_sample(f_placed_free).1
    );

    let f_cat_products = "http/ordering-catalogue-products.json";
    let f_cat_products_p1 = "http/ordering-catalogue-products-page-1.json";
    let merch_products = vec![
        Product {
            code: "PEAR-CONF".to_owned(),
            version: 1,
            name: "Conference pears".to_owned(),
            selling_method: SellingMethod::Weighed,
            price_cents: 201,
            offer_status: OfferStatus::OnOffer,
        },
        Product {
            code: "APPL-GALA".to_owned(),
            version: 2,
            name: "Gala apples".to_owned(),
            selling_method: SellingMethod::Weighed,
            price_cents: 201,
            offer_status: OfferStatus::Withdrawn,
        },
        Product {
            code: "OIL-OLIV-1L".to_owned(),
            version: 1,
            name: "Olive oil, 1 litre".to_owned(),
            selling_method: SellingMethod::Unit,
            price_cents: 890,
            offer_status: OfferStatus::OnOffer,
        },
    ];
    let q_uc015_all = CatalogueProductsQuery::validate(None, None, None, None, None, None).unwrap();
    let res_uc015_all =
        CatalogueProductsResponse::from(list_catalogue_products(&merch_products, &q_uc015_all));
    assert_eq!(
        serde_json::to_value(res_uc015_all).unwrap(),
        read_sample(f_cat_products).1
    );

    let q_uc015_p1 =
        CatalogueProductsQuery::validate(None, None, None, None, Some("2"), None).unwrap();
    let res_uc015_p1 =
        CatalogueProductsResponse::from(list_catalogue_products(&merch_products, &q_uc015_p1));
    assert_eq!(
        serde_json::to_value(&res_uc015_p1).unwrap(),
        read_sample(f_cat_products_p1).1
    );

    let f_cat_products_p2 = "http/ordering-catalogue-products-page-2.json";
    let q_uc015_p2 = CatalogueProductsQuery::validate(
        None,
        None,
        None,
        None,
        Some("2"),
        res_uc015_p1.next_cursor.as_deref(),
    )
    .unwrap();
    let res_uc015_p2 =
        CatalogueProductsResponse::from(list_catalogue_products(&merch_products, &q_uc015_p2));
    assert_eq!(
        serde_json::to_value(res_uc015_p2).unwrap(),
        read_sample(f_cat_products_p2).1
    );

    let f_cat_products_empty = "http/ordering-catalogue-products-empty.json";
    let q_uc015_empty =
        CatalogueProductsQuery::validate(Some("nomatch"), None, None, None, None, None).unwrap();
    let res_uc015_empty =
        CatalogueProductsResponse::from(list_catalogue_products(&merch_products, &q_uc015_empty));
    assert_eq!(
        serde_json::to_value(res_uc015_empty).unwrap(),
        read_sample(f_cat_products_empty).1
    );

    let f_cat_products_withdrawn = "http/ordering-catalogue-products-withdrawn.json";
    let q_uc015_withdrawn =
        CatalogueProductsQuery::validate(None, Some("withdrawn"), None, None, None, None).unwrap();
    let res_uc015_withdrawn = CatalogueProductsResponse::from(list_catalogue_products(
        &merch_products,
        &q_uc015_withdrawn,
    ));
    assert_eq!(
        serde_json::to_value(res_uc015_withdrawn).unwrap(),
        read_sample(f_cat_products_withdrawn).1
    );

    let f_cat_products_unit = "http/ordering-catalogue-products-unit.json";
    let q_uc015_unit =
        CatalogueProductsQuery::validate(None, None, Some("unit"), None, None, None).unwrap();
    let res_uc015_unit =
        CatalogueProductsResponse::from(list_catalogue_products(&merch_products, &q_uc015_unit));
    assert_eq!(
        serde_json::to_value(res_uc015_unit).unwrap(),
        read_sample(f_cat_products_unit).1
    );

    let f_cat_products_price_desc = "http/ordering-catalogue-products-price-desc.json";
    let q_uc015_price_desc =
        CatalogueProductsQuery::validate(None, None, None, Some("price_desc"), None, None).unwrap();
    let res_uc015_price_desc = CatalogueProductsResponse::from(list_catalogue_products(
        &merch_products,
        &q_uc015_price_desc,
    ));
    assert_eq!(
        serde_json::to_value(res_uc015_price_desc).unwrap(),
        read_sample(f_cat_products_price_desc).1
    );

    // UC-011, UC-012, UC-013 request/confirmation DTOs + pure domain projections on catalogue list
    let f_add_req = "http/ordering-add-product-request.json";
    let f_add_conf = "http/ordering-add-product-confirmation.json";
    assert_dto_roundtrip::<AddProductRequest>(f_add_req);
    let add_req: AddProductRequest = serde_json::from_str(&read_sample(f_add_req).0).unwrap();
    let added_product = catalogue::add_product(
        None,
        &add_req.code,
        &add_req.name,
        &add_req.selling_method,
        add_req.price_cents,
    )
    .unwrap();
    assert_eq!(
        serde_json::to_value(ProductConfirmationResponse {
            product_code: added_product.code.clone(),
        })
        .unwrap(),
        read_sample(f_add_conf).1
    );
    let f_cat_after_add = "http/ordering-catalogue-products-after-add.json";
    let mut after_add_products = merch_products.clone();
    after_add_products.push(added_product);
    assert_eq!(
        serde_json::to_value(CatalogueProductsResponse::from(list_catalogue_products(
            &after_add_products,
            &q_uc015_all,
        )))
        .unwrap(),
        read_sample(f_cat_after_add).1
    );

    let f_price_req = "http/ordering-set-product-price-request.json";
    let f_pear_conf = "http/ordering-product-pear-confirmation.json";
    assert_dto_roundtrip::<ProductPriceRequest>(f_price_req);
    let price_req: ProductPriceRequest = serde_json::from_str(&read_sample(f_price_req).0).unwrap();
    let repriced_pear =
        catalogue::set_price(Some(&merch_products[0]), price_req.price_cents).unwrap();
    assert_eq!(
        serde_json::to_value(ProductConfirmationResponse {
            product_code: repriced_pear.code.clone(),
        })
        .unwrap(),
        read_sample(f_pear_conf).1
    );
    let f_cat_after_price = "http/ordering-catalogue-products-after-price-update.json";
    let mut after_price_products = merch_products.clone();
    after_price_products[0] = repriced_pear;
    assert_eq!(
        serde_json::to_value(CatalogueProductsResponse::from(list_catalogue_products(
            &after_price_products,
            &q_uc015_all,
        )))
        .unwrap(),
        read_sample(f_cat_after_price).1
    );

    let f_offer_on_req = "http/ordering-change-offer-status-request.json";
    let f_offer_wdrn_req = "http/ordering-withdraw-offer-status-request.json";
    let f_appl_conf = "http/ordering-product-appl-confirmation.json";
    assert_dto_roundtrip::<OfferStatusRequest>(f_offer_on_req);
    assert_dto_roundtrip::<OfferStatusRequest>(f_offer_wdrn_req);
    let offer_on_req: OfferStatusRequest =
        serde_json::from_str(&read_sample(f_offer_on_req).0).unwrap();
    let toggled_appl =
        catalogue::change_offer_status(Some(&merch_products[1]), &offer_on_req.offer_status)
            .unwrap();
    let _ = catalogue::change_offer_status(
        Some(&toggled_appl),
        &serde_json::from_str::<OfferStatusRequest>(&read_sample(f_offer_wdrn_req).0)
            .unwrap()
            .offer_status,
    )
    .unwrap();
    assert_eq!(
        serde_json::to_value(ProductConfirmationResponse {
            product_code: toggled_appl.code.clone(),
        })
        .unwrap(),
        read_sample(f_appl_conf).1
    );
    let f_cat_after_toggle = "http/ordering-catalogue-products-after-offer-toggle.json";
    let mut after_toggle_products = merch_products.clone();
    after_toggle_products[1] = toggled_appl;
    assert_eq!(
        serde_json::to_value(CatalogueProductsResponse::from(list_catalogue_products(
            &after_toggle_products,
            &q_uc015_all,
        )))
        .unwrap(),
        read_sample(f_cat_after_toggle).1
    );

    let f_cust_orders = "http/ordering-customer-orders.json";
    let (order_o1002_placed, _) = ord_order::place(
        "O-1002".to_owned(),
        "CUST-1".to_owned(),
        "ada@example.com".to_owned(),
        NaiveDate::parse_from_str("2026-03-05", "%Y-%m-%d").unwrap(),
        addr.clone(),
        None,
        &[
            ordering_domain::order::OrderLineInput {
                product_code: "PEAR-CONF".to_owned(),
                requested_quantity: RequestedQuantity::Grams(500),
            },
            ordering_domain::order::OrderLineInput {
                product_code: "OIL-OLIV-1L".to_owned(),
                requested_quantity: RequestedQuantity::Pieces(2),
            },
        ],
        &cat_map,
        ts("2026-03-02T11:30:00Z"),
    )
    .unwrap();
    let (order_o1002, _) = ord_order::confirm(
        &order_o1002_placed,
        order_o1002_placed.maximum_total_cents,
        ts("2026-03-02T11:31:00Z"),
    );

    let q_uc016 = CustomerOrdersQuery::validate("CUST-1", None, None, None, None, None).unwrap();
    let res_uc016 = CustomerOrdersResponse::from(list_customer_orders(
        &[domain_delivered.clone(), order_o1002.clone()],
        &q_uc016,
        ts("2026-03-04T12:00:00Z"),
    ));
    assert_eq!(
        serde_json::to_value(res_uc016).unwrap(),
        read_sample(f_cust_orders).1
    );

    // Extended UC-016, UC-010, UC-003, UC-009 storefront golden samples via pure ordering-domain
    let (order_o1003, _) = ord_order::place(
        "O-1003".to_owned(),
        "CUST-1".to_owned(),
        "ada@example.com".to_owned(),
        NaiveDate::parse_from_str("2026-03-06", "%Y-%m-%d").unwrap(),
        addr.clone(),
        None,
        &[ordering_domain::order::OrderLineInput {
            product_code: "OIL-OLIV-1L".to_owned(),
            requested_quantity: RequestedQuantity::Pieces(2),
        }],
        &cat_map,
        ts("2026-03-04T09:00:00Z"),
    )
    .unwrap();
    let (order_o1003_confirmed, _) =
        ord_order::confirm(&order_o1003, 2270, ts("2026-03-04T12:01:00Z"));

    let (order_o1000_placed, _) = ord_order::place(
        "O-1000".to_owned(),
        "CUST-1".to_owned(),
        "ada@example.com".to_owned(),
        NaiveDate::parse_from_str("2026-03-03", "%Y-%m-%d").unwrap(),
        addr.clone(),
        None,
        &[ordering_domain::order::OrderLineInput {
            product_code: "OIL-OLIV-1L".to_owned(),
            requested_quantity: RequestedQuantity::Pieces(2),
        }],
        &cat_map,
        ts("2026-03-01T15:00:00Z"),
    )
    .unwrap();
    let (order_o1000_cancelled, _, _) = ord_order::cancel(
        Some(&order_o1000_placed),
        "CUST-1",
        ts("2026-03-01T16:00:00Z"),
    )
    .unwrap();

    let now_cust_list = ts("2026-03-04T12:00:00Z");
    let cust_dataset = vec![
        order_o1003.clone(),
        order_o1002.clone(),
        domain_delivered.clone(),
        order_o1000_cancelled.clone(),
    ];

    let f_cust_all = "http/ordering-customer-orders-all.json";
    assert_eq!(
        serde_json::to_value(CustomerOrdersResponse::from(list_customer_orders(
            &cust_dataset,
            &q_uc016,
            now_cust_list
        )))
        .unwrap(),
        read_sample(f_cust_all).1
    );

    let f_cust_p1 = "http/ordering-customer-orders-page-1.json";
    let q_cust_p1 =
        CustomerOrdersQuery::validate("CUST-1", None, None, None, Some("2"), None).unwrap();
    let res_cust_p1 = CustomerOrdersResponse::from(list_customer_orders(
        &cust_dataset,
        &q_cust_p1,
        now_cust_list,
    ));
    assert_eq!(
        serde_json::to_value(&res_cust_p1).unwrap(),
        read_sample(f_cust_p1).1
    );

    let f_cust_p2 = "http/ordering-customer-orders-page-2.json";
    let q_cust_p2 = CustomerOrdersQuery::validate(
        "CUST-1",
        None,
        None,
        None,
        Some("2"),
        res_cust_p1.next_cursor.as_deref(),
    )
    .unwrap();
    assert_eq!(
        serde_json::to_value(CustomerOrdersResponse::from(list_customer_orders(
            &cust_dataset,
            &q_cust_p2,
            now_cust_list
        )))
        .unwrap(),
        read_sample(f_cust_p2).1
    );

    let f_cust_empty = "http/ordering-customer-orders-empty.json";
    let q_cust_empty =
        CustomerOrdersQuery::validate("CUST-1", Some("nomatch"), None, None, None, None).unwrap();
    assert_eq!(
        serde_json::to_value(CustomerOrdersResponse::from(list_customer_orders(
            &cust_dataset,
            &q_cust_empty,
            now_cust_list
        )))
        .unwrap(),
        read_sample(f_cust_empty).1
    );

    let f_cust_awaiting = "http/ordering-customer-orders-awaiting-payment.json";
    let q_cust_awaiting =
        CustomerOrdersQuery::validate("CUST-1", None, Some("awaiting-payment"), None, None, None)
            .unwrap();
    assert_eq!(
        serde_json::to_value(CustomerOrdersResponse::from(list_customer_orders(
            &cust_dataset,
            &q_cust_awaiting,
            now_cust_list
        )))
        .unwrap(),
        read_sample(f_cust_awaiting).1
    );

    let f_cust_delivered = "http/ordering-customer-orders-delivered.json";
    let q_cust_delivered =
        CustomerOrdersQuery::validate("CUST-1", None, Some("delivered"), None, None, None).unwrap();
    assert_eq!(
        serde_json::to_value(CustomerOrdersResponse::from(list_customer_orders(
            &cust_dataset,
            &q_cust_delivered,
            now_cust_list
        )))
        .unwrap(),
        read_sample(f_cust_delivered).1
    );

    let f_cust_del_asc = "http/ordering-customer-orders-delivery-asc.json";
    let q_cust_del_asc =
        CustomerOrdersQuery::validate("CUST-1", None, None, Some("delivery_date_asc"), None, None)
            .unwrap();
    assert_eq!(
        serde_json::to_value(CustomerOrdersResponse::from(list_customer_orders(
            &cust_dataset,
            &q_cust_del_asc,
            now_cust_list
        )))
        .unwrap(),
        read_sample(f_cust_del_asc).1
    );

    let f_cust_search = "http/ordering-customer-orders-search-1001.json";
    let q_cust_search =
        CustomerOrdersQuery::validate("CUST-1", Some("1001"), None, None, None, None).unwrap();
    assert_eq!(
        serde_json::to_value(CustomerOrdersResponse::from(list_customer_orders(
            &cust_dataset,
            &q_cust_search,
            now_cust_list
        )))
        .unwrap(),
        read_sample(f_cust_search).1
    );

    let f_cust_after_pay = "http/ordering-customer-orders-after-payment.json";
    assert_eq!(
        serde_json::to_value(CustomerOrdersResponse::from(list_customer_orders(
            &[
                order_o1003_confirmed.clone(),
                order_o1002.clone(),
                domain_delivered.clone(),
                order_o1000_cancelled.clone(),
            ],
            &q_uc016,
            now_cust_list
        )))
        .unwrap(),
        read_sample(f_cust_after_pay).1
    );

    let (order_o1002_cancelled, o1002_cancel_reason, _) =
        ord_order::cancel(Some(&order_o1002), "CUST-1", ts("2026-03-04T12:05:00Z")).unwrap();
    let f_cust_after_cancel = "http/ordering-customer-orders-after-cancel.json";
    assert_eq!(
        serde_json::to_value(CustomerOrdersResponse::from(list_customer_orders(
            &[
                order_o1003.clone(),
                order_o1002_cancelled.clone(),
                domain_delivered.clone(),
                order_o1000_cancelled.clone(),
            ],
            &q_uc016,
            now_cust_list
        )))
        .unwrap(),
        read_sample(f_cust_after_cancel).1
    );

    let mut special_ord_awaiting = order_o1003.clone();
    special_ord_awaiting.order_number = "O-1001/B".to_owned();
    let mut special_ord_delivered = domain_delivered.clone();
    special_ord_delivered.order_number = "O-1002/B".to_owned();
    let f_cust_special = "http/ordering-customer-orders-special-order.json";
    assert_eq!(
        serde_json::to_value(CustomerOrdersResponse::from(list_customer_orders(
            &[special_ord_awaiting, special_ord_delivered.clone()],
            &q_uc016,
            now_cust_list
        )))
        .unwrap(),
        read_sample(f_cust_special).1
    );

    let mut order_o1003_payment_syncing = order_o1003.clone();
    order_o1003_payment_syncing.payment.status = PaymentDisplayStatus::Authorized;
    order_o1003_payment_syncing.payment.authorized_cents = Some(2270);
    let f_cust_past_cutoff = "http/ordering-customer-orders-confirmed-past-cutoff.json";
    assert_eq!(
        serde_json::to_value(CustomerOrdersResponse::from(list_customer_orders(
            &[order_o1003_payment_syncing, order_o1002.clone()],
            &q_uc016,
            ts("2026-03-05T12:00:00Z")
        )))
        .unwrap(),
        read_sample(f_cust_past_cutoff).1
    );

    let f_cust_o1001_awaiting = "http/ordering-customer-orders-o1001-awaiting.json";
    assert_eq!(
        serde_json::to_value(CustomerOrdersResponse::from(list_customer_orders(
            &[domain_o1001_awaiting.clone()],
            &q_uc016,
            ts("2026-03-02T10:16:00Z")
        )))
        .unwrap(),
        read_sample(f_cust_o1001_awaiting).1
    );

    // UC-010 OrderViewResponse projections across stages
    let f_view_o1001_awaiting = "http/ordering-order-view-o1001-awaiting-payment.json";
    assert_eq!(
        serde_json::to_value(OrderViewResponse::from_order(
            &domain_o1001_awaiting,
            ts("2026-03-02T10:16:00Z")
        ))
        .unwrap(),
        read_sample(f_view_o1001_awaiting).1
    );

    let (domain_o1001_confirmed, _) =
        ord_order::confirm(&domain_o1001_awaiting, 2491, ts("2026-03-02T10:17:01Z"));
    let f_view_o1001_confirmed = "http/ordering-order-view-o1001-confirmed.json";
    assert_eq!(
        serde_json::to_value(OrderViewResponse::from_order(
            &domain_o1001_confirmed,
            ts("2026-03-02T10:18:00Z")
        ))
        .unwrap(),
        read_sample(f_view_o1001_confirmed).1
    );

    let f_view_o1003_awaiting = "http/ordering-order-view-o1003-awaiting-payment.json";
    assert_eq!(
        serde_json::to_value(OrderViewResponse::from_order(&order_o1003, now_cust_list)).unwrap(),
        read_sample(f_view_o1003_awaiting).1
    );

    let f_view_o1003_confirmed = "http/ordering-order-view-o1003-confirmed.json";
    assert_eq!(
        serde_json::to_value(OrderViewResponse::from_order(
            &order_o1003_confirmed,
            ts("2026-03-04T12:02:00Z")
        ))
        .unwrap(),
        read_sample(f_view_o1003_confirmed).1
    );

    let f_view_o1002_confirmed = "http/ordering-order-view-o1002-confirmed.json";
    assert_eq!(
        serde_json::to_value(OrderViewResponse::from_order(&order_o1002, now_cust_list)).unwrap(),
        read_sample(f_view_o1002_confirmed).1
    );

    let f_view_o1002_cancelled = "http/ordering-order-view-o1002-cancelled.json";
    assert_eq!(
        serde_json::to_value(OrderViewResponse::from_order(
            &order_o1002_cancelled,
            ts("2026-03-04T12:06:00Z")
        ))
        .unwrap(),
        read_sample(f_view_o1002_cancelled).1
    );

    // UC-003 CancellationResponse projections
    let f_cancel_resp = "http/ordering-cancellation-response.json";
    assert_eq!(
        serde_json::to_value(CancellationResponse::new(
            order_o1002_cancelled.order_number.clone(),
            o1002_cancel_reason,
        ))
        .unwrap(),
        read_sample(f_cancel_resp).1
    );
    let (_, o1001_cancel_reason, _) = ord_order::cancel(
        Some(&domain_o1001_awaiting),
        "CUST-1",
        ts("2026-03-02T10:20:00Z"),
    )
    .unwrap();
    let f_cancel_o1001_resp = "http/ordering-cancellation-o1001-response.json";
    assert_eq!(
        serde_json::to_value(CancellationResponse::new(
            "O-1001".to_owned(),
            o1001_cancel_reason,
        ))
        .unwrap(),
        read_sample(f_cancel_o1001_resp).1
    );
    let f_cancel_special_resp = "http/ordering-cancellation-special-order.json";
    assert_eq!(
        serde_json::to_value(CancellationResponse::new(
            "O-1001/B".to_owned(),
            CancellationReason::CustomerRequest,
        ))
        .unwrap(),
        read_sample(f_cancel_special_resp).1
    );

    // UC-009 LineRefundRequest + ord_order::request_line_refund -> RefundResponse + OrderViewResponse
    let f_lr_damaged_req = "http/ordering-line-refund-damaged-request.json";
    let f_lr_poor_req = "http/ordering-line-refund-poor-quality-request.json";
    let f_lr_wrong_req = "http/ordering-line-refund-wrong-product-request.json";
    assert_dto_roundtrip::<LineRefundRequest>(f_lr_damaged_req);
    assert_dto_roundtrip::<LineRefundRequest>(f_lr_poor_req);
    assert_dto_roundtrip::<LineRefundRequest>(f_lr_wrong_req);
    let lr_req_dto: LineRefundRequest =
        serde_json::from_str(&read_sample(f_lr_damaged_req).0).unwrap();
    let (delivered_after_refund, granted_refund, _) = ord_order::request_line_refund(
        Some(&domain_delivered),
        "CUST-1",
        &lr_req_dto.product_code,
        &lr_req_dto.reason,
        "REF-2".to_owned(),
        ts("2026-03-05T10:00:00Z"),
    )
    .unwrap();
    let f_lr_resp = "http/ordering-line-refund-response.json";
    assert_eq!(
        serde_json::to_value(RefundResponse::from(&granted_refund)).unwrap(),
        read_sample(f_lr_resp).1
    );
    let f_view_after_lr = "http/ordering-order-view-after-line-refund.json";
    assert_eq!(
        serde_json::to_value(OrderViewResponse::from_order(
            &delivered_after_refund,
            ts("2026-03-05T10:01:00Z")
        ))
        .unwrap(),
        read_sample(f_view_after_lr).1
    );

    let mut domain_undelivered = order_o1000_placed.clone();
    domain_undelivered.order_number = "O-1004".to_owned();
    domain_undelivered.placed_at = ts("2026-03-01T10:00:00Z");
    domain_undelivered.lines[0].picked_quantity = Some(PickedQuantity::Pieces(2));
    domain_undelivered.lines[0].final_amount_cents = Some(1780);
    domain_undelivered.stage = OrderStage::Undelivered {
        confirmed_at: ts("2026-03-01T10:01:00Z"),
        final_merchandise_total_cents: 1780,
        final_total_cents: 2270,
        carrier_id: "C-1".to_owned(),
        tracking_number: "TRACK-44".to_owned(),
        handed_over_at: ts("2026-03-03T08:00:00Z"),
        failure_reason: OrdFailureReason::ParcelLost,
    };
    domain_undelivered.payment = PaymentFacts {
        status: PaymentDisplayStatus::Captured,
        latest_decline_reason: None,
        authorized_cents: Some(2270),
        captured_cents: Some(2270),
        released_cents: Some(0),
    };
    domain_undelivered.refunds = vec![RefundRecord {
        reference: "REF-LOST-1".to_owned(),
        amount_cents: 2270,
        cause: RefundCause::DeliveryRefund,
        granted_at: ts("2026-03-03T14:00:00Z"),
        stage: RefundStage::Paid(ts("2026-03-03T14:00:02Z")),
    }];
    domain_undelivered.history = vec![
        HistoryEntry {
            event: "Order Placed".to_owned(),
            occurred_at: ts("2026-03-01T10:00:00Z"),
        },
        HistoryEntry {
            event: "Delivery Failed".to_owned(),
            occurred_at: ts("2026-03-03T14:00:00Z"),
        },
        HistoryEntry {
            event: "Payment Refunded".to_owned(),
            occurred_at: ts("2026-03-03T14:00:02Z"),
        },
    ];
    let f_view_undelivered = "http/ordering-order-view-undelivered.json";
    assert_eq!(
        serde_json::to_value(OrderViewResponse::from_order(
            &domain_undelivered,
            ts("2026-03-03T15:00:00Z")
        ))
        .unwrap(),
        read_sample(f_view_undelivered).1
    );

    let f_view_special = "http/ordering-order-view-special-order.json";
    assert_eq!(
        serde_json::to_value(OrderViewResponse::from_order(
            &special_ord_delivered,
            now_track
        ))
        .unwrap(),
        read_sample(f_view_special).1
    );

    let f_carrier_shipments = "http/shipping-carrier-shipments.json";
    let mut shp_o1001 = domain_shipment.clone();
    shp_o1001.stage = ShipmentStage::Dispatched {
        picked_at: ts("2026-03-04T06:00:00Z"),
        carrier_id: "CARR-1".to_owned(),
        tracking_number: "TRK-1001".to_owned(),
        handed_over_at: ts("2026-03-04T07:30:00Z"),
        dispatch_recorded_at: ts("2026-03-04T07:30:00Z"),
    };
    let mut shp_o1002 = domain_shipment.clone();
    shp_o1002.order_number = "O-1002".to_owned();
    shp_o1002.delivery_date = NaiveDate::parse_from_str("2026-03-05", "%Y-%m-%d").unwrap();
    shp_o1002.order_cut_off = ts("2026-03-04T20:00:00Z");
    shp_o1002.delivery_note = None;
    shp_o1002.lines.truncate(2);
    shp_o1002.stage = ShipmentStage::Picked {
        picked_at: ts("2026-03-04T21:00:00Z"),
    };
    let q_uc017 =
        CarrierShipmentsQuery::validate("CARR-1", None, None, None, None, None, None).unwrap();
    let res_uc017 = CarrierShipmentsResponse::from(list_carrier_shipments(
        &[shp_o1002.clone(), shp_o1001.clone()],
        &q_uc017,
    ));
    assert_eq!(
        serde_json::to_value(res_uc017).unwrap(),
        read_sample(f_carrier_shipments).1
    );

    // Extended UC-017, UC-007, UC-008 carrier golden samples
    let mut shp_o1003 = shp_o1002.clone();
    shp_o1003.order_number = "O-1003".to_owned();
    shp_o1003.delivery_date = NaiveDate::parse_from_str("2026-03-06", "%Y-%m-%d").unwrap();
    shp_o1003.order_cut_off = ts("2026-03-05T20:00:00Z");
    shp_o1003.delivery_address = ShpAddress {
        recipient_name: "Grace Hopper".to_owned(),
        street_and_number: "44 Fleet St".to_owned(),
        city: "London".to_owned(),
        postcode: "EC4Y 1AA".to_owned(),
    };
    shp_o1003.stage = ShipmentStage::Delivered {
        picked_at: ts("2026-03-06T06:00:00Z"),
        carrier_id: "CARR-1".to_owned(),
        tracking_number: "TRK-1003".to_owned(),
        handed_over_at: ts("2026-03-06T07:15:00Z"),
        dispatch_recorded_at: ts("2026-03-06T07:15:00Z"),
        delivered_at: ts("2026-03-06T10:45:00Z"),
    };

    let mut shp_o1004 = shp_o1002.clone();
    shp_o1004.order_number = "O-1004".to_owned();
    shp_o1004.delivery_date = NaiveDate::parse_from_str("2026-03-03", "%Y-%m-%d").unwrap();
    shp_o1004.order_cut_off = ts("2026-03-02T20:00:00Z");
    shp_o1004.delivery_address = ShpAddress {
        recipient_name: "Alan Turing".to_owned(),
        street_and_number: "8 King's Parade".to_owned(),
        city: "Cambridge".to_owned(),
        postcode: "CB2 1SJ".to_owned(),
    };
    shp_o1004.delivery_note = Some("Ring bell twice".to_owned());
    shp_o1004.lines.truncate(1);
    shp_o1004.stage = ShipmentStage::DeliveryFailed {
        picked_at: ts("2026-03-03T06:00:00Z"),
        carrier_id: "CARR-1".to_owned(),
        tracking_number: "TRK-1004".to_owned(),
        handed_over_at: ts("2026-03-03T08:00:00Z"),
        dispatch_recorded_at: ts("2026-03-03T08:00:00Z"),
        failure_reason: ShpFailureReason::RecipientAbsent,
    };

    let carrier_dataset = vec![
        shp_o1001.clone(),
        shp_o1002.clone(),
        shp_o1003.clone(),
        shp_o1004.clone(),
    ];

    let f_carr_all = "http/shipping-carrier-shipments-all.json";
    assert_eq!(
        serde_json::to_value(CarrierShipmentsResponse::from(list_carrier_shipments(
            &carrier_dataset,
            &q_uc017
        )))
        .unwrap(),
        read_sample(f_carr_all).1
    );

    let f_carr_p1 = "http/shipping-carrier-shipments-page-1.json";
    let q_carr_p1 =
        CarrierShipmentsQuery::validate("CARR-1", None, None, None, None, Some("2"), None).unwrap();
    let res_carr_p1 =
        CarrierShipmentsResponse::from(list_carrier_shipments(&carrier_dataset, &q_carr_p1));
    assert_eq!(
        serde_json::to_value(&res_carr_p1).unwrap(),
        read_sample(f_carr_p1).1
    );

    let f_carr_p2 = "http/shipping-carrier-shipments-page-2.json";
    let q_carr_p2 = CarrierShipmentsQuery::validate(
        "CARR-1",
        None,
        None,
        None,
        None,
        Some("2"),
        res_carr_p1.next_cursor.as_deref(),
    )
    .unwrap();
    assert_eq!(
        serde_json::to_value(CarrierShipmentsResponse::from(list_carrier_shipments(
            &carrier_dataset,
            &q_carr_p2
        )))
        .unwrap(),
        read_sample(f_carr_p2).1
    );

    let f_carr_empty = "http/shipping-carrier-shipments-empty.json";
    let q_carr_empty =
        CarrierShipmentsQuery::validate("CARR-1", Some("nomatch"), None, None, None, None, None)
            .unwrap();
    assert_eq!(
        serde_json::to_value(CarrierShipmentsResponse::from(list_carrier_shipments(
            &carrier_dataset,
            &q_carr_empty
        )))
        .unwrap(),
        read_sample(f_carr_empty).1
    );

    let f_carr_picked = "http/shipping-carrier-shipments-picked.json";
    let q_carr_picked =
        CarrierShipmentsQuery::validate("CARR-1", None, Some("picked"), None, None, None, None)
            .unwrap();
    assert_eq!(
        serde_json::to_value(CarrierShipmentsResponse::from(list_carrier_shipments(
            &carrier_dataset,
            &q_carr_picked
        )))
        .unwrap(),
        read_sample(f_carr_picked).1
    );

    let f_carr_dispatched = "http/shipping-carrier-shipments-dispatched.json";
    let q_carr_dispatched =
        CarrierShipmentsQuery::validate("CARR-1", None, Some("dispatched"), None, None, None, None)
            .unwrap();
    assert_eq!(
        serde_json::to_value(CarrierShipmentsResponse::from(list_carrier_shipments(
            &carrier_dataset,
            &q_carr_dispatched
        )))
        .unwrap(),
        read_sample(f_carr_dispatched).1
    );

    let f_carr_date = "http/shipping-carrier-shipments-date-2026-03-06.json";
    let q_carr_date =
        CarrierShipmentsQuery::validate("CARR-1", None, None, Some("2026-03-06"), None, None, None)
            .unwrap();
    assert_eq!(
        serde_json::to_value(CarrierShipmentsResponse::from(list_carrier_shipments(
            &carrier_dataset,
            &q_carr_date
        )))
        .unwrap(),
        read_sample(f_carr_date).1
    );

    let f_carr_order_asc = "http/shipping-carrier-shipments-order-asc.json";
    let q_carr_order_asc = CarrierShipmentsQuery::validate(
        "CARR-1",
        None,
        None,
        None,
        Some("order_number_asc"),
        None,
        None,
    )
    .unwrap();
    assert_eq!(
        serde_json::to_value(CarrierShipmentsResponse::from(list_carrier_shipments(
            &carrier_dataset,
            &q_carr_order_asc
        )))
        .unwrap(),
        read_sample(f_carr_order_asc).1
    );

    let f_carr_search = "http/shipping-carrier-shipments-search-cb2.json";
    let q_carr_search =
        CarrierShipmentsQuery::validate("CARR-1", Some("CB2"), None, None, None, None, None)
            .unwrap();
    assert_eq!(
        serde_json::to_value(CarrierShipmentsResponse::from(list_carrier_shipments(
            &carrier_dataset,
            &q_carr_search
        )))
        .unwrap(),
        read_sample(f_carr_search).1
    );

    // UC-007 dispatch & UC-008 delivery-outcome projections
    let f_disp_req = "http/shipping-dispatch-request.json";
    let f_disp_conf = "http/shipping-dispatch-confirmation.json";
    let f_disp_conf_special = "http/shipping-dispatch-confirmation-special-order.json";
    assert_dto_roundtrip::<DispatchRequest>(f_disp_req);
    assert_dto_roundtrip::<DispatchConfirmationResponse>(f_disp_conf_special);
    let disp_req_dto: DispatchRequest = serde_json::from_str(&read_sample(f_disp_req).0).unwrap();
    let (dispatched_o1002, _) = shipment::dispatch(
        Some(&shp_o1002),
        "CARR-1",
        &disp_req_dto.tracking_number,
        ts(&disp_req_dto.handed_over_at),
        false,
        ts("2026-03-05T08:16:00Z"),
    )
    .unwrap();
    let dispatch_confirmation = shipping_application::use_cases::DispatchConfirmation {
        order_number: dispatched_o1002.order_number.clone(),
        carrier_id: "CARR-1".to_owned(),
        tracking_number: disp_req_dto.tracking_number.clone(),
        handed_over_at: ts(&disp_req_dto.handed_over_at),
    };
    assert_eq!(
        serde_json::to_value(DispatchConfirmationResponse::from(dispatch_confirmation)).unwrap(),
        read_sample(f_disp_conf).1
    );
    let f_carr_after_disp = "http/shipping-carrier-shipments-after-dispatch.json";
    assert_eq!(
        serde_json::to_value(CarrierShipmentsResponse::from(list_carrier_shipments(
            &[shp_o1001.clone(), dispatched_o1002],
            &q_uc017
        )))
        .unwrap(),
        read_sample(f_carr_after_disp).1
    );

    let f_del_ok_req = "http/shipping-delivery-outcome-delivered-request.json";
    let f_del_fail_req = "http/shipping-delivery-outcome-failed-request.json";
    let f_del_absent_req = "http/shipping-delivery-outcome-absent-request.json";
    let f_del_lost_req = "http/shipping-delivery-outcome-lost-request.json";
    let f_del_ok_conf = "http/shipping-delivery-confirmation-delivered.json";
    let f_del_fail_conf = "http/shipping-delivery-confirmation-failed.json";
    let f_del_special_conf = "http/shipping-delivery-confirmation-special-order.json";
    assert_dto_roundtrip::<DeliveryOutcomeRequest>(f_del_ok_req);
    assert_dto_roundtrip::<DeliveryOutcomeRequest>(f_del_fail_req);
    assert_dto_roundtrip::<DeliveryOutcomeRequest>(f_del_absent_req);
    assert_dto_roundtrip::<DeliveryOutcomeRequest>(f_del_lost_req);
    assert_dto_roundtrip::<DeliveryConfirmationResponse>(f_del_special_conf);

    let del_ok_dto: DeliveryOutcomeRequest =
        serde_json::from_str(&read_sample(f_del_ok_req).0).unwrap();
    let parsed_del_ok = shipment::parse_delivery_outcome(
        &del_ok_dto.outcome,
        del_ok_dto.delivered_at.as_deref().map(ts),
        del_ok_dto.failure_reason.as_deref(),
    )
    .unwrap();
    let (delivered_o1001, _) = shipment::report_delivery_outcome(
        Some(&shp_o1001),
        "CARR-1",
        parsed_del_ok,
        ts("2026-03-04T11:30:00Z"),
    )
    .unwrap();
    assert_eq!(
        serde_json::to_value(DeliveryConfirmationResponse {
            order_number: delivered_o1001.order_number.clone(),
            shipment_stage: delivered_o1001.stage.as_str().to_owned(),
        })
        .unwrap(),
        read_sample(f_del_ok_conf).1
    );
    let f_carr_after_del = "http/shipping-carrier-shipments-after-delivered.json";
    assert_eq!(
        serde_json::to_value(CarrierShipmentsResponse::from(list_carrier_shipments(
            &[delivered_o1001, shp_o1002.clone()],
            &q_uc017
        )))
        .unwrap(),
        read_sample(f_carr_after_del).1
    );

    let del_fail_dto: DeliveryOutcomeRequest =
        serde_json::from_str(&read_sample(f_del_fail_req).0).unwrap();
    let parsed_del_fail = shipment::parse_delivery_outcome(
        &del_fail_dto.outcome,
        None,
        del_fail_dto.failure_reason.as_deref(),
    )
    .unwrap();
    let (failed_o1001, _) = shipment::report_delivery_outcome(
        Some(&shp_o1001),
        "CARR-1",
        parsed_del_fail,
        ts("2026-03-04T11:30:00Z"),
    )
    .unwrap();
    assert_eq!(
        serde_json::to_value(DeliveryConfirmationResponse {
            order_number: failed_o1001.order_number.clone(),
            shipment_stage: failed_o1001.stage.as_str().to_owned(),
        })
        .unwrap(),
        read_sample(f_del_fail_conf).1
    );
    let f_carr_after_fail = "http/shipping-carrier-shipments-after-failed.json";
    assert_eq!(
        serde_json::to_value(CarrierShipmentsResponse::from(list_carrier_shipments(
            &[failed_o1001, shp_o1002.clone()],
            &q_uc017
        )))
        .unwrap(),
        read_sample(f_carr_after_fail).1
    );

    let mut shp_special_disp = shp_o1001.clone();
    shp_special_disp.order_number = "O-1001/B".to_owned();
    let mut shp_special_pick = shp_o1002.clone();
    shp_special_pick.order_number = "O-1002/B".to_owned();
    let f_carr_special = "http/shipping-carrier-shipments-special-order.json";
    assert_eq!(
        serde_json::to_value(CarrierShipmentsResponse::from(list_carrier_shipments(
            &[shp_special_disp, shp_special_pick],
            &q_uc017
        )))
        .unwrap(),
        read_sample(f_carr_special).1
    );

    vec![
        f_place,
        f_place_note,
        f_place_null,
        f_place_free,
        f_placed,
        f_placed_note,
        f_placed_free,
        f_view,
        f_view_note,
        f_view_o1001_awaiting,
        f_view_o1001_confirmed,
        f_view_o1003_awaiting,
        f_view_o1003_confirmed,
        f_view_o1002_confirmed,
        f_view_o1002_cancelled,
        f_view_after_lr,
        f_view_undelivered,
        f_view_special,
        f_cat_offered,
        f_cat_off_p1,
        f_cat_off_p2,
        f_cat_off_empty,
        f_cat_off_weighed,
        f_cat_off_unit,
        f_cat_off_price_asc,
        f_cat_off_price_desc,
        f_cat_off_code_asc,
        f_cat_off_search_pear,
        f_cat_products,
        f_cat_products_p1,
        f_cat_products_p2,
        f_cat_products_empty,
        f_cat_products_withdrawn,
        f_cat_products_unit,
        f_cat_products_price_desc,
        f_cat_after_add,
        f_cat_after_price,
        f_cat_after_toggle,
        f_add_req,
        f_add_conf,
        f_price_req,
        f_pear_conf,
        f_offer_on_req,
        f_offer_wdrn_req,
        f_appl_conf,
        f_cust_orders,
        f_cust_all,
        f_cust_p1,
        f_cust_p2,
        f_cust_empty,
        f_cust_awaiting,
        f_cust_delivered,
        f_cust_del_asc,
        f_cust_search,
        f_cust_after_pay,
        f_cust_after_cancel,
        f_cust_special,
        f_cust_past_cutoff,
        f_cust_o1001_awaiting,
        f_cancel_resp,
        f_cancel_o1001_resp,
        f_cancel_special_resp,
        f_lr_damaged_req,
        f_lr_poor_req,
        f_lr_wrong_req,
        f_lr_resp,
        f_attempt_req,
        f_attempt_decline_req,
        f_attempt,
        f_attempt_declined,
        f_attempt_processing,
        f_attempt_o1003,
        f_attempt_special,
        f_pick_list,
        f_pick_list_note,
        f_pick_list_empty,
        f_pick_list_multi,
        f_pick_list_after,
        f_pick_list_special,
        f_pick_req,
        f_pick_unfulfillable_req,
        f_pick_conf_picked,
        f_pick_conf_unfulfillable,
        f_pick_conf_special,
        f_carrier_shipments,
        f_carr_all,
        f_carr_p1,
        f_carr_p2,
        f_carr_empty,
        f_carr_picked,
        f_carr_dispatched,
        f_carr_date,
        f_carr_order_asc,
        f_carr_search,
        f_carr_after_disp,
        f_carr_after_del,
        f_carr_after_fail,
        f_carr_special,
        f_disp_req,
        f_disp_conf,
        f_disp_conf_special,
        f_del_ok_req,
        f_del_fail_req,
        f_del_absent_req,
        f_del_lost_req,
        f_del_ok_conf,
        f_del_fail_conf,
        f_del_special_conf,
    ]
    .into_iter()
    .map(ToOwned::to_owned)
    .collect()
}

fn verify_provider_http_samples() -> Vec<String> {
    let req_files = [
        "http/provider-authorize-request.json",
        "http/provider-capture-request.json",
        "http/provider-void-request.json",
        "http/provider-payout-request.json",
    ];
    for f in req_files {
        assert_dto_roundtrip::<WireInstructionRequest>(f);
    }
    let f_reply = "http/provider-reply-accepted.json";
    assert_dto_roundtrip::<WireInstructionReply>(f_reply);

    let mut out: Vec<String> = req_files.into_iter().map(ToOwned::to_owned).collect();
    out.push(f_reply.to_owned());
    out
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct WireBffDevTokenExchangeRequest {
    token: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct WireBffSessionResponse {
    authenticated: bool,
    sub: String,
    role: String,
    email: Option<String>,
    csrf_token: String,
    expires_at: String,
}

async fn verify_bff_session_http_samples() -> Vec<String> {
    use edgekit::bff::SessionBackend as _;

    let f_req = "http/bff-session-dev-token-request.json";
    assert_dto_roundtrip::<WireBffDevTokenExchangeRequest>(f_req);

    let edge_yaml = fs::read_to_string(repo_root().join("contracts/edge.yaml")).unwrap();
    let bff_yaml = fs::read_to_string(repo_root().join("contracts/bff.yaml")).unwrap();
    let edge_policy = edgekit::EdgePolicy::from_yaml(&edge_yaml).unwrap();
    let bff_policy = edgekit::bff::BffPolicy::from_yaml(&bff_yaml).unwrap();
    let exp_epoch = clock::parse_rfc3339_utc("2099-01-01T00:00:00Z")
        .unwrap()
        .timestamp() as u64;

    let cases = [
        (
            "merchandising-bff",
            "http/bff-session-merchandiser.json",
            edgekit::bff::SessionRecord {
                sub: "M-1".to_owned(),
                role: "merchandiser".to_owned(),
                email: None,
                claims: BTreeMap::from([
                    ("sub".to_owned(), "M-1".to_owned()),
                    ("role".to_owned(), "merchandiser".to_owned()),
                ]),
                csrf_token: "csrf-merchandiser-01".to_owned(),
                expires_at_epoch_secs: exp_epoch,
            },
        ),
        (
            "storefront-bff",
            "http/bff-session-customer.json",
            edgekit::bff::SessionRecord {
                sub: "CUST-1".to_owned(),
                role: "customer".to_owned(),
                email: Some("ada@example.com".to_owned()),
                claims: BTreeMap::from([
                    ("sub".to_owned(), "CUST-1".to_owned()),
                    ("role".to_owned(), "customer".to_owned()),
                    ("email".to_owned(), "ada@example.com".to_owned()),
                ]),
                csrf_token: "csrf-customer-01".to_owned(),
                expires_at_epoch_secs: exp_epoch,
            },
        ),
        (
            "picking-bff",
            "http/bff-session-picker.json",
            edgekit::bff::SessionRecord {
                sub: "P-1".to_owned(),
                role: "picker".to_owned(),
                email: None,
                claims: BTreeMap::from([
                    ("sub".to_owned(), "P-1".to_owned()),
                    ("role".to_owned(), "picker".to_owned()),
                ]),
                csrf_token: "csrf-picker-01".to_owned(),
                expires_at_epoch_secs: exp_epoch,
            },
        ),
        (
            "carrier-bff",
            "http/bff-session-carrier.json",
            edgekit::bff::SessionRecord {
                sub: "CARR-1".to_owned(),
                role: "carrier".to_owned(),
                email: None,
                claims: BTreeMap::from([
                    ("sub".to_owned(), "CARR-1".to_owned()),
                    ("role".to_owned(), "carrier".to_owned()),
                ]),
                csrf_token: "csrf-carrier-01".to_owned(),
                expires_at_epoch_secs: exp_epoch,
            },
        ),
        (
            "picking-bff",
            "http/bff-session-picker-rotated.json",
            edgekit::bff::SessionRecord {
                sub: "P-1".to_owned(),
                role: "picker".to_owned(),
                email: None,
                claims: BTreeMap::from([
                    ("sub".to_owned(), "P-1".to_owned()),
                    ("role".to_owned(), "picker".to_owned()),
                ]),
                csrf_token: "csrf-picker-rotated-02".to_owned(),
                expires_at_epoch_secs: exp_epoch,
            },
        ),
        (
            "carrier-bff",
            "http/bff-session-carrier-rotated.json",
            edgekit::bff::SessionRecord {
                sub: "CARR-1".to_owned(),
                role: "carrier".to_owned(),
                email: None,
                claims: BTreeMap::from([
                    ("sub".to_owned(), "CARR-1".to_owned()),
                    ("role".to_owned(), "carrier".to_owned()),
                ]),
                csrf_token: "csrf-carrier-rotated-02".to_owned(),
                expires_at_epoch_secs: exp_epoch,
            },
        ),
        (
            "storefront-bff",
            "http/bff-session-customer-rotated.json",
            edgekit::bff::SessionRecord {
                sub: "CUST-1".to_owned(),
                role: "customer".to_owned(),
                email: Some("ada@example.com".to_owned()),
                claims: BTreeMap::from([
                    ("sub".to_owned(), "CUST-1".to_owned()),
                    ("role".to_owned(), "customer".to_owned()),
                    ("email".to_owned(), "ada@example.com".to_owned()),
                ]),
                csrf_token: "csrf-customer-rotated-02".to_owned(),
                expires_at_epoch_secs: exp_epoch,
            },
        ),
        (
            "storefront-bff",
            "http/bff-session-other-customer.json",
            edgekit::bff::SessionRecord {
                sub: "CUST-2".to_owned(),
                role: "customer".to_owned(),
                email: Some("grace@example.com".to_owned()),
                claims: BTreeMap::from([
                    ("sub".to_owned(), "CUST-2".to_owned()),
                    ("role".to_owned(), "customer".to_owned()),
                    ("email".to_owned(), "grace@example.com".to_owned()),
                ]),
                csrf_token: "csrf-customer-other-99".to_owned(),
                expires_at_epoch_secs: exp_epoch,
            },
        ),
    ];

    let mut out = vec![f_req.to_owned()];
    for (bff_name, sample_file, record) in cases {
        assert_dto_roundtrip::<WireBffSessionResponse>(sample_file);
        let resolved = bff_policy.resolve_portal(bff_name, &edge_policy).unwrap();
        let mut upstreams = BTreeMap::new();
        for ctx in resolved.upstreams.keys() {
            upstreams.insert(ctx.clone(), "http://127.0.0.1:9".to_owned());
        }
        let sessions = Arc::new(edgekit::bff::InMemorySessionBackend::new());
        let redis_key = format!(
            "{}:{}:sess-1",
            resolved.session.redis_key_prefix, resolved.portal
        );
        sessions
            .store_session(&redis_key, &record, 3600)
            .await
            .unwrap();
        let app = edgekit::bff::bff_router(
            edgekit::bff::BffState::new(
                resolved,
                upstreams,
                Duration::from_secs(2),
                &edge_policy,
                edgekit::JwtVerifierConfig {
                    algorithm: jsonwebtoken::Algorithm::HS256,
                    key_source: edgekit::JwtKeySource::Static(
                        jsonwebtoken::DecodingKey::from_secret(b"sample-secret"),
                    ),
                    issuer: None,
                    audience: None,
                    role_claim: "role".to_owned(),
                },
                sessions,
                None,
                edgekit::bff::BffRuntimeOptions {
                    cookie_secure: false,
                    dev_auth_token_exchange: true,
                    ..edgekit::bff::BffRuntimeOptions::default()
                },
            )
            .unwrap(),
            httpkit::always_ready(),
        );
        let (status, actual_json) = response_json(
            send_raw(
                &app,
                Method::GET,
                "/auth/session",
                &[("cookie", "bff_session=sess-1")],
                "",
            )
            .await,
        )
        .await;
        assert_eq!(status, StatusCode::OK, "expected 200 on {sample_file}");
        assert_eq!(actual_json, read_sample(sample_file).1);
        out.push(sample_file.to_owned());
    }
    out
}

// Minimal stub stores to drive real Axum presentation routers for boundary & refusal sample checks
#[derive(Clone, Default)]
struct StubOrdStore(Arc<Mutex<HashMap<String, Product>>>);
struct StubOrdTx(HashMap<String, Product>);

#[async_trait]
impl OrderingStore for StubOrdStore {
    type Tx = StubOrdTx;
    async fn begin(&self) -> Result<Self::Tx, CommitError> {
        Ok(StubOrdTx(self.0.lock().unwrap().clone()))
    }
    async fn read_order(&self, _: &str) -> Result<Option<Order>, CommitError> {
        Ok(None)
    }
    async fn query_offered_catalogue(
        &self,
        query: &OfferedCatalogueQuery,
    ) -> Result<OrdPageResult<OfferedProductView>, CommitError> {
        let products: Vec<Product> = self.0.lock().unwrap().values().cloned().collect();
        Ok(browse_offered_catalogue(&products, query))
    }
    async fn query_catalogue_products(
        &self,
        query: &CatalogueProductsQuery,
    ) -> Result<OrdPageResult<CatalogueProductView>, CommitError> {
        let products: Vec<Product> = self.0.lock().unwrap().values().cloned().collect();
        Ok(list_catalogue_products(&products, query))
    }
    async fn query_customer_orders(
        &self,
        _: &CustomerOrdersQuery,
        _: DateTime<Utc>,
    ) -> Result<OrdPageResult<OrderSummary>, CommitError> {
        Ok(OrdPageResult {
            items: Vec::new(),
            next_cursor: None,
        })
    }
}

#[async_trait]
impl OrderingTx for StubOrdTx {
    async fn lookup_request(
        &mut self,
        _: &str,
        _: &str,
    ) -> Result<Option<OrdRequestRecord>, CommitError> {
        Ok(None)
    }
    async fn record_request(
        &mut self,
        _: &str,
        _: &str,
        _: &str,
        _: &str,
        _: &str,
        _: &str,
        _: Option<&str>,
        _: DateTime<Utc>,
    ) -> Result<(), CommitError> {
        Ok(())
    }
    async fn is_event_handled(&mut self, _: &str) -> Result<bool, CommitError> {
        Ok(false)
    }
    async fn mark_event_handled(&mut self, _: &str, _: DateTime<Utc>) -> Result<(), CommitError> {
        Ok(())
    }
    async fn next_order_number(&mut self) -> Result<String, CommitError> {
        Ok("O-1".to_owned())
    }
    async fn next_refund_reference(&mut self) -> Result<String, CommitError> {
        Ok("REF-1".to_owned())
    }
    async fn load_products(
        &mut self,
        codes: &[String],
    ) -> Result<HashMap<String, Product>, CommitError> {
        Ok(codes
            .iter()
            .filter_map(|c| self.0.get(c).map(|p| (c.clone(), p.clone())))
            .collect())
    }
    async fn load_product(&mut self, c: &str) -> Result<Option<Product>, CommitError> {
        Ok(self.0.get(c).cloned())
    }
    async fn insert_product(&mut self, _: &Product) -> Result<(), CommitError> {
        Ok(())
    }
    async fn update_product(&mut self, _: &Product, _: i32) -> Result<(), CommitError> {
        Ok(())
    }
    async fn load_order(&mut self, _: &str) -> Result<Option<Order>, CommitError> {
        Ok(None)
    }
    async fn insert_order(&mut self, _: &Order) -> Result<(), CommitError> {
        Ok(())
    }
    async fn update_order(&mut self, _: &Order, _: i32) -> Result<(), CommitError> {
        Ok(())
    }
    async fn append_events(
        &mut self,
        _: &[OrderingEvent],
        _: DateTime<Utc>,
    ) -> Result<(), CommitError> {
        Ok(())
    }
    async fn commit(self) -> Result<(), CommitError> {
        Ok(())
    }
}

#[derive(Clone, Default)]
struct StubBilStore(Option<Payment>);
struct StubBilTx(Option<Payment>);

#[async_trait]
impl BillingStore for StubBilStore {
    type Tx = StubBilTx;
    async fn begin(&self) -> Result<Self::Tx, CommitError> {
        Ok(StubBilTx(self.0.clone()))
    }
    async fn read_payment(&self, _: &str) -> Result<Option<Payment>, CommitError> {
        Ok(self.0.clone())
    }
    async fn list_unsettled_order_numbers(&self) -> Result<Vec<String>, CommitError> {
        Ok(Vec::new())
    }
    async fn list_open_due_for_lapse(&self, _: DateTime<Utc>) -> Result<Vec<String>, CommitError> {
        Ok(Vec::new())
    }
}

#[async_trait]
impl BillingTx for StubBilTx {
    async fn lookup_request(
        &mut self,
        _: &str,
        _: &str,
    ) -> Result<Option<BilRequestRecord>, CommitError> {
        Ok(None)
    }
    async fn record_request(
        &mut self,
        _: &str,
        _: &str,
        _: &str,
        _: &str,
        _: &str,
        _: &str,
        _: Option<&str>,
        _: DateTime<Utc>,
    ) -> Result<(), CommitError> {
        Ok(())
    }
    async fn is_event_handled(&mut self, _: &str) -> Result<bool, CommitError> {
        Ok(false)
    }
    async fn mark_event_handled(&mut self, _: &str, _: DateTime<Utc>) -> Result<(), CommitError> {
        Ok(())
    }
    async fn load_payment(&mut self, _: &str) -> Result<Option<Payment>, CommitError> {
        Ok(self.0.clone())
    }
    async fn insert_payment(&mut self, _: &Payment) -> Result<(), CommitError> {
        Ok(())
    }
    async fn update_payment(&mut self, _: &Payment, _: i32) -> Result<(), CommitError> {
        Ok(())
    }
    async fn record_escalations(&mut self, _: &[BilEscalation]) -> Result<(), CommitError> {
        Ok(())
    }
    async fn append_events(
        &mut self,
        _: &[BillingEvent],
        _: DateTime<Utc>,
    ) -> Result<(), CommitError> {
        Ok(())
    }
    async fn commit(self) -> Result<(), CommitError> {
        Ok(())
    }
}

#[derive(Clone, Default)]
struct StubProvider;

#[async_trait]
impl PaymentProviderPort for StubProvider {
    async fn instruct(&self, _: &ProviderInstruction) -> ProviderReply {
        ProviderReply::Accepted
    }
    async fn inquire(&self, _: &str) -> ProviderReply {
        ProviderReply::Accepted
    }
}

#[derive(Clone, Default)]
struct StubShpStore;
struct StubShpTx;

#[async_trait]
impl ShippingStore for StubShpStore {
    type Tx = StubShpTx;
    async fn begin(&self) -> Result<Self::Tx, CommitError> {
        Ok(StubShpTx)
    }
    async fn list_awaiting_picking(
        &self,
        _: DateTime<Utc>,
    ) -> Result<Vec<shipment::Shipment>, CommitError> {
        Ok(Vec::new())
    }
    async fn query_carrier_shipments(
        &self,
        _: &CarrierShipmentsQuery,
    ) -> Result<ShpPageResult<CarrierShipmentSummary>, CommitError> {
        Ok(ShpPageResult {
            items: Vec::new(),
            next_cursor: None,
        })
    }
}

#[async_trait]
impl ShippingTx for StubShpTx {
    async fn lookup_request(
        &mut self,
        _: &str,
        _: &str,
    ) -> Result<Option<ShpRequestRecord>, CommitError> {
        Ok(None)
    }
    async fn record_request(
        &mut self,
        _: &str,
        _: &str,
        _: &str,
        _: &str,
        _: &str,
        _: &str,
        _: Option<&str>,
        _: DateTime<Utc>,
    ) -> Result<(), CommitError> {
        Ok(())
    }
    async fn is_event_handled(&mut self, _: &str) -> Result<bool, CommitError> {
        Ok(false)
    }
    async fn mark_event_handled(&mut self, _: &str, _: DateTime<Utc>) -> Result<(), CommitError> {
        Ok(())
    }
    async fn load_shipment(&mut self, _: &str) -> Result<Option<shipment::Shipment>, CommitError> {
        Ok(None)
    }
    async fn insert_shipment(&mut self, _: &shipment::Shipment) -> Result<(), CommitError> {
        Ok(())
    }
    async fn update_shipment(&mut self, _: &shipment::Shipment, _: i32) -> Result<(), CommitError> {
        Ok(())
    }
    async fn is_tracking_number_taken_by_other(
        &mut self,
        _: &str,
        _: &str,
    ) -> Result<bool, CommitError> {
        Ok(false)
    }
    async fn record_escalation_once(&mut self, _: &ShippingEscalation) -> Result<(), CommitError> {
        Ok(())
    }
    async fn append_events(
        &mut self,
        _: &[ShippingEvent],
        _: DateTime<Utc>,
    ) -> Result<(), CommitError> {
        Ok(())
    }
    async fn commit(self) -> Result<(), CommitError> {
        Ok(())
    }
}

fn boundary_router() -> Router {
    let t0 = clock::parse_rfc3339_utc("2026-03-02T10:15:00Z").unwrap();
    let cut_off = clock::parse_rfc3339_utc("2026-03-03T20:00:00Z").unwrap();
    let clk = FixedClock(t0);

    let ord_store = StubOrdStore::default();
    ord_store.0.lock().unwrap().insert(
        "PEAR-CONF".to_owned(),
        Product {
            code: "PEAR-CONF".to_owned(),
            version: 1,
            name: "Pears".to_owned(),
            selling_method: SellingMethod::Weighed,
            price_cents: 201,
            offer_status: OfferStatus::OnOffer,
        },
    );
    let open_payment = billing_domain::payment::open_payment(
        "O-1001".to_owned(),
        "CUST-1".to_owned(),
        2491,
        cut_off,
    );
    let bil_store = StubBilStore(Some(open_payment));

    let ord = Arc::new(OrderingService::new(ord_store, clk));
    let bil = Arc::new(BillingService::new(bil_store, StubProvider, clk, 60, 10));
    let shp = Arc::new(ShippingService::new(StubShpStore, clk));

    Router::new()
        .merge(ordering_presentation::router::router(ord))
        .merge(billing_presentation::router::router(bil))
        .merge(shipping_presentation::router::router(shp))
}

async fn send_raw(
    app: &Router,
    method: Method,
    uri: &str,
    headers: &[(&str, &str)],
    body: &str,
) -> Response {
    let mut builder = Request::builder().method(method).uri(uri);
    for (k, v) in headers {
        builder = builder.header(*k, *v);
    }
    app.clone()
        .oneshot(builder.body(Body::from(body.to_owned())).unwrap())
        .await
        .unwrap()
}

#[tokio::test]
async fn structural_boundary_checks_over_real_routers() {
    let app = boundary_router();

    // 1. Structural-only HTTP decoders let invalid domain values reach the domain for 422
    let (s_blank_pm, b_blank_pm) = response_json(
        send_raw(
            &app,
            Method::POST,
            "/billing/payments/O-1001/attempts",
            &[
                ("content-type", "application/json"),
                ("x-customer-id", "CUST-1"),
                ("idempotency-key", "K-1"),
            ],
            r#"{"payment_method":""}"#,
        )
        .await,
    )
    .await;
    assert_eq!(s_blank_pm, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(b_blank_pm["refusal"], "payment-method-blank");

    let (s_zero_price, b_zero_price) = response_json(
        send_raw(
            &app,
            Method::PUT,
            "/ordering/products/PEAR-CONF/price",
            &[
                ("content-type", "application/json"),
                ("x-merchandiser-id", "M-1"),
                ("idempotency-key", "K-2"),
            ],
            r#"{"price_cents":0}"#,
        )
        .await,
    )
    .await;
    assert_eq!(s_zero_price, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(b_zero_price["refusal"], "product-price-below-one-cent");

    // 2. Unknown fields & ambiguous untagged quantity rejected with 400 request-unreadable
    for (method, uri, headers, payload) in [
        (
            Method::POST,
            "/billing/payments/O-1001/attempts",
            vec![
                ("content-type", "application/json"),
                ("x-customer-id", "CUST-1"),
                ("idempotency-key", "K-3"),
            ],
            r#"{"payment_method":"pm-ok","unexpected":true}"#,
        ),
        (
            Method::POST,
            "/ordering/orders",
            vec![
                ("content-type", "application/json"),
                ("x-customer-id", "CUST-1"),
                ("x-customer-email", "ada@example.com"),
                ("idempotency-key", "K-4"),
            ],
            r#"{"delivery_date":"2026-03-04","delivery_address":{"recipient_name":"Ada","street_and_number":"12 High St","city":"London","postcode":"SW1A 1AA","unexpected":true},"lines":[]}"#,
        ),
        (
            Method::PUT,
            "/shipping/shipments/O-1001/picking-result",
            vec![
                ("content-type", "application/json"),
                ("x-picker-id", "P-1"),
                ("idempotency-key", "K-5"),
            ],
            r#"{"lines":[{"product_code":"PEAR-CONF","picked_quantity":{"grams":500,"pieces":1}}]}"#,
        ),
        // 3. Non-UTC timestamp offset (+01:00 instead of trailing Z) rejected structurally (ADR-0011)
        (
            Method::PUT,
            "/shipping/shipments/O-1001/dispatch",
            vec![
                ("content-type", "application/json"),
                ("x-carrier-id", "C-1"),
            ],
            r#"{"tracking_number":"T1","handed_over_at":"2026-03-04T08:30:00+01:00"}"#,
        ),
    ] {
        let (st, body) = response_json(send_raw(&app, method, uri, &headers, payload).await).await;
        assert_eq!(st, StatusCode::BAD_REQUEST, "expected 400 on {uri}");
        assert_eq!(body["refusal"], "request-unreadable");
    }
}

async fn verify_refusal_samples() -> Vec<String> {
    let ts = |s: &str| clock::parse_rfc3339_utc(s).unwrap();
    let app = boundary_router();

    // Trigger 400 request-unreadable and 415 unsupported-media-type through the real Axum router
    let resp_unreadable = send_raw(
        &app,
        Method::PUT,
        "/shipping/shipments/O-1001/dispatch",
        &[
            ("content-type", "application/json"),
            ("x-carrier-id", "C-1"),
        ],
        r#"{"tracking_number":"T1","handed_over_at":"2026-03-04T08:30:00+01:00"}"#,
    )
    .await;
    let resp_415 = send_raw(
        &app,
        Method::POST,
        "/billing/payments/O-1001/attempts",
        &[
            ("content-type", "text/plain"),
            ("x-customer-id", "CUST-1"),
            ("idempotency-key", "K-415"),
        ],
        "not json",
    )
    .await;

    let resp_limit_oob = send_raw(
        &app,
        Method::GET,
        "/ordering/catalogue?limit=0",
        &[("x-customer-id", "CUST-1")],
        "",
    )
    .await;
    let resp_cursor_invalid = send_raw(
        &app,
        Method::GET,
        "/ordering/catalogue?cursor=not-a-valid-cursor",
        &[("x-customer-id", "CUST-1")],
        "",
    )
    .await;
    let resp_sort_unknown = send_raw(
        &app,
        Method::GET,
        "/ordering/catalogue?sort=newest",
        &[("x-customer-id", "CUST-1")],
        "",
    )
    .await;
    let resp_order_stage_unknown = send_raw(
        &app,
        Method::GET,
        "/ordering/orders?stage=shipped",
        &[("x-customer-id", "CUST-1")],
        "",
    )
    .await;
    let resp_shipment_stage_unknown = send_raw(
        &app,
        Method::GET,
        "/shipping/shipments?stage=awaiting-picking",
        &[("x-carrier-id", "CARR-1")],
        "",
    )
    .await;
    let resp_delivery_date_invalid = send_raw(
        &app,
        Method::GET,
        "/shipping/shipments?delivery_date=2026-02-30",
        &[("x-carrier-id", "CARR-1")],
        "",
    )
    .await;

    // Trigger 403 csrf-rejected through the real declarative BFF router parsed from contracts/bff.yaml
    let edge_yaml = fs::read_to_string(repo_root().join("contracts/edge.yaml")).unwrap();
    let bff_yaml = fs::read_to_string(repo_root().join("contracts/bff.yaml")).unwrap();
    let edge_policy = edgekit::EdgePolicy::from_yaml(&edge_yaml).unwrap();
    let bff_policy = edgekit::bff::BffPolicy::from_yaml(&bff_yaml).unwrap();
    let storefront_portal = bff_policy
        .resolve_portal("storefront-bff", &edge_policy)
        .unwrap();
    let mut bff_upstreams = BTreeMap::new();
    bff_upstreams.insert("ordering".to_owned(), "http://127.0.0.1:9".to_owned());
    bff_upstreams.insert("billing".to_owned(), "http://127.0.0.1:9".to_owned());
    let bff_app = edgekit::bff::bff_router(
        edgekit::bff::BffState::new(
            storefront_portal,
            bff_upstreams,
            Duration::from_secs(2),
            &edge_policy,
            edgekit::JwtVerifierConfig {
                algorithm: jsonwebtoken::Algorithm::HS256,
                key_source: edgekit::JwtKeySource::Static(jsonwebtoken::DecodingKey::from_secret(
                    b"sample-secret",
                )),
                issuer: None,
                audience: None,
                role_claim: "role".to_owned(),
            },
            Arc::new(edgekit::bff::InMemorySessionBackend::new()),
            None,
            edgekit::bff::BffRuntimeOptions {
                cookie_secure: false,
                dev_auth_token_exchange: true,
                ..edgekit::bff::BffRuntimeOptions::default()
            },
        )
        .unwrap(),
        httpkit::always_ready(),
    );
    let resp_csrf_rejected = send_raw(
        &bff_app,
        Method::POST,
        "/auth/session",
        &[
            ("content-type", "application/json"),
            ("sec-fetch-site", "cross-site"),
        ],
        r#"{"token":"dummy"}"#,
    )
    .await;
    let resp_not_authenticated = send_raw(&bff_app, Method::GET, "/auth/session", &[], "").await;
    let wrong_role_jwt = jsonwebtoken::encode(
        &jsonwebtoken::Header::new(jsonwebtoken::Algorithm::HS256),
        &serde_json::json!({"sub": "M-1", "role": "merchandiser", "exp": 4_070_908_800u64}),
        &jsonwebtoken::EncodingKey::from_secret(b"sample-secret"),
    )
    .unwrap();
    let resp_not_authorised = send_raw(
        &bff_app,
        Method::POST,
        "/auth/session",
        &[
            ("content-type", "application/json"),
            ("sec-fetch-site", "same-origin"),
        ],
        &serde_json::json!({"token": wrong_role_jwt}).to_string(),
    )
    .await;

    let cases: Vec<(&str, StatusCode, Response)> = vec![
        (
            "http/refusal-request-unreadable.json",
            StatusCode::BAD_REQUEST,
            resp_unreadable,
        ),
        (
            "http/refusal-unsupported-media-type.json",
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            resp_415,
        ),
        (
            "http/refusal-below-minimum-order-value.json",
            StatusCode::UNPROCESSABLE_ENTITY,
            ord_refusals::map_place_failure(Failure::Refusal(PlaceFailureRefusal::Invalid(
                PlacementRefusal::BelowMinimumOrderValue {
                    estimated_merchandise_total_cents: 101,
                    minimum_cents: 1500,
                },
            ))),
        ),
        (
            "http/refusal-order-request-invalid.json",
            StatusCode::UNPROCESSABLE_ENTITY,
            ord_refusals::map_place_failure(Failure::Refusal(PlaceFailureRefusal::Invalid(
                PlacementRefusal::OrderRequestInvalid(vec![PlacementViolation::WeightOutOfBounds(
                    "PEAR-CONF".to_owned(),
                )]),
            ))),
        ),
        (
            "http/refusal-order-request-invalid-delivery-note.json",
            StatusCode::UNPROCESSABLE_ENTITY,
            ord_refusals::map_place_failure(Failure::Refusal(PlaceFailureRefusal::Invalid(
                PlacementRefusal::OrderRequestInvalid(vec![
                    PlacementViolation::DeliveryNoteInvalid,
                ]),
            ))),
        ),
        (
            "http/refusal-order-cut-off-reached.json",
            StatusCode::CONFLICT,
            ord_refusals::map_cancel_failure(Failure::Refusal(CancelFailureRefusal::Failed(
                CancelRefusal::OrderCutOffReached(ts("2026-03-03T20:00:00Z")),
            ))),
        ),
        (
            "http/refusal-outside-refund-window.json",
            StatusCode::CONFLICT,
            ord_refusals::map_line_refund_failure(Failure::Refusal(
                LineRefundFailureRefusal::Failed(LineRefundRefusal::OutsideRefundWindow {
                    from: ts("2026-03-04T11:20:00Z"),
                    to: ts("2026-03-06T11:20:00Z"),
                }),
            )),
        ),
        (
            "http/refusal-picking-result-invalid.json",
            StatusCode::UNPROCESSABLE_ENTITY,
            shp_refusals::map_pick_failure(Failure::Refusal(PickFailureRefusal::Failed(
                PickRefusal::PickingResultInvalid(vec![PickingViolation::WeightOutOfBounds {
                    product_code: "PEAR-CONF".to_owned(),
                    upper_weight_limit_grams: 550,
                }]),
            ))),
        ),
        (
            "http/refusal-picking-result-unreadable.json",
            StatusCode::BAD_REQUEST,
            shp_refusals::map_pick_failure(Failure::Refusal(PickFailureRefusal::Failed(
                PickRefusal::PickingResultUnreadable(vec![PickingProblem::ProductCodeBlank {
                    line_position: 2,
                }]),
            ))),
        ),
        (
            "http/refusal-page-limit-out-of-bounds.json",
            StatusCode::UNPROCESSABLE_ENTITY,
            resp_limit_oob,
        ),
        (
            "http/refusal-cursor-invalid.json",
            StatusCode::UNPROCESSABLE_ENTITY,
            resp_cursor_invalid,
        ),
        (
            "http/refusal-sort-order-unknown.json",
            StatusCode::UNPROCESSABLE_ENTITY,
            resp_sort_unknown,
        ),
        (
            "http/refusal-order-stage-unknown.json",
            StatusCode::UNPROCESSABLE_ENTITY,
            resp_order_stage_unknown,
        ),
        (
            "http/refusal-shipment-stage-unknown.json",
            StatusCode::UNPROCESSABLE_ENTITY,
            resp_shipment_stage_unknown,
        ),
        (
            "http/refusal-delivery-date-invalid.json",
            StatusCode::UNPROCESSABLE_ENTITY,
            resp_delivery_date_invalid,
        ),
        (
            "http/refusal-csrf-rejected.json",
            StatusCode::FORBIDDEN,
            resp_csrf_rejected,
        ),
        (
            "http/refusal-not-authenticated.json",
            StatusCode::UNAUTHORIZED,
            resp_not_authenticated,
        ),
        (
            "http/refusal-not-authorised.json",
            StatusCode::FORBIDDEN,
            resp_not_authorised,
        ),
        (
            "http/refusal-product-code-taken.json",
            StatusCode::CONFLICT,
            ord_refusals::map_catalogue_failure(Failure::Refusal(CatalogueFailureRefusal::Failed(
                CatalogueRefusal::ProductCodeTaken,
            ))),
        ),
        (
            "http/refusal-product-not-found.json",
            StatusCode::NOT_FOUND,
            ord_refusals::map_catalogue_failure(Failure::Refusal(CatalogueFailureRefusal::Failed(
                CatalogueRefusal::ProductNotFound,
            ))),
        ),
        (
            "http/refusal-product-price-below-one-cent.json",
            StatusCode::UNPROCESSABLE_ENTITY,
            ord_refusals::map_catalogue_failure(Failure::Refusal(CatalogueFailureRefusal::Failed(
                CatalogueRefusal::ProductPriceBelowOneCent,
            ))),
        ),
        (
            "http/refusal-ordering-unavailable.json",
            StatusCode::SERVICE_UNAVAILABLE,
            ord_refusals::map_catalogue_failure(Failure::Unavailable("db down".to_owned())),
        ),
        (
            "http/refusal-shipping-unavailable.json",
            StatusCode::SERVICE_UNAVAILABLE,
            shp_refusals::map_unavailable(),
        ),
        (
            "http/refusal-shipment-not-found.json",
            StatusCode::NOT_FOUND,
            shp_refusals::map_pick_failure(Failure::Refusal(PickFailureRefusal::Failed(
                PickRefusal::ShipmentNotFound,
            ))),
        ),
        (
            "http/refusal-request-identifier-conflict.json",
            StatusCode::CONFLICT,
            shp_refusals::map_pick_failure(Failure::Refusal(PickFailureRefusal::RequestConflict)),
        ),
        (
            "http/refusal-picking-conflict.json",
            StatusCode::CONFLICT,
            shp_refusals::map_pick_failure(Failure::Refusal(PickFailureRefusal::Failed(
                PickRefusal::PickingConflict,
            ))),
        ),
        (
            "http/refusal-shipment-not-awaiting-picking.json",
            StatusCode::CONFLICT,
            shp_refusals::map_pick_failure(Failure::Refusal(PickFailureRefusal::Failed(
                PickRefusal::ShipmentNotAwaitingPicking("cancelled"),
            ))),
        ),
        (
            "http/refusal-order-cut-off-not-reached.json",
            StatusCode::CONFLICT,
            shp_refusals::map_pick_failure(Failure::Refusal(PickFailureRefusal::Failed(
                PickRefusal::OrderCutOffNotReached(ts("2026-03-03T20:00:00Z")),
            ))),
        ),
        (
            "http/refusal-picking-result-invalid-multi.json",
            StatusCode::UNPROCESSABLE_ENTITY,
            shp_refusals::map_pick_failure(Failure::Refusal(PickFailureRefusal::Failed(
                PickRefusal::PickingResultInvalid(vec![
                    PickingViolation::WeightOutOfBounds {
                        product_code: "PEAR-CONF".to_owned(),
                        upper_weight_limit_grams: 550,
                    },
                    PickingViolation::PieceCountOutOfBounds {
                        product_code: "OIL-OLIV-1L".to_owned(),
                        requested_pieces: 2,
                    },
                ]),
            ))),
        ),
        (
            "http/refusal-tracking-number-malformed.json",
            StatusCode::UNPROCESSABLE_ENTITY,
            shp_refusals::map_dispatch_failure(Failure::Refusal(
                DispatchRefusal::TrackingNumberMalformed,
            )),
        ),
        (
            "http/refusal-handover-timestamp-out-of-bounds.json",
            StatusCode::UNPROCESSABLE_ENTITY,
            shp_refusals::map_dispatch_failure(Failure::Refusal(
                DispatchRefusal::HandoverTimestampOutOfBounds {
                    earliest: ts("2026-03-04T21:00:00Z"),
                    latest: ts("2026-03-05T09:00:00Z"),
                },
            )),
        ),
        (
            "http/refusal-tracking-number-taken.json",
            StatusCode::CONFLICT,
            shp_refusals::map_dispatch_failure(Failure::Refusal(
                DispatchRefusal::TrackingNumberTaken,
            )),
        ),
        (
            "http/refusal-dispatch-conflict.json",
            StatusCode::CONFLICT,
            shp_refusals::map_dispatch_failure(Failure::Refusal(DispatchRefusal::DispatchConflict)),
        ),
        (
            "http/refusal-shipment-cancelled.json",
            StatusCode::CONFLICT,
            shp_refusals::map_dispatch_failure(Failure::Refusal(
                DispatchRefusal::ShipmentCancelled,
            )),
        ),
        (
            "http/refusal-shipment-not-picked.json",
            StatusCode::CONFLICT,
            shp_refusals::map_dispatch_failure(Failure::Refusal(
                DispatchRefusal::ShipmentNotPicked("awaiting-picking"),
            )),
        ),
        (
            "http/refusal-not-the-dispatching-carrier.json",
            StatusCode::FORBIDDEN,
            shp_refusals::map_delivery_outcome_failure(Failure::Refusal(
                DeliveryOutcomeRefusal::NotTheDispatchingCarrier,
            )),
        ),
        (
            "http/refusal-shipment-not-dispatched.json",
            StatusCode::CONFLICT,
            shp_refusals::map_delivery_outcome_failure(Failure::Refusal(
                DeliveryOutcomeRefusal::ShipmentNotDispatched("picked"),
            )),
        ),
        (
            "http/refusal-delivery-outcome-conflict.json",
            StatusCode::CONFLICT,
            shp_refusals::map_delivery_outcome_failure(Failure::Refusal(
                DeliveryOutcomeRefusal::DeliveryOutcomeConflict,
            )),
        ),
        (
            "http/refusal-delivery-timestamp-out-of-bounds.json",
            StatusCode::UNPROCESSABLE_ENTITY,
            shp_refusals::map_delivery_outcome_failure(Failure::Refusal(
                DeliveryOutcomeRefusal::DeliveryTimestampOutOfBounds {
                    earliest: ts("2026-03-04T07:30:00Z"),
                    latest: ts("2026-03-04T12:00:00Z"),
                },
            )),
        ),
        (
            "http/refusal-picking-result-invalid-line-not-covered.json",
            StatusCode::UNPROCESSABLE_ENTITY,
            shp_refusals::map_pick_failure(Failure::Refusal(PickFailureRefusal::Failed(
                PickRefusal::PickingResultInvalid(vec![PickingViolation::LineNotCovered(
                    "APPL-GALA".to_owned(),
                )]),
            ))),
        ),
        (
            "http/refusal-shipment-not-awaiting-picking-picked.json",
            StatusCode::CONFLICT,
            shp_refusals::map_pick_failure(Failure::Refusal(PickFailureRefusal::Failed(
                PickRefusal::ShipmentNotAwaitingPicking("picked"),
            ))),
        ),
        (
            "http/refusal-order-request-invalid-multi.json",
            StatusCode::UNPROCESSABLE_ENTITY,
            ord_refusals::map_place_failure(Failure::Refusal(PlaceFailureRefusal::Invalid(
                PlacementRefusal::OrderRequestInvalid(vec![
                    PlacementViolation::OrderCutOffReached(ts("2026-03-03T20:00:00Z")),
                    PlacementViolation::AddressFieldBlank("postcode"),
                    PlacementViolation::WeightOutOfBounds("PEAR-CONF".to_owned()),
                ]),
            ))),
        ),
        (
            "http/refusal-order-not-found.json",
            StatusCode::NOT_FOUND,
            ord_refusals::map_track_failure(Failure::Refusal(TrackRefusal::OrderNotFound)),
        ),
        (
            "http/refusal-order-stage-too-late.json",
            StatusCode::CONFLICT,
            ord_refusals::map_cancel_failure(Failure::Refusal(CancelFailureRefusal::Failed(
                CancelRefusal::OrderStageTooLate("finalized"),
            ))),
        ),
        (
            "http/refusal-order-not-delivered.json",
            StatusCode::CONFLICT,
            ord_refusals::map_line_refund_failure(Failure::Refusal(
                LineRefundFailureRefusal::Failed(LineRefundRefusal::OrderNotDelivered(
                    "dispatched",
                )),
            )),
        ),
        (
            "http/refusal-nothing-charged.json",
            StatusCode::CONFLICT,
            ord_refusals::map_line_refund_failure(Failure::Refusal(
                LineRefundFailureRefusal::Failed(LineRefundRefusal::NothingCharged),
            )),
        ),
        (
            "http/refusal-line-already-refunded.json",
            StatusCode::CONFLICT,
            ord_refusals::map_line_refund_failure(Failure::Refusal(
                LineRefundFailureRefusal::Failed(LineRefundRefusal::LineAlreadyRefunded),
            )),
        ),
        (
            "http/refusal-refund-reason-unknown.json",
            StatusCode::UNPROCESSABLE_ENTITY,
            ord_refusals::map_line_refund_failure(Failure::Refusal(
                LineRefundFailureRefusal::Failed(LineRefundRefusal::RefundReasonUnknown),
            )),
        ),
        (
            "http/refusal-product-not-on-order.json",
            StatusCode::UNPROCESSABLE_ENTITY,
            ord_refusals::map_line_refund_failure(Failure::Refusal(
                LineRefundFailureRefusal::Failed(LineRefundRefusal::ProductNotOnOrder),
            )),
        ),
        (
            "http/refusal-payment-method-blank.json",
            StatusCode::UNPROCESSABLE_ENTITY,
            bil_refusals::map_pay_failure(Failure::Refusal(PayFailureRefusal::Failed(
                AttemptRefusal::PaymentMethodBlank,
            ))),
        ),
        (
            "http/refusal-payment-pending.json",
            StatusCode::NOT_FOUND,
            bil_refusals::map_pay_failure(Failure::Refusal(PayFailureRefusal::Failed(
                AttemptRefusal::PaymentPending,
            ))),
        ),
        (
            "http/refusal-payment-closed-to-attempts.json",
            StatusCode::CONFLICT,
            bil_refusals::map_pay_failure(Failure::Refusal(PayFailureRefusal::Failed(
                AttemptRefusal::PaymentClosedToAttempts("authorized"),
            ))),
        ),
        (
            "http/refusal-earlier-attempt-awaiting-reply.json",
            StatusCode::CONFLICT,
            bil_refusals::map_pay_failure(Failure::Refusal(PayFailureRefusal::Failed(
                AttemptRefusal::EarlierAttemptAwaitingReply,
            ))),
        ),
        (
            "http/refusal-billing-unavailable.json",
            StatusCode::SERVICE_UNAVAILABLE,
            bil_refusals::map_pay_failure(Failure::Unavailable("provider timeout".to_owned())),
        ),
    ];

    let mut out = Vec::with_capacity(cases.len());
    for (file, expected_status, resp) in cases {
        let (_, expected) = read_sample(file);
        let (status, body) = response_json(resp).await;
        assert_eq!(status, expected_status, "status mismatch on {file}");
        assert_eq!(body, expected, "body mismatch on {file}");
        out.push(file.to_owned());
    }
    out
}
