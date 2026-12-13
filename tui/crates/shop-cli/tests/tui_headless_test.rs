//! Headless `TestBackend` TUI integration tests verifying multi-role workspace selection,
//! auto-entry for single-role users, live `W` role switching, golden-sample rendering across all
//! four actor workspaces, modal form submission, and structured refusal display.
//! @implements ADR-0016, ADR-0017, UC-001, UC-002, UC-003, UC-005, UC-006, UC-007, UC-008, UC-009, UC-010, UC-011, UC-012, UC-013, UC-014, UC-015, UC-016, UC-017

use std::fs;
use std::path::PathBuf;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use shop_api_client::{
    AddProductRequest, ApiError, ApiRefusal, DeliveryConfirmationResponse,
    DispatchConfirmationResponse, GatewayEndpoints, OrderViewResponse, PickingListResponse,
    ProductConfirmationResponse, RefusalPayload,
};
use shop_cli::auth::SessionInfo;
use shop_cli::config::ProfileConfig;
use shop_cli::tui::render::render_app;
use shop_cli::tui::state::{
    ActorRole, AppState, AsyncCommand, AsyncEvent, DevicePromptView, Screen,
};
use tuikit::{ColorMode, ThemeId, testing};

fn key(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::NONE)
}

fn load_sample(name: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../contracts/samples/http")
        .join(name);
    fs::read_to_string(&path).unwrap()
}

fn make_session(roles: &[&str]) -> SessionInfo {
    let roles_vec: Vec<String> = roles.iter().map(|s| (*s).to_owned()).collect();
    SessionInfo {
        profile: "local".to_owned(),
        subject: "user-1".to_owned(),
        email: Some("user@theshop.example".to_owned()),
        preferred_username: Some("user".to_owned()),
        roles: roles_vec.clone(),
        authorized_roles: roles_vec,
        available_command_groups: vec![],
        expires_at: Some(4_102_444_800),
        endpoints: GatewayEndpoints::default(),
    }
}

#[test]
fn login_screen_device_flow_and_access_denied_render_cleanly() {
    let mut state = AppState::new(
        "local".to_owned(),
        ProfileConfig::default(),
        None,
        ColorMode::Color,
    );

    let login_view = testing::render_to_string(110, 28, |f| render_app(f, &state));
    assert!(login_view.contains("Sign in with Keycloak OIDC"));
    assert!(login_view.contains("Browser PKCE"));

    // Pressing 'd' emits StartDeviceLogin and displays DevicePromptView when event arrives
    let cmds = state.handle_key(key(KeyCode::Char('d')));
    assert!(matches!(cmds.as_slice(), [AsyncCommand::StartDeviceLogin]));
    state.apply_event(AsyncEvent::DevicePrompt(DevicePromptView {
        verification_uri: "http://127.0.0.1:8088/realms/the-shop/device".to_owned(),
        verification_uri_complete: None,
        user_code: "WXYZ-1234".to_owned(),
    }));
    let dev_view = testing::render_to_string(110, 28, |f| render_app(f, &state));
    assert!(dev_view.contains("WXYZ-1234"));

    // Zero recognized roles lands on AccessDenied
    state.enter_authenticated_session("tok".to_owned(), make_session(&[]));
    assert_eq!(state.screen, Screen::AccessDenied);
    let denied = testing::render_to_string(110, 28, |f| render_app(f, &state));
    assert!(denied.contains("Access Denied"));
}

#[test]
fn single_role_auto_enters_workspace_and_multi_role_opens_picker_with_live_switch() {
    // 1. Single role -> auto-enters directly without picker
    let mut single = AppState::new(
        "local".to_owned(),
        ProfileConfig::default(),
        None,
        ColorMode::Color,
    );
    let startup = single.enter_authenticated_session("tok".to_owned(), make_session(&["picker"]));
    assert_eq!(single.screen, Screen::Workspace(ActorRole::Picker));
    assert_eq!(single.active_theme(), ThemeId::Tactile);
    assert!(
        startup
            .iter()
            .any(|c| matches!(c, AsyncCommand::RefreshPickingList))
    );

    // 2. Multi-role -> lands on WorkspacePicker, keyboard selects Merchandiser, 'W' switches live
    let mut multi = AppState::new(
        "local".to_owned(),
        ProfileConfig::default(),
        None,
        ColorMode::Color,
    );
    multi.enter_authenticated_session(
        "tok".to_owned(),
        make_session(&["customer", "merchandiser", "picker", "carrier"]),
    );
    assert_eq!(multi.screen, Screen::WorkspacePicker { selected: 0 });
    let picker_view = testing::render_to_string(110, 28, |f| render_app(f, &multi));
    assert!(picker_view.contains("Select Operational Workspace"));
    assert!(picker_view.contains("Customer (Storefront)"));
    assert!(picker_view.contains("Merchandiser (Catalogue)"));

    // Move down to Merchandiser and press Enter
    multi.handle_key(key(KeyCode::Char('j')));
    assert_eq!(multi.screen, Screen::WorkspacePicker { selected: 1 });
    multi.handle_key(key(KeyCode::Enter));
    assert_eq!(multi.screen, Screen::Workspace(ActorRole::Merchandiser));
    assert_eq!(multi.active_theme(), ThemeId::Ledger);

    // Press 'W' to switch workspace without logging out
    multi.handle_key(key(KeyCode::Char('W')));
    assert_eq!(multi.screen, Screen::WorkspacePicker { selected: 1 });
    // Quick jump '4' to Carrier
    multi.handle_key(key(KeyCode::Char('4')));
    assert_eq!(multi.screen, Screen::Workspace(ActorRole::Carrier));
    assert_eq!(multi.active_theme(), ThemeId::Tactile);
}

