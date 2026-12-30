use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Wrap};

use crate::domain::device::{AuthorizationTarget, DeviceRecord};
use crate::domain::identity::DeviceId;
use crate::domain::state::EventRecord;
use crate::domain::topology::{TopologyNode, TopologyNodeKind, TopologyOrigin};
use crate::ui::app::App;
use crate::ui::privacy::{MASK, display_text, masked_text};
use crate::ui::text::sanitize;
use crate::ui::views::{events::change_text, panel, reject_detail};

pub fn render(
    frame: &mut Frame,
    app: &App,
    area: Rect,
    device: Option<&DeviceRecord>,
    node: Option<&TopologyNode>,
) {
    let Some(device) = device else {
        let message = match node {
            Some(node) => node_lines(app, node),
            None => vec![Line::from("Select a device to inspect it.")],
        };
        let title = " Inspector (i toggle, PgUp/PgDn scroll) ";
        render_lines(frame, app, area, title, message);
        return;
    };
    let title = if app.reveal_sensitive() {
        " Inspector — device details | SENSITIVE VALUES REVEALED | PgUp/PgDn scroll "
    } else {
        " Inspector — device details (i/Esc toggle, PgUp/PgDn scroll) "
    };
    let lines = device_lines(app, device, node);
    render_lines(frame, app, area, title, lines);
}

fn render_lines(
    frame: &mut Frame,
    app: &App,
    area: Rect,
    title: &'static str,
    lines: Vec<Line<'static>>,
) {
    let scroll = app
        .inspector_scroll()
        .min(lines.len().saturating_sub(1) as u16);
    frame.render_widget(
        Paragraph::new(lines)
            .wrap(Wrap { trim: true })
            .scroll((scroll, 0))
            .block(panel(title)),
        area,
    );
}

fn device_lines(
    app: &App,
    device: &DeviceRecord,
    node: Option<&TopologyNode>,
) -> Vec<Line<'static>> {
    let mut lines = vec![heading("Identity".to_owned())];
    if app.reveal_sensitive() {
        lines.push(Line::from(Span::styled(
            "SENSITIVE VALUES REVEALED for this view (v to hide).",
            app.theme().danger(),
        )));
    }
    lines.extend([
        field("Source", "USBGuard D-Bus device rule".to_owned()),
        field("Session ID", device.id.to_string()),
        field("USBGuard target", target_status(device.target)),
        field(
            "Permanent actions",
            "disabled: persistence unverifiable; Shift+A/B shows manual warning".to_owned(),
        ),
    ]);
    lines.extend(identity_lines(app, device));
    lines.extend(connection_lines(app, device, node));
    lines.extend(interface_lines(app, device));
    lines.extend(power_lines(device));
    lines.extend(policy_lines(app, device));
    lines.extend(recent_events_lines(app, device.id));
    lines.push(Line::from(
        "Interfaces belong to this USB device; allow/block applies to the whole device. Interfaces have no separate action.",
    ));
    if let Some(error) = &device.parse_error {
        lines.push(Line::from(Span::styled(
            format!("Parse issue: {}", masked_text(error, 120)),
            app.theme().warning(),
        )));
    }
    lines.push(Line::from(
        "Session ID is not a persistent identity; serial, hashes and raw rules are masked by default. Metadata is read-only and never used for authorization.",
    ));
    lines
}

fn recent_events_lines(app: &App, device_id: DeviceId) -> Vec<Line<'static>> {
    let mut lines = vec![heading("Recent events".to_owned())];
    let events: Vec<&EventRecord> = app
        .state()
        .events()
        .iter()
        .rev()
        .filter(|event| event.device_id == Some(device_id))
        .take(4)
        .collect();
    if events.is_empty() {
        lines.push(Line::from("No events for this device in this session."));
        return lines;
    }
    let reveal = app.reveal_sensitive();
    for event in events {
        let mut parts = vec![
            format!("#{} {}", event.sequence, event.kind.as_str()),
            change_text(event),
        ];
        if let Some(rule_id) = event.rule_id {
            parts.push(format!("rule #{rule_id}"));
        }
        if let Some(detail) = event.detail.as_deref() {
            let detail = display_text(detail, 80, reveal);
            if !detail.trim().is_empty() {
                parts.push(detail);
            }
        }
        lines.push(Line::from(format!("  {}", parts.join(" | "))));
    }
    lines
}

fn identity_lines(app: &App, device: &DeviceRecord) -> Vec<Line<'static>> {
    let fingerprint = &device.fingerprint;
    let metadata = device.metadata.as_ref();
    let reveal = app.reveal_sensitive();
    let name = sanitize(&device.display_name(), 120);
    vec![
        field("Name", name),
        field(
            "Manufacturer",
            metadata_value(metadata.and_then(|value| value.manufacturer.as_deref())),
        ),
        field(
            "Product",
            metadata_value(metadata.and_then(|value| value.product.as_deref())),
        ),
        field("VID:PID", optional_usbguard(fingerprint.vid_pid.as_deref())),
        field(
            "Device class",
            metadata
                .and_then(|value| value.device_class.as_ref())
                .map(|class| sanitize(&class.label(), 120))
                .unwrap_or_else(|| "unavailable".to_owned()),
        ),
        field(
            "USB speed",
            metadata
                .and_then(|value| value.speed.as_deref())
                .map(|speed| {
                    if speed.is_empty() {
                        "empty".to_owned()
                    } else {
                        format!("{} Mbps", sanitize(speed, 32))
                    }
                })
                .unwrap_or_else(|| "unavailable".to_owned()),
        ),
        field(
            "Serial",
            secret_value(fingerprint.serial.as_deref(), reveal),
        ),
        field("Hash", hash_value(device, reveal)),
        field(
            "Parent hash",
            secret_value(fingerprint.parent_hash.as_deref(), reveal),
        ),
    ]
}

