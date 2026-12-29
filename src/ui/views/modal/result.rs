use ratatui::text::{Line, Span};

use crate::domain::action_guard::MutationOutcome;
use crate::domain::backend::{MutationFailure, MutationUncertainty};
use crate::domain::engine::EngineError;
use crate::ui::app::App;
use crate::ui::modal::{HoldFocus, HoldModal, OutcomeFocus, OutcomeModal};
use crate::ui::privacy::display_text;
use crate::ui::text::{format_age, sanitize};

use super::{button, field, heading};

pub(super) fn outcome_buttons(modal: &OutcomeModal, app: &App) -> Vec<Line<'static>> {
    let can_ack = modal.can_acknowledge(app.hold());
    let mut spans = vec![
        button(modal.focus == OutcomeFocus::Close, "Close", app.theme()),
        Span::raw("  "),
    ];
    let ack_label = if can_ack {
        "Acknowledge hold"
    } else {
        "Acknowledge (wait)"
    };
    spans.push(button(
        modal.focus == OutcomeFocus::Acknowledge,
        ack_label,
        app.theme(),
    ));
    vec![
        Line::from(spans),
        Line::from(
            "Left/Right or Tab focus | Shift+Tab reverse | Enter | Esc close | v reveal | PgUp/PgDn",
        ),
    ]
}

pub(super) fn hold_buttons(modal: &HoldModal, app: &App) -> Vec<Line<'static>> {
    let reconciled = app.hold().is_some_and(|hold| hold.is_reconciled());
    let mut spans = vec![
        button(modal.focus == HoldFocus::Close, "Close", app.theme()),
        Span::raw("  "),
    ];
    let ack_label = if reconciled {
        "Acknowledge hold"
    } else {
        "Acknowledge (wait)"
    };
    spans.push(button(
        modal.focus == HoldFocus::Acknowledge,
        ack_label,
        app.theme(),
    ));
    vec![
        Line::from(spans),
        Line::from(
            "Left/Right or Tab focus | Shift+Tab reverse | Enter | Esc close | v reveal | PgUp/PgDn",
        ),
    ]
}

pub(super) fn outcome_lines(app: &App, modal: &OutcomeModal) -> Vec<Line<'static>> {
    let mut lines = Vec::new();
    if let Some(context) = &modal.context {
        lines.push(field("Operation", sanitize(context, 160)));
    }
    if app.reveal_sensitive() {
        lines.push(Line::from(Span::styled(
            "SENSITIVE VALUES REVEALED for this view only (v to hide).",
            app.theme().danger(),
        )));
    }
    match &modal.result {
        Err(error) => lines.extend(error_lines(error, app.reveal_sensitive())),
        Ok(report) => lines.extend(report_lines(app, report)),
    }
    if let Some(hold) = app.hold() {
        lines.push(Line::from(""));
        lines.push(heading("Mutation hold".to_owned()));
        lines.push(field(
            "Operation ID",
            format!("#{}", hold.operation_id().get()),
        ));
        lines.push(field(
            "Reconciliation",
            if hold.is_reconciled() {
                "reconciled by fresh state; explicit acknowledgement required".to_owned()
            } else {
                "waiting for a complete fresh snapshot at a higher revision".to_owned()
            },
        ));
        lines.push(Line::from(
            "No automatic retry. New mutations remain blocked until acknowledgement.",
        ));
    }
    lines
}

fn error_lines(error: &EngineError, reveal: bool) -> Vec<Line<'static>> {
    vec![
        heading("Operation refused".to_owned()),
        Line::from("Nothing was sent by this request."),
        field("Reason", display_text(&error.to_string(), 300, reveal)),
        Line::from("No automatic retry."),
    ]
}

fn report_lines(app: &App, report: &crate::domain::engine::OperationReport) -> Vec<Line<'static>> {
    let reveal = app.reveal_sensitive();
    let mut lines = vec![heading(outcome_title(report.outcome))];
    lines.push(Line::from(outcome_explanation(report.outcome)));
    if let Some(failure) = &report.failure {
        lines.push(field("Failure", failure_text(failure, reveal)));
    }
    if let Some(ambiguity) = &report.ambiguity {
        lines.push(field("Uncertainty", ambiguity_text(ambiguity, reveal)));
    }
    lines.push(field(
        "Operation ID",
        format!("#{}", report.operation_id.get()),
    ));
    lines.push(field(
        "Snapshot revision",
        report.snapshot_revision.get().to_string(),
    ));
    if report.failure.is_none() && report.ambiguity.is_none() {
        lines.push(field(
            "Evidence",
            match report.outcome {
                MutationOutcome::ObservedApplied => {
                    "fresh snapshot matched expected identity and target"
                }
                MutationOutcome::RemovedObserved => {
                    "fresh rule list no longer contains the exact rule"
                }
                MutationOutcome::Conflict => "fresh snapshot contradicted the expected result",
                MutationOutcome::Accepted => "accepted reply only; observation unavailable",
                MutationOutcome::NotApplied => "explicitly not applied",
                MutationOutcome::OutcomeUnknown => {
                    "no definitive reply; delayed authorization may still apply"
                }
            }
            .to_owned(),
        ));
    }
    lines.push(Line::from(match report.outcome {
        MutationOutcome::RemovedObserved => {
            "Persistence unknown: the daemon may save policy; the removal is not labelled permanent."
        }
        _ => "Temporary device changes are not persistent. Permanent device actions stay disabled.",
    }));
    if app.reveal_sensitive() {
        lines.push(Line::from(
            "Reveal preference is on for this view; no revealed value is written to disk.",
        ));
    }
    lines
}

