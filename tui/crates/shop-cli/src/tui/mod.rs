//! Interactive terminal runtime (crossterm raw mode + alternate screen + Tokio async worker loop).
//! @implements ADR-0016, ADR-0017, UC-014, UC-015, UC-016, UC-017

pub mod render;
pub mod state;

use std::io;
use std::sync::Arc;
use std::time::{Duration, Instant};

use crossterm::event::{self, Event, KeyEventKind};
use crossterm::execute;
use crossterm::terminal::{
    EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode,
};
use oidckit::TokenStore;
use ratatui::Terminal;
use ratatui::backend::CrosstermBackend;
use shop_api_client::{PaymentAttemptRequest, ShopApiClient};
use tokio::sync::mpsc;
use tuikit::{Theme, ThemeId};

use crate::auth::{
    build_session_info, login_device_flow, login_password_grant, login_pkce_loopback,
    resolve_access_token,
};
use crate::config::ProfileConfig;
use crate::tui::render::render_app;
use crate::tui::state::{AppState, AsyncCommand, AsyncEvent, DevicePromptView};

struct TerminalGuard;

impl TerminalGuard {
    fn enter() -> io::Result<Self> {
        enable_raw_mode()?;
        let mut stdout = io::stdout();
        execute!(stdout, EnterAlternateScreen)?;
        Ok(Self)
    }
}

impl Drop for TerminalGuard {
    fn drop(&mut self) {
        let _ = disable_raw_mode();
        let mut stdout = io::stdout();
        let _ = execute!(stdout, LeaveAlternateScreen);
    }
}

/// Runs the interactive multi-role TUI event loop on the current TTY.
pub async fn run_terminal_app(
    profile_name: &str,
    profile: &ProfileConfig,
    store: Arc<dyn TokenStore>,
    explicit_token: Option<&str>,
    requested_role: Option<&str>,
) -> io::Result<()> {
    let color_mode = Theme::for_env(ThemeId::Atelier).mode;
    let mut state = AppState::new(
        profile_name.to_owned(),
        profile.clone(),
        requested_role,
        color_mode,
    );

    let (ev_tx, mut ev_rx) = mpsc::unbounded_channel::<AsyncEvent>();

    // Check existing session before entering raw mode so silent refresh completes cleanly
    let mut startup_cmds = Vec::new();
    if let Ok(tok) =
        resolve_access_token(explicit_token, profile_name, profile, store.as_ref()).await
        && let Ok(info) = build_session_info(profile_name, profile, &tok)
    {
        startup_cmds = state.enter_authenticated_session(tok, info);
    }

    let _guard = TerminalGuard::enter()?;
    let backend = CrosstermBackend::new(io::stdout());
    let mut terminal = Terminal::new(backend)?;
    terminal.clear()?;

    let bg_store = store;

    for cmd in startup_cmds {
        spawn_command(
            cmd,
            state.profile_name.clone(),
            state.profile.clone(),
            state.bearer_token.clone(),
            bg_store.clone(),
            ev_tx.clone(),
        );
    }

    let mut last_clock_tick = Instant::now();

    loop {
        if last_clock_tick.elapsed() >= Duration::from_secs(1) {
            state.refresh_clock();
            last_clock_tick = Instant::now();
        }

        // Drain all ready background events
        while let Ok(ev) = ev_rx.try_recv() {
            let follow_ups = state.apply_event(ev);
            for cmd in follow_ups {
                spawn_command(
                    cmd,
                    state.profile_name.clone(),
                    state.profile.clone(),
                    state.bearer_token.clone(),
                    bg_store.clone(),
                    ev_tx.clone(),
                );
            }
        }

        terminal.draw(|f| render_app(f, &state))?;

        if state.should_quit {
            break;
        }

        if event::poll(Duration::from_millis(50))?
            && let Event::Key(key) = event::read()?
            && key.kind == KeyEventKind::Press
        {
            let cmds = state.handle_key(key);
            for cmd in cmds {
                spawn_command(
                    cmd,
                    state.profile_name.clone(),
                    state.profile.clone(),
                    state.bearer_token.clone(),
                    bg_store.clone(),
                    ev_tx.clone(),
                );
            }
        }
    }

    Ok(())
}