#[test]
fn customer_merchandiser_picker_and_carrier_workspaces_render_golden_samples_and_refusals() {
    // --- Customer workspace (Atelier) with golden OrderViewResponse + RefusalPanel ---
    let mut state = AppState::new(
        "local".to_owned(),
        ProfileConfig::default(),
        None,
        ColorMode::Color,
    );
    state.enter_authenticated_session("tok".to_owned(), make_session(&["customer"]));
    let order_view: OrderViewResponse =
        serde_json::from_str(&load_sample("ordering-order-view-with-note.json")).unwrap();
    let order_num = order_view.order_number.clone();
    state.apply_event(AsyncEvent::OrderTracked(Box::new(order_view)));

    let refusal_payload: RefusalPayload =
        serde_json::from_str(&load_sample("refusal-order-request-invalid.json")).unwrap();
    state.apply_event(AsyncEvent::ApiFailed(ApiError::Refusal(ApiRefusal {
        status: 422,
        payload: refusal_payload,
        retry_after_secs: None,
    })));

    let cust_out = testing::render_to_string(120, 36, |f| render_app(f, &state));
    assert!(cust_out.contains(&order_num));
    assert!(cust_out.contains("HTTP 422"));
    assert!(cust_out.contains("order-request-invalid"));

    // Esc dismisses refusal, 'c' opens cancel confirm, 'y' emits CancelOrder
    state.handle_key(key(KeyCode::Esc));
    assert!(state.active_refusal.is_none());
    state.handle_key(key(KeyCode::Char('c')));
    let cancel_out = testing::render_to_string(120, 36, |f| render_app(f, &state));
    assert!(cancel_out.contains("Cancel Order (UC-003)"));
    let cancel_cmds = state.handle_key(key(KeyCode::Char('y')));
    assert!(matches!(
        cancel_cmds.as_slice(),
        [AsyncCommand::CancelOrder(ord)] if ord == &order_num
    ));

    // --- Merchandiser workspace (Ledger) ---
    let mut merch = AppState::new(
        "local".to_owned(),
        ProfileConfig::default(),
        None,
        ColorMode::Color,
    );
    merch.enter_authenticated_session("tok".to_owned(), make_session(&["merchandiser"]));
    merch.apply_event(AsyncEvent::ProductAdded {
        req: AddProductRequest {
            code: "PEAR-CONF".to_owned(),
            name: "Conference Pear".to_owned(),
            selling_method: "weighed".to_owned(),
            price_cents: 450,
        },
        resp: ProductConfirmationResponse {
            product_code: "PEAR-CONF".to_owned(),
        },
    });
    merch.apply_event(AsyncEvent::ProductPriceUpdated {
        code: "PEAR-CONF".to_owned(),
        price_cents: 499,
    });
    let merch_out = testing::render_to_string(110, 28, |f| render_app(f, &merch));
    assert!(merch_out.contains("PEAR-CONF"));
    assert!(merch_out.contains("4.99"));

    // --- Picker workspace (Tactile) with golden PickingListResponse + Picking modal ---
    let mut picker = AppState::new(
        "local".to_owned(),
        ProfileConfig::default(),
        None,
        ColorMode::Color,
    );
    picker.enter_authenticated_session("tok".to_owned(), make_session(&["picker"]));
    let plist: PickingListResponse =
        serde_json::from_str(&load_sample("shipping-picking-list-with-note.json")).unwrap();
    let expected_ship = plist.shipments[0].order_number.clone();
    picker.apply_event(AsyncEvent::PickingListLoaded(plist));
    let pick_out = testing::render_to_string(120, 34, |f| render_app(f, &picker));
    assert!(pick_out.contains(&expected_ship));

    // Enter opens pre-populated UC-006 modal, Enter submits picking result command
    picker.handle_key(key(KeyCode::Enter));
    let modal_out = testing::render_to_string(120, 34, |f| render_app(f, &picker));
    assert!(modal_out.contains("Submit Picking Result"));
    let pick_cmds = picker.handle_key(key(KeyCode::Enter));
    assert!(matches!(
        pick_cmds.as_slice(),
        [AsyncCommand::SubmitPicking { order_number, .. }] if order_number == &expected_ship
    ));

    // --- Carrier workspace (Tactile) ---
    let mut carrier = AppState::new(
        "local".to_owned(),
        ProfileConfig::default(),
        None,
        ColorMode::Color,
    );
    carrier.enter_authenticated_session("tok".to_owned(), make_session(&["carrier"]));
    carrier.apply_event(AsyncEvent::ShipmentDispatched(
        DispatchConfirmationResponse {
            order_number: "ORD-20260609-0001".to_owned(),
            carrier_id: "carlos".to_owned(),
            tracking_number: "TRK-KC-999".to_owned(),
            handed_over_at: "2026-06-11T08:00:00Z".to_owned(),
        },
    ));
    carrier.apply_event(AsyncEvent::DeliveryReported(DeliveryConfirmationResponse {
        order_number: "ORD-20260609-0001".to_owned(),
        shipment_stage: "delivered".to_owned(),
    }));
    let car_out = testing::render_to_string(120, 28, |f| render_app(f, &carrier));
    assert!(car_out.contains("TRK-KC-999"));
    assert!(car_out.contains("delivered"));
}

