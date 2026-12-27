use std::collections::{BTreeMap, VecDeque};
use std::fmt;
use std::time::Instant;

use crate::domain::backend::{BackendEvent, DeviceEventKind, RawDevice, RawRule};
use crate::domain::device::{AuthorizationTarget, DeviceRecord};
use crate::domain::identity::{ConnectionGeneration, DeviceId, RuleId, SnapshotRevision};
use crate::domain::reject::RejectAnalysis;
use crate::domain::rule::RuleRecord;

pub const EVENT_HISTORY_CAPACITY: usize = 512;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConnectionStatus {
    Disconnected,
    Connecting,
    Connected,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EventKind {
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

impl EventKind {
    pub const fn as_str(self) -> &'static str {
        match self {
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
}

#[derive(Clone, PartialEq, Eq)]
pub struct EventRecord {
    pub sequence: u64,
    pub received_at: Instant,
    pub kind: EventKind,
    pub device_id: Option<DeviceId>,
    pub device_label: Option<String>,
    pub old_target: Option<AuthorizationTarget>,
    pub new_target: Option<AuthorizationTarget>,
    pub rule_id: Option<RuleId>,
    pub detail: Option<String>,
}

impl fmt::Debug for EventRecord {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("EventRecord")
            .field("sequence", &self.sequence)
            .field("kind", &self.kind)
            .field("device_id", &self.device_id)
            .field("device_label", &self.device_label)
            .field("old_target", &self.old_target)
            .field("new_target", &self.new_target)
            .field("rule_id", &self.rule_id)
            .field("detail", &self.detail.as_ref().map(|_| "<redacted>"))
            .finish()
    }
}

#[derive(Clone)]
pub struct ReadOnlyState {
    generation: ConnectionGeneration,
    revision: SnapshotRevision,
    devices: BTreeMap<DeviceId, DeviceRecord>,
    rules: Vec<RuleRecord>,
    events: VecDeque<EventRecord>,
    status: ConnectionStatus,
    devices_fresh: bool,
    rules_fresh: bool,
    parameter_fresh: bool,
    reject_analysis_settled: bool,
    events_dropped: u64,
    last_device_sync: Option<Instant>,
    last_rule_sync: Option<Instant>,
    last_error: Option<String>,
    implicit_policy_target: Option<String>,
    reject_analysis: Option<RejectAnalysis>,
    next_event_sequence: u64,
}

impl Default for ReadOnlyState {
    fn default() -> Self {
        Self::new(ConnectionGeneration::new(0))
    }
}

impl fmt::Debug for ReadOnlyState {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.diagnostics_snapshot())
    }
}

impl ReadOnlyState {
    pub fn new(generation: ConnectionGeneration) -> Self {
        Self {
            generation,
            revision: SnapshotRevision::new(0),
            devices: BTreeMap::new(),
            rules: Vec::new(),
            events: VecDeque::new(),
            status: ConnectionStatus::Disconnected,
            devices_fresh: false,
            rules_fresh: false,
            parameter_fresh: false,
            reject_analysis_settled: false,
            events_dropped: 0,
            last_device_sync: None,
            last_rule_sync: None,
            last_error: None,
            implicit_policy_target: None,
            reject_analysis: None,
            next_event_sequence: 1,
        }
    }

    pub fn diagnostics_snapshot(&self) -> String {
        format!(
            "status={:?} generation={} revision={} devices={} rules={} events={} events_dropped={} \
             fresh(devices={},rules={},parameter={}) reject_settled={}",
            self.status,
            self.generation.get(),
            self.revision.get(),
            self.devices.len(),
            self.rules.len(),
            self.events.len(),
            self.events_dropped,
            self.devices_fresh,
            self.rules_fresh,
            self.parameter_fresh,
            self.reject_analysis_settled
        )
    }

    pub fn generation(&self) -> ConnectionGeneration {
        self.generation
    }

    pub fn snapshot_revision(&self) -> SnapshotRevision {
        self.revision
    }

    pub fn devices(&self) -> impl Iterator<Item = &DeviceRecord> {
        self.devices.values()
    }