fn connection_lines(
    app: &App,
    device: &DeviceRecord,
    node: Option<&TopologyNode>,
) -> Vec<Line<'static>> {
    let fingerprint = &device.fingerprint;
    let metadata = device.metadata.as_ref();
    let placement = app.placement_for_device(device);
    let parent_summary = node
        .map(|node| parent_text(app, node))
        .unwrap_or_else(|| "topology unavailable".to_owned());
    let source = metadata
        .map(|value| value.source.as_str())
        .unwrap_or("not available");
    let note = metadata
        .and_then(|value| value.note.as_deref())
        .map(|note| format!(" ({})", sanitize(note, 140)))
        .unwrap_or_default();
    let mut lines = vec![
        heading("Topology and connection".to_owned()),
        field(
            "Node type",
            node.map(node_type_text)
                .unwrap_or_else(|| "not available".to_owned()),
        ),
        field(
            "Port path",
            optional_usbguard(fingerprint.via_port.as_deref()),
        ),
        field("Parent", parent_summary),
        field(
            "Upstream port",
            node.and_then(|node| node.port.as_deref())
                .map(|port| format!("port {port}"))
                .unwrap_or_else(|| "root hub or unavailable".to_owned()),
        ),
        field("Placement", placement.summary()),
        field("Placement evidence", placement.evidence()),
        field(
            "Downstream",
            node.map(|node| {
                if node.kind.is_hub() {
                    format!(
                        "{} downstream USBGuard device(s)",
                        node.descendant_device_count()
                    )
                } else {
                    "no downstream USB ports".to_owned()
                }
            })
            .unwrap_or_else(|| "unavailable".to_owned()),
        ),
        field(
            "Connect type",
            optional_usbguard(fingerprint.connect_type.as_deref()),
        ),
        field(
            "Kernel authorized",
            metadata
                .and_then(|value| value.kernel_authorized)
                .map(|value| if value { "yes" } else { "no" }.to_owned())
                .unwrap_or_else(|| "unavailable".to_owned()),
        ),
        field("Metadata source", format!("{source}{note}")),
    ];
    if let Some(node) = node
        && let Some(note) = &node.note
        && metadata.and_then(|value| value.note.as_deref()) != Some(note.as_str())
    {
        lines.push(field("Topology note", sanitize(note, 160)));
    }
    lines
}

fn interface_lines(app: &App, device: &DeviceRecord) -> Vec<Line<'static>> {
    let mut lines = vec![heading("Interfaces".to_owned())];
    let metadata = device.metadata.as_ref();
    let interfaces = metadata
        .map(|value| value.interfaces.as_slice())
        .unwrap_or(&[]);
    if interfaces.is_empty() {
        lines.push(Line::from(
            "Interface details unavailable from matched sysfs metadata.",
        ));
    } else {
        for interface in interfaces {
            let number = interface.number.as_deref().unwrap_or("?");
            lines.push(Line::from(format!(
                "  Interface {}: {}",
                sanitize(number, 16),
                sanitize(&interface.summary(), 160)
            )));
        }
    }
    let selectors = if device.fingerprint.interfaces.is_empty() {
        "not provided".to_owned()
    } else {
        sanitize(&device.fingerprint.interfaces.join(", "), 160)
    };
    lines.push(field("USBGuard interface selectors", selectors));
    lines.push(Line::from(if app.reveal_sensitive() {
        "Reveal is active only for sensitive fields; interface descriptors are not secrets."
    } else {
        "Interface descriptors are hardware class codes, not secrets; serials and hashes remain masked."
    }));
    lines
}

fn policy_lines(app: &App, device: &DeviceRecord) -> Vec<Line<'static>> {
    let reveal = app.reveal_sensitive();
    let rule_text = if reveal {
        sanitize(&device.raw_rule, 260)
    } else {
        masked_text(&device.raw_rule, 260)
    };
    vec![
        heading("USBGuard evaluation".to_owned()),
        field("Reject check", reject_detail(app.state(), device.id)),
        field(
            "Matching policy rule",
            "not exposed by USBGuard D-Bus; target is the evaluated result".to_owned(),
        ),
        field("Device rule", rule_text),
    ]
}

