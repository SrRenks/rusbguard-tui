use ratatui::widgets::{Block, Borders};

use crate::domain::ReadOnlyState;
use crate::domain::device::AuthorizationTarget;
use crate::domain::identity::DeviceId;
use crate::domain::reject::RejectImpact;
use crate::domain::rule_syntax::PolicyTarget;

pub mod device_details;
pub mod devices;
pub mod diagnostics;
pub mod events;
pub mod help;
pub mod modal;
pub mod rules;
pub mod topology;

pub fn panel(title: impl Into<String>) -> Block<'static> {
    Block::default().borders(Borders::ALL).title(title.into())
}

pub fn empty_panel(title: impl Into<String>, message: &str) -> Block<'static> {
    Block::default()
        .borders(Borders::ALL)
        .title(title.into())
        .title_bottom(message.to_owned())
}

pub fn target_text(target: Option<AuthorizationTarget>) -> &'static str {
    match target {
        Some(AuthorizationTarget::Allow) => "allow",
        Some(AuthorizationTarget::Block) => "block",
        Some(AuthorizationTarget::Reject) => "reject",
        None => "unknown",
    }
}

pub fn status_text(target: Option<AuthorizationTarget>) -> String {
    let marker = match target {
        Some(AuthorizationTarget::Allow) => "+",
        Some(AuthorizationTarget::Block) => "-",
        Some(AuthorizationTarget::Reject) => "x",
        None => "?",
    };
    format!("{marker} {}", target_text(target))
}

pub fn policy_target_text(target: PolicyTarget) -> &'static str {
    target.as_str()
}

pub fn reject_note(state: &ReadOnlyState, id: DeviceId) -> &'static str {
    let Some(analysis) = state.reject_analysis() else {
        return "pending";
    };
    match analysis.impact_for(id) {
        Some(RejectImpact::Clear { .. }) => "clear",
        Some(RejectImpact::Candidate { .. }) => "candidate",
        Some(RejectImpact::Unknown { .. }) => "unknown",
        None => "unknown",
    }
}

pub fn reject_detail(state: &ReadOnlyState, id: DeviceId) -> String {
    let Some(analysis) = state.reject_analysis() else {
        return "reject analysis pending or unavailable".to_owned();
    };
    match analysis.impact_for(id) {
        Some(RejectImpact::Clear { checked_rule_ids }) => {
            if checked_rule_ids.is_empty() {
                "clear (no reject rules checked)".to_owned()
            } else {
                format!(
                    "clear (checked reject rules: {})",
                    join_ids(checked_rule_ids)
                )
            }
        }
        Some(RejectImpact::Candidate { rule_ids }) => {
            format!("candidate reject rules: {}", join_ids(rule_ids))
        }
        Some(RejectImpact::Unknown { rule_ids, reason }) => format!(
            "reject impact unknown; rules: {}; reason: {}",
            join_ids(rule_ids),
            crate::ui::text::sanitize(reason, 120)
        ),
        None => "reject impact unavailable for this device".to_owned(),
    }
}

pub fn join_ids(ids: &[crate::domain::identity::RuleId]) -> String {
    if ids.is_empty() {
        "none".to_owned()
    } else {
        ids.iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join(", ")
    }
}