    pub fn device(&self, id: DeviceId) -> Option<&DeviceRecord> {
        self.devices.get(&id)
    }

    pub fn device_count(&self) -> usize {
        self.devices.len()
    }

    pub fn rules(&self) -> &[RuleRecord] {
        &self.rules
    }

    pub fn events(&self) -> &VecDeque<EventRecord> {
        &self.events
    }

    pub fn events_dropped(&self) -> u64 {
        self.events_dropped
    }

    pub fn status(&self) -> ConnectionStatus {
        self.status
    }

    pub fn devices_are_fresh(&self) -> bool {
        self.devices_fresh
    }

    pub fn rules_are_fresh(&self) -> bool {
        self.rules_fresh
    }

    pub fn parameter_is_fresh(&self) -> bool {
        self.parameter_fresh
    }

    pub fn reject_analysis_is_settled(&self) -> bool {
        self.reject_analysis_settled
    }

    pub fn is_connected(&self) -> bool {
        self.status == ConnectionStatus::Connected
    }

    pub fn is_mutation_ready(&self) -> bool {
        self.is_connected()
            && self.devices_fresh
            && self.rules_fresh
            && self.parameter_fresh
            && self.reject_analysis_settled
            && self.reject_analysis.is_some()
    }

    pub fn last_device_sync(&self) -> Option<Instant> {
        self.last_device_sync
    }

    pub fn last_rule_sync(&self) -> Option<Instant> {
        self.last_rule_sync
    }

    pub fn last_error(&self) -> Option<&str> {
        self.last_error.as_deref()
    }

    pub fn implicit_policy_target(&self) -> Option<&str> {
        self.implicit_policy_target.as_deref()
    }

    pub fn reject_analysis(&self) -> Option<&RejectAnalysis> {
        self.reject_analysis.as_ref()
    }

    pub fn set_connecting(&mut self) {
        self.status = ConnectionStatus::Connecting;
        self.last_error = None;
        self.invalidate_all();
    }

    pub fn set_connected(&mut self, generation: ConnectionGeneration) {
        self.generation = generation;
        self.status = ConnectionStatus::Connected;
        self.last_error = None;
        self.invalidate_all();
    }

    pub fn set_disconnected(&mut self, error: impl Into<String>) {
        self.status = ConnectionStatus::Disconnected;
        self.last_error = Some(error.into());
        self.invalidate_all();
    }

    pub fn mark_devices_stale(&mut self, error: impl Into<String>) {
        self.devices_fresh = false;
        self.reject_analysis = None;
        self.reject_analysis_settled = false;
        self.last_error = Some(error.into());
        self.bump_revision();
    }

    pub fn mark_rules_stale(&mut self, error: impl Into<String>) {
        self.rules_fresh = false;
        self.reject_analysis = None;
        self.reject_analysis_settled = false;
        self.last_error = Some(error.into());
        self.bump_revision();
    }

    pub fn set_error(&mut self, error: impl Into<String>) {
        self.last_error = Some(error.into());
        self.parameter_fresh = false;
        self.bump_revision();
    }

    pub fn replace_devices(&mut self, raw_devices: Vec<RawDevice>) {
        self.devices = raw_devices
            .into_iter()
            .map(|raw| {
                let record = DeviceRecord::parse(raw.id, &raw.rule).with_metadata(raw.metadata);
                (record.id, record)
            })
            .collect();
        self.devices_fresh = true;
        self.reject_analysis = None;
        self.reject_analysis_settled = false;
        self.last_device_sync = Some(Instant::now());
        self.bump_revision();
    }

    pub fn replace_rules(&mut self, raw_rules: Vec<RawRule>) {
        let mut parsed: Vec<RuleRecord> = raw_rules
            .into_iter()
            .map(|raw| RuleRecord::parse(raw.id, &raw.text))
            .collect();
        for rule in &mut parsed {
            if let Some(previous) = self
                .rules
                .iter()
                .find(|old| old.id == rule.id && old.raw_text == rule.raw_text)
            {
                rule.preserve_provenance_from(previous);
            }
        }
        self.rules = parsed;
        self.rules_fresh = true;
        self.reject_analysis = None;
        self.reject_analysis_settled = false;
        self.last_rule_sync = Some(Instant::now());
        self.bump_revision();
    }

