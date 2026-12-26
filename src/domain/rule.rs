use std::fmt;

use crate::domain::error::RuleSyntaxError;
use crate::domain::identity::RuleId;
use crate::domain::rule_syntax::{PolicyTarget, RuleSelector};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RulePersistence {
    /// USBGuard does not report whether an existing rule is on disk.
    Unknown,
    Temporary,
    Permanent,
}

impl RulePersistence {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Unknown => "unknown",
            Self::Temporary => "temporary",
            Self::Permanent => "permanent",
        }
    }
}

/// Opaque proof that this process created a rule during its lifetime.
///
/// There is intentionally no production constructor. A future rule-adding
/// operation must mint this proof at the point where it records the added
/// rule; existing daemon rules always carry `RuleProvenance::Unknown`.
///
/// External code cannot construct a session-added provenance:
/// ```compile_fail
/// use usbguard_tui_rs::domain::rule::{
///     RulePersistence, RuleProvenance, SessionRuleOrigin,
/// };
/// let _ = RuleProvenance::SessionAdded {
///     scope: RulePersistence::Temporary,
///     origin: SessionRuleOrigin { _private: () },
/// };
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SessionRuleOrigin {
    _private: (),
}

impl SessionRuleOrigin {
    #[cfg(test)]
    pub(crate) fn for_test() -> Self {
        Self { _private: () }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuleProvenance {
    Unknown,
    SessionAdded {
        scope: RulePersistence,
        origin: SessionRuleOrigin,
    },
}

impl RuleProvenance {
    pub const fn is_session_added(self) -> bool {
        matches!(self, Self::SessionAdded { .. })
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct RuleRecord {
    pub id: RuleId,
    pub raw_text: String,
    pub target: Option<PolicyTarget>,
    pub selector: Option<RuleSelector>,
    pub persistence: RulePersistence,
    provenance: RuleProvenance,
    pub parse_error: Option<String>,
}

impl fmt::Debug for RuleRecord {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("RuleRecord")
            .field("id", &self.id)
            .field("target", &self.target)
            .field("persistence", &self.persistence)
            .field("provenance", &self.provenance)
            .field("parse_error", &self.parse_error)
            .field("raw_text", &"<redacted>")
            .finish()
    }
}

impl RuleRecord {
    pub fn parse(id: RuleId, raw_text: &str) -> Self {
        let (target, selector, parse_error) = match parse_rule_target(raw_text) {
            Ok((target, selector)) => (Some(target), Some(selector), None),
            Err(error) => (None, None, Some(error.to_string())),
        };
        Self {
            id,
            raw_text: raw_text.to_owned(),
            target,
            selector,
            persistence: RulePersistence::Unknown,
            provenance: RuleProvenance::Unknown,
            parse_error,
        }
    }

    pub const fn provenance(&self) -> RuleProvenance {
        self.provenance
    }

    pub const fn is_session_added(&self) -> bool {
        self.provenance.is_session_added()
    }

    pub(crate) fn preserve_provenance_from(&mut self, previous: &Self) {
        if self.id == previous.id && self.raw_text == previous.raw_text {
            self.provenance = previous.provenance;
            self.persistence = previous.persistence;
        }
    }

    pub fn is_reject(&self) -> bool {
        self.target == Some(PolicyTarget::Reject)
    }

    pub fn has_unparseable_target(&self) -> bool {
        self.target.is_none()
    }

    #[cfg(test)]
    pub(crate) fn session_added_for_test(
        id: RuleId,
        raw_text: &str,
        persistence: RulePersistence,
    ) -> Self {
        let mut rule = Self::parse(id, raw_text);
        rule.persistence = persistence;
        rule.provenance = RuleProvenance::SessionAdded {
            scope: persistence,
            origin: SessionRuleOrigin::for_test(),
        };
        rule
    }
}

fn parse_rule_target(raw_text: &str) -> Result<(PolicyTarget, RuleSelector), RuleSyntaxError> {
    let selector = RuleSelector::from_rule_text(raw_text)?;
    Ok((selector.target(), selector))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn existing_rule_persistence_is_unknown() {
        let rule = RuleRecord::parse(RuleId::new(1), "allow name \"Keyboard\"");
        assert_eq!(rule.persistence, RulePersistence::Unknown);
        assert_eq!(rule.target, Some(PolicyTarget::Allow));
    }

    #[test]
    fn reject_rule_can_be_identified_without_evaluating_conditions() {
        let rule = RuleRecord::parse(
            RuleId::new(2),
            "reject id 7777:8888 if allowed-matches(name \"x\")",
        );
        assert!(rule.is_reject());
        assert!(rule.selector.is_some());
    }

    #[test]
    fn unparseable_rule_is_not_assumed_safe() {
        let rule = RuleRecord::parse(RuleId::new(3), "permit id 1:2");
        assert!(rule.has_unparseable_target());
        assert!(rule.parse_error.is_some());
    }

    #[test]
    fn debug_redacts_raw_rule_text_and_provenance_starts_unknown() {
        let rule = RuleRecord::parse(
            RuleId::new(4),
            "allow id 1:2 serial \"SERIAL-SECRET\" hash \"HASH-SECRET\" name \"Keyboard\"",
        );
        let debug = format!("{rule:?}");
        assert!(!debug.contains("SERIAL-SECRET"));
        assert!(!debug.contains("HASH-SECRET"));
        assert!(debug.contains("<redacted>"));
        assert_eq!(rule.provenance(), RuleProvenance::Unknown);
        assert!(!rule.is_session_added());
    }
}
