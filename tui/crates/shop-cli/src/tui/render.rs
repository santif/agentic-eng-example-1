//! Pure `ratatui` rendering for Login, Workspace Picker, all four actor workspaces, refusals, and modals.
//! @implements ADR-0016, ADR-0017, UC-001, UC-002, UC-003, UC-005, UC-006, UC-007, UC-008, UC-009, UC-010, UC-011, UC-012, UC-013, UC-014, UC-015, UC-016, UC-017

use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, List, ListItem, Paragraph, Wrap};
use shop_api_client::{format_cents, format_wire_utc_in_shop_time};
use tuikit::{
    NavItem, ShellHeader, ShellProps, Theme, render_confirm_dialog, render_data_table,
    render_form_modal, render_help_overlay, render_refusal_panel, render_shell,
};

use crate::tui::state::{ActorRole, AppState, ModalKind, Screen};

/// Renders the entire application frame deterministically from `AppState`.
pub fn render_app(frame: &mut Frame, state: &AppState) {
    let theme = Theme::new(state.active_theme(), state.color_mode);
    let area = frame.area();

    let workspace_badge = match state.screen {
        Screen::Workspace(role) => Some(role.badge().to_owned()),
        Screen::WorkspacePicker { .. } => Some("SELECT WORKSPACE".to_owned()),
        Screen::Login { .. } => Some("SIGN IN".to_owned()),
        Screen::AccessDenied => Some("ACCESS DENIED".to_owned()),
    };
    let identity_label = state.session.as_ref().map(|s| {
        let who = s.email.as_deref().unwrap_or(&s.subject);
        if state.busy {
            format!("{who}  [working...]")
        } else {
            who.to_owned()
        }
    });
    let header = ShellHeader {
        app_title: "The Shop".to_owned(),
        profile_badge: Some(state.profile_name.clone()),
        identity_label,
        workspace_badge,
        clock_label: Some(state.clock_label.clone()),
    };

    let (nav_items, active_nav) = match state.screen {
        Screen::Workspace(ActorRole::Customer) => (
            vec![
                NavItem {
                    label: "Orders & Tracking".to_owned(),
                    shortcut: Some("1".to_owned()),
                },
                NavItem {
                    label: "Catalogue".to_owned(),
                    shortcut: Some("2".to_owned()),
                },
            ],
            state.customer_tab,
        ),
        Screen::Workspace(ActorRole::Merchandiser) => (
            vec![NavItem {
                label: "Catalogue".to_owned(),
                shortcut: Some("1".to_owned()),
            }],
            0,
        ),
        Screen::Workspace(ActorRole::Picker) => (
            vec![NavItem {
                label: "Picking List".to_owned(),
                shortcut: Some("1".to_owned()),
            }],
            0,
        ),
        Screen::Workspace(ActorRole::Carrier) => (
            vec![NavItem {
                label: "Shipments".to_owned(),
                shortcut: Some("1".to_owned()),
            }],
            0,
        ),
        _ => (Vec::new(), 0),
    };

    let hints = state.current_hints();
    let body = render_shell(
        frame,
        area,
        &theme,
        &ShellProps {
            header: &header,
            nav_items: &nav_items,
            active_nav,
            nav_focused: false,
            toast: state.toast.as_ref(),
            hints: &hints,
        },
    );

    // Split body if a structured refusal banner is active
    let main_body = if let Some(refusal) = &state.active_refusal {
        let ref_height = (refusal.details.len() as u16 + 4).clamp(4, 10);
        let split = Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Min(8), Constraint::Length(ref_height)])
            .split(body);
        render_refusal_panel(frame, split[1], &theme, refusal);
        split[0]
    } else {
        body
    };

    match &state.screen {
        Screen::Login {
            status,
            device_prompt,
        } => render_login(
            frame,
            main_body,
            &theme,
            state,
            status.as_deref(),
            device_prompt.as_ref(),
        ),
        Screen::AccessDenied => render_access_denied(frame, main_body, &theme, state),
        Screen::WorkspacePicker { selected } => {
            render_workspace_picker(frame, main_body, &theme, state, *selected)
        }
        Screen::Workspace(ActorRole::Customer) => render_customer(frame, main_body, &theme, state),
        Screen::Workspace(ActorRole::Merchandiser) => {
            render_merchandiser(frame, main_body, &theme, state)
        }
        Screen::Workspace(ActorRole::Picker) => render_picker(frame, main_body, &theme, state),
        Screen::Workspace(ActorRole::Carrier) => render_carrier(frame, main_body, &theme, state),
    }

    if let Some(modal) = &state.modal {
        render_modal(frame, area, &theme, modal, &hints);
    }
}