    #[cfg(test)]
    pub(crate) fn replace_rules_for_test(&mut self, rules: Vec<RuleRecord>) {
        self.rules = rules;
        self.rules_fresh = true;
        self.reject_analysis = None;
        self.reject_analysis_settled = false;
        self.last_rule_sync = Some(Instant::now());
        self.bump_revision();
    }

    /// Build a same-revision verification view from a preflight read.
    ///
    /// This view is never stored as canonical state and never bumps the
    /// snapshot revision. The guard compares it to the confirmed basis.
    pub(crate) fn build_verification_state(
        &self,
        raw_devices: &[RawDevice],
        raw_rules: &[RawRule],
        implicit_policy_target: String,
        reject_analysis: RejectAnalysis,
    ) -> Self {
        let devices = raw_devices
            .iter()
            .map(|raw| {
                let record = DeviceRecord::parse(raw.id, &raw.rule);
                (record.id, record)
            })
            .collect();
        let rules = raw_rules
            .iter()
            .map(|raw| {
                let mut record = RuleRecord::parse(raw.id, &raw.text);
                if let Some(previous) = self
                    .rules
                    .iter()
                    .find(|old| old.id == record.id && old.raw_text == record.raw_text)
                {
                    record.preserve_provenance_from(previous);
                }
                record
            })
            .collect();
        let mut view = Self::new(self.generation);
        view.revision = self.revision;
        view.devices = devices;
        view.rules = rules;
        view.status = self.status;
        view.devices_fresh = true;
        view.rules_fresh = true;
        view.parameter_fresh = true;
        view.reject_analysis_settled = true;
        view.last_device_sync = Some(Instant::now());
        view.last_rule_sync = Some(Instant::now());
        view.implicit_policy_target = Some(implicit_policy_target);
        view.reject_analysis = Some(reject_analysis);
        view
    }

    pub fn set_implicit_policy_target(&mut self, value: impl Into<String>) {
        self.implicit_policy_target = Some(value.into());
        self.parameter_fresh = true;
        self.bump_revision();
    }

    pub fn set_reject_analysis(&mut self, analysis: RejectAnalysis) {
        self.reject_analysis = Some(analysis);
        self.reject_analysis_settled = true;
        self.bump_revision();
    }

    pub fn record_event(&mut self, event: BackendEvent) {
        if let BackendEvent::ProtocolError { detail, .. } = &event {
            self.last_error = Some(detail.clone());
        }
        self.invalidate_all();
        let record = EventRecord::from_backend_event(event, self.next_event_sequence);
        self.next_event_sequence += 1;
        self.events.push_back(record);
        while self.events.len() > EVENT_HISTORY_CAPACITY {
            self.events.pop_front();
            self.events_dropped = self.events_dropped.saturating_add(1);
        }
    }

    fn invalidate_all(&mut self) {
        self.devices_fresh = false;
        self.rules_fresh = false;
        self.parameter_fresh = false;
        self.reject_analysis = None;
        self.reject_analysis_settled = false;
        self.bump_revision();
    }

    fn bump_revision(&mut self) {
        self.revision = SnapshotRevision::new(self.revision.get() + 1);
    }
}

