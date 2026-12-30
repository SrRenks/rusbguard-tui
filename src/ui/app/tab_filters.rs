//! Events and Rules column filter actions.

use crate::domain::rule::RuleRecord;
use crate::domain::state::EventRecord;
use crate::ui::modal::{EventFilterModal, Modal, RuleFilterModal};
use crate::ui::tab_filter::{EventFilterState, RuleFilterState};

use super::App;

impl App {
    pub fn event_filter(&self) -> &EventFilterState {
        &self.event_filter
    }

    pub fn event_filters_active(&self) -> bool {
        self.event_filter.filters_active()
    }

    pub fn event_filter_summary(&self) -> Option<String> {
        self.event_filter.summary()
    }

    pub fn open_event_filter(&mut self) {
        self.modal = Some(Modal::EventFilter(EventFilterModal::new(self.event_filter)));
        self.notice = None;
    }

    pub fn set_event_filter(&mut self, filter: EventFilterState) {
        self.event_filter = filter;
        self.reconcile_search_selection();
    }

    pub fn clear_event_filters(&mut self) {
        if self.event_filters_active() {
            self.event_filter.clear_all();
            self.reconcile_search_selection();
        }
    }

    pub fn event_filter_matches(&self, event: &EventRecord) -> bool {
        self.event_filter.matches(event)
    }

    pub fn match_count_for_event_filter(&self, filter: &EventFilterState) -> usize {
        self.state
            .events()
            .iter()
            .filter(|event| self.event_search_matches(event) && filter.matches(event))
            .count()
    }

    pub fn rule_filter(&self) -> &RuleFilterState {
        &self.rule_filter
    }

    pub fn rule_filters_active(&self) -> bool {
        self.rule_filter.filters_active()
    }

    pub fn rule_filter_summary(&self) -> Option<String> {
        self.rule_filter.summary()
    }

    pub fn open_rule_filter(&mut self) {
        self.modal = Some(Modal::RuleFilter(RuleFilterModal::new(self.rule_filter)));
        self.notice = None;
    }

    pub fn set_rule_filter(&mut self, filter: RuleFilterState) {
        self.rule_filter = filter;
        self.reconcile_search_selection();
    }

    pub fn clear_rule_filters(&mut self) {
        if self.rule_filters_active() {
            self.rule_filter.clear_all();
            self.reconcile_search_selection();
        }
    }

    pub fn rule_filter_matches(&self, rule: &RuleRecord) -> bool {
        self.rule_filter.matches(rule)
    }

    pub fn match_count_for_rule_filter(&self, filter: &RuleFilterState) -> usize {
        self.state
            .rules()
            .iter()
            .filter(|rule| self.rule_search_matches(rule) && filter.matches(rule))
            .count()
    }
}