fn render_login(
    frame: &mut Frame,
    area: Rect,
    theme: &Theme,
    state: &AppState,
    status: Option<&str>,
    device_prompt: Option<&crate::tui::state::DevicePromptView>,
) {
    let mut lines = vec![
        Line::from(Span::styled(
            "Sign in with Keycloak OIDC",
            theme.header_style(),
        )),
        Line::raw(""),
        Line::from(vec![
            Span::styled("Profile:   ", theme.muted_style()),
            Span::raw(state.profile_name.clone()),
        ]),
        Line::from(vec![
            Span::styled("Issuer:    ", theme.muted_style()),
            Span::raw(state.profile.issuer_url.clone()),
        ]),
        Line::from(vec![
            Span::styled("Client ID: ", theme.muted_style()),
            Span::raw(state.profile.client_id.clone()),
        ]),
        Line::raw(""),
        Line::from(vec![
            Span::styled("[Enter / b] ", theme.accent_style()),
            Span::raw("Open browser (OIDC PKCE loopback RFC 8252)"),
        ]),
        Line::from(vec![
            Span::styled("[d]         ", theme.accent_style()),
            Span::raw("Device code flow (SSH / headless RFC 8628 + PKCE S256)"),
        ]),
        Line::from(vec![
            Span::styled("[p]         ", theme.accent_style()),
            Span::raw("Local dev username & password login"),
        ]),
    ];

    if let Some(prompt) = device_prompt {
        lines.push(Line::raw(""));
        lines.push(Line::from(Span::styled(
            "Device Authorization Active:",
            theme.success_style(),
        )));
        lines.push(Line::from(vec![
            Span::styled("  URL:  ", theme.muted_style()),
            Span::raw(
                prompt
                    .verification_uri_complete
                    .as_deref()
                    .unwrap_or(&prompt.verification_uri),
            ),
        ]));
        lines.push(Line::from(vec![
            Span::styled("  Code: ", theme.muted_style()),
            Span::styled(prompt.user_code.clone(), theme.warning_style()),
        ]));
    }

    if let Some(msg) = status {
        lines.push(Line::raw(""));
        lines.push(Line::from(Span::styled(msg, theme.warning_style())));
    }

    let widget = Paragraph::new(lines).wrap(Wrap { trim: false }).block(
        Block::default()
            .title(" Authentication ")
            .borders(Borders::ALL)
            .border_style(theme.border_style(true)),
    );
    frame.render_widget(widget, area);
}

fn render_access_denied(frame: &mut Frame, area: Rect, theme: &Theme, state: &AppState) {
    let (sub, raw_roles) = match &state.session {
        Some(s) => (s.subject.as_str(), s.roles.join(", ")),
        None => ("unknown", String::new()),
    };
    let lines = vec![
        Line::from(Span::styled(
            "No recognized domain actor roles found in your OIDC token.",
            theme.danger_style(),
        )),
        Line::raw(""),
        Line::from(format!("Subject: {sub}")),
        Line::from(format!(
            "Token roles: {}",
            if raw_roles.is_empty() {
                "(none)"
            } else {
                &raw_roles
            }
        )),
        Line::from("Expected at least one of: customer, merchandiser, picker, carrier."),
        Line::raw(""),
        Line::from("Press [L] to sign out and try another account, or [q] to quit."),
    ];
    let widget = Paragraph::new(lines).wrap(Wrap { trim: false }).block(
        Block::default()
            .title(" Access Denied ")
            .borders(Borders::ALL)
            .border_style(theme.danger_style()),
    );
    frame.render_widget(widget, area);
}