impl EventRecord {
    fn from_backend_event(event: BackendEvent, sequence: u64) -> Self {
        let received_at = Instant::now();
        match event {
            BackendEvent::DevicePresenceChanged {
                id,
                event,
                target,
                device_rule,
                ..
            } => Self {
                sequence,
                received_at,
                kind: presence_kind(event),
                device_id: Some(id),
                device_label: Some(device_label(id, &device_rule)),
                old_target: None,
                new_target: Some(target),
                rule_id: None,
                detail: None,
            },
            BackendEvent::DevicePolicyChanged {
                id,
                target_old,
                target_new,
                device_rule,
                rule_id,
                ..
            } => Self {
                sequence,
                received_at,
                kind: EventKind::PolicyChanged,
                device_id: Some(id),
                device_label: Some(device_label(id, &device_rule)),
                old_target: Some(target_old),
                new_target: Some(target_new),
                rule_id: Some(rule_id),
                detail: None,
            },
            BackendEvent::DevicePolicyApplied {
                id,
                target_new,
                device_rule,
                rule_id,
                ..
            } => Self {
                sequence,
                received_at,
                kind: EventKind::PolicyApplied,
                device_id: Some(id),
                device_label: Some(device_label(id, &device_rule)),
                old_target: None,
                new_target: Some(target_new),
                rule_id: Some(rule_id),
                detail: None,
            },
            BackendEvent::ExceptionMessage {
                context,
                object,
                reason,
            } => Self {
                sequence,
                received_at,
                kind: EventKind::Exception,
                device_id: None,
                device_label: None,
                old_target: None,
                new_target: None,
                rule_id: None,
                detail: Some(format!("{context}: {object}: {reason}")),
            },
            BackendEvent::PropertyParameterChanged {
                name,
                value_old,
                value_new,
            } => Self {
                sequence,
                received_at,
                kind: EventKind::ParameterChanged,
                device_id: None,
                device_label: None,
                old_target: None,
                new_target: None,
                rule_id: None,
                detail: Some(format!("{name}: {value_old} -> {value_new}")),
            },
            BackendEvent::SubscriptionLost { stream, detail } => Self {
                sequence,
                received_at,
                kind: EventKind::SubscriptionLost,
                device_id: None,
                device_label: None,
                old_target: None,
                new_target: None,
                rule_id: None,
                detail: Some(format!("{stream}: {detail}")),
            },
            BackendEvent::ProtocolError { stream, detail } => Self {
                sequence,
                received_at,
                kind: EventKind::ProtocolError,
                device_id: None,
                device_label: None,
                old_target: None,
                new_target: None,
                rule_id: None,
                detail: Some(format!("{stream}: {detail}")),
            },
            BackendEvent::ServiceOwnerChanged { has_owner, .. } => Self {
                sequence,
                received_at,
                kind: EventKind::ServiceOwnerChanged,
                device_id: None,
                device_label: None,
                old_target: None,
                new_target: None,
                rule_id: None,
                detail: Some(if has_owner {
                    "service owner present".to_owned()
                } else {
                    "service owner lost".to_owned()
                }),
            },
            BackendEvent::SignalGap { dropped } => Self {
                sequence,
                received_at,
                kind: EventKind::SignalGap,
                device_id: None,
                device_label: None,
                old_target: None,
                new_target: None,
                rule_id: None,
                detail: Some(format!("{dropped} signal(s) dropped")),
            },
        }
    }
}

fn presence_kind(event: DeviceEventKind) -> EventKind {
    match event {
        DeviceEventKind::Present => EventKind::Present,
        DeviceEventKind::Insert => EventKind::Insert,
        DeviceEventKind::Update => EventKind::Update,
        DeviceEventKind::Remove => EventKind::Remove,
    }
}

