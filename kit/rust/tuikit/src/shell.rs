use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::Modifier;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, List, ListItem, Paragraph};

use crate::theme::Theme;

/// Single navigation destination rendered in the shell rail.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NavItem {
    pub label: String,
    pub shortcut: Option<String>,
}

/// Keybinding hint rendered in the bottom status bar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyHint {
    pub key: String,
    pub action: String,
}

impl KeyHint {
    pub fn new(key: impl Into<String>, action: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            action: action.into(),
        }
    }
}

/// Severity level for transient toast banners.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToastLevel {
    Info,
    Success,
    Warning,
    Error,
}

/// Transient footer status message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Toast {
    pub level: ToastLevel,
    pub text: String,
}

/// Header metadata rendered across the top bar of the shell.
#[derive(Debug, Clone, Default)]
pub struct ShellHeader {
    pub app_title: String,
    pub profile_badge: Option<String>,
    pub identity_label: Option<String>,
    pub workspace_badge: Option<String>,
    pub clock_label: Option<String>,
}

/// View properties for rendering the outer application shell.
#[derive(Debug, Clone)]
pub struct ShellProps<'a> {
    pub header: &'a ShellHeader,
    pub nav_items: &'a [NavItem],
    pub active_nav: usize,
    pub nav_focused: bool,
    pub toast: Option<&'a Toast>,
    pub hints: &'a [KeyHint],
}

/// Renders the outer application chrome (header bar, optional left nav rail, footer with toast/hints)
/// and returns the inner `Rect` allocated for the active screen body.
pub fn render_shell(frame: &mut Frame, area: Rect, theme: &Theme, props: &ShellProps<'_>) -> Rect {
    let header = props.header;
    let nav_items = props.nav_items;
    let active_nav = props.active_nav;
    let nav_focused = props.nav_focused;
    let toast = props.toast;
    let hints = props.hints;
    let hint_lines = build_wrapped_hint_lines(hints, theme, area.width as usize);
    let toast_rows: u16 = if toast.is_some() { 1 } else { 0 };
    let footer_height = toast_rows + (hint_lines.len().max(1) as u16);
    let vertical = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3),
            Constraint::Min(5),
            Constraint::Length(footer_height),
        ])
        .split(area);

    // 1. Header bar
    let mut header_spans = vec![Span::styled(
        format!(" {} ", header.app_title),
        theme.header_style(),
    )];
    if let Some(profile) = &header.profile_badge {
        header_spans.push(Span::raw("  "));
        header_spans.push(Span::styled(format!("[{profile}]"), theme.accent_style()));
    }
    if let Some(ws) = &header.workspace_badge {
        header_spans.push(Span::raw("  "));
        header_spans.push(Span::styled(
            format!("WORKSPACE: {ws}"),
            theme.success_style(),
        ));
    }
    if let Some(id) = &header.identity_label {
        header_spans.push(Span::raw("  "));
        header_spans.push(Span::styled(id.clone(), theme.muted_style()));
    }
    if let Some(clock) = &header.clock_label {
        header_spans.push(Span::raw("  "));
        header_spans.push(Span::styled(clock.clone(), theme.muted_style()));
    }

    let header_widget = Paragraph::new(Line::from(header_spans)).block(
        Block::default()
            .borders(Borders::ALL)
            .border_style(theme.border_style(false)),
    );
    frame.render_widget(header_widget, vertical[0]);

    // 2. Main area (optional left nav rail + screen body)
    let body_rect = if nav_items.is_empty() || vertical[1].width < 48 {
        vertical[1]
    } else {
        let horizontal = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Length(24), Constraint::Min(24)])
            .split(vertical[1]);

        let list_items: Vec<ListItem> = nav_items
            .iter()
            .enumerate()
            .map(|(idx, item)| {
                let prefix = item
                    .shortcut
                    .as_deref()
                    .map(|s| format!("[{s}] "))
                    .unwrap_or_default();
                let line = format!("{prefix}{}", item.label);
                let style = if idx == active_nav {
                    theme.selected_style()
                } else {
                    ratatui::style::Style::default()
                };
                ListItem::new(line).style(style)
            })
            .collect();

        let nav_widget = List::new(list_items).block(
            Block::default()
                .title(" Navigation ")
                .borders(Borders::ALL)
                .border_style(theme.border_style(nav_focused)),
        );
        frame.render_widget(nav_widget, horizontal[0]);
        horizontal[1]
    };

    // 3. Footer (optional toast line + keybinding hints)
    let mut footer_lines = Vec::new();
    if let Some(t) = toast {
        let style = match t.level {
            ToastLevel::Info => theme.accent_style(),
            ToastLevel::Success => theme.success_style(),
            ToastLevel::Warning => theme.warning_style(),
            ToastLevel::Error => theme.danger_style(),
        };
        let label = match t.level {
            ToastLevel::Info => "INFO",
            ToastLevel::Success => "OK",
            ToastLevel::Warning => "WARN",
            ToastLevel::Error => "ERR",
        };
        footer_lines.push(Line::from(vec![
            Span::styled(format!(" [{label}] "), style),
            Span::raw(t.text.clone()),
        ]));
    }

    footer_lines.extend(hint_lines);
    frame.render_widget(Paragraph::new(footer_lines), vertical[2]);

    body_rect
}

/// Packs keybinding hints into as many lines as needed to fit `max_width` without splitting
/// any `key action` pair across lines.
fn build_wrapped_hint_lines(
    hints: &[KeyHint],
    theme: &Theme,
    max_width: usize,
) -> Vec<Line<'static>> {
    if hints.is_empty() {
        return vec![Line::raw("")];
    }

    let limit = max_width.max(20);
    let sep = " • ";
    let sep_width = sep.chars().count();
    let mut lines: Vec<Line<'static>> = Vec::new();
    let mut current_spans: Vec<Span<'static>> = Vec::new();
    let mut current_width: usize = 0;

    for h in hints {
        let item_width = h.key.chars().count() + 1 + h.action.chars().count();
        let needed = if current_spans.is_empty() {
            item_width
        } else {
            sep_width + item_width
        };

        if !current_spans.is_empty() && current_width + needed > limit {
            lines.push(Line::from(std::mem::take(&mut current_spans)));
            current_width = 0;
        }

        if !current_spans.is_empty() {
            current_spans.push(Span::styled(sep.to_owned(), theme.muted_style()));
            current_width += sep_width;
        }

        current_spans.push(Span::styled(
            h.key.clone(),
            theme.accent_style().add_modifier(Modifier::BOLD),
        ));
        current_spans.push(Span::raw(format!(" {}", h.action)));
        current_width += item_width;
    }

    if !current_spans.is_empty() {
        lines.push(Line::from(current_spans));
    }

    lines
}
