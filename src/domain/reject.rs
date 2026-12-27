use std::collections::BTreeMap;

use crate::domain::backend::{DeviceQuery, UsbGuardBackend};
use crate::domain::error::BackendError;
use crate::domain::identity::{DeviceId, RuleId};
use crate::domain::rule::RuleRecord;
use crate::domain::rule_syntax::PolicyTarget;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RejectImpact {
    Clear {
        checked_rule_ids: Vec<RuleId>,
    },
    Candidate {
        rule_ids: Vec<RuleId>,
    },
    Unknown {
        rule_ids: Vec<RuleId>,
        reason: String,
    },
}

impl RejectImpact {
    pub fn allows_allow_action(&self) -> bool {
        matches!(self, Self::Clear { .. })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RejectAnalysis {
    pub impacts: BTreeMap<DeviceId, RejectImpact>,
    pub candidates: BTreeMap<RuleId, Vec<DeviceId>>,
    pub failed_rule_ids: Vec<RuleId>,
    pub unparseable_rule_ids: Vec<RuleId>,
}

impl RejectAnalysis {
    pub fn all_probes_succeeded(&self) -> bool {
        self.failed_rule_ids.is_empty() && self.unparseable_rule_ids.is_empty()
    }

    pub fn impact_for(&self, device: DeviceId) -> Option<&RejectImpact> {
        self.impacts.get(&device)
    }

    pub fn allows_allow_for_device(&self, device: DeviceId) -> bool {
        self.impact_for(device)
            .is_some_and(RejectImpact::allows_allow_action)
    }
}

/// Ask USBGuard for attribute-level candidates of every reject rule.
///
/// This function never evaluates selector attributes or rule conditions. The
/// device manager's list query ignores conditions, so a candidate is a
/// deliberately conservative superset. Any failed or unparseable probe makes
/// every current device Unknown, which disables allow actions fail-safe.
pub async fn analyze_reject_impact<B: UsbGuardBackend>(
    backend: &B,
    rules: &[RuleRecord],
    device_ids: &[DeviceId],
) -> RejectAnalysis {
    let mut candidates = BTreeMap::new();
    let mut failed_rule_ids = Vec::new();
    let mut unparseable_rule_ids = Vec::new();
    let mut reject_rule_ids = Vec::new();

    for rule in rules {
        match rule.target {
            Some(PolicyTarget::Reject) => {
                reject_rule_ids.push(rule.id);
                let Some(selector) = &rule.selector else {
                    failed_rule_ids.push(rule.id);
                    continue;
                };
                match query_reject_candidates(backend, selector.body()).await {
                    Ok(devices) => {
                        candidates.insert(rule.id, devices);
                    }
                    Err(_) => failed_rule_ids.push(rule.id),
                }
            }
            Some(_) => {}
            None => {
                unparseable_rule_ids.push(rule.id);
            }
        }
    }

    let impacts = classify_impacts(
        device_ids,
        &reject_rule_ids,
        &candidates,
        &failed_rule_ids,
        &unparseable_rule_ids,
    );
    RejectAnalysis {
        impacts,
        candidates,
        failed_rule_ids,
        unparseable_rule_ids,
    }
}

async fn query_reject_candidates<B: UsbGuardBackend>(
    backend: &B,
    selector_body: &str,
) -> Result<Vec<DeviceId>, BackendError> {
    let mut devices = backend
        .list_devices(&DeviceQuery::MatchSelector(selector_body.to_owned()))
        .await?;
    devices.sort_by_key(|device| device.id);
    devices.dedup_by_key(|device| device.id);
    Ok(devices.into_iter().map(|device| device.id).collect())
}

fn classify_impacts(
    device_ids: &[DeviceId],
    reject_rule_ids: &[RuleId],
    candidates: &BTreeMap<RuleId, Vec<DeviceId>>,
    failed_rule_ids: &[RuleId],
    unparseable_rule_ids: &[RuleId],
) -> BTreeMap<DeviceId, RejectImpact> {
    let mut impacts = BTreeMap::new();
    if !failed_rule_ids.is_empty() || !unparseable_rule_ids.is_empty() {
        let mut rule_ids = failed_rule_ids.to_vec();
        rule_ids.extend(unparseable_rule_ids.iter().copied());
        let reason = "not every reject-rule selector could be evaluated".to_owned();
        for device in device_ids {
            impacts.insert(
                *device,
                RejectImpact::Unknown {
                    rule_ids: rule_ids.clone(),
                    reason: reason.clone(),
                },
            );
        }
        return impacts;
    }

    for device in device_ids {
        let candidate_rules: Vec<RuleId> = candidates
            .iter()
            .filter(|(_, devices)| devices.contains(device))
            .map(|(rule_id, _)| *rule_id)
            .collect();
        let impact = if candidate_rules.is_empty() {
            RejectImpact::Clear {
                checked_rule_ids: reject_rule_ids.to_vec(),
            }
        } else {
            RejectImpact::Candidate {
                rule_ids: candidate_rules,
            }
        };
        impacts.insert(*device, impact);
    }
    impacts
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;
    use std::sync::Mutex;

    use futures_util::stream;

    use super::*;
    use crate::domain::backend::{BackendEvent, BackendEventStream, RawDevice, RawRule};
    use crate::domain::rule::RuleRecord;

    struct FakeBackend {
        responses: Mutex<VecDeque<Result<Vec<RawDevice>, BackendError>>>,
        queries: Mutex<Vec<String>>,
    }

    impl UsbGuardBackend for FakeBackend {
        async fn list_devices(&self, query: &DeviceQuery) -> Result<Vec<RawDevice>, BackendError> {
            self.queries.lock().unwrap().push(format!("{query:?}"));
            self.responses
                .lock()
                .unwrap()
                .pop_front()
                .unwrap_or_else(|| Ok(Vec::new()))
        }

        async fn list_rules(&self, _label: &str) -> Result<Vec<RawRule>, BackendError> {
            Ok(Vec::new())
        }

        async fn get_parameter(&self, _name: &str) -> Result<String, BackendError> {
            Ok(String::new())
        }

        fn subscribe_events(&self) -> Result<BackendEventStream, BackendError> {
            Ok(Box::pin(stream::empty::<BackendEvent>()))
        }
    }

    #[tokio::test]
    async fn unconditional_reject_rule_marks_candidate_and_disables_allow() {
        let backend = FakeBackend {
            responses: Mutex::new(VecDeque::from([Ok(vec![RawDevice {
                id: DeviceId::new(4),
                rule: String::new(),
                metadata: None,
            }])])),
            queries: Mutex::new(Vec::new()),
        };
        let rules = vec![RuleRecord::parse(RuleId::new(9), "reject id 1:2")];
        let devices = vec![DeviceId::new(3), DeviceId::new(4)];
        let analysis = analyze_reject_impact(&backend, &rules, &devices).await;
        assert!(analysis.allows_allow_for_device(DeviceId::new(3)));
        assert!(!analysis.allows_allow_for_device(DeviceId::new(4)));
        assert_eq!(
            analysis.impact_for(DeviceId::new(4)),
            Some(&RejectImpact::Candidate {
                rule_ids: vec![RuleId::new(9)]
            })
        );
        assert_eq!(
            backend.queries.lock().unwrap().as_slice(),
            &["MatchSelector(\"id 1:2\")".to_owned()]
        );
    }

    #[tokio::test]
    async fn failed_probe_marks_every_device_unknown() {
        let backend = FakeBackend {
            responses: Mutex::new(VecDeque::from([Err(BackendError::Protocol(
                "reject query failed".to_owned(),
            ))])),
            queries: Mutex::new(Vec::new()),
        };
        let rules = vec![RuleRecord::parse(RuleId::new(9), "reject id 1:2")];
        let analysis =
            analyze_reject_impact(&backend, &rules, &[DeviceId::new(3), DeviceId::new(4)]).await;
        for device in [DeviceId::new(3), DeviceId::new(4)] {
            assert!(matches!(
                analysis.impact_for(device),
                Some(RejectImpact::Unknown { .. })
            ));
            assert!(!analysis.allows_allow_for_device(device));
        }
    }

    #[tokio::test]
    async fn unparseable_policy_rule_fails_safe() {
        let backend = FakeBackend {
            responses: Mutex::new(VecDeque::new()),
            queries: Mutex::new(Vec::new()),
        };
        let rules = vec![RuleRecord::parse(RuleId::new(9), "permit id 1:2")];
        let analysis = analyze_reject_impact(&backend, &rules, &[DeviceId::new(3)]).await;
        assert!(matches!(
            analysis.impact_for(DeviceId::new(3)),
            Some(RejectImpact::Unknown { .. })
        ));
    }

    #[tokio::test]
    async fn no_reject_rules_is_clear() {
        let backend = FakeBackend {
            responses: Mutex::new(VecDeque::new()),
            queries: Mutex::new(Vec::new()),
        };
        let rules = vec![RuleRecord::parse(RuleId::new(1), "allow name \"Keyboard\"")];
        let analysis = analyze_reject_impact(&backend, &rules, &[DeviceId::new(3)]).await;
        assert_eq!(
            analysis.impact_for(DeviceId::new(3)),
            Some(&RejectImpact::Clear {
                checked_rule_ids: vec![]
            })
        );
        assert!(analysis.allows_allow_for_device(DeviceId::new(3)));
    }
}
