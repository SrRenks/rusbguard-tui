//! Events and Rules column filters.

use crate::domain::device::AuthorizationTarget;
use crate::domain::rule::{RulePersistence, RuleRecord};
use crate::domain::rule_syntax::PolicyTarget;
use crate::domain::state::{EventKind, EventRecord};
use crate::ui::filter::cycle_values;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum EventKindFilter {
    #[default]
    Any,
    Present,
    Insert,
    Update,
    Remove,
    PolicyChanged,
    PolicyApplied,
    Exception,
    ParameterChanged,
    SubscriptionLost,
    ProtocolError,
    ServiceOwnerChanged,
    SignalGap,
}

impl EventKindFilter {
    const ALL: [Self; 13] = [
        Self::Any,
        Self::Present,
        Self::Insert,
        Self::Update,
        Self::Remove,
        Self::PolicyChanged,
        Self::PolicyApplied,
        Self::Exception,
        Self::ParameterChanged,
        Self::SubscriptionLost,
        Self::ProtocolError,
        Self::ServiceOwnerChanged,
        Self::SignalGap,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Any => "Any",
            Self::Present => "present",
            Self::Insert => "insert",
            Self::Update => "update",
            Self::Remove => "remove",
            Self::PolicyChanged => "policy-changed",
            Self::PolicyApplied => "policy-applied",
            Self::Exception => "exception",
            Self::ParameterChanged => "parameter-changed",
            Self::SubscriptionLost => "subscription-lost",
            Self::ProtocolError => "protocol-error",
            Self::ServiceOwnerChanged => "service-owner-changed",
            Self::SignalGap => "signal-gap",
        }
    }

    pub fn matches(self, kind: EventKind) -> bool {
        self == Self::Any || self.label() == kind.as_str()
    }

    fn cycle(self, delta: isize) -> Self {
        cycle_values(&Self::ALL, self, delta)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum EventTargetFilter {
    #[default]
    Any,
    Allow,
    Block,
    Reject,
}

impl EventTargetFilter {
    const ALL: [Self; 4] = [Self::Any, Self::Allow, Self::Block, Self::Reject];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Any => "Any",
            Self::Allow => "allow",
            Self::Block => "block",
            Self::Reject => "reject",
        }
    }

    const fn matches(self, target: Option<AuthorizationTarget>) -> bool {
        matches!(
            (self, target),
            (Self::Any, _)
                | (Self::Allow, Some(AuthorizationTarget::Allow))
                | (Self::Block, Some(AuthorizationTarget::Block))
                | (Self::Reject, Some(AuthorizationTarget::Reject))
        )
    }

    fn cycle(self, delta: isize) -> Self {
        cycle_values(&Self::ALL, self, delta)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PresenceFilter {
    #[default]
    Any,
    With,
    Without,
}

impl PresenceFilter {
    const ALL: [Self; 3] = [Self::Any, Self::With, Self::Without];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Any => "Any",
            Self::With => "With",
            Self::Without => "Without",
        }
    }

    const fn matches(self, present: bool) -> bool {
        match self {
            Self::Any => true,
            Self::With => present,
            Self::Without => !present,
        }
    }

    fn cycle(self, delta: isize) -> Self {
        cycle_values(&Self::ALL, self, delta)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct EventFilterState {
    pub kind: EventKindFilter,
    pub target: EventTargetFilter,
    pub device: PresenceFilter,
    pub rule: PresenceFilter,
}

impl EventFilterState {
    pub const ROWS: usize = 4;

    pub const fn filters_active(&self) -> bool {
        !matches!(
            (self.kind, self.target, self.device, self.rule),
            (
                EventKindFilter::Any,
                EventTargetFilter::Any,
                PresenceFilter::Any,
                PresenceFilter::Any
            )
        )
    }

    pub fn clear_all(&mut self) {
        *self = Self::default();
    }

    pub fn matches(&self, event: &EventRecord) -> bool {
        self.kind.matches(event.kind)
            && (self.target.matches(event.old_target) || self.target.matches(event.new_target))
            && self.device.matches(event.device_id.is_some())
            && self.rule.matches(event.rule_id.is_some())
    }

    pub fn summary(&self) -> Option<String> {
        let mut parts = Vec::new();
        if self.kind != EventKindFilter::Any {
            parts.push(format!("Kind {}", self.kind.label()));
        }
        if self.target != EventTargetFilter::Any {
            parts.push(format!("Target {}", self.target.label()));
        }
        if self.device != PresenceFilter::Any {
            parts.push(format!("Device {}", self.device.label()));
        }
        if self.rule != PresenceFilter::Any {
            parts.push(format!("Rule {}", self.rule.label()));
        }
        (!parts.is_empty()).then(|| parts.join(" | "))
    }

    pub const fn row_label(row: usize) -> &'static str {
        match row {
            0 => "Kind",
            1 => "Target",
            2 => "Device",
            _ => "Rule",
        }
    }

    pub fn row_value(&self, row: usize) -> String {
        match row {
            0 => self.kind.label().to_owned(),
            1 => self.target.label().to_owned(),
            2 => self.device.label().to_owned(),
            _ => self.rule.label().to_owned(),
        }
    }

    pub fn cycle_row(&mut self, row: usize, delta: isize) {
        match row {
            0 => self.kind = self.kind.cycle(delta),
            1 => self.target = self.target.cycle(delta),
            2 => self.device = self.device.cycle(delta),
            _ => self.rule = self.rule.cycle(delta),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RuleTargetFilter {
    #[default]
    Any,
    Allow,
    Block,
    Reject,
    Match,
    Device,
}

impl RuleTargetFilter {
    const ALL: [Self; 6] = [
        Self::Any,
        Self::Allow,
        Self::Block,
        Self::Reject,
        Self::Match,
        Self::Device,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Any => "Any",
            Self::Allow => "allow",
            Self::Block => "block",
            Self::Reject => "reject",
            Self::Match => "match",
            Self::Device => "device",
        }
    }

    const fn matches(self, target: Option<PolicyTarget>) -> bool {
        matches!(
            (self, target),
            (Self::Any, _)
                | (Self::Allow, Some(PolicyTarget::Allow))
                | (Self::Block, Some(PolicyTarget::Block))
                | (Self::Reject, Some(PolicyTarget::Reject))
                | (Self::Match, Some(PolicyTarget::Match))
                | (Self::Device, Some(PolicyTarget::Device))
        )
    }

    fn cycle(self, delta: isize) -> Self {
        cycle_values(&Self::ALL, self, delta)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RulePersistenceFilter {
    #[default]
    Any,
    Unknown,
    Temporary,
    Permanent,
}

impl RulePersistenceFilter {
    const ALL: [Self; 4] = [Self::Any, Self::Unknown, Self::Temporary, Self::Permanent];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Any => "Any",
            Self::Unknown => "unknown",
            Self::Temporary => "temporary",
            Self::Permanent => "permanent",
        }
    }

    const fn matches(self, persistence: RulePersistence) -> bool {
        matches!(
            (self, persistence),
            (Self::Any, _)
                | (Self::Unknown, RulePersistence::Unknown)
                | (Self::Temporary, RulePersistence::Temporary)
                | (Self::Permanent, RulePersistence::Permanent)
        )
    }

    fn cycle(self, delta: isize) -> Self {
        cycle_values(&Self::ALL, self, delta)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RuleProvenanceFilter {
    #[default]
    Any,
    Session,
    Unknown,
}

impl RuleProvenanceFilter {
    const ALL: [Self; 3] = [Self::Any, Self::Session, Self::Unknown];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Any => "Any",
            Self::Session => "session",
            Self::Unknown => "unknown",
        }
    }

    const fn matches(self, session: bool) -> bool {
        match self {
            Self::Any => true,
            Self::Session => session,
            Self::Unknown => !session,
        }
    }

    fn cycle(self, delta: isize) -> Self {
        cycle_values(&Self::ALL, self, delta)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RuleParseFilter {
    #[default]
    Any,
    Valid,
    Invalid,
}

impl RuleParseFilter {
    const ALL: [Self; 3] = [Self::Any, Self::Valid, Self::Invalid];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Any => "Any",
            Self::Valid => "valid",
            Self::Invalid => "invalid",
        }
    }

    const fn matches(self, valid: bool) -> bool {
        match self {
            Self::Any => true,
            Self::Valid => valid,
            Self::Invalid => !valid,
        }
    }

    fn cycle(self, delta: isize) -> Self {
        cycle_values(&Self::ALL, self, delta)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RuleFilterState {
    pub target: RuleTargetFilter,
    pub persistence: RulePersistenceFilter,
    pub provenance: RuleProvenanceFilter,
    pub parse: RuleParseFilter,
}

impl RuleFilterState {
    pub const ROWS: usize = 4;

    pub const fn filters_active(&self) -> bool {
        !matches!(
            (self.target, self.persistence, self.provenance, self.parse),
            (
                RuleTargetFilter::Any,
                RulePersistenceFilter::Any,
                RuleProvenanceFilter::Any,
                RuleParseFilter::Any
            )
        )
    }

    pub fn clear_all(&mut self) {
        *self = Self::default();
    }

    pub fn matches(&self, rule: &RuleRecord) -> bool {
        let valid = rule.parse_error.is_none() && rule.selector.is_some();
        self.target.matches(rule.target)
            && self.persistence.matches(rule.persistence)
            && self.provenance.matches(rule.is_session_added())
            && self.parse.matches(valid)
    }

    pub fn summary(&self) -> Option<String> {
        let mut parts = Vec::new();
        if self.target != RuleTargetFilter::Any {
            parts.push(format!("Target {}", self.target.label()));
        }
        if self.persistence != RulePersistenceFilter::Any {
            parts.push(format!("Persistence {}", self.persistence.label()));
        }
        if self.provenance != RuleProvenanceFilter::Any {
            parts.push(format!("Provenance {}", self.provenance.label()));
        }
        if self.parse != RuleParseFilter::Any {
            parts.push(format!("Parse {}", self.parse.label()));
        }
        (!parts.is_empty()).then(|| parts.join(" | "))
    }

    pub const fn row_label(row: usize) -> &'static str {
        match row {
            0 => "Target",
            1 => "Persistence",
            2 => "Provenance",
            _ => "Parse",
        }
    }

    pub fn row_value(&self, row: usize) -> String {
        match row {
            0 => self.target.label().to_owned(),
            1 => self.persistence.label().to_owned(),
            2 => self.provenance.label().to_owned(),
            _ => self.parse.label().to_owned(),
        }
    }

    pub fn cycle_row(&mut self, row: usize, delta: isize) {
        match row {
            0 => self.target = self.target.cycle(delta),
            1 => self.persistence = self.persistence.cycle(delta),
            2 => self.provenance = self.provenance.cycle(delta),
            _ => self.parse = self.parse.cycle(delta),
        }
    }
}
