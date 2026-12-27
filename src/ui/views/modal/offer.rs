use std::time::Instant;

use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};

use crate::domain::action_guard::DeviceAction;
use crate::domain::engine::OfferSubject;
use crate::ui::app::App;
use crate::ui::modal::{OfferFocus, OfferModal};
use crate::ui::privacy::masked_text;
use crate::ui::text::sanitize;
use crate::ui::views::{join_ids, reject_detail, target_text};

use super::{button, field, heading, secret_text};

pub(super) fn offer_lines(app: &App, modal: &OfferModal) -> Vec<Line<'static>> {
    let now = Instant::now();
    let mut lines = vec![Line::from(Span::styled(
        format!(
            "Offer #{} expires in {}s.",
            modal.view.offer.id().get(),
            modal.remaining_seconds(now)
        ),
        Style::default().fg(Color::Yellow),
    ))];
    if app.reveal_sensitive() {
        lines.push(Line::from(Span::styled(
            "SENSITIVE VALUES REVEALED for this view only (v to hide).",
            Style::default().fg(Color::Red).add_modifier(Modifier::BOLD),
        )));
    }
    match &modal.view.subject {
        OfferSubject::Device {
            device_id,
            display_label,
            action,
            persistence,
            current_target,
            reject_impact,
            reject_candidates,
        } => {
            lines.extend(device_offer_lines(
                app,
                *device_id,
                display_label,
                *action,
                persistence.as_str(),
                *current_target,
            ));
            lines.push(field(
                "Reject impact",
                reject_detail(app.state(), *device_id),
            ));
            lines.push(Line::from(format!(
                "Offered reject impact: {}",
                impact_summary(reject_impact)
            )));
            lines.extend(other_reject_lines(app, reject_candidates));
        }
        OfferSubject::RuleRemoval {
            rule_id,
            position,
            candidate_devices,
        } => lines.extend(rule_offer_lines(
            app,
            *rule_id,
            *position,
            candidate_devices,
        )),
    }
    lines.push(Line::from(
        "Selector candidate sets do not evaluate rule conditions and are not policy predictions.",
    ));
    lines.push(Line::from(
        "Permanent device actions are disabled: persistence cannot be verified through USBGuard 1.1.4 D-Bus.",
    ));
    lines
}

fn device_offer_lines(
    app: &App,
    device_id: crate::domain::DeviceId,
    display_label: &str,
    action: DeviceAction,
    persistence: &str,
    current_target: crate::domain::AuthorizationTarget,
) -> Vec<Line<'static>> {
    let mut lines = vec![
        heading(format!(
            "Temporary {} on device #{}",
            action.as_str().to_ascii_uppercase(),
            device_id
        )),
        Line::from(format!(
            "Scope: {persistence} (current device session only; no policy rule is stored and the change is not persistent)."
        )),
        field(
            "Target device",
            format!("#{} {}", device_id, sanitize(display_label, 100)),
        ),
        field(
            "Target change",
            format!(
                "{} -> {}",
                target_text(Some(current_target)),
                action.as_str()
            ),
        ),
    ];
    lines.extend(scope_lines(app, device_id));
    if let Some(device) = app.state().device(device_id) {
        let fingerprint = &device.fingerprint;
        lines.push(field(
            "VID:PID / name",
            format!(
                "{} / {}",
                fingerprint
                    .vid_pid
                    .as_deref()
                    .map(|value| sanitize(value, 32))
                    .unwrap_or_else(|| "not provided".to_owned()),
                fingerprint
                    .name
                    .as_deref()
                    .map(|value| sanitize(value, 80))
                    .unwrap_or_else(|| "not provided".to_owned())
            ),
        ));
        lines.push(field(
            "Port / connect",
            format!(
                "{} / {}",
                fingerprint
                    .via_port
                    .as_deref()
                    .map(|value| sanitize(value, 32))
                    .unwrap_or_else(|| "not provided".to_owned()),
                fingerprint
                    .connect_type
                    .as_deref()
                    .map(|value| sanitize(value, 32))
                    .unwrap_or_else(|| "not provided".to_owned())
            ),
        ));
        lines.push(field(
            "Serial",
            secret_text(fingerprint.serial.as_deref(), app.reveal_sensitive()),
        ));
        lines.push(field(
            "Hash",
            secret_text(fingerprint.hash.as_deref(), app.reveal_sensitive()),
        ));
        lines.push(field(
            "Parent hash",
            secret_text(fingerprint.parent_hash.as_deref(), app.reveal_sensitive()),
        ));
    }
    lines.push(field(
        "ImplicitPolicyTarget",
        app.state()
            .implicit_policy_target()
            .map(|value| sanitize(value, 80))
            .unwrap_or_else(|| "unavailable".to_owned()),
    ));
    lines
}