fn render_workspace_picker(
    frame: &mut Frame,
    area: Rect,
    theme: &Theme,
    state: &AppState,
    selected: usize,
) {
    let items: Vec<ListItem> = state
        .authorized_roles
        .iter()
        .enumerate()
        .map(|(idx, role)| {
            let is_selected = idx == selected;
            let header_line = Line::from(vec![
                Span::styled(
                    format!("[{}] {} ", idx + 1, role.display_name()),
                    if is_selected {
                        theme.selected_style()
                    } else {
                        theme.header_style()
                    },
                ),
                Span::styled(
                    format!(" [theme: {}]", role.theme_id().as_str()),
                    if is_selected {
                        theme.selected_style()
                    } else {
                        theme.muted_style()
                    },
                ),
            ]);
            let desc_line = Line::from(Span::styled(
                format!("    {}", role.description()),
                if is_selected {
                    theme.selected_style()
                } else {
                    theme.muted_style()
                },
            ));
            let style = if is_selected {
                theme.selected_style()
            } else {
                ratatui::style::Style::default()
            };
            ListItem::new(vec![header_line, desc_line]).style(style)
        })
        .collect();

    let list = List::new(items).block(
        Block::default()
            .title(" Select Operational Workspace (Multi-Role Account) ")
            .borders(Borders::ALL)
            .border_style(theme.border_style(true)),
    );
    frame.render_widget(list, area);
}

