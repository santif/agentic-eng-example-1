use ratatui::Frame;
use ratatui::layout::{Constraint, Rect};
use ratatui::style::Modifier;
use ratatui::widgets::{Block, Borders, Cell, Paragraph, Row, Table, TableState, Wrap};

use crate::theme::Theme;

/// Reusable selection and filtering state for keyboard-navigable tables and lists.
#[derive(Debug, Clone, Default)]
pub struct SelectableListState {
    pub selected: Option<usize>,
    pub filter: String,
    pub filtering: bool,
}

impl SelectableListState {
    pub fn clamp(&mut self, len: usize) {
        if len == 0 {
            self.selected = None;
        } else {
            let idx = self.selected.unwrap_or(0).min(len - 1);
            self.selected = Some(idx);
        }
    }

    pub fn select_next(&mut self, len: usize) {
        if len == 0 {
            self.selected = None;
            return;
        }
        let next = match self.selected {
            Some(i) if i + 1 < len => i + 1,
            Some(_) => 0,
            None => 0,
        };
        self.selected = Some(next);
    }

    pub fn select_prev(&mut self, len: usize) {
        if len == 0 {
            self.selected = None;
            return;
        }
        let prev = match self.selected {
            Some(0) | None => len - 1,
            Some(i) => i - 1,
        };
        self.selected = Some(prev);
    }

    pub fn select_first(&mut self, len: usize) {
        self.selected = if len == 0 { None } else { Some(0) };
    }

    pub fn select_last(&mut self, len: usize) {
        self.selected = len.checked_sub(1);
    }
}

/// Renders a themed table with header row, highlighted selection, or an empty-state placeholder.
#[allow(clippy::too_many_arguments)]
pub fn render_data_table(
    frame: &mut Frame,
    area: Rect,
    theme: &Theme,
    title: &str,
    headers: &[&str],
    rows: &[Vec<String>],
    widths: &[Constraint],
    selected: Option<usize>,
    focused: bool,
    empty_message: &str,
) {
    let block = Block::default()
        .title(format!(" {title} "))
        .borders(Borders::ALL)
        .border_style(theme.border_style(focused));

    if rows.is_empty() {
        let empty = Paragraph::new(empty_message)
            .style(theme.muted_style())
            .wrap(Wrap { trim: true })
            .block(block);
        frame.render_widget(empty, area);
        return;
    }

    let header_row = Row::new(headers.iter().map(|h| Cell::from(*h)))
        .style(theme.accent_style().add_modifier(Modifier::UNDERLINED))
        .bottom_margin(1);

    let body_rows = rows
        .iter()
        .map(|cols| Row::new(cols.iter().map(|c| Cell::from(c.as_str()))));

    let table = Table::new(body_rows, widths)
        .header(header_row)
        .block(block)
        .row_highlight_style(theme.selected_style())
        .highlight_symbol("▸ ");

    let mut table_state = TableState::default();
    table_state.select(selected.map(|i| i.min(rows.len() - 1)));
    frame.render_stateful_widget(table, area, &mut table_state);
}
