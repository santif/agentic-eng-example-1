//! Pure TEA/Elm state machine for the multi-role interactive TUI (100% headlessly testable).
//! @implements ADR-0016, ADR-0017, UC-001, UC-002, UC-003, UC-005, UC-006, UC-007, UC-008, UC-009, UC-010, UC-011, UC-012, UC-013, UC-014, UC-015, UC-016, UC-017

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use serde_json::Value;
use shop_api_client::{
    AddProductRequest, Address, ApiError, ApiRefusal, AttemptStatusResponse, CancellationResponse,
    CollectionQueryOutcome, DeliveryConfirmationResponse, DeliveryOutcomeRequest,
    DispatchConfirmationResponse, DispatchRequest, LineRefundRequest, OfferStatusRequest,
    OrderViewResponse, PickingConfirmationResponse, PickingListResponse, PickingListShipment,
    PickingResultLineRequest, PickingResultRequest, PlaceOrderLineRequest, PlaceOrderRequest,
    PlacedOrderResponse, ProductConfirmationResponse, ProductPriceRequest, Quantity,
    RefundResponse, format_cents, now_shop_display, now_utc_wire,
};
use tuikit::{
    ColorMode, FormField, FormState, KeyHint, RefusalDetail, SelectableListState,
    StructuredRefusal, ThemeId, Toast, ToastLevel,
};

use crate::auth::SessionInfo;
use crate::cli::parse_line_spec;
use crate::config::ProfileConfig;

/// The four operational actor workspaces.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ActorRole {
    Customer,
    Merchandiser,
    Picker,
    Carrier,
}

impl ActorRole {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "customer" => Some(Self::Customer),
            "merchandiser" => Some(Self::Merchandiser),
            "picker" => Some(Self::Picker),
            "carrier" => Some(Self::Carrier),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Customer => "customer",
            Self::Merchandiser => "merchandiser",
            Self::Picker => "picker",
            Self::Carrier => "carrier",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::Customer => "Customer (Storefront)",
            Self::Merchandiser => "Merchandiser (Catalogue)",
            Self::Picker => "Picker (Warehouse)",
            Self::Carrier => "Carrier (Dispatch & Delivery)",
        }
    }

    pub fn badge(self) -> &'static str {
        match self {
            Self::Customer => "CUSTOMER",
            Self::Merchandiser => "MERCHANDISER",
            Self::Picker => "PICKER",
            Self::Carrier => "CARRIER",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::Customer => {
                "Place orders, pay (202/404 retry), track status, cancel, and request line refunds."
            }
            Self::Merchandiser => {
                "Add products, update prices, and toggle offer status (on-offer / withdrawn)."
            }
            Self::Picker => {
                "Review eligible picking lists past cut-off and submit picked weights/pieces."
            }
            Self::Carrier => {
                "Confirm parcel handover dispatch with tracking numbers and report delivery outcomes."
            }
        }
    }

    pub fn theme_id(self) -> ThemeId {
        match self {
            Self::Customer => ThemeId::Atelier,
            Self::Merchandiser => ThemeId::Ledger,
            Self::Picker | Self::Carrier => ThemeId::Tactile,
        }
    }
}

/// Active device-flow verification instructions displayed on the Login screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DevicePromptView {
    pub verification_uri: String,
    pub verification_uri_complete: Option<String>,
    pub user_code: String,
}

/// Top-level screen state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Screen {
    Login {
        status: Option<String>,
        device_prompt: Option<DevicePromptView>,
    },
    AccessDenied,
    WorkspacePicker {
        selected: usize,
    },
    Workspace(ActorRole),
}

/// Cached/displayed catalogue product row (populated from session operations or GET /ordering/products).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProductRow {
    pub code: String,
    pub name: String,
    pub selling_method: String,
    pub price_cents: i64,
    pub offer_status: String,
}

/// Cached/displayed carrier shipment row (populated from session dispatches or GET /shipping/shipments).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CarrierRow {
    pub order_number: String,
    pub tracking_number: String,
    pub stage: String,
    pub updated_at: String,
}

/// Metadata kept per line while the picker fills in a picking-result form (`UC-006`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PickingLineMeta {
    pub product_code: String,
    pub is_weighed: bool,
}

/// Active modal dialog overlay.
#[derive(Debug, Clone)]
pub enum ModalKind {
    LoginPassword(FormState),
    CustomerPlaceOrder(FormState),
    CustomerTrackOrder(FormState),
    CustomerPayOrder {
        order_number: String,
        form: FormState,
    },
    CustomerCancelConfirm {
        order_number: String,
    },
    CustomerRefundLine {
        order_number: String,
        form: FormState,
    },
    MerchandiserAddProduct(FormState),
    MerchandiserSetPrice(FormState),
    MerchandiserSetStatus(FormState),
    PickerSubmit {
        order_number: String,
        lines: Vec<PickingLineMeta>,
        form: FormState,
    },
    CarrierDispatch(FormState),
    CarrierDeliver(FormState),
    Help,
}

/// Side-effect commands returned by pure `AppState::handle_key` for execution by the async Tokio loop.
#[derive(Debug, Clone)]
pub enum AsyncCommand {
    StartBrowserLogin,
    StartDeviceLogin,
    SubmitPasswordLogin {
        username: String,
        password: String,
    },
    Logout,
    PlaceOrder(PlaceOrderRequest),
    TrackOrder(String),
    PayOrder {
        order_number: String,
        payment_method: String,
    },
    CancelOrder(String),
    RefundLine {
        order_number: String,
        req: LineRefundRequest,
    },
    RefreshCustomerOrders,
    RefreshOfferedCatalogue,
    RefreshMerchandiserProducts,
    AddProduct(AddProductRequest),
    SetProductPrice {
        code: String,
        req: ProductPriceRequest,
    },
    SetOfferStatus {
        code: String,
        req: OfferStatusRequest,
    },
    RefreshPickingList,
    SubmitPicking {
        order_number: String,
        req: PickingResultRequest,
    },
    RefreshCarrierShipments,
    DispatchShipment {
        order_number: String,
        req: DispatchRequest,
    },
    ReportDelivery {
        order_number: String,
        req: DeliveryOutcomeRequest,
    },
}

/// Events produced by background Tokio tasks and fed into pure `AppState::apply_event`.
#[derive(Debug)]
pub enum AsyncEvent {
    LoginStatus(String),
    DevicePrompt(DevicePromptView),
    LoginSucceeded {
        token: String,
        session: SessionInfo,
    },
    LoginFailed(String),
    LoggedOut,
    OrderPlaced(PlacedOrderResponse),
    OrderTracked(Box<OrderViewResponse>),
    PaymentAttempted {
        status: u16,
        resp: AttemptStatusResponse,
    },
    OrderCancelled(CancellationResponse),
    RefundGranted(RefundResponse),
    CustomerOrdersLoaded(CollectionQueryOutcome),
    OfferedCatalogueLoaded(CollectionQueryOutcome),
    MerchandiserProductsLoaded(CollectionQueryOutcome),
    ProductAdded {
        req: AddProductRequest,
        resp: ProductConfirmationResponse,
    },
    ProductPriceUpdated {
        code: String,
        price_cents: i64,
    },
    ProductStatusUpdated {
        code: String,
        offer_status: String,
    },
    PickingListLoaded(PickingListResponse),
    PickingSubmitted(PickingConfirmationResponse),
    CarrierShipmentsLoaded(CollectionQueryOutcome),
    ShipmentDispatched(DispatchConfirmationResponse),
    DeliveryReported(DeliveryConfirmationResponse),
    ApiFailed(ApiError),
}