fn render_customer(frame: &mut Frame, area: Rect, theme: &Theme, state: &AppState) {
    if state.customer_tab == 1 {
        let rows: Vec<Vec<String>> = state
            .catalogue_items
            .iter()
            .map(|p| {
                vec![
                    p.code.clone(),
                    p.name.clone(),
                    p.selling_method.clone(),
                    format_cents(p.price_cents),
                    p.offer_status.clone(),
                ]
            })
            .collect();
        let empty = state.catalogue_notice.as_deref().unwrap_or(
            "No products loaded. Press 'n' to place an order by product code or 'r' to refresh.",
        );
        render_data_table(
            frame,
            area,
            theme,
            "Catalogue (Customer View)",
            &["Code", "Product", "Method", "Price", "Status"],
            &rows,
            &[
                Constraint::Length(14),
                Constraint::Min(20),
                Constraint::Length(10),
                Constraint::Length(10),
                Constraint::Length(12),
            ],
            state.catalogue_list.selected,
            true,
            empty,
        );
        return;
    }

    let split = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Length(28), Constraint::Min(40)])
        .split(area);

    let order_rows: Vec<Vec<String>> = state
        .customer_orders
        .iter()
        .map(|ord| vec![ord.clone()])
        .collect();
    let empty_orders = state
        .customer_orders_notice
        .as_deref()
        .unwrap_or("No orders yet. Press 'n' to place an order or 't' to track by order number.");
    render_data_table(
        frame,
        split[0],
        theme,
        "My Orders",
        &["Order Number"],
        &order_rows,
        &[Constraint::Min(20)],
        state.customer_orders_list.selected,
        true,
        empty_orders,
    );

    let detail_lines = if let Some(view) = &state.active_order_view {
        let mut lines = vec![
            Line::from(vec![
                Span::styled(
                    format!("Order {}  ", view.order_number),
                    theme.header_style(),
                ),
                Span::styled(format!("[{}]", view.stage), theme.accent_style()),
                if view.can_be_cancelled {
                    Span::styled("  (cancellable)", theme.success_style())
                } else {
                    Span::styled("  (locked)", theme.muted_style())
                },
            ]),
            Line::from(format!(
                "Delivery: {}  |  Cut-off: {}",
                view.delivery_date,
                format_wire_utc_in_shop_time(&view.order_cut_off)
            )),
            Line::from(format!(
                "Address: {}, {}, {}, {}",
                view.delivery_address.recipient_name,
                view.delivery_address.street_and_number,
                view.delivery_address.city,
                view.delivery_address.postcode
            )),
        ];
        if let Some(note) = &view.delivery_note {
            lines.push(Line::from(vec![
                Span::styled("Delivery note: ", theme.accent_style()),
                Span::raw(note.clone()),
            ]));
        }
        lines.push(Line::raw(""));
        lines.push(Line::from(Span::styled("Lines:", theme.accent_style())));
        for line in &view.lines {
            let picked = line
                .picked_quantity
                .as_ref()
                .map(|q| format!(" -> picked {}", q.format_human()))
                .unwrap_or_default();
            let final_amt = line
                .final_amount_cents
                .map(|c| format!(" (final {})", format_cents(c)))
                .unwrap_or_default();
            lines.push(Line::from(format!(
                "  • {} ({}): req {}{}  est {}{}",
                line.product_code,
                line.product_name,
                line.requested_quantity.format_human(),
                picked,
                format_cents(line.estimated_amount_cents),
                final_amt
            )));
        }
        lines.push(Line::raw(""));
        lines.push(Line::from(format!(
            "Totals: est={}  max={}  fee={}  final={}",
            format_cents(view.totals.estimated_total_cents),
            format_cents(view.totals.maximum_total_cents),
            format_cents(view.totals.delivery_fee_cents),
            view.totals
                .final_total_cents
                .map(format_cents)
                .unwrap_or_else(|| "-".to_owned())
        )));
        lines.push(Line::from(format!(
            "Payment: {}  authorized={}  captured={}  refunded={}",
            view.payment.status,
            view.payment
                .authorized_cents
                .map(format_cents)
                .unwrap_or_else(|| "-".to_owned()),
            view.payment
                .captured_cents
                .map(format_cents)
                .unwrap_or_else(|| "-".to_owned()),
            format_cents(view.payment.refunded_cents),
        )));
        if let Some(ship) = &view.shipment {
            lines.push(Line::from(format!(
                "Shipment: carrier={}  tracking={}  outcome={}",
                ship.carrier_id,
                ship.tracking_number,
                ship.outcome.as_deref().unwrap_or("in-transit")
            )));
        }
        if !view.refunds.is_empty() {
            lines.push(Line::raw(""));
            lines.push(Line::from(Span::styled("Refunds:", theme.accent_style())));
            for rf in &view.refunds {
                lines.push(Line::from(format!(
                    "  • {}  {}  {} [{}]",
                    rf.reference,
                    format_cents(rf.amount_cents),
                    rf.cause,
                    rf.stage
                )));
            }
        }
        if !view.history.is_empty() {
            lines.push(Line::raw(""));
            lines.push(Line::from(Span::styled(
                "Event History (oldest first):",
                theme.accent_style(),
            )));
            for h in &view.history {
                lines.push(Line::from(format!(
                    "  • {}  {}",
                    format_wire_utc_in_shop_time(&h.occurred_at),
                    h.event
                )));
            }
        }
        lines
    } else {
        vec![
            Line::from("No order currently loaded."),
            Line::raw(""),
            Line::from(
                "Press [n] to place a new order (UC-001), or [t] to track an existing order (UC-010).",
            ),
        ]
    };

    let detail = Paragraph::new(detail_lines)
        .wrap(Wrap { trim: false })
        .block(
            Block::default()
                .title(" Order Tracking View (UC-010) ")
                .borders(Borders::ALL)
                .border_style(theme.border_style(false)),
        );
    frame.render_widget(detail, split[1]);
}

