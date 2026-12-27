mod action_tests;

use std::collections::BTreeMap;
use std::sync::Mutex;

use futures_util::stream;

use crate::domain::action_guard::{
    DeviceAction, GuardError, MutationOutcome, OfferId, Persistence, VerifiedDeviceTarget,
    VerifiedRuleTarget,
};
use crate::domain::backend::{
    BackendEvent, BackendEventStream, DeviceQuery, MutationCallResult, MutationFailure,
    MutationUncertainty, RawDevice, RawRule, UsbGuardBackend, UsbGuardMutationBackend,
};
use crate::domain::error::BackendError;
use crate::domain::identity::{ConnectionGeneration, DeviceId, RuleId};
use crate::domain::rule::{RulePersistence, RuleRecord};

use super::{Engine, EngineError, OfferSubject, OperationReport};

#[derive(Debug, Clone, PartialEq, Eq)]
struct DeviceMutation {
    device_id: DeviceId,
    action: DeviceAction,
    persistence: Persistence,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct RuleMutation {
    rule_id: RuleId,
    provenance_session: bool,
}

struct FakeBackend {
    devices: Mutex<Vec<RawDevice>>,
    rules: Mutex<Vec<RawRule>>,
    parameter: Mutex<String>,
    devices_error: Mutex<Option<BackendError>>,
    rules_error: Mutex<Option<BackendError>>,
    parameter_error: Mutex<Option<BackendError>>,
    selector_responses: Mutex<BTreeMap<String, Vec<RawDevice>>>,
    selector_errors: Mutex<BTreeMap<String, BackendError>>,
    match_queries: Mutex<Vec<String>>,
    mutation_result: Mutex<MutationCallResult>,
    read_delay: Mutex<Option<std::time::Duration>>,
    apply_device_on_call: Mutex<bool>,
    fail_devices_after_call: Mutex<bool>,
    remove_rule_on_call: Mutex<bool>,
    replace_removed_rule_text: Mutex<Option<String>>,
    device_mutations: Mutex<Vec<DeviceMutation>>,
    rule_mutations: Mutex<Vec<RuleMutation>>,
}

impl FakeBackend {
    fn new() -> Self {
        Self {
            devices: Mutex::new(vec![RawDevice {
                id: DeviceId::new(1),
                rule: "allow id 1:2 serial \"SERIAL-TEST\" name \"Keyboard\"".to_owned(),
                metadata: None,
            }]),
            rules: Mutex::new(Vec::new()),
            parameter: Mutex::new("block".to_owned()),
            devices_error: Mutex::new(None),
            rules_error: Mutex::new(None),
            parameter_error: Mutex::new(None),
            selector_responses: Mutex::new(BTreeMap::new()),
            selector_errors: Mutex::new(BTreeMap::new()),
            match_queries: Mutex::new(Vec::new()),
            mutation_result: Mutex::new(MutationCallResult::Accepted),
            read_delay: Mutex::new(None),
            apply_device_on_call: Mutex::new(false),
            fail_devices_after_call: Mutex::new(false),
            remove_rule_on_call: Mutex::new(false),
            replace_removed_rule_text: Mutex::new(None),
            device_mutations: Mutex::new(Vec::new()),
            rule_mutations: Mutex::new(Vec::new()),
        }
    }

    fn set_device_target(&self, device_id: u32, target: &str) {
        let mut devices = self.devices.lock().unwrap();
        if let Some(device) = devices
            .iter_mut()
            .find(|device| device.id == DeviceId::new(device_id))
        {
            let rest = device
                .rule
                .split_once(char::is_whitespace)
                .map(|(_, rest)| rest)
                .unwrap_or("");
            device.rule = format!("{target} {rest}");
        }
    }

    fn set_rules(&self, rules: Vec<RawRule>) {
        *self.rules.lock().unwrap() = rules;
    }

    fn set_selector_response(&self, selector: &str, devices: Vec<RawDevice>) {
        self.selector_responses
            .lock()
            .unwrap()
            .insert(selector.to_owned(), devices);
    }

    fn set_selector_error(&self, selector: &str, error: BackendError) {
        self.selector_errors
            .lock()
            .unwrap()
            .insert(selector.to_owned(), error);
    }

    fn set_mutation_result(&self, result: MutationCallResult) {
        *self.mutation_result.lock().unwrap() = result;
    }

    fn set_read_delay(&self, delay: Option<std::time::Duration>) {
        *self.read_delay.lock().unwrap() = delay;
    }

    fn set_apply_device_on_call(&self, enabled: bool) {
        *self.apply_device_on_call.lock().unwrap() = enabled;
    }

    fn set_fail_devices_after_call(&self, enabled: bool) {
        *self.fail_devices_after_call.lock().unwrap() = enabled;
    }

