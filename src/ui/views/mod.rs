use ratatui::widgets::{Block, Borders};

use crate::domain::ReadOnlyState;
use crate::domain::device::AuthorizationTarget;
use crate::domain::identity::DeviceId;
use crate::domain::reject::RejectImpact;
use crate::domain::rule_syntax::PolicyTarget;

pub mod devices;
pub mod diagnostics;
pub mod events;
pub mod rules;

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
