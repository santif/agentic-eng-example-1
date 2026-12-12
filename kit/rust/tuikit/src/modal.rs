use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Clear, Paragraph, Wrap};

use crate::shell::KeyHint;
use crate::theme::Theme;

/// Computes a centered rectangle inside `area` using percentage dimensions.
pub fn centered_rect(percent_x: u16, percent_y: u16, area: Rect) -> Rect {
    let vertical = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Percentage((100u16.saturating_sub(percent_y)) / 2),
            Constraint::Percentage(percent_y),
            Constraint::Percentage((100u16.saturating_sub(percent_y)) / 2),
        ])
        .split(area);

    Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage((100u16.saturating_sub(percent_x)) / 2),
            Constraint::Percentage(percent_x),
            Constraint::Percentage((100u16.saturating_sub(percent_x)) / 2),
        ])
        .split(vertical[1])[1]
}

/// Single editable input field inside a modal form.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FormField {
    pub key: String,
    pub label: String,
    pub value: String,
    pub placeholder: String,
    pub masked: bool,
    pub error: Option<String>,
}

impl FormField {
    pub fn new(key: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            label: label.into(),
            value: String::new(),
            placeholder: String::new(),
            masked: false,
            error: None,
        }
    }

    pub fn with_placeholder(mut self, placeholder: impl Into<String>) -> Self {
        self.placeholder = placeholder.into();
        self
    }

    pub fn with_value(mut self, value: impl Into<String>) -> Self {
        self.value = value.into();
        self
    }

    pub fn masked(mut self) -> Self {
        self.masked = true;
        self
    }
}

/// Stateful keyboard form supporting field focus cycling and basic text editing.
#[derive(Debug, Clone, Default)]
pub struct FormState {
    pub fields: Vec<FormField>,
    pub active_index: usize,
}

impl FormState {
    pub fn new(fields: Vec<FormField>) -> Self {
        Self {
            fields,
            active_index: 0,
        }
    }

    pub fn next_field(&mut self) {
        if !self.fields.is_empty() {
            self.active_index = (self.active_index + 1) % self.fields.len();
        }
    }

    pub fn prev_field(&mut self) {
        if !self.fields.is_empty() {
            self.active_index = if self.active_index == 0 {
                self.fields.len() - 1
            } else {
                self.active_index - 1
            };
        }
    }

    pub fn push_char(&mut self, c: char) {
        if let Some(field) = self.fields.get_mut(self.active_index) {
            field.value.push(c);
            field.error = None;
        }
    }

    pub fn backspace(&mut self) {
        if let Some(field) = self.fields.get_mut(self.active_index) {
            field.value.pop();
            field.error = None;
        }
    }

    pub fn value(&self, key: &str) -> &str {
        self.fields
            .iter()
            .find(|f| f.key == key)
            .map(|f| f.value.as_str())
            .unwrap_or("")
    }

    pub fn set_error(&mut self, key: &str, message: impl Into<String>) {
        if let Some(field) = self.fields.iter_mut().find(|f| f.key == key) {
            field.error = Some(message.into());
        }
    }
}

/// Renders a centered modal form overlay.
pub fn render_form_modal(
    frame: &mut Frame,
    area: Rect,
    theme: &Theme,
    title: &str,
    form: &FormState,
    footer_hint: &str,
) {
    let popup = centered_rect(70, 70, area);
    frame.render_widget(Clear, popup);

    let mut lines = Vec::new();
    for (idx, field) in form.fields.iter().enumerate() {
        let active = idx == form.active_index;
        let marker = if active { "▸ " } else { "  " };
        let display_val = if field.value.is_empty() {
            field.placeholder.clone()
        } else if field.masked {
            "*".repeat(field.value.chars().count())
        } else {
            field.value.clone()
        };
        let val_style = if field.value.is_empty() {
            theme.muted_style()
        } else if active {
            theme.selected_style()
        } else {
            ratatui::style::Style::default()
        };

        lines.push(Line::from(vec![
            Span::styled(marker, theme.accent_style()),
            Span::styled(format!("{}: ", field.label), theme.accent_style()),
            Span::styled(display_val, val_style),
        ]));
        if let Some(err) = &field.error {
            lines.push(Line::from(Span::styled(
                format!("    ! {err}"),
                theme.danger_style(),
            )));
        }
        lines.push(Line::raw(""));
    }

    lines.push(Line::from(Span::styled(footer_hint, theme.muted_style())));

    let modal = Paragraph::new(lines).wrap(Wrap { trim: false }).block(
        Block::default()
            .title(format!(" {title} "))
            .borders(Borders::ALL)
            .border_style(theme.border_style(true)),
    );
    frame.render_widget(modal, popup);
}

/// Renders a centered confirmation modal dialog.
pub fn render_confirm_dialog(
    frame: &mut Frame,
    area: Rect,
    theme: &Theme,
    title: &str,
    message: &str,
) {
    let popup = centered_rect(60, 35, area);
    frame.render_widget(Clear, popup);

    let lines = vec![
        Line::raw(message),
        Line::raw(""),
        Line::from(vec![
            Span::styled("[Enter / y]", theme.success_style()),
            Span::raw(" Confirm    "),
            Span::styled("[Esc / n]", theme.danger_style()),
            Span::raw(" Cancel"),
        ]),
    ];

    let widget = Paragraph::new(lines).wrap(Wrap { trim: false }).block(
        Block::default()
            .title(format!(" {title} "))
            .borders(Borders::ALL)
            .border_style(theme.border_style(true)),
    );
    frame.render_widget(widget, popup);
}

/// Renders a centered keybinding help overlay (`?`).
pub fn render_help_overlay(
    frame: &mut Frame,
    area: Rect,
    theme: &Theme,
    title: &str,
    hints: &[KeyHint],
) {
    let popup = centered_rect(65, 65, area);
    frame.render_widget(Clear, popup);

    let mut lines: Vec<Line> = hints
        .iter()
        .map(|h| {
            Line::from(vec![
                Span::styled(format!("{:<14}", h.key), theme.accent_style()),
                Span::raw(h.action.clone()),
            ])
        })
        .collect();
    lines.push(Line::raw(""));
    lines.push(Line::from(Span::styled(
        "Press Esc or ? to close",
        theme.muted_style(),
    )));

    let widget = Paragraph::new(lines).wrap(Wrap { trim: false }).block(
        Block::default()
            .title(format!(" {title} "))
            .borders(Borders::ALL)
            .border_style(theme.border_style(true)),
    );
    frame.render_widget(widget, popup);
}
