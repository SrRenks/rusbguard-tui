use ratatui::style::Modifier;
use ratatui::text::{Line, Span};

use crate::domain::action_guard::DeviceAction;
use crate::ui::app::App;
use crate::ui::modal::PermanentWarningModal;
use crate::ui::text::sanitize;
use crate::ui::views::target_text;

use super::{button, field, heading};

pub(super) fn warning_lines(app: &App, modal: &PermanentWarningModal) -> Vec<Line<'static>> {
    let danger = app.theme().danger().add_modifier(Modifier::BOLD);
    let mut lines = vec![
        Line::from(Span::styled(
            "WARNING: PERMANENT POLICY CHANGE AT YOUR OWN RISK",
            danger,
        )),
        Line::from(Span::styled(
            "This screen does not execute anything. It shows an administrator command for the selected device.",
            app.theme().danger(),
        )),
        heading("Selected device".to_owned()),
        field("Action", format!("permanent {}", modal.action.as_str())),
        field("Device ID", modal.device_id.to_string()),
        field("Device", sanitize(&modal.device_label, 120)),
        field(
            "VID:PID",
            modal
                .vid_pid
                .as_deref()
                .map(|value| sanitize(value, 32))
                .unwrap_or_else(|| "not provided".to_owned()),
        ),
        field("Current target", target_text(modal.current_target)),
    ];
    if let Some(device) = app.state().device(modal.device_id) {
        lines.push(field(
            "Placement",
            app.placement_for_device(device).summary(),
        ));
    }
    lines.push(heading("USBGuard CLI version".to_owned()));
    lines.push(Line::from(modal.cli.summary()));
    if let Some(command) = &modal.command {
        lines.push(heading("Exact command for this device".to_owned()));
        lines.push(Line::from(Span::styled(
            format!("  {command}  "),
            app.theme().focus(),
        )));
        lines.push(Line::from(
            "Use this only with USBGuard IPC access. Review `usbguard list-rules` and back up the rules configuration first.",
        ));
    } else {
        lines.push(heading("Exact command withheld".to_owned()));
        lines.push(Line::from(Span::styled(
            "The command is shown only when the USBGuard CLI version is verified as 1.1.4, so its syntax cannot be confused with another version.",
            app.theme().warning(),
        )));
    }
    lines.extend([
        heading("Why rusbguard-tui does not run this".to_owned()),
        Line::from(
            "- USBGuard's permanent device-policy call is an upsert: it can modify or replace an existing matching rule.",
        ),
        Line::from(
            "- A save error can leave an in-memory policy change; persistence depends on daemon configuration not visible over D-Bus.",
        ),
        Line::from(
            "- A timeout can complete after delayed Polkit authorization, leaving an ambiguous persistent outcome.",
        ),
        Line::from(
            "- The append-rule option does not update active devices immediately, can be shadowed by earlier rules, shares the save and timeout limits, and has runtime-only rule IDs.",
        ),
        Line::from(
            "- The requested action therefore stays a manual administrator decision outside the guarded temporary-action flow.",
        ),
    ]);
    if modal.action == DeviceAction::Allow {
        lines.push(Line::from(
            "This command can allow a device to interact with the system. Verify the device identity before running it.",
        ));
    } else {
        lines.push(Line::from(
            "This command can block a device, including input or storage devices. Verify the device identity before running it.",
        ));
    }
    lines
}

pub(super) fn warning_footer(app: &App) -> Vec<Line<'static>> {
    vec![
        Line::from(vec![Span::raw(" "), button(true, "Back", app.theme())]),
        Line::from(
            "Esc/Enter: back | PgUp/PgDn or Up/Down scroll. No action was sent by rusbguard-tui.",
        ),
    ]
}