fn power_lines(device: &DeviceRecord) -> Vec<Line<'static>> {
    let runtime = device
        .metadata
        .as_ref()
        .and_then(|value| value.runtime_power.as_ref());
    vec![
        heading("Runtime power (read-only)".to_owned()),
        field(
            "Runtime PM",
            runtime
                .map(|value| sanitize(&value.summary(), 180))
                .unwrap_or_else(|| "unavailable".to_owned()),
        ),
    ]
}

fn node_lines(app: &App, node: &TopologyNode) -> Vec<Line<'static>> {
    let parent = parent_text(app, node);
    let mut lines = Vec::new();
    if app.reveal_sensitive() {
        lines.push(Line::from(Span::styled(
            "SENSITIVE VALUES REVEALED for this view (v to hide).",
            app.theme().danger(),
        )));
    }
    lines.extend([
        heading("Topology entry".to_owned()),
        field("Label", sanitize(&node.label, 120)),
        field("Path", sanitize(&node.path, 64)),
        field("Node type", node_type_text(node)),
        field("Parent", parent),
        field(
            "Upstream port",
            node.port
                .as_deref()
                .map(|port| format!("port {port}"))
                .unwrap_or_else(|| "root hub or unavailable".to_owned()),
        ),
        field(
            "Downstream",
            if node.kind.is_hub() {
                format!(
                    "{} downstream USBGuard device(s)",
                    node.descendant_device_count()
                )
            } else {
                "none".to_owned()
            },
        ),
        field("VID:PID", optional_usbguard(node.vid_pid.as_deref())),
    ]);
    if let Some(note) = &node.note {
        lines.push(field("Note", sanitize(note, 180)));
    }
    lines.push(Line::from(
        "Not a USBGuard device; no allow/block action is available here.",
    ));
    lines.push(Line::from(
        "Downstream devices remain individually selectable.",
    ));
    lines.push(Line::from(if app.reveal_sensitive() {
        "Sensitive reveal is active; this placeholder carries no sensitive identifiers."
    } else {
        "Sensitive values are masked by default."
    }));
    lines
}

fn heading(text: String) -> Line<'static> {
    Line::from(Span::styled(
        text,
        Style::new().add_modifier(Modifier::BOLD),
    ))
}

fn field<'a>(label: &'a str, value: String) -> Line<'a> {
    Line::from(vec![
        Span::styled(
            format!("{label}: "),
            Style::new().add_modifier(Modifier::DIM),
        ),
        Span::raw(value),
    ])
}

fn target_status(target: Option<AuthorizationTarget>) -> String {
    match target {
        Some(AuthorizationTarget::Allow) => {
            "allow — USBGuard authorizes this whole device".to_owned()
        }
        Some(AuthorizationTarget::Block) => {
            "block — USBGuard deauthorizes this whole device".to_owned()
        }
        Some(AuthorizationTarget::Reject) => {
            "reject — USBGuard removes this whole device".to_owned()
        }
        None => "unknown — USBGuard target unavailable".to_owned(),
    }
}

fn node_type_text(node: &TopologyNode) -> String {
    if node.origin == TopologyOrigin::Placeholder {
        return format!("{} placeholder (not a USBGuard device)", node.kind.label());
    }
    let mut parts = vec![node.kind.label().to_owned()];
    if node.kind == TopologyNodeKind::Composite {
        parts.push(format!("{} interfaces", node.interface_count));
    }
    if node.kind.is_hub() {
        parts.push("downstream ports present".to_owned());
    }
    parts.join(", ")
}

fn parent_text(app: &App, node: &TopologyNode) -> String {
    let Some(parent) = crate::domain::topology::parent_port(&node.path) else {
        return "none (root hub)".to_owned();
    };
    match app.topology().find_node(&parent) {
        Some(parent_node) => format!(
            "{parent} — {} [{}]",
            sanitize(&parent_node.label, 80),
            parent_node.kind.label()
        ),
        None => format!("{parent} (not in current USBGuard snapshot)"),
    }
}

fn optional_usbguard(value: Option<&str>) -> String {
    match value {
        None => "not provided".to_owned(),
        Some("") => "empty".to_owned(),
        Some(value) => sanitize(value, 120),
    }
}

fn metadata_value(value: Option<&str>) -> String {
    match value {
        None => "unavailable".to_owned(),
        Some("") => "empty".to_owned(),
        Some(value) => sanitize(value, 120),
    }
}

fn secret_value(value: Option<&str>, reveal: bool) -> String {
    match value {
        None => "not provided".to_owned(),
        Some("") => "empty".to_owned(),
        Some(secret) if reveal => sanitize(secret, 120),
        Some(_) => MASK.to_owned(),
    }
}

fn hash_value(device: &DeviceRecord, reveal: bool) -> String {
    let fingerprint = &device.fingerprint;
    match fingerprint.hash.as_deref() {
        None => "not provided".to_owned(),
        Some("") => "empty".to_owned(),
        Some(value) if reveal => {
            let validity = if fingerprint.has_valid_hash() {
                "valid format"
            } else {
                "unrecognized format"
            };
            format!("{} ({validity})", sanitize(value, 120))
        }
        Some(_) if fingerprint.has_valid_hash() => format!("{MASK} (valid format)"),
        Some(_) => format!("{MASK} (unrecognized format)"),
    }
}