    fn set_remove_rule_on_call(&self, enabled: bool) {
        *self.remove_rule_on_call.lock().unwrap() = enabled;
    }

    fn set_replace_removed_rule_text(&self, text: Option<&str>) {
        *self.replace_removed_rule_text.lock().unwrap() = text.map(str::to_owned);
    }

    fn device_mutations(&self) -> Vec<DeviceMutation> {
        self.device_mutations.lock().unwrap().clone()
    }

    fn rule_mutations(&self) -> Vec<RuleMutation> {
        self.rule_mutations.lock().unwrap().clone()
    }

    fn match_queries(&self) -> Vec<String> {
        self.match_queries.lock().unwrap().clone()
    }
}

impl UsbGuardBackend for FakeBackend {
    async fn list_devices(&self, query: &DeviceQuery) -> Result<Vec<RawDevice>, BackendError> {
        match query {
            DeviceQuery::All => {
                let delay = *self.read_delay.lock().unwrap();
                if let Some(delay) = delay {
                    tokio::time::sleep(delay).await;
                }
                if let Some(error) = self.devices_error.lock().unwrap().clone() {
                    return Err(error);
                }
                Ok(self.devices.lock().unwrap().clone())
            }
            DeviceQuery::MatchSelector(selector) => {
                self.match_queries.lock().unwrap().push(selector.clone());
                if let Some(error) = self.selector_errors.lock().unwrap().get(selector).cloned() {
                    return Err(error);
                }
                Ok(self
                    .selector_responses
                    .lock()
                    .unwrap()
                    .get(selector)
                    .cloned()
                    .unwrap_or_default())
            }
        }
    }

    async fn list_rules(&self, _label: &str) -> Result<Vec<RawRule>, BackendError> {
        if let Some(error) = self.rules_error.lock().unwrap().clone() {
            return Err(error);
        }
        Ok(self.rules.lock().unwrap().clone())
    }

    async fn get_parameter(&self, _name: &str) -> Result<String, BackendError> {
        if let Some(error) = self.parameter_error.lock().unwrap().clone() {
            return Err(error);
        }
        Ok(self.parameter.lock().unwrap().clone())
    }

    fn subscribe_events(&self) -> Result<BackendEventStream, BackendError> {
        Ok(Box::pin(stream::empty()))
    }
}

impl UsbGuardMutationBackend for FakeBackend {
    async fn apply_temporary_device_policy(
        &self,
        target: VerifiedDeviceTarget<'_>,
    ) -> MutationCallResult {
        let parts = target.into_parts();
        self.device_mutations.lock().unwrap().push(DeviceMutation {
            device_id: parts.device_id,
            action: parts.action,
            persistence: parts.persistence,
        });
        let result = self.mutation_result.lock().unwrap().clone();
        if *self.apply_device_on_call.lock().unwrap() {
            self.set_device_target(parts.device_id.get(), parts.action.as_str());
        }
        if *self.fail_devices_after_call.lock().unwrap() {
            *self.devices_error.lock().unwrap() =
                Some(BackendError::Unavailable("connection lost".to_owned()));
        }
        result
    }

    async fn remove_rule(&self, target: VerifiedRuleTarget<'_>) -> MutationCallResult {
        let parts = target.into_parts();
        self.rule_mutations.lock().unwrap().push(RuleMutation {
            rule_id: parts.rule_id,
            provenance_session: parts.provenance.is_session_added(),
        });
        let result = self.mutation_result.lock().unwrap().clone();
        if *self.remove_rule_on_call.lock().unwrap() {
            self.rules
                .lock()
                .unwrap()
                .retain(|rule| rule.id != parts.rule_id);
        } else if let Some(new_text) = self.replace_removed_rule_text.lock().unwrap().clone()
            && let Some(rule) = self
                .rules
                .lock()
                .unwrap()
                .iter_mut()
                .find(|rule| rule.id == parts.rule_id)
        {
            rule.text = new_text;
        }
        result
    }
}

fn connected_engine() -> Engine {
    let engine = Engine::new();
    engine.set_connected(ConnectionGeneration::new(1));
    engine
}

async fn ready_engine(backend: &FakeBackend) -> Engine {
    let engine = connected_engine();
    engine.refresh(backend).await;
    assert!(engine.state().is_mutation_ready());
    engine
}

fn session_rule_state(engine: &Engine, rule_id: u32, text: &str) {
    engine.replace_rules_for_test(vec![RuleRecord::session_added_for_test(
        RuleId::new(rule_id),
        text,
        RulePersistence::Temporary,
    )]);
}

fn assert_not_applied(report: &OperationReport) {
    assert_eq!(report.outcome, MutationOutcome::NotApplied);
    assert!(report.failure.is_some());
    assert!(report.ambiguity.is_none());
    assert!(!report.hold_active);
}