/// Complete pure TUI application state.
#[derive(Debug)]
pub struct AppState {
    pub profile_name: String,
    pub profile: ProfileConfig,
    pub color_mode: ColorMode,
    pub clock_label: String,
    pub should_quit: bool,
    pub busy: bool,

    pub bearer_token: Option<String>,
    pub session: Option<SessionInfo>,
    pub authorized_roles: Vec<ActorRole>,
    pub requested_role: Option<ActorRole>,

    pub screen: Screen,
    pub modal: Option<ModalKind>,
    pub active_refusal: Option<StructuredRefusal>,
    pub toast: Option<Toast>,

    // Customer state
    pub customer_tab: usize,
    pub customer_orders: Vec<String>,
    pub customer_orders_list: SelectableListState,
    pub active_order_view: Option<OrderViewResponse>,
    pub customer_orders_notice: Option<String>,
    pub catalogue_items: Vec<ProductRow>,
    pub catalogue_list: SelectableListState,
    pub catalogue_notice: Option<String>,

    // Merchandiser state
    pub merch_products: Vec<ProductRow>,
    pub merch_list: SelectableListState,
    pub merch_notice: Option<String>,

    // Picker state
    pub picking_shipments: Vec<PickingListShipment>,
    pub picking_list: SelectableListState,

    // Carrier state
    pub carrier_shipments: Vec<CarrierRow>,
    pub carrier_list: SelectableListState,
    pub carrier_notice: Option<String>,
}

impl AppState {
    pub fn new(
        profile_name: String,
        profile: ProfileConfig,
        requested_role: Option<&str>,
        color_mode: ColorMode,
    ) -> Self {
        Self {
            profile_name,
            profile,
            color_mode,
            clock_label: now_shop_display(),
            should_quit: false,
            busy: false,
            bearer_token: None,
            session: None,
            authorized_roles: Vec::new(),
            requested_role: requested_role.and_then(ActorRole::parse),
            screen: Screen::Login {
                status: None,
                device_prompt: None,
            },
            modal: None,
            active_refusal: None,
            toast: None,
            customer_tab: 0,
            customer_orders: Vec::new(),
            customer_orders_list: SelectableListState::default(),
            active_order_view: None,
            customer_orders_notice: None,
            catalogue_items: Vec::new(),
            catalogue_list: SelectableListState::default(),
            catalogue_notice: None,
            merch_products: Vec::new(),
            merch_list: SelectableListState::default(),
            merch_notice: None,
            picking_shipments: Vec::new(),
            picking_list: SelectableListState::default(),
            carrier_shipments: Vec::new(),
            carrier_list: SelectableListState::default(),
            carrier_notice: None,
        }
    }

    pub fn active_theme(&self) -> ThemeId {
        match self.screen {
            Screen::Workspace(role) => role.theme_id(),
            _ => ThemeId::Atelier,
        }
    }

    pub fn refresh_clock(&mut self) {
        self.clock_label = now_shop_display();
    }

    /// Initializes an authenticated session and transitions directly to the role workspace (if 1 role
    /// or `--role` matches) or the multi-role `WorkspacePicker`. Returns any startup refresh commands.
    pub fn enter_authenticated_session(
        &mut self,
        token: String,
        session: SessionInfo,
    ) -> Vec<AsyncCommand> {
        let roles: Vec<ActorRole> = session
            .authorized_roles
            .iter()
            .filter_map(|r| ActorRole::parse(r))
            .collect();
        self.bearer_token = Some(token);
        self.session = Some(session);
        self.authorized_roles = roles.clone();
        self.active_refusal = None;
        self.modal = None;
        self.busy = false;

        if roles.is_empty() {
            self.screen = Screen::AccessDenied;
            return Vec::new();
        }
        if let Some(req_role) = self.requested_role
            && roles.contains(&req_role)
        {
            return self.select_workspace(req_role);
        }
        if roles.len() == 1 {
            return self.select_workspace(roles[0]);
        }
        self.screen = Screen::WorkspacePicker { selected: 0 };
        self.toast = Some(Toast {
            level: ToastLevel::Info,
            text: format!(
                "{} roles authorized — choose a workspace to begin.",
                roles.len()
            ),
        });
        Vec::new()
    }

    pub fn select_workspace(&mut self, role: ActorRole) -> Vec<AsyncCommand> {
        self.screen = Screen::Workspace(role);
        self.active_refusal = None;
        self.modal = None;
        self.toast = Some(Toast {
            level: ToastLevel::Success,
            text: format!("Entered {} workspace.", role.display_name()),
        });
        match role {
            ActorRole::Picker => {
                self.busy = true;
                vec![AsyncCommand::RefreshPickingList]
            }
            ActorRole::Customer => {
                vec![
                    AsyncCommand::RefreshCustomerOrders,
                    AsyncCommand::RefreshOfferedCatalogue,
                ]
            }
            ActorRole::Merchandiser => vec![AsyncCommand::RefreshMerchandiserProducts],
            ActorRole::Carrier => vec![AsyncCommand::RefreshCarrierShipments],
        }
    }

    pub fn current_hints(&self) -> Vec<KeyHint> {
        if self.modal.is_some() {
            return vec![
                KeyHint::new("Tab", "Next field"),
                KeyHint::new("Enter", "Submit"),
                KeyHint::new("Esc", "Close"),
            ];
        }
        match self.screen {
            Screen::Login { .. } => vec![
                KeyHint::new("Enter/b", "Browser PKCE"),
                KeyHint::new("d", "Device Code"),
                KeyHint::new("p", "Dev Password"),
                KeyHint::new("q", "Quit"),
            ],
            Screen::AccessDenied => vec![KeyHint::new("L", "Logout"), KeyHint::new("q", "Quit")],
            Screen::WorkspacePicker { .. } => vec![
                KeyHint::new("j/k", "Select"),
                KeyHint::new("Enter", "Open workspace"),
                KeyHint::new("L", "Logout"),
                KeyHint::new("q", "Quit"),
            ],
            Screen::Workspace(role) => {
                let mut hints = match role {
                    ActorRole::Customer => vec![
                        KeyHint::new("1/2", "Tabs"),
                        KeyHint::new("n", "Place order"),
                        KeyHint::new("t", "Track"),
                        KeyHint::new("p", "Pay"),
                        KeyHint::new("c", "Cancel"),
                        KeyHint::new("f", "Refund"),
                        KeyHint::new("r", "Refresh"),
                    ],
                    ActorRole::Merchandiser => vec![
                        KeyHint::new("a", "Add product"),
                        KeyHint::new("p", "Set price"),
                        KeyHint::new("s", "Offer status"),
                        KeyHint::new("r", "Refresh"),
                    ],
                    ActorRole::Picker => vec![
                        KeyHint::new("j/k", "Select"),
                        KeyHint::new("Enter", "Pick shipment"),
                        KeyHint::new("r", "Refresh"),
                    ],
                    ActorRole::Carrier => vec![
                        KeyHint::new("d", "Dispatch"),
                        KeyHint::new("o", "Delivery outcome"),
                        KeyHint::new("r", "Refresh"),
                    ],
                };
                if self.authorized_roles.len() > 1 {
                    hints.push(KeyHint::new("W", "Switch role"));
                }
                hints.push(KeyHint::new("?", "Help"));
                hints.push(KeyHint::new("L", "Logout"));
                hints.push(KeyHint::new("q", "Quit"));
                hints
            }
        }
    }

