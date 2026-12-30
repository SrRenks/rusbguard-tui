use std::collections::BTreeMap;

use super::*;

fn vars(entries: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
    let map: BTreeMap<String, String> = entries
        .iter()
        .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
        .collect();
    move |key| map.get(key).cloned()
}

#[test]
fn color_policy_parses_and_rejects_unknown_values() {
    assert_eq!(ColorPolicy::parse("auto"), Ok(ColorPolicy::Auto));
    assert_eq!(ColorPolicy::parse("never"), Ok(ColorPolicy::Never));
    assert_eq!(ColorPolicy::parse("always"), Ok(ColorPolicy::Always));
    assert_eq!(ColorPolicy::parse("16"), Ok(ColorPolicy::Ansi16));
    assert_eq!(ColorPolicy::parse("256"), Ok(ColorPolicy::Ansi256));
    assert_eq!(ColorPolicy::parse("truecolor"), Ok(ColorPolicy::TrueColor));
    assert!(ColorPolicy::parse("rgb").is_err());
}

#[test]
fn auto_detection_respects_no_color_dumb_term_and_capabilities() {
    let no_color = vars(&[("TERM", "xterm-256color"), ("NO_COLOR", "1")]);
    assert_eq!(
        detect_mode_from(ColorPolicy::Auto, &no_color, true),
        ColorMode::None
    );
    let empty_no_color = vars(&[("TERM", "xterm-256color"), ("NO_COLOR", "")]);
    assert_eq!(
        detect_mode_from(ColorPolicy::Auto, &empty_no_color, true),
        ColorMode::Ansi256
    );
    let dumb = vars(&[("TERM", "dumb")]);
    assert_eq!(
        detect_mode_from(ColorPolicy::Auto, &dumb, true),
        ColorMode::None
    );
    let tty_256 = vars(&[("TERM", "xterm-256color")]);
    assert_eq!(
        detect_mode_from(ColorPolicy::Auto, &tty_256, true),
        ColorMode::Ansi256
    );
    let truecolor = vars(&[("TERM", "xterm-256color"), ("COLORTERM", "truecolor")]);
    assert_eq!(
        detect_mode_from(ColorPolicy::Auto, &truecolor, true),
        ColorMode::TrueColor
    );
    let ansi16 = vars(&[("TERM", "linux")]);
    assert_eq!(
        detect_mode_from(ColorPolicy::Auto, &ansi16, true),
        ColorMode::Ansi16
    );
    let unknown = vars(&[("TERM", "some-future-terminal")]);
    assert_eq!(
        detect_mode_from(ColorPolicy::Auto, &unknown, true),
        ColorMode::Ansi16
    );
    let non_tty = vars(&[("TERM", "xterm-256color")]);
    assert_eq!(
        detect_mode_from(ColorPolicy::Auto, &non_tty, false),
        ColorMode::None
    );
}

#[test]
fn explicit_policy_overrides_no_color_and_terminal_detection() {
    let disabled = vars(&[("TERM", "dumb"), ("NO_COLOR", "1")]);
    assert_eq!(
        detect_mode_from(ColorPolicy::Always, &disabled, false),
        ColorMode::Ansi16
    );
    assert_eq!(
        detect_mode_from(ColorPolicy::Ansi16, &disabled, false),
        ColorMode::Ansi16
    );
    assert_eq!(
        detect_mode_from(ColorPolicy::Ansi256, &disabled, false),
        ColorMode::Ansi256
    );
    assert_eq!(
        detect_mode_from(ColorPolicy::TrueColor, &disabled, false),
        ColorMode::TrueColor
    );
    assert_eq!(
        detect_mode_from(ColorPolicy::Never, &disabled, true),
        ColorMode::None
    );
}

#[test]
fn no_color_theme_uses_modifiers_only_and_semantic_color_uses_ansi_names() {
    let none = Theme::from_mode(ColorMode::None);
    assert!(!none.color_enabled());
    for style in [
        none.accent(),
        none.success(),
        none.warning(),
        none.danger(),
        none.target(Some(AuthorizationTarget::Allow)),
        none.heading(),
        none.section(),
        none.freshness(true),
        none.freshness(false),
    ] {
        assert!(style.fg.is_none());
        assert!(style.bg.is_none());
        assert!(style.add_modifier.contains(Modifier::BOLD));
    }
    let ansi = Theme::from_mode(ColorMode::Ansi16);
    assert!(ansi.color_enabled());
    assert_eq!(ansi.success().fg, Some(Color::Green));
    assert_eq!(ansi.warning().fg, Some(Color::Yellow));
    assert_eq!(ansi.danger().fg, Some(Color::Red));
    assert_eq!(ansi.accent().fg, Some(Color::Cyan));
    assert_eq!(ansi.heading().fg, Some(Color::Cyan));
    assert!(ansi.heading().add_modifier.contains(Modifier::BOLD));
    assert_eq!(ansi.section().fg, Some(Color::Cyan));
    assert_eq!(ansi.field_label().fg, Some(Color::Cyan));
    assert_eq!(ansi.label().fg, Some(Color::Cyan));
    assert_eq!(ansi.freshness(true).fg, Some(Color::Green));
    assert_eq!(ansi.freshness(false).fg, Some(Color::Yellow));
    assert_eq!(
        ansi.policy_target(Some(crate::domain::rule_syntax::PolicyTarget::Allow))
            .fg,
        Some(Color::Green)
    );
    assert_eq!(
        ansi.policy_target(Some(crate::domain::rule_syntax::PolicyTarget::Reject))
            .fg,
        Some(Color::Red)
    );
    assert_eq!(
        ansi.policy_target(Some(crate::domain::rule_syntax::PolicyTarget::Match))
            .fg,
        Some(Color::Cyan)
    );
    assert_eq!(ansi.policy_target(None).fg, Some(Color::Yellow));
    assert_eq!(none.field_label().fg, None);
    assert!(none.field_label().add_modifier.contains(Modifier::DIM));
    assert!(ansi.selection().fg.is_none());
    assert!(ansi.selection().add_modifier.contains(Modifier::REVERSED));
    assert!(!matches!(ansi.success().fg, Some(Color::Rgb(_, _, _))));
    assert_eq!(
        ansi.placement(PlacementExposure::External).fg,
        Some(Color::Green)
    );
    assert_eq!(
        ansi.placement(PlacementExposure::Internal).fg,
        Some(Color::Magenta)
    );
    assert_eq!(
        ansi.placement(PlacementExposure::Unknown).fg,
        Some(Color::Yellow)
    );
    assert!(ansi.placement(PlacementExposure::RootHub).fg.is_none());
    assert!(
        ansi.placement(PlacementExposure::External)
            .add_modifier
            .contains(Modifier::BOLD)
    );
    assert!(
        ansi.placement(PlacementExposure::Internal)
            .add_modifier
            .contains(Modifier::BOLD)
    );
    assert!(
        none.placement(PlacementExposure::External)
            .add_modifier
            .contains(Modifier::BOLD)
    );
    assert!(
        none.placement(PlacementExposure::RootHub)
            .add_modifier
            .contains(Modifier::DIM)
    );
    assert_eq!(ansi.help_section().fg, Some(Color::Cyan));
    assert_eq!(ansi.help_key().fg, Some(Color::Yellow));
    assert!(ansi.help_section().add_modifier.contains(Modifier::BOLD));
    assert!(ansi.help_key().add_modifier.contains(Modifier::BOLD));
    assert!(none.help_key().add_modifier.contains(Modifier::BOLD));
}