#[test]
fn renders_live_uc014_through_uc017_collection_tables_from_golden_samples() {
    use shop_api_client::CollectionQueryOutcome;

    let offered: serde_json::Value =
        serde_json::from_str(&load_sample("ordering-offered-catalogue.json")).unwrap();
    let products: serde_json::Value =
        serde_json::from_str(&load_sample("ordering-catalogue-products.json")).unwrap();
    let orders: serde_json::Value =
        serde_json::from_str(&load_sample("ordering-customer-orders.json")).unwrap();
    let shipments: serde_json::Value =
        serde_json::from_str(&load_sample("shipping-carrier-shipments.json")).unwrap();

    // Customer UC-014 (offered catalogue) & UC-016 (customer orders)
    let mut cust = AppState::new(
        "local".to_owned(),
        ProfileConfig::default(),
        None,
        ColorMode::NoColor,
    );
    cust.enter_authenticated_session("tok".to_owned(), make_session(&["customer"]));
    cust.apply_event(AsyncEvent::CustomerOrdersLoaded(
        CollectionQueryOutcome::Available { data: orders },
    ));
    cust.apply_event(AsyncEvent::OfferedCatalogueLoaded(
        CollectionQueryOutcome::Available { data: offered },
    ));
    let cust_orders_out = testing::render_to_string(120, 28, |f| render_app(f, &cust));
    assert!(cust_orders_out.contains("O-1002"));
    assert!(cust_orders_out.contains("O-1001"));

    cust.handle_key(key(KeyCode::Char('2')));
    let cust_cat_out = testing::render_to_string(120, 28, |f| render_app(f, &cust));
    assert!(cust_cat_out.contains("PEAR-CONF"));
    assert!(cust_cat_out.contains("OIL-OLIV-1L"));

    // Merchandiser UC-015 (catalogue products with withdrawn status)
    let mut merch = AppState::new(
        "local".to_owned(),
        ProfileConfig::default(),
        None,
        ColorMode::NoColor,
    );
    merch.enter_authenticated_session("tok".to_owned(), make_session(&["merchandiser"]));
    merch.apply_event(AsyncEvent::MerchandiserProductsLoaded(
        CollectionQueryOutcome::Available { data: products },
    ));
    let merch_out = testing::render_to_string(120, 28, |f| render_app(f, &merch));
    assert!(merch_out.contains("APPL-GALA"));
    assert!(merch_out.contains("withdrawn"));

    // Carrier UC-017 (carrier shipments)
    let mut car = AppState::new(
        "local".to_owned(),
        ProfileConfig::default(),
        None,
        ColorMode::NoColor,
    );
    car.enter_authenticated_session("tok".to_owned(), make_session(&["carrier"]));
    car.apply_event(AsyncEvent::CarrierShipmentsLoaded(
        CollectionQueryOutcome::Available { data: shipments },
    ));
    let car_out = testing::render_to_string(120, 28, |f| render_app(f, &car));
    assert!(car_out.contains("O-1001"));
    assert!(car_out.contains("TRK-1001"));
    assert!(car_out.contains("O-1002"));
    assert!(car_out.contains("picked"));
}
