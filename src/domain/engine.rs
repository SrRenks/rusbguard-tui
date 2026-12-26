use std::collections::BTreeMap;
use std::sync::Mutex;

use thiserror::Error;
use tokio::sync::Mutex as AsyncMutex;

use crate::domain::action_guard::{
    ActionGuard, ActionOffer, DeviceAction, GuardError, MutationHold, MutationOutcome, OfferId,
    Persistence,
};
use crate::domain::backend::{
    BackendEvent, DeviceQuery, MutationFailure, MutationUncertainty, RawDevice, RawRule,
    UsbGuardBackend,
};
use crate::domain::device::{AuthorizationTarget, DeviceRecord};
use crate::domain::error::BackendError;
use crate::domain::identity::{
    ConnectionGeneration, DeviceFingerprint, DeviceId, RuleId, SnapshotRevision,
};
use crate::domain::reject::{RejectAnalysis, RejectImpact, analyze_reject_impact};
use crate::domain::rule::RuleRecord;
use crate::domain::state::ReadOnlyState;

mod actions;
#[cfg(test)]
mod tests;

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum EngineError {
    #[error(transparent)]
    Guard(#[from] GuardError),
    #[error("rule-removal preview is unavailable: {0}")]
    RulePreviewUnavailable(String),
    #[error("no active engine offer matches this request")]
    OfferNotFound,
    #[error("another mutation is already in progress")]
    MutationInProgress,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RefreshResult {
    pub devices_error: Option<String>,
    pub rules_error: Option<String>,
    pub parameter_error: Option<String>,
    pub fatal: Option<String>,
    pub snapshot_revision: SnapshotRevision,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CandidateDevice {
    pub device_id: DeviceId,
    pub current_target: Option<AuthorizationTarget>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OfferSubject {
    Device {
        device_id: DeviceId,
        display_label: String,
        action: DeviceAction,
        persistence: Persistence,
        current_target: AuthorizationTarget,
        reject_impact: RejectImpact,
        reject_candidates: BTreeMap<RuleId, Vec<DeviceId>>,
    },
    RuleRemoval {
        rule_id: RuleId,
        position: usize,
        candidate_devices: Vec<CandidateDevice>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OfferView {
    pub offer: ActionOffer,
    pub subject: OfferSubject,
    pub connection_generation: ConnectionGeneration,
    pub snapshot_revision: SnapshotRevision,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OperationReport {
    pub operation_id: OfferId,
    pub outcome: MutationOutcome,
    pub failure: Option<MutationFailure>,
    pub ambiguity: Option<MutationUncertainty>,
    pub hold_active: bool,
    pub hold_reconciled: bool,
    pub snapshot_revision: SnapshotRevision,
}

enum PendingKind {
    Device {
        device_id: DeviceId,
        fingerprint: DeviceFingerprint,
        expected_target: AuthorizationTarget,
    },
    RuleRemoval {
        rule_id: RuleId,
        raw_text: String,
        position: usize,
        candidate_devices: Vec<CandidateDevice>,
    },
}

struct PendingOffer {
    offer_id: OfferId,
    kind: PendingKind,
}

struct FreshRead {
    devices: Result<Vec<RawDevice>, BackendError>,
    rules: Result<Vec<RawRule>, BackendError>,
    parameter: Result<String, BackendError>,
    analysis: Option<RejectAnalysis>,
}

struct PreflightData {
    devices: Vec<RawDevice>,
    rules: Vec<RawRule>,
    parameter: String,
    analysis: RejectAnalysis,
}

impl FreshRead {
    fn preflight_data(&self) -> Result<PreflightData, String> {
        let devices = self
            .devices
            .as_ref()
            .map_err(|error| format!("device read failed: {error}"))?
            .clone();
        let rules = self
            .rules
            .as_ref()
            .map_err(|error| format!("rule read failed: {error}"))?
            .clone();
        let parameter = self
            .parameter
            .as_ref()
            .map_err(|error| format!("parameter read failed: {error}"))?
            .clone();
        let analysis = self
            .analysis
            .clone()
            .ok_or_else(|| "reject analysis unavailable".to_owned())?;
        Ok(PreflightData {
            devices,
            rules,
            parameter,
            analysis,
        })
    }
}

/// Single authoritative owner of canonical read state, guard state and pending offers.
///
/// State and pending offers use short synchronous locks. The guard uses an async
/// mutex held across a backend mutation call, so the worker can continue
/// processing signals and view updates while the mutation is in flight.
pub struct Engine {
    state: Mutex<ReadOnlyState>,
    guard: AsyncMutex<ActionGuard>,
    pending_offer: Mutex<Option<PendingOffer>>,
    last_connection_failure: Mutex<Option<String>>,
}

impl Default for Engine {
    fn default() -> Self {
        Self::new()
    }
}

impl Engine {
    pub fn new() -> Self {
        Self {
            state: Mutex::new(ReadOnlyState::default()),
            guard: AsyncMutex::new(ActionGuard::new()),
            pending_offer: Mutex::new(None),
            last_connection_failure: Mutex::new(None),
        }
    }

    pub fn state(&self) -> ReadOnlyState {
        self.state.lock().unwrap().clone()
    }

    pub fn hold(&self) -> Option<MutationHold> {
        self.guard
            .try_lock()
            .ok()
            .and_then(|guard| guard.hold().cloned())
    }

    pub fn set_connecting(&self) {
        self.state.lock().unwrap().set_connecting();
        *self.pending_offer.lock().unwrap() = None;
        *self.last_connection_failure.lock().unwrap() = None;
    }

    pub fn set_connected(&self, generation: ConnectionGeneration) {
        self.state.lock().unwrap().set_connected(generation);
        *self.pending_offer.lock().unwrap() = None;
        *self.last_connection_failure.lock().unwrap() = None;
    }

    pub fn set_disconnected(&self, detail: impl Into<String>) {
        self.state.lock().unwrap().set_disconnected(detail);
        *self.pending_offer.lock().unwrap() = None;
        *self.last_connection_failure.lock().unwrap() = None;
    }

    pub fn last_connection_failure(&self) -> Option<String> {
        self.last_connection_failure.lock().unwrap().clone()
    }

    pub fn record_event(&self, event: BackendEvent) {
        self.state.lock().unwrap().record_event(event);
        *self.pending_offer.lock().unwrap() = None;
    }

    pub async fn refresh<B: UsbGuardBackend>(&self, backend: &B) -> RefreshResult {
        let expected_revision = self.state.lock().unwrap().snapshot_revision();
        let fresh = read_fresh(backend).await;
        self.apply_fresh_read(fresh, expected_revision)
    }

    pub fn acknowledge_hold(&self) -> Result<(), EngineError> {
        let mut guard = self
            .guard
            .try_lock()
            .map_err(|_| EngineError::MutationInProgress)?;
        guard.acknowledge_hold().map_err(EngineError::from)
    }

    fn apply_fresh_read(
        &self,
        fresh: FreshRead,
        expected_revision: SnapshotRevision,
    ) -> RefreshResult {
        let mut devices_error = None;
        let mut rules_error = None;
        let mut parameter_error = None;
        let mut fatal = None;
        let mut devices_ok = false;
        let mut rules_ok = false;
        let mut state = self.state.lock().unwrap();
        if state.snapshot_revision() != expected_revision {
            let revision = state.snapshot_revision();
            drop(state);
            *self.pending_offer.lock().unwrap() = None;
            let detail = "refresh superseded by concurrent state change".to_owned();
            return RefreshResult {
                devices_error: Some(detail.clone()),
                rules_error: Some(detail),
                parameter_error: None,
                fatal: None,
                snapshot_revision: revision,
            };
        }

        match fresh.devices {
            Ok(devices) => {
                state.replace_devices(devices);
                devices_ok = true;
            }
            Err(error) => {
                let detail = error.to_string();
                fatal = fatal.or_else(|| connection_failure(&error));
                state.mark_devices_stale(detail.clone());
                devices_error = Some(detail);
            }
        }
        match fresh.rules {
            Ok(rules) => {
                state.replace_rules(rules);
                rules_ok = true;
            }
            Err(error) => {
                let detail = error.to_string();
                fatal = fatal.or_else(|| connection_failure(&error));
                state.mark_rules_stale(detail.clone());
                rules_error = Some(detail);
            }
        }
        match fresh.parameter {
            Ok(parameter) => state.set_implicit_policy_target(parameter),
            Err(error) => {
                let detail = format!("ImplicitPolicyTarget: {error}");
                state.set_error(detail.clone());
                parameter_error = Some(detail);
            }
        }
        if devices_ok
            && rules_ok
            && let Some(analysis) = fresh.analysis
        {
            state.set_reject_analysis(analysis);
        }
        *self.pending_offer.lock().unwrap() = None;
        self.reconcile_hold(&state);
        let revision = state.snapshot_revision();
        drop(state);
        *self.last_connection_failure.lock().unwrap() = fatal.clone();
        RefreshResult {
            devices_error,
            rules_error,
            parameter_error,
            fatal,
            snapshot_revision: revision,
        }
    }

    fn reconcile_hold(&self, state: &ReadOnlyState) {
        let Ok(mut guard) = self.guard.try_lock() else {
            return;
        };
        let revision = guard
            .hold()
            .filter(|hold| !hold.is_reconciled())
            .map(|hold| hold.snapshot_revision());
        if let Some(revision) = revision
            && state.is_mutation_ready()
            && state.snapshot_revision() > revision
        {
            let _ = guard.mark_hold_reconciled(state);
        }
    }

    #[cfg(test)]
    pub(crate) fn replace_rules_for_test(&self, rules: Vec<RuleRecord>) {
        self.state.lock().unwrap().replace_rules_for_test(rules);
    }
}

async fn read_fresh<B: UsbGuardBackend>(backend: &B) -> FreshRead {
    let devices = backend.list_devices(&DeviceQuery::All).await;
    let rules = backend.list_rules("").await;
    let parameter = backend.get_parameter("ImplicitPolicyTarget").await;
    let analysis = match (&devices, &rules) {
        (Ok(devices), Ok(rules)) => {
            let rule_records: Vec<RuleRecord> = rules
                .iter()
                .map(|rule| RuleRecord::parse(rule.id, &rule.text))
                .collect();
            let device_ids: Vec<DeviceId> = devices.iter().map(|device| device.id).collect();
            Some(analyze_reject_impact(backend, &rule_records, &device_ids).await)
        }
        _ => None,
    };
    FreshRead {
        devices,
        rules,
        parameter,
        analysis,
    }
}

async fn query_rule_candidates<B: UsbGuardBackend>(
    backend: &B,
    selector_body: &str,
) -> Result<Vec<CandidateDevice>, BackendError> {
    let devices = backend
        .list_devices(&DeviceQuery::MatchSelector(selector_body.to_owned()))
        .await?;
    let candidates = devices
        .into_iter()
        .map(|raw| {
            let record = DeviceRecord::parse(raw.id, &raw.rule);
            (
                record.id,
                CandidateDevice {
                    device_id: record.id,
                    current_target: record.target,
                },
            )
        })
        .collect::<BTreeMap<_, _>>();
    Ok(candidates.into_values().collect())
}

fn connection_failure(error: &BackendError) -> Option<String> {
    match error {
        BackendError::Unavailable(detail)
        | BackendError::Timeout(detail)
        | BackendError::Subscription(detail) => Some(detail.clone()),
        _ => None,
    }
}
