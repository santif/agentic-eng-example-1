use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Paragraph, Wrap};

use crate::theme::Theme;

/// Single structured detail item inside a refusal banner (such as a field violation or time window).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RefusalDetail {
    pub label: String,
    pub value: String,
}

impl RefusalDetail {
    pub fn new(label: impl Into<String>, value: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            value: value.into(),
        }
    }
}

/// Structured HTTP/domain refusal representation rendered uniformly in terminal views.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StructuredRefusal {
    pub status: u16,
    pub code: String,
    pub summary: String,
    pub details: Vec<RefusalDetail>,
}

/// Renders a structured refusal panel with status, refusal code, summary, and detail items.
pub fn render_refusal_panel(
    frame: &mut Frame,
    area: Rect,
    theme: &Theme,
    refusal: &StructuredRefusal,
) {
    let mut lines = vec![Line::from(vec![
        Span::styled(format!("HTTP {} ", refusal.status), theme.danger_style()),
        Span::styled(format!("[{}] ", refusal.code), theme.warning_style()),
        Span::raw(refusal.summary.clone()),
    ])];

    for detail in &refusal.details {
        lines.push(Line::from(vec![
            Span::styled(format!("  • {}: ", detail.label), theme.accent_style()),
            Span::raw(detail.value.clone()),
        ]));
    }

    let widget = Paragraph::new(lines).wrap(Wrap { trim: false }).block(
        Block::default()
            .title(" Refusal ")
            .borders(Borders::ALL)
            .border_style(theme.danger_style()),
    );
    frame.render_widget(widget, area);
}
