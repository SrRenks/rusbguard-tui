use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Tabs};

use crate::domain::state::ConnectionStatus;
use crate::ui::app::{App, Tab};
use crate::ui::views;

const MIN_WIDTH: u16 = 60;
const MIN_HEIGHT: u16 = 16;

pub fn render(frame: &mut Frame, app: &App) {
    let area = frame.area();
    if area.width < MIN_WIDTH || area.height < MIN_HEIGHT {
        frame.render_widget(
            Paragraph::new(format!(
                "Terminal too small. Need at least {MIN_WIDTH}x{MIN_HEIGHT}."
            )),
            area,
        );
        return;
    }

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3),
            Constraint::Min(1),
            Constraint::Length(2),
        ])
        .split(area);
    render_header(frame, app, chunks[0]);
    render_body(frame, app, chunks[1]);
    render_footer(frame, app, chunks[2]);
}

fn render_header(frame: &mut Frame, app: &App, area: ratatui::layout::Rect) {
    let connection = match app.state().status() {
        ConnectionStatus::Disconnected => "disconnected",
        ConnectionStatus::Connecting => "connecting",
        ConnectionStatus::Connected => "connected",
    };
    let freshness = if app.state().devices_are_fresh() && app.state().rules_are_fresh() {
        "fresh"
    } else if app.state().device_count() > 0 || !app.state().rules().is_empty() {
        "STALE"
    } else {
        "no data"
    };
    let title = format!(" USBGuard TUI | READ ONLY | D-Bus: {connection} | data: {freshness} ");
    let tabs: Vec<Line> = Tab::ALL
        .iter()
        .map(|tab| Line::from(format!(" {} ", tab.title())))
        .collect();
    let tabs = Tabs::new(tabs)
        .select(app.tab().index())
        .block(views::panel(title))
        .divider(" ")
        .highlight_style(
            Style::default()
                .fg(Color::Black)
                .bg(Color::Cyan)
                .add_modifier(Modifier::BOLD),
        );
    frame.render_widget(tabs, area);
}

fn render_body(frame: &mut Frame, app: &App, area: ratatui::layout::Rect) {
    match app.tab() {
        Tab::Devices => views::devices::render(frame, app, area),
        Tab::Events => views::events::render(frame, app, area),
        Tab::Rules => views::rules::render(frame, app, area),
        Tab::Diagnostics => views::diagnostics::render(frame, app, area),
    }
}

fn render_footer(frame: &mut Frame, app: &App, area: ratatui::layout::Rect) {
    let status = match app.state().status() {
        ConnectionStatus::Disconnected => Span::styled(
            "D-Bus disconnected — cached data is stale; no mutation is available.",
            Style::default().fg(Color::Yellow),
        ),
        ConnectionStatus::Connecting => Span::styled(
            "Connecting to the USBGuard D-Bus service...",
            Style::default().fg(Color::Yellow),
        ),
        ConnectionStatus::Connected
            if !app.state().devices_are_fresh() || !app.state().rules_are_fresh() =>
        {
            Span::styled(
                "Cached data is STALE; waiting for a successful read.",
                Style::default().fg(Color::Yellow),
            )
        }
        ConnectionStatus::Connected => Span::styled(
            "Read-only mode: device authorization and policy changes are not implemented in Phase 1.",
            Style::default().fg(Color::DarkGray),
        ),
    };
    let keys = Span::styled(
        "q quit | r refresh | 1-4 tabs | Tab cycle | Up/Down select",
        Style::default().fg(Color::DarkGray),
    );
    frame.render_widget(
        Paragraph::new(vec![Line::from(status), Line::from(keys)]),
        area,
    );
}

#[cfg(test)]
mod tests {
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    use super::*;
    use crate::domain::backend::{RawDevice, RawRule};
    use crate::domain::identity::{ConnectionGeneration, DeviceId, RuleId};

    fn text_of(terminal: &Terminal<TestBackend>) -> String {
        let buffer = terminal.backend().buffer();
        let mut output = String::new();
        for y in 0..buffer.area.height {
            for x in 0..buffer.area.width {
                output.push_str(buffer.cell((x, y)).map(|cell| cell.symbol()).unwrap_or(" "));
            }
            output.push('\n');
        }
        output
    }

    fn populated_app() -> App {
        let mut app = App::new();
        app.state_mut().set_connected(ConnectionGeneration::new(1));
        app.state_mut().replace_devices(vec![RawDevice {
            id: DeviceId::new(1),
            rule: "allow id 1d6b:0002 serial \"SECRET\" name \"Keyboard\" \
                   hash \"0123456789abcdef0123456789abcdef\" via-port \"usb1\""
                .to_owned(),
        }]);
        app.state_mut().replace_rules(vec![RawRule {
            id: RuleId::new(3),
            text: "allow name \"Keyboard\"".to_owned(),
        }]);
        app
    }

    #[test]
    fn renders_read_only_device_table_and_hides_serial() {
        let app = populated_app();
        let mut terminal = Terminal::new(TestBackend::new(120, 30)).unwrap();
        terminal.draw(|frame| render(frame, &app)).unwrap();
        let text = text_of(&terminal);
        assert!(text.contains("READ ONLY"));
        assert!(text.contains("Devices (1)"));
        assert!(text.contains("Keyboard"));
        assert!(text.contains("Inspector (read-only)"));
        assert!(!text.contains("SECRET"));
    }

    #[test]
    fn renders_small_terminal_notice() {
        let app = App::new();
        let mut terminal = Terminal::new(TestBackend::new(40, 12)).unwrap();
        terminal.draw(|frame| render(frame, &app)).unwrap();
        assert!(text_of(&terminal).contains("Terminal too small"));
    }

    #[test]
    fn connecting_footer_does_not_claim_disconnected() {
        let mut app = App::new();
        app.state_mut().set_connecting();
        let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
        terminal.draw(|frame| render(frame, &app)).unwrap();
        let text = text_of(&terminal);
        assert!(text.contains("Connecting to the USBGuard D-Bus service"));
        assert!(!text.contains("D-Bus disconnected"));
    }
}