fn render_merchandiser(frame: &mut Frame, area: Rect, theme: &Theme, state: &AppState) {
    let rows: Vec<Vec<String>> = state
        .merch_products
        .iter()
        .map(|p| {
            vec![
                p.code.clone(),
                p.name.clone(),
                p.selling_method.clone(),
                format_cents(p.price_cents),
                p.offer_status.clone(),
            ]
        })
        .collect();
    let empty = state.merch_notice.as_deref().unwrap_or(
        "No products tracked in session yet. Press 'a' to add a product (UC-011), 'p' to set price (UC-012), or 's' to change offer status (UC-013).",
    );
    render_data_table(
        frame,
        area,
        theme,
        "Catalogue Management (UC-011 / UC-012 / UC-013)",
        &[
            "Code",
            "Product Name",
            "Selling Method",
            "Price",
            "Offer Status",
        ],
        &rows,
        &[
            Constraint::Length(14),
            Constraint::Min(24),
            Constraint::Length(15),
            Constraint::Length(10),
            Constraint::Length(14),
        ],
        state.merch_list.selected,
        true,
        empty,
    );
}

fn render_picker(frame: &mut Frame, area: Rect, theme: &Theme, state: &AppState) {
    let split = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Percentage(45), Constraint::Percentage(55)])
        .split(area);

    let rows: Vec<Vec<String>> = state
        .picking_shipments
        .iter()
        .map(|s| {
            vec![
                s.order_number.clone(),
                s.delivery_date.clone(),
                s.lines.len().to_string(),
                s.delivery_note.clone().unwrap_or_else(|| "-".to_owned()),
            ]
        })
        .collect();
    render_data_table(
        frame,
        split[0],
        theme,
        "Eligible Picking List (UC-005)",
        &["Order Number", "Delivery Date", "Lines", "Delivery Note"],
        &rows,
        &[
            Constraint::Length(20),
            Constraint::Length(14),
            Constraint::Length(8),
            Constraint::Min(20),
        ],
        state.picking_list.selected,
        true,
        "No shipments awaiting picking past cut-off. Press 'r' to refresh.",
    );

    let detail_lines = if let Some(idx) = state.picking_list.selected
        && let Some(ship) = state.picking_shipments.get(idx)
    {
        let mut lines = vec![
            Line::from(vec![
                Span::styled(
                    format!("Shipment {}  ", ship.order_number),
                    theme.header_style(),
                ),
                Span::raw(format!("Delivery: {}", ship.delivery_date)),
            ]),
            Line::raw(""),
        ];
        if let Some(note) = &ship.delivery_note {
            lines.push(Line::from(vec![
                Span::styled("NOTE: ", theme.warning_style()),
                Span::raw(note.clone()),
            ]));
            lines.push(Line::raw(""));
        }
        for l in &ship.lines {
            let max_str = l
                .upper_weight_limit_grams
                .map(|m| format!("  (upper limit: {m} g)"))
                .unwrap_or_default();
            lines.push(Line::from(format!(
                "  • {} — {}: requested {}{}",
                l.product_code,
                l.product_name,
                l.requested_quantity.format_human(),
                max_str
            )));
        }
        lines.push(Line::raw(""));
        lines.push(Line::from(Span::styled(
            "Press [Enter] to record picked quantities (UC-006).",
            theme.accent_style(),
        )));
        lines
    } else {
        vec![Line::from("Select a shipment above to inspect lines.")]
    };

    let detail = Paragraph::new(detail_lines)
        .wrap(Wrap { trim: false })
        .block(
            Block::default()
                .title(" Shipment Lines ")
                .borders(Borders::ALL)
                .border_style(theme.border_style(false)),
        );
    frame.render_widget(detail, split[1]);
}