fn spawn_command(
    cmd: AsyncCommand,
    profile_name: String,
    profile: ProfileConfig,
    bearer_token: Option<String>,
    store: Arc<dyn TokenStore>,
    tx: mpsc::UnboundedSender<AsyncEvent>,
) {
    tokio::spawn(async move {
        match cmd {
            AsyncCommand::StartBrowserLogin => {
                let tx_url = tx.clone();
                match login_pkce_loopback(&profile_name, &profile, store.as_ref(), |url, opened| {
                    let msg = if opened {
                        "Browser opened — complete sign-in in Keycloak...".to_owned()
                    } else {
                        format!("Open in browser: {url}")
                    };
                    let _ = tx_url.send(AsyncEvent::LoginStatus(msg));
                })
                .await
                {
                    Ok(tokens) => {
                        match build_session_info(&profile_name, &profile, &tokens.access_token) {
                            Ok(session) => {
                                let _ = tx.send(AsyncEvent::LoginSucceeded {
                                    token: tokens.access_token,
                                    session,
                                });
                            }
                            Err(e) => {
                                let _ = tx.send(AsyncEvent::LoginFailed(e.to_string()));
                            }
                        }
                    }
                    Err(e) => {
                        let _ = tx.send(AsyncEvent::LoginFailed(e.to_string()));
                    }
                }
            }
            AsyncCommand::StartDeviceLogin => {
                let tx_prompt = tx.clone();
                match login_device_flow(&profile_name, &profile, store.as_ref(), |prompt| {
                    let _ = tx_prompt.send(AsyncEvent::DevicePrompt(DevicePromptView {
                        verification_uri: prompt.verification_uri.clone(),
                        verification_uri_complete: prompt.verification_uri_complete.clone(),
                        user_code: prompt.user_code.clone(),
                    }));
                })
                .await
                {
                    Ok(tokens) => {
                        match build_session_info(&profile_name, &profile, &tokens.access_token) {
                            Ok(session) => {
                                let _ = tx.send(AsyncEvent::LoginSucceeded {
                                    token: tokens.access_token,
                                    session,
                                });
                            }
                            Err(e) => {
                                let _ = tx.send(AsyncEvent::LoginFailed(e.to_string()));
                            }
                        }
                    }
                    Err(e) => {
                        let _ = tx.send(AsyncEvent::LoginFailed(e.to_string()));
                    }
                }
            }
            AsyncCommand::SubmitPasswordLogin { username, password } => match login_password_grant(
                &profile_name,
                &profile,
                store.as_ref(),
                &username,
                &password,
            )
            .await
            {
                Ok(tokens) => {
                    match build_session_info(&profile_name, &profile, &tokens.access_token) {
                        Ok(session) => {
                            let _ = tx.send(AsyncEvent::LoginSucceeded {
                                token: tokens.access_token,
                                session,
                            });
                        }
                        Err(e) => {
                            let _ = tx.send(AsyncEvent::LoginFailed(e.to_string()));
                        }
                    }
                }
                Err(e) => {
                    let _ = tx.send(AsyncEvent::LoginFailed(e.to_string()));
                }
            },
            AsyncCommand::Logout => {
                let _ = store.delete(&profile_name);
                let _ = tx.send(AsyncEvent::LoggedOut);
            }
            other => {
                let client = match ShopApiClient::new(profile.endpoints.clone(), bearer_token) {
                    Ok(c) => c,
                    Err(err) => {
                        let _ = tx.send(AsyncEvent::ApiFailed(err));
                        return;
                    }
                };
                match other {
                    AsyncCommand::PlaceOrder(req) => match client.place_order(&req, None).await {
                        Ok(out) => {
                            let _ = tx.send(AsyncEvent::OrderPlaced(out.data));
                        }
                        Err(e) => {
                            let _ = tx.send(AsyncEvent::ApiFailed(e));
                        }
                    },
                    AsyncCommand::TrackOrder(ord) => match client.track_order(&ord).await {
                        Ok(out) => {
                            let _ = tx.send(AsyncEvent::OrderTracked(Box::new(out.data)));
                        }
                        Err(e) => {
                            let _ = tx.send(AsyncEvent::ApiFailed(e));
                        }
                    },
                    AsyncCommand::PayOrder {
                        order_number,
                        payment_method,
                    } => {
                        match client
                            .pay_for_order(
                                &order_number,
                                &PaymentAttemptRequest { payment_method },
                                None,
                                true,
                                Duration::from_millis(300),
                                20,
                            )
                            .await
                        {
                            Ok(out) => {
                                let _ = tx.send(AsyncEvent::PaymentAttempted {
                                    status: out.status,
                                    resp: out.data,
                                });
                            }
                            Err(e) => {
                                let _ = tx.send(AsyncEvent::ApiFailed(e));
                            }
                        }
                    }
                    AsyncCommand::CancelOrder(ord) => match client.cancel_order(&ord, None).await {
                        Ok(out) => {
                            let _ = tx.send(AsyncEvent::OrderCancelled(out.data));
                        }
                        Err(e) => {
                            let _ = tx.send(AsyncEvent::ApiFailed(e));
                        }
                    },
                    AsyncCommand::RefundLine { order_number, req } => {
                        match client.request_line_refund(&order_number, &req, None).await {
                            Ok(out) => {
                                let _ = tx.send(AsyncEvent::RefundGranted(out.data));
                            }
                            Err(e) => {
                                let _ = tx.send(AsyncEvent::ApiFailed(e));
                            }
                        }
                    }
                    AsyncCommand::RefreshCustomerOrders => {
                        match client
                            .list_orders(&shop_api_client::CustomerOrdersQuery::default())
                            .await
                        {
                            Ok(out) => {
                                let _ = tx.send(AsyncEvent::CustomerOrdersLoaded(out));
                            }
                            Err(e) => {
                                let _ = tx.send(AsyncEvent::ApiFailed(e));
                            }
                        }
                    }
                    AsyncCommand::RefreshOfferedCatalogue => {
                        match client
                            .list_offered_catalogue(
                                &shop_api_client::OfferedCatalogueQuery::default(),
                            )
                            .await
                        {
                            Ok(out) => {
                                let _ = tx.send(AsyncEvent::OfferedCatalogueLoaded(out));
                            }
                            Err(e) => {
                                let _ = tx.send(AsyncEvent::ApiFailed(e));
                            }
                        }
                    }
                    AsyncCommand::RefreshMerchandiserProducts => {
                        match client
                            .list_products(&shop_api_client::CatalogueProductsQuery::default())
                            .await
                        {
                            Ok(out) => {
                                let _ = tx.send(AsyncEvent::MerchandiserProductsLoaded(out));
                            }
                            Err(e) => {
                                let _ = tx.send(AsyncEvent::ApiFailed(e));
                            }
                        }
                    }
                    AsyncCommand::AddProduct(req) => match client.add_product(&req, None).await {
                        Ok(out) => {
                            let _ = tx.send(AsyncEvent::ProductAdded {
                                req,
                                resp: out.data,
                            });
                        }
                        Err(e) => {
                            let _ = tx.send(AsyncEvent::ApiFailed(e));
                        }
                    },
                    AsyncCommand::SetProductPrice { code, req } => {
                        match client.set_product_price(&code, &req, None).await {
                            Ok(_) => {
                                let _ = tx.send(AsyncEvent::ProductPriceUpdated {
                                    code,
                                    price_cents: req.price_cents,
                                });
                            }
                            Err(e) => {
                                let _ = tx.send(AsyncEvent::ApiFailed(e));
                            }
                        }
                    }
                    AsyncCommand::SetOfferStatus { code, req } => {
                        match client.change_offer_status(&code, &req, None).await {
                            Ok(_) => {
                                let _ = tx.send(AsyncEvent::ProductStatusUpdated {
                                    code,
                                    offer_status: req.offer_status,
                                });
                            }
                            Err(e) => {
                                let _ = tx.send(AsyncEvent::ApiFailed(e));
                            }
                        }
                    }
                    AsyncCommand::RefreshPickingList => match client.view_picking_list().await {
                        Ok(out) => {
                            let _ = tx.send(AsyncEvent::PickingListLoaded(out.data));
                        }
                        Err(e) => {
                            let _ = tx.send(AsyncEvent::ApiFailed(e));
                        }
                    },
                    AsyncCommand::SubmitPicking { order_number, req } => {
                        match client.pick_shipment(&order_number, &req, None).await {
                            Ok(out) => {
                                let _ = tx.send(AsyncEvent::PickingSubmitted(out.data));
                            }
                            Err(e) => {
                                let _ = tx.send(AsyncEvent::ApiFailed(e));
                            }
                        }
                    }
                    AsyncCommand::RefreshCarrierShipments => {
                        match client
                            .list_shipments(&shop_api_client::CarrierShipmentsQuery::default())
                            .await
                        {
                            Ok(out) => {
                                let _ = tx.send(AsyncEvent::CarrierShipmentsLoaded(out));
                            }
                            Err(e) => {
                                let _ = tx.send(AsyncEvent::ApiFailed(e));
                            }
                        }
                    }
                    AsyncCommand::DispatchShipment { order_number, req } => {
                        match client.dispatch_shipment(&order_number, &req).await {
                            Ok(out) => {
                                let _ = tx.send(AsyncEvent::ShipmentDispatched(out.data));
                            }
                            Err(e) => {
                                let _ = tx.send(AsyncEvent::ApiFailed(e));
                            }
                        }
                    }
                    AsyncCommand::ReportDelivery { order_number, req } => {
                        match client.report_delivery_outcome(&order_number, &req).await {
                            Ok(out) => {
                                let _ = tx.send(AsyncEvent::DeliveryReported(out.data));
                            }
                            Err(e) => {
                                let _ = tx.send(AsyncEvent::ApiFailed(e));
                            }
                        }
                    }
                    AsyncCommand::StartBrowserLogin
                    | AsyncCommand::StartDeviceLogin
                    | AsyncCommand::SubmitPasswordLogin { .. }
                    | AsyncCommand::Logout => unreachable!(),
                }
            }
        }
    });
}
