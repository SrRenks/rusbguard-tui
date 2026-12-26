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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuleRecord {
    pub id: RuleId,
    pub raw_text: String,
    pub target: Option<PolicyTarget>,
    pub selector: Option<RuleSelector>,
    pub persistence: RulePersistence,
    pub parse_error: Option<String>,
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
            parse_error,
        }
    }

    pub fn is_reject(&self) -> bool {
        self.target == Some(PolicyTarget::Reject)
    }

    pub fn has_unparseable_target(&self) -> bool {
        self.target.is_none()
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
}