fn device_label(id: DeviceId, raw_rule: &str) -> String {
    let parsed = DeviceRecord::parse(id, raw_rule);
    if parsed.parse_error.is_some() {
        format!("Unknown device (id {id})")
    } else {
        parsed.display_label()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::backend::RawDevice;
    use crate::domain::identity::RuleId;
    use crate::domain::rule::RulePersistence;
    use crate::domain::rule_syntax::PolicyTarget;

    fn raw_device(id: u32) -> RawDevice {
        RawDevice {
            id: DeviceId::new(id),
            rule: "allow id 1:2 serial \"SECRET\" name \"Keyboard\"".to_owned(),
            metadata: None,
        }
    }

    #[test]
    fn snapshots_increment_revision_and_mark_freshness() {
        let mut state = ReadOnlyState::default();
        state.set_connected(ConnectionGeneration::new(1));
        state.replace_devices(vec![raw_device(2), raw_device(1)]);
        state.replace_rules(vec![RawRule {
            id: RuleId::new(7),
            text: "allow name \"Keyboard\"".to_owned(),
        }]);
        assert_eq!(state.snapshot_revision().get(), 3);
        assert!(state.devices_are_fresh());
        assert!(state.rules_are_fresh());
        assert_eq!(
            state.devices().map(|device| device.id).collect::<Vec<_>>(),
            vec![DeviceId::new(1), DeviceId::new(2)]
        );
        assert_eq!(state.rules()[0].persistence, RulePersistence::Unknown);
        assert_eq!(state.rules()[0].target, Some(PolicyTarget::Allow));
    }

    #[test]
    fn disconnect_marks_existing_data_stale() {
        let mut state = ReadOnlyState::default();
        state.replace_devices(vec![raw_device(1)]);
        state.replace_rules(Vec::new());
        state.set_disconnected("daemon restart");
        assert!(!state.devices_are_fresh());
        assert!(!state.rules_are_fresh());
        assert_eq!(state.status(), ConnectionStatus::Disconnected);
        assert_eq!(state.last_error(), Some("daemon restart"));
        assert_eq!(state.device_count(), 1);
    }

    #[test]
    fn events_are_minimized_and_sequence_bound() {
        let mut state = ReadOnlyState::default();
        let event = BackendEvent::DevicePolicyChanged {
            id: DeviceId::new(1),
            target_old: AuthorizationTarget::Allow,
            target_new: AuthorizationTarget::Block,
            device_rule: "block id 1:2 serial \"SECRET\" name \"Keyboard\"".to_owned(),
            rule_id: RuleId::new(4),
            attributes: BTreeMap::new(),
        };
        state.record_event(event);
        let record = state.events().back().unwrap();
        assert_eq!(record.sequence, 1);
        assert_eq!(record.kind, EventKind::PolicyChanged);
        assert_eq!(record.device_label.as_deref(), Some("Keyboard (1:2)"));
        assert_eq!(record.old_target, Some(AuthorizationTarget::Allow));
        assert_eq!(record.new_target, Some(AuthorizationTarget::Block));
        assert_eq!(record.rule_id, Some(RuleId::new(4)));
        assert!(!format!("{record:?}").contains("SECRET"));
    }

    #[test]
    fn event_history_is_bounded() {
        let mut state = ReadOnlyState::default();
        for index in 0..(EVENT_HISTORY_CAPACITY + 2) {
            state.record_event(BackendEvent::ExceptionMessage {
                context: "test".to_owned(),
                object: format!("object-{index}"),
                reason: "reason".to_owned(),
            });
        }
        assert_eq!(state.events().len(), EVENT_HISTORY_CAPACITY);
        assert_eq!(state.events().front().unwrap().sequence, 3);
        assert_eq!(state.events_dropped(), 2);
    }

    #[test]
    fn every_signal_and_parameter_error_invalidates_dependent_state() {
        let mut state = ReadOnlyState::default();
        state.set_connected(ConnectionGeneration::new(1));
        state.replace_devices(vec![raw_device(1)]);
        state.replace_rules(Vec::new());
        state.set_implicit_policy_target("block");
        state.set_reject_analysis(RejectAnalysis::default());
        assert!(state.is_mutation_ready());
        let revision = state.snapshot_revision();

        state.record_event(BackendEvent::ExceptionMessage {
            context: "test".to_owned(),
            object: "state".to_owned(),
            reason: "invalidate".to_owned(),
        });
        assert!(state.snapshot_revision() > revision);
        assert!(!state.is_mutation_ready());
        assert!(!state.parameter_is_fresh());
        assert!(!state.reject_analysis_is_settled());
        assert!(state.reject_analysis().is_none());

        state.replace_devices(vec![raw_device(1)]);
        state.replace_rules(Vec::new());
        state.set_implicit_policy_target("block");
        state.set_reject_analysis(RejectAnalysis::default());
        assert!(state.is_mutation_ready());
        let revision = state.snapshot_revision();
        state.set_error("parameter read failed");
        assert!(state.snapshot_revision() > revision);
        assert!(!state.parameter_is_fresh());
        assert!(!state.is_mutation_ready());
    }
}
