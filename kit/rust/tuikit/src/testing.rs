use ratatui::backend::TestBackend;
use ratatui::{Frame, Terminal};

/// Renders a ratatui frame headlessly into lines of text using `TestBackend`.
pub fn render_to_lines<F>(width: u16, height: u16, draw: F) -> Vec<String>
where
    F: for<'a, 'b> FnOnce(&'a mut Frame<'b>),
{
    let backend = TestBackend::new(width, height);
    let mut terminal = Terminal::new(backend).expect("create test terminal");
    terminal.draw(draw).expect("draw test frame");
    let buf = terminal.backend().buffer();
    let mut lines = Vec::with_capacity(height as usize);
    for y in 0..height {
        let mut row = String::with_capacity(width as usize);
        for x in 0..width {
            row.push_str(buf[(x, y)].symbol());
        }
        lines.push(row.trim_end().to_owned());
    }
    lines
}

/// Renders a ratatui frame headlessly into a newline-joined string for snapshot/text assertions.
pub fn render_to_string<F>(width: u16, height: u16, draw: F) -> String
where
    F: for<'a, 'b> FnOnce(&'a mut Frame<'b>),
{
    render_to_lines(width, height, draw).join("\n")
}