fn scope_lines(app: &App, device_id: crate::domain::DeviceId) -> Vec<Line<'static>> {
    let Some(node) = app.topology().node_for_device(device_id) else {
        return vec![Line::from(
            "Scope: this USBGuard device only; interfaces share its authorization and have no separate action.",
        )];
    };
    if node.kind.is_hub() {
        let descendants: Vec<_> = node
            .descendants()
            .into_iter()
            .filter(|item| item.device_id.is_some())
            .collect();
        if descendants.is_empty() {
            return vec![Line::from(format!(
                "Scope: this {} only; no downstream devices are currently reported. Actions are not recursive.",
                node.kind.label()
            ))];
        }
        let preview = descendants
            .iter()
            .take(6)
            .map(|item| {
                format!(
                    "#{} {}",
                    item.device_id.expect("filtered device"),
                    sanitize(&item.label, 60)
                )
            })
            .collect::<Vec<_>>()
            .join(", ");
        let more = descendants.len().saturating_sub(6);
        let suffix = if more > 0 {
            format!(" (+{more} more)")
        } else {
            String::new()
        };
        return vec![
            Line::from(format!(
                "WARNING: this is a {}. Blocking it can disconnect {} downstream USBGuard device(s).",
                node.kind.label(),
                descendants.len()
            )),
            Line::from(
                "Actions apply to this device only; they are not recursive and do not select descendants.",
            ),
            Line::from(format!("Downstream: {preview}{suffix}")),
        ];
    }
    if node.kind == crate::domain::topology::TopologyNodeKind::Composite {
        return vec![Line::from(format!(
            "Scope: this composite device with {} interface(s); allow/block applies to the whole device. Interfaces have no separate action.",
            node.interface_count
        ))];
    }
    vec![Line::from(
        "Scope: this USB device only; interfaces share its authorization and have no separate action.",
    )]
}

fn rule_offer_lines(
    app: &App,
    rule_id: crate::domain::RuleId,
    position: usize,
    candidates: &[crate::domain::engine::CandidateDevice],
) -> Vec<Line<'static>> {
    let mut lines = vec![
        heading(format!(
            "Remove policy rule #{} (position {})",
            rule_id, position
        )),
        Line::from(
            "Scope: active policy removal. Persistence is UNKNOWN; the daemon may save the policy when configured.",
        ),
        Line::from(
            "Eligibility: session-added provenance only. Existing daemon rules with unknown provenance are not removable.",
        ),
    ];
    if let Some(rule) = app.state().rules().get(position) {
        let raw = if app.reveal_sensitive() {
            sanitize(&rule.raw_text, 300)
        } else {
            masked_text(&rule.raw_text, 300)
        };
        lines.push(field("Rule text", raw));
    }
    lines.push(Line::from(format!(
        "Candidate devices: {} (selector matches only; rule conditions are not evaluated).",
        candidates.len()
    )));
    if candidates.is_empty() {
        lines.push(Line::from(
            "No current candidate devices returned by the selector query.",
        ));
    }
    for candidate in candidates {
        let label = app
            .state()
            .device(candidate.device_id)
            .map(|device| sanitize(&device.display_label(), 80))
            .unwrap_or_else(|| "(not in current snapshot)".to_owned());
        lines.push(Line::from(format!(
            "  - device #{} target {} {}",
            candidate.device_id,
            target_text(candidate.current_target),
            label
        )));
    }
    lines.push(Line::from(
        "This candidate list does not prove the post-removal outcome; fresh reconciliation is authoritative.",
    ));
    lines
}

fn other_reject_lines(
    app: &App,
    candidates: &std::collections::BTreeMap<crate::domain::RuleId, Vec<crate::domain::DeviceId>>,
) -> Vec<Line<'static>> {
    let mut lines = vec![Line::from(
        "Other devices affected by reject-rule candidates:",
    )];
    let mut any = false;
    for (rule_id, device_ids) in candidates {
        for device_id in device_ids {
            any = true;
            let target = app
                .state()
                .device(*device_id)
                .and_then(|device| device.target);
            let label = app
                .state()
                .device(*device_id)
                .map(|device| sanitize(&device.display_label(), 80))
                .unwrap_or_else(|| "(not in current snapshot)".to_owned());
            lines.push(Line::from(format!(
                "  - reject rule #{} -> device #{} target {} {}",
                rule_id,
                device_id,
                target_text(target),
                label
            )));
        }
    }
    if !any {
        lines.push(Line::from("  none returned by reject-selector queries."));
    }
    lines.push(Line::from(
        "Affected devices are selector candidates only, not an exact condition evaluation.",
    ));
    lines
}

pub(super) fn offer_buttons(modal: &OfferModal) -> Vec<Line<'static>> {
    let mut spans = Vec::new();
    spans.push(button(modal.focus == OfferFocus::Cancel, "Cancel"));
    spans.push(Span::raw("  "));
    if let Some(rule_id) = modal.rule_id() {
        let input = format!("Rule ID: {}_ (need {})", modal.rule_input, rule_id);
        spans.push(if modal.focus == OfferFocus::RuleId {
            Span::styled(
                format!("[ {input} ]"),
                Style::default()
                    .fg(Color::Black)
                    .bg(Color::Cyan)
                    .add_modifier(Modifier::BOLD),
            )
        } else {
            Span::raw(format!("  {input}  "))
        });
        spans.push(Span::raw("  "));
    }
    let confirm_label = if modal.confirm_enabled() {
        "Confirm"
    } else {
        "Confirm (need ID)"
    };
    spans.push(button(modal.focus == OfferFocus::Confirm, confirm_label));
    vec![
        Line::from(spans),
        Line::from(
            "Left/Right or Tab focus | Shift+Tab reverse | Enter | Esc cancel | v reveal | PgUp/PgDn",
        ),
    ]
}

fn impact_summary(impact: &crate::domain::reject::RejectImpact) -> String {
    use crate::domain::reject::RejectImpact;
    match impact {
        RejectImpact::Clear { checked_rule_ids } => {
            format!("Clear (checked rules: {})", join_ids(checked_rule_ids))
        }
        RejectImpact::Candidate { rule_ids } => {
            format!("Candidate (rules: {})", join_ids(rule_ids))
        }
        RejectImpact::Unknown { rule_ids, reason } => format!(
            "Unknown (rules: {}; reason: {})",
            join_ids(rule_ids),
            sanitize(reason, 120)
        ),
    }
}
