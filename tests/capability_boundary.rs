const UI_SOURCES: &[(&str, &str)] = &[
    ("ui/mod.rs", include_str!("../src/ui/mod.rs")),
    ("ui/app.rs", include_str!("../src/ui/app.rs")),
    ("ui/app/keys.rs", include_str!("../src/ui/app/keys.rs")),
    ("ui/app/events.rs", include_str!("../src/ui/app/events.rs")),
    (
        "ui/app/topology.rs",
        include_str!("../src/ui/app/topology.rs"),
    ),
    ("ui/modal.rs", include_str!("../src/ui/modal.rs")),
    ("ui/privacy.rs", include_str!("../src/ui/privacy.rs")),
    ("ui/render.rs", include_str!("../src/ui/render.rs")),
    ("ui/text.rs", include_str!("../src/ui/text.rs")),
    ("ui/views/mod.rs", include_str!("../src/ui/views/mod.rs")),
    (
        "ui/views/devices.rs",
        include_str!("../src/ui/views/devices.rs"),
    ),
    (
        "ui/views/device_details.rs",
        include_str!("../src/ui/views/device_details.rs"),
    ),
    (
        "ui/views/topology.rs",
        include_str!("../src/ui/views/topology.rs"),
    ),
    (
        "ui/views/events.rs",
        include_str!("../src/ui/views/events.rs"),
    ),
    (
        "ui/views/rules.rs",
        include_str!("../src/ui/views/rules.rs"),
    ),
    (
        "ui/views/diagnostics.rs",
        include_str!("../src/ui/views/diagnostics.rs"),
    ),
    (
        "ui/views/modal.rs",
        include_str!("../src/ui/views/modal.rs"),
    ),
    (
        "ui/views/modal/offer.rs",
        include_str!("../src/ui/views/modal/offer.rs"),
    ),
    (
        "ui/views/modal/permanent.rs",
        include_str!("../src/ui/views/modal/permanent.rs"),
    ),
    (
        "ui/views/modal/result.rs",
        include_str!("../src/ui/views/modal/result.rs"),
    ),
];

const FORBIDDEN_IN_UI: &[&str] = &[
    "UsbGuardMutationBackend",
    "VerifiedDeviceTarget",
    "VerifiedRuleTarget",
    "ConfirmedIntent",
    "ActionBasis",
    "ActionGuard",
    "DbusBackend",
    "apply_temporary_device_policy",
    "applyDevicePolicy",
    "removeRule",
    "remove_rule",
    "appendRule",
    "append_rule",
    "setParameter",
    "set_parameter",
    "WorkerHandle",
    "SysfsMetadataReader",
];

#[test]
fn tui_has_no_backend_handle_token_or_raw_mutation_capability() {
    for (name, source) in UI_SOURCES {
        for forbidden in FORBIDDEN_IN_UI {
            assert!(
                !source.contains(forbidden),
                "{name} contains forbidden capability symbol {forbidden}"
            );
        }
    }
}

#[test]
fn binary_terminal_sends_only_approved_worker_commands() {
    let terminal = include_str!("../src/terminal.rs");
    let allowed = [
        "WorkerCommand::Refresh",
        "WorkerCommand::Shutdown",
        "WorkerCommand::RequestDeviceOffer",
        "WorkerCommand::RequestRuleRemovalOffer",
        "WorkerCommand::ConfirmOffer",
        "WorkerCommand::AcknowledgeHold",
    ];
    for line in terminal
        .lines()
        .filter(|line| line.contains("WorkerCommand::"))
    {
        assert!(
            allowed.iter().any(|variant| line.contains(variant)),
            "unexpected worker command in terminal: {line}"
        );
    }
    for forbidden in [
        "UsbGuardMutationBackend",
        "VerifiedDeviceTarget",
        "VerifiedRuleTarget",
        "ConfirmedIntent",
        "ActionBasis",
        "ActionGuard",
        "DbusBackend",
        "apply_temporary_device_policy",
        "remove_rule",
        "appendRule",
        "setParameter",
    ] {
        assert!(
            !terminal.contains(forbidden),
            "terminal contains forbidden mutation symbol {forbidden}"
        );
    }
    let main = include_str!("../src/main.rs");
    assert!(main.contains("ensure_non_root"));
    assert!(!main.contains("appendRule"));
    assert!(!main.contains("setParameter"));
}
