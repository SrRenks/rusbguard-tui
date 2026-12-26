use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use crate::domain::ReadOnlyState;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Devices,
    Events,
    Rules,
    Diagnostics,
}

impl Tab {
    pub const ALL: [Tab; 4] = [Tab::Devices, Tab::Events, Tab::Rules, Tab::Diagnostics];

    pub const fn index(self) -> usize {
        match self {
            Tab::Devices => 0,
            Tab::Events => 1,
            Tab::Rules => 2,
            Tab::Diagnostics => 3,
        }
    }

    pub const fn title(self) -> &'static str {
        match self {
            Tab::Devices => "Devices",
            Tab::Events => "Events",
            Tab::Rules => "Rules",
            Tab::Diagnostics => "Diagnostics",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UiAction {
    None,
    Refresh,
    Quit,
}

#[derive(Debug)]
pub struct App {
    state: ReadOnlyState,
    tab: Tab,
    device_selected: usize,
    event_selected: usize,
    rule_selected: usize,
}

impl Default for App {
    fn default() -> Self {
        Self::new()
    }
}

impl App {
    pub fn new() -> Self {
        Self {
            state: ReadOnlyState::default(),
            tab: Tab::Devices,
            device_selected: 0,
            event_selected: 0,
            rule_selected: 0,
        }
    }

    pub fn tab(&self) -> Tab {
        self.tab
    }

    pub fn state(&self) -> &ReadOnlyState {
        &self.state
    }

    pub fn state_mut(&mut self) -> &mut ReadOnlyState {
        &mut self.state
    }

    pub fn replace_state(&mut self, state: ReadOnlyState) {
        self.state = state;
        self.clamp_selection();
    }

    pub fn selected_device(&self) -> usize {
        self.device_selected
    }

    pub fn selected_event(&self) -> usize {
        self.event_selected
    }

    pub fn selected_rule(&self) -> usize {
        self.rule_selected
    }

    pub fn clamp_selection(&mut self) {
        self.device_selected = clamp(self.device_selected, self.state.device_count());
        self.event_selected = clamp(self.event_selected, self.state.events().len());
        self.rule_selected = clamp(self.rule_selected, self.state.rules().len());
    }

    pub fn set_tab(&mut self, tab: Tab) {
        self.tab = tab;
        self.clamp_selection();
    }

    pub fn next_tab(&mut self) {
        let next = (self.tab.index() + 1) % Tab::ALL.len();
        self.set_tab(Tab::ALL[next]);
    }

    pub fn previous_tab(&mut self) {
        let next = (self.tab.index() + Tab::ALL.len() - 1) % Tab::ALL.len();
        self.set_tab(Tab::ALL[next]);
    }

    pub fn select_next(&mut self) {
        match self.tab {
            Tab::Devices => self.device_selected = self.device_selected.saturating_add(1),
            Tab::Events => self.event_selected = self.event_selected.saturating_add(1),
            Tab::Rules => self.rule_selected = self.rule_selected.saturating_add(1),
            Tab::Diagnostics => {}
        }
        self.clamp_selection();
    }

    pub fn select_previous(&mut self) {
        match self.tab {
            Tab::Devices => self.device_selected = self.device_selected.saturating_sub(1),
            Tab::Events => self.event_selected = self.event_selected.saturating_sub(1),
            Tab::Rules => self.rule_selected = self.rule_selected.saturating_sub(1),
            Tab::Diagnostics => {}
        }
    }

    pub fn handle_key(&mut self, key: KeyEvent) -> UiAction {
        if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
            return UiAction::Quit;
        }
        match key.code {
            KeyCode::Char('q') => UiAction::Quit,
            KeyCode::Char('r') => UiAction::Refresh,
            KeyCode::Char('1') => {
                self.set_tab(Tab::Devices);
                UiAction::None
            }
            KeyCode::Char('2') => {
                self.set_tab(Tab::Events);
                UiAction::None
            }
            KeyCode::Char('3') => {
                self.set_tab(Tab::Rules);
                UiAction::None
            }
            KeyCode::Char('4') => {
                self.set_tab(Tab::Diagnostics);
                UiAction::None
            }
            KeyCode::Tab => {
                self.next_tab();
                UiAction::None
            }
            KeyCode::BackTab => {
                self.previous_tab();
                UiAction::None
            }
            KeyCode::Up | KeyCode::Char('k') => {
                self.select_previous();
                UiAction::None
            }
            KeyCode::Down | KeyCode::Char('j') => {
                self.select_next();
                UiAction::None
            }
            _ => UiAction::None,
        }
    }
}

fn clamp(index: usize, len: usize) -> usize {
    if len == 0 { 0 } else { index.min(len - 1) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tab_keys_and_navigation_are_read_only_commands() {
        let mut app = App::new();
        assert_eq!(
            app.handle_key(KeyEvent::new(KeyCode::Char('2'), KeyModifiers::NONE)),
            UiAction::None
        );
        assert_eq!(app.tab(), Tab::Events);
        assert_eq!(
            app.handle_key(KeyEvent::new(KeyCode::Char('r'), KeyModifiers::NONE)),
            UiAction::Refresh
        );
        assert_eq!(
            app.handle_key(KeyEvent::new(KeyCode::Char('q'), KeyModifiers::NONE)),
            UiAction::Quit
        );
        assert_eq!(
            app.handle_key(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL)),
            UiAction::Quit
        );
    }
}
