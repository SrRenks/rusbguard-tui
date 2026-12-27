use std::fmt;

use crate::domain::error::RuleSyntaxError;
use crate::domain::identity::{DeviceFingerprint, DeviceId, is_valid_device_hash};
use crate::domain::metadata::DeviceMetadata;
use crate::domain::rule_syntax::{Token, tokenize};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuthorizationTarget {
    Allow,
    Block,
    Reject,
}

impl AuthorizationTarget {
    pub fn from_word(word: &str) -> Option<Self> {
        match word {
            "allow" => Some(Self::Allow),
            "block" => Some(Self::Block),
            "reject" => Some(Self::Reject),
            _ => None,
        }
    }

    pub fn from_number(number: u32) -> Option<Self> {
        match number {
            0 => Some(Self::Allow),
            1 => Some(Self::Block),
            2 => Some(Self::Reject),
            _ => None,
        }
    }

    pub const fn as_number(self) -> u32 {
        match self {
            Self::Allow => 0,
            Self::Block => 1,
            Self::Reject => 2,
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Allow => "allow",
            Self::Block => "block",
            Self::Reject => "reject",
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct DeviceRecord {
    pub id: DeviceId,
    pub raw_rule: String,
    pub target: Option<AuthorizationTarget>,
    pub fingerprint: DeviceFingerprint,
    /// Display-only metadata; never used for authorization or identity checks.
    pub metadata: Option<DeviceMetadata>,
    pub parse_error: Option<String>,
}

impl fmt::Debug for DeviceRecord {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("DeviceRecord")
            .field("id", &self.id)
            .field("target", &self.target)
            .field("fingerprint", &self.fingerprint)
            .field("metadata", &self.metadata)
            .field("parse_error", &self.parse_error)
            .field("raw_rule", &"<redacted>")
            .finish()
    }
}

impl DeviceRecord {
    pub fn parse(id: DeviceId, raw_rule: &str) -> Self {
        match parse_device_rule(raw_rule) {
            Ok((target, fingerprint)) => Self {
                id,
                raw_rule: raw_rule.to_owned(),
                target: Some(target),
                fingerprint,
                metadata: None,
                parse_error: None,
            },
            Err(error) => Self {
                id,
                raw_rule: raw_rule.to_owned(),
                target: None,
                fingerprint: DeviceFingerprint::default(),
                metadata: None,
                parse_error: Some(error.to_string()),
            },
        }
    }

    pub fn is_complete(&self) -> bool {
        self.parse_error.is_none() && self.target.is_some() && self.fingerprint.vid_pid.is_some()
    }

    pub fn with_metadata(mut self, metadata: Option<DeviceMetadata>) -> Self {
        self.metadata = metadata;
        self
    }

    /// Product-oriented display name, with the sysfs manufacturer prefix when
    /// it adds information and the USBGuard name is present.
    pub fn display_name(&self) -> String {
        let name = self
            .fingerprint
            .name
            .as_deref()
            .filter(|value| !value.is_empty())
            .or_else(|| {
                self.metadata
                    .as_ref()
                    .and_then(|metadata| metadata.product.as_deref())
                    .filter(|value| !value.is_empty())
            })
            .unwrap_or("Unknown device");
        let manufacturer = self
            .metadata
            .as_ref()
            .and_then(|metadata| metadata.manufacturer.as_deref())
            .map(str::trim)
            .filter(|value| !value.is_empty());
        let Some(manufacturer) = manufacturer else {
            return name.to_owned();
        };
        if name
            .to_ascii_lowercase()
            .starts_with(&manufacturer.to_ascii_lowercase())
        {
            name.to_owned()
        } else {
            format!("{manufacturer} {name}")
        }
    }

    pub fn display_label(&self) -> String {
        let name = self.display_name();
        match self.fingerprint.vid_pid.as_deref() {
            Some(vid_pid) => format!("{name} ({vid_pid})"),
            None => name,
        }
    }

    pub fn has_valid_device_hash(&self) -> bool {
        self.fingerprint.has_valid_hash()
    }
}

pub fn parse_device_rule(
    raw_rule: &str,
) -> Result<(AuthorizationTarget, DeviceFingerprint), RuleSyntaxError> {
    let tokens = tokenize(raw_rule)?;
    if tokens.is_empty() {
        return Err(RuleSyntaxError::EmptyRule);
    }
    let mut index = 0;
    let target_word = take_word(&tokens, &mut index)?;
    let target = AuthorizationTarget::from_word(&target_word)
        .ok_or_else(|| RuleSyntaxError::UnknownTarget(target_word.clone()))?;
    let mut fingerprint = DeviceFingerprint::default();
    while index < tokens.len() {
        let field = take_word(&tokens, &mut index)?;
        read_field(&tokens, &mut index, &field, &mut fingerprint)?;
    }
    if fingerprint.vid_pid.is_none() {
        return Err(RuleSyntaxError::MissingField("id"));
    }
    Ok((target, fingerprint))
}

fn read_field(
    tokens: &[Token],
    index: &mut usize,
    field: &str,
    fingerprint: &mut DeviceFingerprint,
) -> Result<(), RuleSyntaxError> {
    match field {
        "id" => fingerprint.vid_pid = Some(take_value(tokens, index, field)?),
        "serial" => fingerprint.serial = Some(take_value(tokens, index, field)?),
        "name" => fingerprint.name = Some(take_value(tokens, index, field)?),
        "hash" => fingerprint.hash = Some(take_value(tokens, index, field)?),
        "parent-hash" => {
            fingerprint.parent_hash = Some(take_value(tokens, index, field)?);
        }
        "via-port" => fingerprint.via_port = Some(take_value(tokens, index, field)?),
        "with-connect-type" => {
            fingerprint.connect_type = Some(take_value(tokens, index, field)?);
        }
        "with-interface" => {
            fingerprint.interfaces.push(take_interface(tokens, index)?);
        }
        "if" => return Err(RuleSyntaxError::UnsupportedField("if".to_owned())),
        other => return Err(RuleSyntaxError::UnsupportedField(other.to_owned())),
    }
    Ok(())
}

fn take_word(tokens: &[Token], index: &mut usize) -> Result<String, RuleSyntaxError> {
    let token = tokens
        .get(*index)
        .ok_or_else(|| RuleSyntaxError::MissingValue("field".to_owned()))?;
    *index += 1;
    match token {
        Token::Word(value) => Ok(value.clone()),
        other => Err(RuleSyntaxError::ExpectedWord(other.display())),
    }
}

fn take_value(tokens: &[Token], index: &mut usize, field: &str) -> Result<String, RuleSyntaxError> {
    let token = tokens
        .get(*index)
        .ok_or_else(|| RuleSyntaxError::MissingValue(field.to_owned()))?;
    *index += 1;
    match token {
        Token::Word(value) | Token::Quoted(value) => Ok(value.clone()),
        other => Err(RuleSyntaxError::UnexpectedToken(other.display())),
    }
}

fn take_interface(tokens: &[Token], index: &mut usize) -> Result<String, RuleSyntaxError> {
    let first = tokens
        .get(*index)
        .ok_or_else(|| RuleSyntaxError::MissingValue("with-interface".to_owned()))?
        .clone();
    *index += 1;
    match first {
        Token::Word(word) if is_set_operator(&word) => {
            let values = take_set(tokens, index)?;
            Ok(format!("{word} {{ {} }}", values.join(" ")))
        }
        Token::LeftBrace => {
            let values = take_set_values(tokens, index)?;
            Ok(format!("{{ {} }}", values.join(" ")))
        }
        Token::Word(value) | Token::Quoted(value) => Ok(value),
        other => Err(RuleSyntaxError::UnexpectedToken(other.display())),
    }
}

fn take_set(tokens: &[Token], index: &mut usize) -> Result<Vec<String>, RuleSyntaxError> {
    match tokens.get(*index) {
        Some(Token::LeftBrace) => {
            *index += 1;
        }
        Some(other) => return Err(RuleSyntaxError::UnexpectedToken(other.display())),
        None => return Err(RuleSyntaxError::UnterminatedSet),
    }
    take_set_values(tokens, index)
}

fn take_set_values(tokens: &[Token], index: &mut usize) -> Result<Vec<String>, RuleSyntaxError> {
    let mut values = Vec::new();
    while let Some(token) = tokens.get(*index) {
        *index += 1;
        match token {
            Token::RightBrace => return Ok(values),
            Token::Word(value) | Token::Quoted(value) => values.push(value.clone()),
            Token::LeftBrace => return Err(RuleSyntaxError::UnterminatedSet),
        }
    }
    Err(RuleSyntaxError::UnterminatedSet)
}

fn is_set_operator(word: &str) -> bool {
    matches!(
        word,
        "one-of" | "all-of" | "none-of" | "equals" | "equals-ordered" | "match" | "match-all"
    )
}

pub fn validate_device_hash(value: &str) -> bool {
    is_valid_device_hash(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_rule() -> &'static str {
        "block id 1d6b:0002 serial \"SYNTHETIC-ROOT-SERIAL\" name \"Fake Root Hub\" \
         hash \"0123456789abcdef0123456789abcdef\" parent-hash \"root\" \
         via-port \"usb1\" with-interface 09:00:00 with-connect-type \"hardwired\""
    }

    #[test]
    fn authorization_target_numbers_roundtrip() {
        for target in [
            AuthorizationTarget::Allow,
            AuthorizationTarget::Block,
            AuthorizationTarget::Reject,
        ] {
            assert_eq!(
                AuthorizationTarget::from_number(target.as_number()),
                Some(target)
            );
        }
    }

    #[test]
    fn parses_canonical_device_rule() {
        let record = DeviceRecord::parse(DeviceId::new(7), sample_rule());
        assert!(record.is_complete());
        assert_eq!(record.target, Some(AuthorizationTarget::Block));
        assert_eq!(record.fingerprint.vid_pid.as_deref(), Some("1d6b:0002"));
        assert_eq!(record.fingerprint.name.as_deref(), Some("Fake Root Hub"));
        assert_eq!(
            record.fingerprint.serial.as_deref(),
            Some("SYNTHETIC-ROOT-SERIAL")
        );
        assert_eq!(record.fingerprint.via_port.as_deref(), Some("usb1"));
        assert_eq!(record.fingerprint.interfaces, vec!["09:00:00"]);
        assert!(record.has_valid_device_hash());
    }

    #[test]
    fn supports_escaped_quoted_values_and_missing_optional_fields() {
        let rule = "allow id 7777:8888 name \"ACME \\\"Drive\\\" \\\\ v2\"";
        let record = DeviceRecord::parse(DeviceId::new(1), rule);
        assert!(record.is_complete());
        assert_eq!(
            record.fingerprint.name.as_deref(),
            Some("ACME \"Drive\" \\ v2")
        );
        assert!(record.fingerprint.serial.is_none());
        assert!(!record.has_valid_device_hash());
    }

    #[test]
    fn parses_interface_sets_without_evaluating_them() {
        let rule = "allow id 1d6b:0002 with-interface one-of { 03:00:00 08:06:50 }";
        let record = DeviceRecord::parse(DeviceId::new(2), rule);
        assert!(record.is_complete());
        assert_eq!(
            record.fingerprint.interfaces,
            vec!["one-of { 03:00:00 08:06:50 }"]
        );
    }

    #[test]
    fn malformed_rules_remain_unknown_and_keep_raw_text() {
        let record = DeviceRecord::parse(DeviceId::new(3), "allow id 1:2 unexpected-field");
        assert!(!record.is_complete());
        assert_eq!(record.target, None);
        assert!(record.parse_error.is_some());
        assert_eq!(record.raw_rule, "allow id 1:2 unexpected-field");
    }

    #[test]
    fn parse_errors_do_not_embed_offending_tokens() {
        let record = DeviceRecord::parse(
            DeviceId::new(4),
            "allow id 1:2 with-interface serial \"SERIAL-SECRET\"",
        );
        let error = record.parse_error.clone().unwrap();
        assert!(!error.contains("SERIAL-SECRET"));
        assert!(!format!("{record:?}").contains("SERIAL-SECRET"));
    }

    #[test]
    fn rejects_invalid_target_and_missing_id() {
        assert!(
            DeviceRecord::parse(DeviceId::new(1), "deny id 1:2")
                .target
                .is_none()
        );
        assert!(
            DeviceRecord::parse(DeviceId::new(1), "allow name \"x\"")
                .target
                .is_none()
        );
    }

    #[test]
    fn hash_validation_accepts_daemon_and_legacy_formats() {
        assert!(validate_device_hash("0123456789abcdef0123456789abcdef"));
        assert!(validate_device_hash(
            "AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8="
        ));
        assert!(!validate_device_hash("0123456789abcdef0123456789abcde"));
        assert!(!validate_device_hash("0123456789ABCDEF0123456789abcdef"));
        assert!(!validate_device_hash(
            "AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8A"
        ));
        assert!(!validate_device_hash(""));
    }
}