fn render_carrier(frame: &mut Frame, area: Rect, theme: &Theme, state: &AppState) {
    let rows: Vec<Vec<String>> = state
        .carrier_shipments
        .iter()
        .map(|r| {
            vec![
                r.order_number.clone(),
                r.tracking_number.clone(),
                r.stage.clone(),
                format_wire_utc_in_shop_time(&r.updated_at),
            ]
        })
        .collect();
    let empty = state.carrier_notice.as_deref().unwrap_or(
        "No shipments tracked yet. Press 'd' to dispatch a picked shipment (UC-007) or 'o' to report delivery outcome (UC-008).",
    );
    render_data_table(
        frame,
        area,
        theme,
        "Carrier Dispatch & Delivery (UC-007 / UC-008)",
        &[
            "Order Number",
            "Tracking Number",
            "Stage",
            "Last Handover (Shop Time)",
        ],
        &rows,
        &[
            Constraint::Length(20),
            Constraint::Length(22),
            Constraint::Length(16),
            Constraint::Min(20),
        ],
        state.carrier_list.selected,
        true,
        empty,
    );
}

fn render_modal(
    frame: &mut Frame,
    area: Rect,
    theme: &Theme,
    modal: &ModalKind,
    hints: &[tuikit::KeyHint],
) {
    match modal {
        ModalKind::LoginPassword(form) => render_form_modal(
            frame,
            area,
            theme,
            "Dev Password Login",
            form,
            "Tab: next field  •  Enter: sign in  •  Esc: cancel",
        ),
        ModalKind::CustomerPlaceOrder(form) => render_form_modal(
            frame,
            area,
            theme,
            "Place Order (UC-001)",
            form,
            "Tab: next field  •  Enter: submit order  •  Esc: cancel",
        ),
        ModalKind::CustomerTrackOrder(form) => render_form_modal(
            frame,
            area,
            theme,
            "Track Order (UC-010)",
            form,
            "Enter: fetch order view  •  Esc: cancel",
        ),
        ModalKind::CustomerPayOrder { order_number, form } => render_form_modal(
            frame,
            area,
            theme,
            &format!("Pay Order {order_number} (UC-002)"),
            form,
            "Enter: authorize (auto-retries 404/202)  •  Esc: cancel",
        ),
        ModalKind::CustomerCancelConfirm { order_number } => render_confirm_dialog(
            frame,
            area,
            theme,
            "Cancel Order (UC-003)",
            &format!("Cancel order {order_number} before cut-off at 0.00 customer charge?"),
        ),
        ModalKind::CustomerRefundLine { order_number, form } => render_form_modal(
            frame,
            area,
            theme,
            &format!("Request Line Refund — {order_number} (UC-009)"),
            form,
            "Tab: next field  •  Enter: request refund  •  Esc: cancel",
        ),
        ModalKind::MerchandiserAddProduct(form) => render_form_modal(
            frame,
            area,
            theme,
            "Add Product (UC-011)",
            form,
            "Tab: next field  •  Enter: add product  •  Esc: cancel",
        ),
        ModalKind::MerchandiserSetPrice(form) => render_form_modal(
            frame,
            area,
            theme,
            "Set Product Price (UC-012)",
            form,
            "Tab: next field  •  Enter: update price  •  Esc: cancel",
        ),
        ModalKind::MerchandiserSetStatus(form) => render_form_modal(
            frame,
            area,
            theme,
            "Change Offer Status (UC-013)",
            form,
            "Tab: next field  •  Enter: update status  •  Esc: cancel",
        ),
        ModalKind::PickerSubmit {
            order_number, form, ..
        } => render_form_modal(
            frame,
            area,
            theme,
            &format!("Submit Picking Result — {order_number} (UC-006)"),
            form,
            "Tab: next line  •  Enter: submit picked quantities (0 = unavailable)  •  Esc: cancel",
        ),
        ModalKind::CarrierDispatch(form) => render_form_modal(
            frame,
            area,
            theme,
            "Dispatch Shipment (UC-007)",
            form,
            "Tab: next field  •  Enter: confirm dispatch  •  Esc: cancel",
        ),
        ModalKind::CarrierDeliver(form) => render_form_modal(
            frame,
            area,
            theme,
            "Report Delivery Outcome (UC-008)",
            form,
            "Tab: next field  •  Enter: record outcome  •  Esc: cancel",
        ),
        ModalKind::Help => render_help_overlay(frame, area, theme, "Keyboard Shortcuts", hints),
    }
}