pub(super) fn hold_lines(app: &App) -> Vec<Line<'static>> {
    let Some(hold) = app.hold() else {
        return vec![Line::from("No mutation hold is active.")];
    };
    vec![
        heading("Mutation hold active".to_owned()),
        field("Operation ID", format!("#{}", hold.operation_id().get())),
        field("Connection generation", hold.generation().get().to_string()),
        field("Basis revision", hold.snapshot_revision().get().to_string()),
        field("Hold age", format_age(Some(hold.since()))),
        field(
            "Reconciled revision",
            hold.reconciled_revision()
                .map(|revision| revision.get().to_string())
                .unwrap_or_else(|| "not yet reconciled".to_owned()),
        ),
        Line::from(if hold.is_reconciled() {
            "A complete fresh state at a higher revision has been observed. Explicit acknowledgement releases the hold."
        } else {
            "Waiting for a complete fresh state at a higher revision. New mutations remain blocked."
        }),
        Line::from(
            "No automatic retry or silent hold clearing occurs. A delayed authorization may still apply.",
        ),
    ]
}

pub(super) fn outcome_title(outcome: MutationOutcome) -> String {
    match outcome {
        MutationOutcome::NotApplied => "NOT APPLIED",
        MutationOutcome::Accepted => "ACCEPTED, AWAITING RECONCILIATION",
        MutationOutcome::ObservedApplied => "OBSERVED APPLIED",
        MutationOutcome::RemovedObserved => "REMOVAL OBSERVED",
        MutationOutcome::Conflict => "CONFLICT",
        MutationOutcome::OutcomeUnknown => "OUTCOME UNKNOWN",
    }
    .to_owned()
}

pub(super) fn outcome_explanation(outcome: MutationOutcome) -> &'static str {
    match outcome {
        MutationOutcome::NotApplied => {
            "Nothing was sent, or the daemon or Polkit explicitly rejected the request. No retry."
        }
        MutationOutcome::Accepted => {
            "The daemon accepted the call, but a fresh snapshot could not confirm the result. Acceptance is not proof of applied state or persistence."
        }
        MutationOutcome::ObservedApplied => {
            "A fresh snapshot shows the expected temporary device target. This does not claim persistence."
        }
        MutationOutcome::RemovedObserved => {
            "A fresh rule list no longer contains the exact rule. Removal persistence is unknown."
        }
        MutationOutcome::Conflict => {
            "The fresh snapshot contradicted the expected result. No retry; review state and confirm again."
        }
        MutationOutcome::OutcomeUnknown => {
            "The mutation was dispatched but no definitive result exists. A delayed authorization may still apply it. No automatic retry; mutations remain blocked until reconciliation and acknowledgement."
        }
    }
}

pub(super) fn failure_text(failure: &MutationFailure, reveal: bool) -> String {
    match failure {
        MutationFailure::PermissionDenied(detail) => {
            format!(
                "Permission denied (explicit Polkit/D-Bus denial or no authentication agent): {}. If no prompt appeared in a TTY/SSH session, run `pkttyagent --process <rusbguard-tui-pid> --fallback` in another terminal, start with `--auth-agent auto` on a local TTY, or use a desktop Polkit agent; USBGuard D-Bus policy may also deny this caller.",
                display_text(detail, 200, reveal)
            )
        }
        MutationFailure::Rejected(detail) => {
            format!(
                "Rejected before applying: {}",
                display_text(detail, 200, reveal)
            )
        }
        MutationFailure::NotSent(detail) => {
            format!("Not sent: {}", display_text(detail, 200, reveal))
        }
    }
}

pub(super) fn ambiguity_text(ambiguity: &MutationUncertainty, reveal: bool) -> String {
    match ambiguity {
        MutationUncertainty::TimeoutAfterDispatch(detail) => {
            format!(
                "Timeout after dispatch: {}",
                display_text(detail, 200, reveal)
            )
        }
        MutationUncertainty::ConnectionLostAfterDispatch(detail) => {
            format!(
                "Connection lost after dispatch: {}",
                display_text(detail, 200, reveal)
            )
        }
        MutationUncertainty::AmbiguousReply(detail) => {
            format!("Ambiguous reply: {}", display_text(detail, 200, reveal))
        }
        MutationUncertainty::TransportAfterDispatch(detail) => {
            format!(
                "Transport failure after dispatch: {}",
                display_text(detail, 200, reveal)
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn permission_denied_includes_agent_guidance() {
        let text = failure_text(
            &MutationFailure::PermissionDenied("not authorized".to_owned()),
            false,
        );
        assert!(text.contains("Permission denied"));
        assert!(text.contains("pkttyagent --process"));
        assert!(text.contains("desktop Polkit agent"));
        assert!(text.contains("D-Bus policy may also deny"));
    }
}