    /// Processes a single keyboard event and returns zero or more async commands to execute.
    pub fn handle_key(&mut self, key: KeyEvent) -> Vec<AsyncCommand> {
        if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
            self.should_quit = true;
            return Vec::new();
        }

        // Modal input takes priority
        if self.modal.is_some() {
            return self.handle_modal_key(key);
        }

        // Dismiss refusal panel with Esc
        if self.active_refusal.is_some() && key.code == KeyCode::Esc {
            self.active_refusal = None;
            return Vec::new();
        }

        match self.screen.clone() {
            Screen::Login { .. } => self.handle_login_key(key),
            Screen::AccessDenied => match key.code {
                KeyCode::Char('q') => {
                    self.should_quit = true;
                    Vec::new()
                }
                KeyCode::Char('L') => vec![AsyncCommand::Logout],
                _ => Vec::new(),
            },
            Screen::WorkspacePicker { selected } => self.handle_picker_key(key, selected),
            Screen::Workspace(role) => self.handle_workspace_key(key, role),
        }
    }

    fn handle_login_key(&mut self, key: KeyEvent) -> Vec<AsyncCommand> {
        match key.code {
            KeyCode::Char('q') => {
                self.should_quit = true;
                Vec::new()
            }
            KeyCode::Enter | KeyCode::Char('b') => {
                self.busy = true;
                self.screen = Screen::Login {
                    status: Some("Starting Keycloak PKCE browser login...".to_owned()),
                    device_prompt: None,
                };
                vec![AsyncCommand::StartBrowserLogin]
            }
            KeyCode::Char('d') => {
                self.busy = true;
                self.screen = Screen::Login {
                    status: Some("Requesting RFC 8628 Device Authorization code...".to_owned()),
                    device_prompt: None,
                };
                vec![AsyncCommand::StartDeviceLogin]
            }
            KeyCode::Char('p') => {
                self.modal = Some(ModalKind::LoginPassword(FormState::new(vec![
                    FormField::new("username", "Username").with_placeholder("multi"),
                    FormField::new("password", "Password")
                        .with_placeholder("multi-dev")
                        .masked(),
                ])));
                Vec::new()
            }
            _ => Vec::new(),
        }
    }

    fn handle_picker_key(&mut self, key: KeyEvent, selected: usize) -> Vec<AsyncCommand> {
        let len = self.authorized_roles.len();
        match key.code {
            KeyCode::Char('q') => {
                self.should_quit = true;
                Vec::new()
            }
            KeyCode::Char('L') => vec![AsyncCommand::Logout],
            KeyCode::Down | KeyCode::Char('j') if len > 0 => {
                self.screen = Screen::WorkspacePicker {
                    selected: (selected + 1) % len,
                };
                Vec::new()
            }
            KeyCode::Up | KeyCode::Char('k') if len > 0 => {
                self.screen = Screen::WorkspacePicker {
                    selected: if selected == 0 { len - 1 } else { selected - 1 },
                };
                Vec::new()
            }
            KeyCode::Enter => {
                if let Some(&role) = self.authorized_roles.get(selected) {
                    return self.select_workspace(role);
                }
                Vec::new()
            }
            KeyCode::Char(c @ '1'..='4') => {
                let idx = (c as usize) - ('1' as usize);
                if let Some(&role) = self.authorized_roles.get(idx) {
                    return self.select_workspace(role);
                }
                Vec::new()
            }
            _ => Vec::new(),
        }
    }

    fn handle_workspace_key(&mut self, key: KeyEvent, role: ActorRole) -> Vec<AsyncCommand> {
        match key.code {
            KeyCode::Char('q') => {
                self.should_quit = true;
                return Vec::new();
            }
            KeyCode::Char('?') => {
                self.modal = Some(ModalKind::Help);
                return Vec::new();
            }
            KeyCode::Char('L') => return vec![AsyncCommand::Logout],
            KeyCode::Char('W') if self.authorized_roles.len() > 1 => {
                let cur_idx = self
                    .authorized_roles
                    .iter()
                    .position(|r| *r == role)
                    .unwrap_or(0);
                self.screen = Screen::WorkspacePicker { selected: cur_idx };
                return Vec::new();
            }
            _ => {}
        }

        match role {
            ActorRole::Customer => self.handle_customer_key(key),
            ActorRole::Merchandiser => self.handle_merchandiser_key(key),
            ActorRole::Picker => self.handle_picker_role_key(key),
            ActorRole::Carrier => self.handle_carrier_key(key),
        }
    }

    fn handle_customer_key(&mut self, key: KeyEvent) -> Vec<AsyncCommand> {
        match key.code {
            KeyCode::Char('1') => {
                self.customer_tab = 0;
                Vec::new()
            }
            KeyCode::Char('2') => {
                self.customer_tab = 1;
                Vec::new()
            }
            KeyCode::Down | KeyCode::Char('j') => {
                if self.customer_tab == 0 {
                    self.customer_orders_list
                        .select_next(self.customer_orders.len());
                } else {
                    self.catalogue_list.select_next(self.catalogue_items.len());
                }
                Vec::new()
            }
            KeyCode::Up | KeyCode::Char('k') => {
                if self.customer_tab == 0 {
                    self.customer_orders_list
                        .select_prev(self.customer_orders.len());
                } else {
                    self.catalogue_list.select_prev(self.catalogue_items.len());
                }
                Vec::new()
            }
            KeyCode::Enter if self.customer_tab == 0 => {
                if let Some(idx) = self.customer_orders_list.selected
                    && let Some(ord) = self.customer_orders.get(idx).cloned()
                {
                    self.busy = true;
                    return vec![AsyncCommand::TrackOrder(ord)];
                }
                Vec::new()
            }
            KeyCode::Char('n') => {
                self.modal = Some(ModalKind::CustomerPlaceOrder(FormState::new(vec![
                    FormField::new("delivery_date", "Delivery date").with_placeholder("2026-06-11"),
                    FormField::new("recipient", "Recipient").with_placeholder("Alice Customer"),
                    FormField::new("street", "Street & number").with_placeholder("10 Market St"),
                    FormField::new("city", "City").with_placeholder("London"),
                    FormField::new("postcode", "Postcode").with_placeholder("E1 6AN"),
                    FormField::new("delivery_note", "Delivery note (optional)")
                        .with_placeholder("Leave at side gate"),
                    FormField::new("lines", "Lines (CODE:4000g, CODE:2p)")
                        .with_placeholder("PEAR-CONF:4000g, OIL-OLIV:2p"),
                ])));
                Vec::new()
            }
            KeyCode::Char('t') => {
                let default_ord = self.selected_customer_order().unwrap_or_default();
                self.modal = Some(ModalKind::CustomerTrackOrder(FormState::new(vec![
                    FormField::new("order_number", "Order number")
                        .with_placeholder("ORD-20260609-0001")
                        .with_value(default_ord),
                ])));
                Vec::new()
            }
            KeyCode::Char('p') => {
                let Some(ord) = self.selected_customer_order() else {
                    self.toast = Some(Toast {
                        level: ToastLevel::Warning,
                        text: "Select or track an order first (press 't' or 'n').".to_owned(),
                    });
                    return Vec::new();
                };
                self.modal = Some(ModalKind::CustomerPayOrder {
                    order_number: ord,
                    form: FormState::new(vec![
                        FormField::new("payment_method", "Payment method")
                            .with_placeholder("card-visa-4242"),
                    ]),
                });
                Vec::new()
            }
            KeyCode::Char('c') => {
                let Some(ord) = self.selected_customer_order() else {
                    self.toast = Some(Toast {
                        level: ToastLevel::Warning,
                        text: "Select or track an order to cancel first.".to_owned(),
                    });
                    return Vec::new();
                };
                self.modal = Some(ModalKind::CustomerCancelConfirm { order_number: ord });
                Vec::new()
            }
            KeyCode::Char('f') => {
                let Some(ord) = self.selected_customer_order() else {
                    self.toast = Some(Toast {
                        level: ToastLevel::Warning,
                        text: "Select or track a delivered order first.".to_owned(),
                    });
                    return Vec::new();
                };
                let default_code = self
                    .active_order_view
                    .as_ref()
                    .and_then(|v| v.lines.first())
                    .map(|l| l.product_code.clone())
                    .unwrap_or_default();
                self.modal = Some(ModalKind::CustomerRefundLine {
                    order_number: ord,
                    form: FormState::new(vec![
                        FormField::new("product_code", "Product code")
                            .with_placeholder("PEAR-CONF")
                            .with_value(default_code),
                        FormField::new("reason", "Reason (damaged|poor-quality|wrong-product)")
                            .with_placeholder("damaged"),
                    ]),
                });
                Vec::new()
            }
            KeyCode::Char('r') => {
                let mut cmds = vec![
                    AsyncCommand::RefreshCustomerOrders,
                    AsyncCommand::RefreshOfferedCatalogue,
                ];
                if let Some(ord) = self.selected_customer_order() {
                    self.busy = true;
                    cmds.push(AsyncCommand::TrackOrder(ord));
                }
                cmds
            }
            _ => Vec::new(),
        }
    }

    fn selected_customer_order(&self) -> Option<String> {
        if let Some(view) = &self.active_order_view {
            return Some(view.order_number.clone());
        }
        self.customer_orders_list
            .selected
            .and_then(|i| self.customer_orders.get(i).cloned())
    }

    fn handle_merchandiser_key(&mut self, key: KeyEvent) -> Vec<AsyncCommand> {
        match key.code {
            KeyCode::Down | KeyCode::Char('j') => {
                self.merch_list.select_next(self.merch_products.len());
                Vec::new()
            }
            KeyCode::Up | KeyCode::Char('k') => {
                self.merch_list.select_prev(self.merch_products.len());
                Vec::new()
            }
            KeyCode::Char('a') => {
                self.modal = Some(ModalKind::MerchandiserAddProduct(FormState::new(vec![
                    FormField::new("code", "Product code").with_placeholder("PEAR-CONF"),
                    FormField::new("name", "Product name").with_placeholder("Conference Pear"),
                    FormField::new("selling_method", "Selling method (weighed|unit)")
                        .with_placeholder("weighed"),
                    FormField::new("price_cents", "Price in cents (>= 1)").with_placeholder("450"),
                ])));
                Vec::new()
            }
            KeyCode::Char('p') => {
                let selected = self
                    .merch_list
                    .selected
                    .and_then(|i| self.merch_products.get(i));
                self.modal = Some(ModalKind::MerchandiserSetPrice(FormState::new(vec![
                    FormField::new("code", "Product code")
                        .with_placeholder("PEAR-CONF")
                        .with_value(selected.map(|p| p.code.clone()).unwrap_or_default()),
                    FormField::new("price_cents", "New price in cents (>= 1)")
                        .with_placeholder("500")
                        .with_value(
                            selected
                                .map(|p| p.price_cents.to_string())
                                .unwrap_or_default(),
                        ),
                ])));
                Vec::new()
            }
            KeyCode::Char('s') => {
                let selected = self
                    .merch_list
                    .selected
                    .and_then(|i| self.merch_products.get(i));
                let next_status = match selected.map(|p| p.offer_status.as_str()) {
                    Some("on-offer") => "withdrawn",
                    _ => "on-offer",
                };
                self.modal = Some(ModalKind::MerchandiserSetStatus(FormState::new(vec![
                    FormField::new("code", "Product code")
                        .with_placeholder("PEAR-CONF")
                        .with_value(selected.map(|p| p.code.clone()).unwrap_or_default()),
                    FormField::new("offer_status", "Offer status (on-offer|withdrawn)")
                        .with_value(next_status),
                ])));
                Vec::new()
            }
            KeyCode::Char('r') => {
                self.busy = true;
                vec![AsyncCommand::RefreshMerchandiserProducts]
            }
            _ => Vec::new(),
        }
    }

    fn handle_picker_role_key(&mut self, key: KeyEvent) -> Vec<AsyncCommand> {
        match key.code {
            KeyCode::Down | KeyCode::Char('j') => {
                self.picking_list.select_next(self.picking_shipments.len());
                Vec::new()
            }
            KeyCode::Up | KeyCode::Char('k') => {
                self.picking_list.select_prev(self.picking_shipments.len());
                Vec::new()
            }
            KeyCode::Char('r') => {
                self.busy = true;
                vec![AsyncCommand::RefreshPickingList]
            }
            KeyCode::Enter | KeyCode::Char('p') => {
                let Some(idx) = self.picking_list.selected else {
                    self.toast = Some(Toast {
                        level: ToastLevel::Warning,
                        text: "No shipment selected on the picking list.".to_owned(),
                    });
                    return Vec::new();
                };
                let Some(shipment) = self.picking_shipments.get(idx) else {
                    return Vec::new();
                };
                let mut fields = Vec::new();
                let mut metas = Vec::new();
                for line in &shipment.lines {
                    let (is_weighed, label, default_val) = match &line.requested_quantity {
                        Quantity::Grams { grams } => {
                            let max_hint = line
                                .upper_weight_limit_grams
                                .map(|m| format!(", max {m}g"))
                                .unwrap_or_default();
                            (
                                true,
                                format!("{} (req {grams}g{max_hint}) [grams]", line.product_code),
                                grams.to_string(),
                            )
                        }
                        Quantity::Pieces { pieces } => (
                            false,
                            format!(
                                "{} (req {pieces}p, max {pieces}p) [pieces]",
                                line.product_code
                            ),
                            pieces.to_string(),
                        ),
                    };
                    metas.push(PickingLineMeta {
                        product_code: line.product_code.clone(),
                        is_weighed,
                    });
                    fields.push(FormField::new(&line.product_code, label).with_value(default_val));
                }
                self.modal = Some(ModalKind::PickerSubmit {
                    order_number: shipment.order_number.clone(),
                    lines: metas,
                    form: FormState::new(fields),
                });
                Vec::new()
            }
            _ => Vec::new(),
        }
    }

    fn handle_carrier_key(&mut self, key: KeyEvent) -> Vec<AsyncCommand> {
        match key.code {
            KeyCode::Down | KeyCode::Char('j') => {
                self.carrier_list.select_next(self.carrier_shipments.len());
                Vec::new()
            }
            KeyCode::Up | KeyCode::Char('k') => {
                self.carrier_list.select_prev(self.carrier_shipments.len());
                Vec::new()
            }
            KeyCode::Char('d') => {
                let default_ord = self
                    .carrier_list
                    .selected
                    .and_then(|i| self.carrier_shipments.get(i))
                    .map(|r| r.order_number.clone())
                    .unwrap_or_default();
                self.modal = Some(ModalKind::CarrierDispatch(FormState::new(vec![
                    FormField::new("order_number", "Order number")
                        .with_placeholder("ORD-20260609-0001")
                        .with_value(default_ord),
                    FormField::new("tracking_number", "Tracking number")
                        .with_placeholder("TRK-2026-0001"),
                    FormField::new("handed_over_at", "Handed over at (RFC 3339 UTC)")
                        .with_value(now_utc_wire()),
                ])));
                Vec::new()
            }
            KeyCode::Char('o') => {
                let default_ord = self
                    .carrier_list
                    .selected
                    .and_then(|i| self.carrier_shipments.get(i))
                    .map(|r| r.order_number.clone())
                    .unwrap_or_default();
                self.modal = Some(ModalKind::CarrierDeliver(FormState::new(vec![
                    FormField::new("order_number", "Order number")
                        .with_placeholder("ORD-20260609-0001")
                        .with_value(default_ord),
                    FormField::new("outcome", "Outcome (delivered|failed)").with_value("delivered"),
                    FormField::new("delivered_at", "Delivered at UTC (when delivered)")
                        .with_value(now_utc_wire()),
                    FormField::new(
                        "failure_reason",
                        "Failure reason (recipient-absent|parcel-damaged|parcel-lost)",
                    )
                    .with_placeholder("Leave blank if delivered"),
                ])));
                Vec::new()
            }
            KeyCode::Char('r') => {
                self.busy = true;
                vec![AsyncCommand::RefreshCarrierShipments]
            }
            _ => Vec::new(),
        }
    }

    fn handle_modal_key(&mut self, key: KeyEvent) -> Vec<AsyncCommand> {
        let Some(mut modal) = self.modal.take() else {
            return Vec::new();
        };

        if key.code == KeyCode::Esc {
            return Vec::new();
        }

        match &mut modal {
            ModalKind::Help => {
                if key.code == KeyCode::Char('?') || key.code == KeyCode::Enter {
                    return Vec::new();
                }
                self.modal = Some(modal);
                return Vec::new();
            }
            ModalKind::CustomerCancelConfirm { order_number } => match key.code {
                KeyCode::Enter | KeyCode::Char('y') | KeyCode::Char('Y') => {
                    self.busy = true;
                    return vec![AsyncCommand::CancelOrder(order_number.clone())];
                }
                KeyCode::Char('n') | KeyCode::Char('N') => return Vec::new(),
                _ => {
                    self.modal = Some(modal);
                    return Vec::new();
                }
            },
            _ => {}
        }

        // Form editing keys
        let form = match &mut modal {
            ModalKind::LoginPassword(f)
            | ModalKind::CustomerPlaceOrder(f)
            | ModalKind::CustomerTrackOrder(f)
            | ModalKind::CustomerPayOrder { form: f, .. }
            | ModalKind::CustomerRefundLine { form: f, .. }
            | ModalKind::MerchandiserAddProduct(f)
            | ModalKind::MerchandiserSetPrice(f)
            | ModalKind::MerchandiserSetStatus(f)
            | ModalKind::PickerSubmit { form: f, .. }
            | ModalKind::CarrierDispatch(f)
            | ModalKind::CarrierDeliver(f) => f,
            ModalKind::Help | ModalKind::CustomerCancelConfirm { .. } => unreachable!(),
        };

        match key.code {
            KeyCode::Tab | KeyCode::Down => {
                form.next_field();
                self.modal = Some(modal);
                Vec::new()
            }
            KeyCode::BackTab | KeyCode::Up => {
                form.prev_field();
                self.modal = Some(modal);
                Vec::new()
            }
            KeyCode::Backspace => {
                form.backspace();
                self.modal = Some(modal);
                Vec::new()
            }
            KeyCode::Char(c) => {
                form.push_char(c);
                self.modal = Some(modal);
                Vec::new()
            }
            KeyCode::Enter => self.submit_modal(modal),
            _ => {
                self.modal = Some(modal);
                Vec::new()
            }
        }
    }

    fn submit_modal(&mut self, mut modal: ModalKind) -> Vec<AsyncCommand> {
        match &mut modal {
            ModalKind::LoginPassword(form) => {
                let u = form.value("username").trim().to_owned();
                let p = form.value("password").to_owned();
                if u.is_empty() {
                    form.set_error("username", "required");
                    self.modal = Some(modal);
                    return Vec::new();
                }
                if p.is_empty() {
                    form.set_error("password", "required");
                    self.modal = Some(modal);
                    return Vec::new();
                }
                self.busy = true;
                self.screen = Screen::Login {
                    status: Some(format!("Signing in as {u}...")),
                    device_prompt: None,
                };
                vec![AsyncCommand::SubmitPasswordLogin {
                    username: u,
                    password: p,
                }]
            }
            ModalKind::CustomerPlaceOrder(form) => {
                let raw_lines = form.value("lines").trim().to_owned();
                let mut lines = Vec::new();
                for part in raw_lines
                    .split(',')
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    match parse_line_spec(part) {
                        Ok((product_code, requested_quantity)) => {
                            lines.push(PlaceOrderLineRequest {
                                product_code,
                                requested_quantity,
                            });
                        }
                        Err(err) => {
                            form.set_error("lines", err);
                            self.modal = Some(modal);
                            return Vec::new();
                        }
                    }
                }
                let delivery_note = {
                    let s = form.value("delivery_note");
                    if s.is_empty() {
                        None
                    } else {
                        Some(s.to_owned())
                    }
                };
                let req = PlaceOrderRequest {
                    delivery_date: form.value("delivery_date").trim().to_owned(),
                    delivery_address: Address {
                        recipient_name: form.value("recipient").trim().to_owned(),
                        street_and_number: form.value("street").trim().to_owned(),
                        city: form.value("city").trim().to_owned(),
                        postcode: form.value("postcode").trim().to_owned(),
                    },
                    delivery_note,
                    lines,
                };
                self.busy = true;
                vec![AsyncCommand::PlaceOrder(req)]
            }
            ModalKind::CustomerTrackOrder(form) => {
                let ord = form.value("order_number").trim().to_owned();
                if ord.is_empty() {
                    form.set_error("order_number", "required");
                    self.modal = Some(modal);
                    return Vec::new();
                }
                self.busy = true;
                vec![AsyncCommand::TrackOrder(ord)]
            }
            ModalKind::CustomerPayOrder { order_number, form } => {
                let pm = form.value("payment_method").trim().to_owned();
                if pm.is_empty() {
                    form.set_error("payment_method", "required");
                    self.modal = Some(modal);
                    return Vec::new();
                }
                self.busy = true;
                vec![AsyncCommand::PayOrder {
                    order_number: order_number.clone(),
                    payment_method: pm,
                }]
            }
            ModalKind::CustomerRefundLine { order_number, form } => {
                let code = form.value("product_code").trim().to_owned();
                let reason = form.value("reason").trim().to_owned();
                if code.is_empty() {
                    form.set_error("product_code", "required");
                    self.modal = Some(modal);
                    return Vec::new();
                }
                self.busy = true;
                vec![AsyncCommand::RefundLine {
                    order_number: order_number.clone(),
                    req: LineRefundRequest {
                        product_code: code,
                        reason,
                    },
                }]
            }
            ModalKind::MerchandiserAddProduct(form) => {
                let Ok(price_cents) = form.value("price_cents").trim().parse::<i64>() else {
                    form.set_error("price_cents", "must be an integer");
                    self.modal = Some(modal);
                    return Vec::new();
                };
                let req = AddProductRequest {
                    code: form.value("code").trim().to_owned(),
                    name: form.value("name").trim().to_owned(),
                    selling_method: form.value("selling_method").trim().to_owned(),
                    price_cents,
                };
                self.busy = true;
                vec![AsyncCommand::AddProduct(req)]
            }
            ModalKind::MerchandiserSetPrice(form) => {
                let code = form.value("code").trim().to_owned();
                if code.is_empty() {
                    form.set_error("code", "required");
                    self.modal = Some(modal);
                    return Vec::new();
                }
                let Ok(price_cents) = form.value("price_cents").trim().parse::<i64>() else {
                    form.set_error("price_cents", "must be an integer");
                    self.modal = Some(modal);
                    return Vec::new();
                };
                self.busy = true;
                vec![AsyncCommand::SetProductPrice {
                    code,
                    req: ProductPriceRequest { price_cents },
                }]
            }
            ModalKind::MerchandiserSetStatus(form) => {
                let code = form.value("code").trim().to_owned();
                if code.is_empty() {
                    form.set_error("code", "required");
                    self.modal = Some(modal);
                    return Vec::new();
                }
                let offer_status = form.value("offer_status").trim().to_owned();
                self.busy = true;
                vec![AsyncCommand::SetOfferStatus {
                    code,
                    req: OfferStatusRequest { offer_status },
                }]
            }
            ModalKind::PickerSubmit {
                order_number,
                lines,
                form,
            } => {
                let mut req_lines = Vec::new();
                for meta in lines.iter() {
                    let raw = form.value(&meta.product_code).trim();
                    let Ok(qty_num) = raw.parse::<i64>() else {
                        form.set_error(&meta.product_code, "must be integer >= 0");
                        self.modal = Some(modal);
                        return Vec::new();
                    };
                    let picked_quantity = if meta.is_weighed {
                        Quantity::Grams { grams: qty_num }
                    } else {
                        Quantity::Pieces { pieces: qty_num }
                    };
                    req_lines.push(PickingResultLineRequest {
                        product_code: meta.product_code.clone(),
                        picked_quantity,
                    });
                }
                self.busy = true;
                vec![AsyncCommand::SubmitPicking {
                    order_number: order_number.clone(),
                    req: PickingResultRequest { lines: req_lines },
                }]
            }
            ModalKind::CarrierDispatch(form) => {
                let order_number = form.value("order_number").trim().to_owned();
                if order_number.is_empty() {
                    form.set_error("order_number", "required");
                    self.modal = Some(modal);
                    return Vec::new();
                }
                let tracking_number = form.value("tracking_number").trim().to_owned();
                let handed_over_at = {
                    let raw = form.value("handed_over_at").trim();
                    if raw.is_empty() {
                        now_utc_wire()
                    } else {
                        raw.to_owned()
                    }
                };
                self.busy = true;
                vec![AsyncCommand::DispatchShipment {
                    order_number,
                    req: DispatchRequest {
                        tracking_number,
                        handed_over_at,
                    },
                }]
            }
            ModalKind::CarrierDeliver(form) => {
                let order_number = form.value("order_number").trim().to_owned();
                if order_number.is_empty() {
                    form.set_error("order_number", "required");
                    self.modal = Some(modal);
                    return Vec::new();
                }
                let outcome = form.value("outcome").trim().to_owned();
                let delivered_at = if outcome == "delivered" {
                    let raw = form.value("delivered_at").trim();
                    Some(if raw.is_empty() {
                        now_utc_wire()
                    } else {
                        raw.to_owned()
                    })
                } else {
                    None
                };
                let failure_reason = {
                    let raw = form.value("failure_reason").trim();
                    if raw.is_empty() {
                        None
                    } else {
                        Some(raw.to_owned())
                    }
                };
                self.busy = true;
                vec![AsyncCommand::ReportDelivery {
                    order_number,
                    req: DeliveryOutcomeRequest {
                        outcome,
                        delivered_at,
                        failure_reason,
                    },
                }]
            }
            ModalKind::Help | ModalKind::CustomerCancelConfirm { .. } => Vec::new(),
        }
    }

    /// Applies an asynchronous background event to the application state, optionally returning
    /// follow-up commands (such as auto-refreshing an order after payment or picking list after submit).
    pub fn apply_event(&mut self, event: AsyncEvent) -> Vec<AsyncCommand> {
        match event {
            AsyncEvent::LoginStatus(msg) => {
                if let Screen::Login { status, .. } = &mut self.screen {
                    *status = Some(msg);
                }
                Vec::new()
            }
            AsyncEvent::DevicePrompt(prompt) => {
                self.screen = Screen::Login {
                    status: Some(
                        "Approve sign-in in your browser using the code below.".to_owned(),
                    ),
                    device_prompt: Some(prompt),
                };
                Vec::new()
            }
            AsyncEvent::LoginSucceeded { token, session } => {
                self.enter_authenticated_session(token, session)
            }
            AsyncEvent::LoginFailed(err) => {
                self.busy = false;
                self.screen = Screen::Login {
                    status: Some(format!("Login failed: {err}")),
                    device_prompt: None,
                };
                self.toast = Some(Toast {
                    level: ToastLevel::Error,
                    text: err,
                });
                Vec::new()
            }
            AsyncEvent::LoggedOut => {
                self.busy = false;
                self.bearer_token = None;
                self.session = None;
                self.authorized_roles.clear();
                self.active_refusal = None;
                self.modal = None;
                self.screen = Screen::Login {
                    status: Some("Signed out.".to_owned()),
                    device_prompt: None,
                };
                self.toast = Some(Toast {
                    level: ToastLevel::Info,
                    text: "Signed out.".to_owned(),
                });
                Vec::new()
            }
            AsyncEvent::OrderPlaced(placed) => {
                self.busy = false;
                self.active_refusal = None;
                if !self.customer_orders.contains(&placed.order_number) {
                    self.customer_orders.insert(0, placed.order_number.clone());
                }
                self.customer_orders_list.selected = Some(0);
                self.toast = Some(Toast {
                    level: ToastLevel::Success,
                    text: format!(
                        "Placed {} (est {}, max {}).",
                        placed.order_number,
                        format_cents(placed.estimated_total_cents),
                        format_cents(placed.maximum_total_cents)
                    ),
                });
                vec![AsyncCommand::TrackOrder(placed.order_number)]
            }
            AsyncEvent::OrderTracked(view) => {
                let view = *view;
                self.busy = false;
                self.active_refusal = None;
                if !self.customer_orders.contains(&view.order_number) {
                    self.customer_orders.insert(0, view.order_number.clone());
                }
                if let Some(pos) = self
                    .customer_orders
                    .iter()
                    .position(|o| o == &view.order_number)
                {
                    self.customer_orders_list.selected = Some(pos);
                }
                self.toast = Some(Toast {
                    level: ToastLevel::Info,
                    text: format!("Loaded {} [{}].", view.order_number, view.stage),
                });
                self.active_order_view = Some(view);
                Vec::new()
            }
            AsyncEvent::PaymentAttempted { status, resp } => {
                self.busy = false;
                self.active_refusal = None;
                let level = if resp.attempt_status == "authorized" {
                    ToastLevel::Success
                } else {
                    ToastLevel::Warning
                };
                self.toast = Some(Toast {
                    level,
                    text: format!(
                        "Payment {}: {} (HTTP {status}).",
                        resp.order_number, resp.attempt_status
                    ),
                });
                vec![AsyncCommand::TrackOrder(resp.order_number)]
            }
            AsyncEvent::OrderCancelled(resp) => {
                self.busy = false;
                self.active_refusal = None;
                self.toast = Some(Toast {
                    level: ToastLevel::Success,
                    text: format!(
                        "Cancelled {} (charged {}).",
                        resp.order_number,
                        format_cents(resp.charged_cents)
                    ),
                });
                vec![AsyncCommand::TrackOrder(resp.order_number)]
            }
            AsyncEvent::RefundGranted(resp) => {
                self.busy = false;
                self.active_refusal = None;
                self.toast = Some(Toast {
                    level: ToastLevel::Success,
                    text: format!(
                        "Refund {} granted ({}).",
                        resp.reference,
                        format_cents(resp.amount_cents)
                    ),
                });
                if let Some(ord) = self.selected_customer_order() {
                    return vec![AsyncCommand::TrackOrder(ord)];
                }
                Vec::new()
            }
            AsyncEvent::CustomerOrdersLoaded(outcome) => {
                self.busy = false;
                match outcome {
                    CollectionQueryOutcome::Available { data } => {
                        self.customer_orders_notice = None;
                        if let Some(arr) = data
                            .get("orders")
                            .and_then(Value::as_array)
                            .or_else(|| data.as_array())
                        {
                            for item in arr {
                                if let Some(ord) = item.get("order_number").and_then(Value::as_str)
                                    && !self.customer_orders.iter().any(|o| o == ord)
                                {
                                    self.customer_orders.push(ord.to_owned());
                                }
                            }
                            self.customer_orders_list.clamp(self.customer_orders.len());
                        }
                    }
                    CollectionQueryOutcome::NotYetSupported { message, .. } => {
                        self.customer_orders_notice = Some(message);
                    }
                }
                Vec::new()
            }
            AsyncEvent::OfferedCatalogueLoaded(outcome) => {
                self.busy = false;
                match outcome {
                    CollectionQueryOutcome::Available { data } => {
                        self.catalogue_notice = None;
                        if let Some(arr) = data
                            .get("products")
                            .and_then(Value::as_array)
                            .or_else(|| data.as_array())
                        {
                            self.catalogue_items = parse_product_rows(arr);
                            self.catalogue_list.clamp(self.catalogue_items.len());
                        }
                    }
                    CollectionQueryOutcome::NotYetSupported { message, .. } => {
                        self.catalogue_notice = Some(message);
                    }
                }
                Vec::new()
            }
            AsyncEvent::MerchandiserProductsLoaded(outcome) => {
                self.busy = false;
                match outcome {
                    CollectionQueryOutcome::Available { data } => {
                        self.merch_notice = None;
                        if let Some(arr) = data
                            .get("products")
                            .and_then(Value::as_array)
                            .or_else(|| data.as_array())
                        {
                            self.merch_products = parse_product_rows(arr);
                            self.merch_list.clamp(self.merch_products.len());
                        }
                    }
                    CollectionQueryOutcome::NotYetSupported { message, .. } => {
                        self.merch_notice = Some(message);
                    }
                }
                Vec::new()
            }
            AsyncEvent::ProductAdded { req, resp } => {
                self.busy = false;
                self.active_refusal = None;
                let row = ProductRow {
                    code: resp.product_code.clone(),
                    name: req.name,
                    selling_method: req.selling_method,
                    price_cents: req.price_cents,
                    offer_status: "on-offer".to_owned(),
                };
                if let Some(existing) = self.merch_products.iter_mut().find(|p| p.code == row.code)
                {
                    *existing = row;
                } else {
                    self.merch_products.insert(0, row);
                }
                self.merch_list.clamp(self.merch_products.len());
                self.toast = Some(Toast {
                    level: ToastLevel::Success,
                    text: format!("Added product {}.", resp.product_code),
                });
                Vec::new()
            }
            AsyncEvent::ProductPriceUpdated { code, price_cents } => {
                self.busy = false;
                self.active_refusal = None;
                if let Some(existing) = self.merch_products.iter_mut().find(|p| p.code == code) {
                    existing.price_cents = price_cents;
                }
                self.toast = Some(Toast {
                    level: ToastLevel::Success,
                    text: format!("Updated price for {code} to {}.", format_cents(price_cents)),
                });
                Vec::new()
            }
            AsyncEvent::ProductStatusUpdated { code, offer_status } => {
                self.busy = false;
                self.active_refusal = None;
                if let Some(existing) = self.merch_products.iter_mut().find(|p| p.code == code) {
                    existing.offer_status = offer_status.clone();
                }
                self.toast = Some(Toast {
                    level: ToastLevel::Success,
                    text: format!("Set {code} offer status to {offer_status}."),
                });
                Vec::new()
            }
            AsyncEvent::PickingListLoaded(list) => {
                self.busy = false;
                self.active_refusal = None;
                let count = list.shipments.len();
                self.picking_shipments = list.shipments;
                self.picking_list.clamp(self.picking_shipments.len());
                self.toast = Some(Toast {
                    level: ToastLevel::Info,
                    text: format!("Picking list synced ({count} eligible shipment(s))."),
                });
                Vec::new()
            }
            AsyncEvent::PickingSubmitted(resp) => {
                self.busy = false;
                self.active_refusal = None;
                self.toast = Some(Toast {
                    level: ToastLevel::Success,
                    text: format!(
                        "Shipment {} recorded as {}.",
                        resp.order_number, resp.shipment_stage
                    ),
                });
                vec![AsyncCommand::RefreshPickingList]
            }
            AsyncEvent::CarrierShipmentsLoaded(outcome) => {
                self.busy = false;
                match outcome {
                    CollectionQueryOutcome::Available { data } => {
                        self.carrier_notice = None;
                        if let Some(arr) = data
                            .get("shipments")
                            .and_then(Value::as_array)
                            .or_else(|| data.as_array())
                        {
                            let mut parsed = Vec::new();
                            for item in arr {
                                let ord = item
                                    .get("order_number")
                                    .and_then(Value::as_str)
                                    .unwrap_or("")
                                    .to_owned();
                                if ord.is_empty() {
                                    continue;
                                }
                                parsed.push(CarrierRow {
                                    order_number: ord,
                                    tracking_number: item
                                        .get("tracking_number")
                                        .and_then(Value::as_str)
                                        .unwrap_or("-")
                                        .to_owned(),
                                    stage: item
                                        .get("stage")
                                        .or_else(|| item.get("shipment_stage"))
                                        .and_then(Value::as_str)
                                        .unwrap_or("picked")
                                        .to_owned(),
                                    updated_at: item
                                        .get("delivered_at")
                                        .or_else(|| item.get("handed_over_at"))
                                        .or_else(|| item.get("delivery_date"))
                                        .and_then(Value::as_str)
                                        .unwrap_or("-")
                                        .to_owned(),
                                });
                            }
                            self.carrier_shipments = parsed;
                            self.carrier_list.clamp(self.carrier_shipments.len());
                        }
                    }
                    CollectionQueryOutcome::NotYetSupported { message, .. } => {
                        self.carrier_notice = Some(message);
                    }
                }
                Vec::new()
            }
            AsyncEvent::ShipmentDispatched(resp) => {
                self.busy = false;
                self.active_refusal = None;
                let row = CarrierRow {
                    order_number: resp.order_number.clone(),
                    tracking_number: resp.tracking_number.clone(),
                    stage: "dispatched".to_owned(),
                    updated_at: resp.handed_over_at.clone(),
                };
                if let Some(existing) = self
                    .carrier_shipments
                    .iter_mut()
                    .find(|r| r.order_number == row.order_number)
                {
                    *existing = row;
                } else {
                    self.carrier_shipments.insert(0, row);
                }
                self.carrier_list.clamp(self.carrier_shipments.len());
                self.toast = Some(Toast {
                    level: ToastLevel::Success,
                    text: format!(
                        "Dispatched {} under {}.",
                        resp.order_number, resp.tracking_number
                    ),
                });
                Vec::new()
            }
            AsyncEvent::DeliveryReported(resp) => {
                self.busy = false;
                self.active_refusal = None;
                if let Some(existing) = self
                    .carrier_shipments
                    .iter_mut()
                    .find(|r| r.order_number == resp.order_number)
                {
                    existing.stage = resp.shipment_stage.clone();
                } else {
                    self.carrier_shipments.insert(
                        0,
                        CarrierRow {
                            order_number: resp.order_number.clone(),
                            tracking_number: "-".to_owned(),
                            stage: resp.shipment_stage.clone(),
                            updated_at: now_utc_wire(),
                        },
                    );
                }
                self.carrier_list.clamp(self.carrier_shipments.len());
                self.toast = Some(Toast {
                    level: ToastLevel::Success,
                    text: format!(
                        "Shipment {} recorded as {}.",
                        resp.order_number, resp.shipment_stage
                    ),
                });
                Vec::new()
            }
            AsyncEvent::ApiFailed(err) => {
                self.busy = false;
                match err {
                    ApiError::Unauthenticated(r) => {
                        self.active_refusal = Some(api_refusal_to_structured(&r));
                        self.toast = Some(Toast {
                            level: ToastLevel::Error,
                            text: "Session expired or unauthenticated (press 'L' to re-login)."
                                .to_owned(),
                        });
                    }
                    ApiError::Unauthorised(r) | ApiError::Refusal(r) => {
                        self.active_refusal = Some(api_refusal_to_structured(&r));
                        self.toast = Some(Toast {
                            level: ToastLevel::Warning,
                            text: format!("HTTP {} {} (Esc to dismiss).", r.status, r.code()),
                        });
                    }
                    ApiError::ServerError { status, body } => {
                        self.toast = Some(Toast {
                            level: ToastLevel::Error,
                            text: format!("Upstream error HTTP {status}: {body}"),
                        });
                    }
                    ApiError::Transport(msg) | ApiError::Decode(msg) => {
                        self.toast = Some(Toast {
                            level: ToastLevel::Error,
                            text: msg,
                        });
                    }
                }
                Vec::new()
            }
        }
    }
}

fn parse_product_rows(arr: &[Value]) -> Vec<ProductRow> {
    let mut parsed = Vec::new();
    for item in arr {
        let code = item
            .get("product_code")
            .or_else(|| item.get("code"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned();
        if code.is_empty() {
            continue;
        }
        parsed.push(ProductRow {
            code,
            name: item
                .get("product_name")
                .or_else(|| item.get("name"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned(),
            selling_method: item
                .get("selling_method")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned(),
            price_cents: item.get("price_cents").and_then(Value::as_i64).unwrap_or(0),
            offer_status: item
                .get("offer_status")
                .and_then(Value::as_str)
                .unwrap_or("on-offer")
                .to_owned(),
        });
    }
    parsed
}

pub fn api_refusal_to_structured(refusal: &ApiRefusal) -> StructuredRefusal {
    StructuredRefusal {
        status: refusal.status,
        code: refusal.code().to_owned(),
        summary: refusal.human_summary(),
        details: refusal
            .detail_pairs()
            .into_iter()
            .map(|(k, v)| RefusalDetail::new(k, v))
            .collect(),
    }
}
