use crate::domain::error::RuleSyntaxError;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Token {
    Word(String),
    Quoted(String),
    LeftBrace,
    RightBrace,
}

impl Token {
    pub(crate) fn display(&self) -> String {
        match self {
            Self::Word(value) | Self::Quoted(value) => value.clone(),
            Self::LeftBrace => "{".to_owned(),
            Self::RightBrace => "}".to_owned(),
        }
    }
}

pub(crate) fn tokenize(input: &str) -> Result<Vec<Token>, RuleSyntaxError> {
    let mut tokens = Vec::new();
    let mut chars = input.chars().peekable();
    while let Some(character) = chars.peek().copied() {
        if character.is_whitespace() {
            chars.next();
            continue;
        }
        match character {
            '"' => {
                chars.next();
                tokens.push(Token::Quoted(read_quoted(&mut chars)?));
            }
            '{' => {
                chars.next();
                tokens.push(Token::LeftBrace);
            }
            '}' => {
                chars.next();
                tokens.push(Token::RightBrace);
            }
            _ => tokens.push(Token::Word(read_word(&mut chars))),
        }
    }
    Ok(tokens)
}

fn read_quoted(
    chars: &mut std::iter::Peekable<std::str::Chars<'_>>,
) -> Result<String, RuleSyntaxError> {
    let mut value = String::new();
    loop {
        match chars.next() {
            None => return Err(RuleSyntaxError::UnterminatedQuote),
            Some('"') => return Ok(value),
            Some('\\') => value.push(read_escape(chars)?),
            Some(character) => value.push(character),
        }
    }
}

fn read_escape(
    chars: &mut std::iter::Peekable<std::str::Chars<'_>>,
) -> Result<char, RuleSyntaxError> {
    match chars.next() {
        None => Err(RuleSyntaxError::UnterminatedQuote),
        Some('"') => Ok('"'),
        Some('\\') => Ok('\\'),
        Some('n') => Ok('\n'),
        Some('r') => Ok('\r'),
        Some('t') => Ok('\t'),
        Some(other) => Ok(other),
    }
}

fn read_word(chars: &mut std::iter::Peekable<std::str::Chars<'_>>) -> String {
    let mut value = String::new();
    while let Some(character) = chars.peek().copied() {
        if character.is_whitespace() || matches!(character, '"' | '{' | '}') {
            break;
        }
        value.push(character);
        chars.next();
    }
    value
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PolicyTarget {
    Allow,
    Block,
    Reject,
    Match,
    Device,
}

impl PolicyTarget {
    pub fn from_word(word: &str) -> Option<Self> {
        match word {
            "allow" => Some(Self::Allow),
            "block" => Some(Self::Block),
            "reject" => Some(Self::Reject),
            "match" => Some(Self::Match),
            "device" => Some(Self::Device),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Allow => "allow",
            Self::Block => "block",
            Self::Reject => "reject",
            Self::Match => "match",
            Self::Device => "device",
        }
    }
}

/// The target and selector portion of a policy rule.
///
/// This is a lexical split only. The selector is sent back to USBGuard, which
/// owns parsing, matching and condition evaluation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuleSelector {
    target: PolicyTarget,
    body: String,
}

impl RuleSelector {
    pub fn from_rule_text(text: &str) -> Result<Self, RuleSyntaxError> {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return Err(RuleSyntaxError::EmptyRule);
        }
        let end = trimmed.find(char::is_whitespace).unwrap_or(trimmed.len());
        let target_word = &trimmed[..end];
        let target = PolicyTarget::from_word(target_word)
            .ok_or_else(|| RuleSyntaxError::UnknownTarget(target_word.to_owned()))?;
        let body = trimmed[end..].trim().to_owned();
        Ok(Self { target, body })
    }

    pub fn target(&self) -> PolicyTarget {
        self.target
    }

    pub fn body(&self) -> &str {
        &self.body
    }

    pub fn match_query(&self) -> String {
        if self.body.is_empty() {
            "match".to_owned()
        } else {
            format!("match {}", self.body)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_target_and_preserves_selector_body() {
        let selector =
            RuleSelector::from_rule_text("reject id 7777:8888 name \"Fake USB Drive\"").unwrap();
        assert_eq!(selector.target(), PolicyTarget::Reject);
        assert_eq!(selector.body(), "id 7777:8888 name \"Fake USB Drive\"");
        assert_eq!(
            selector.match_query(),
            "match id 7777:8888 name \"Fake USB Drive\""
        );
    }

    #[test]
    fn target_only_rule_becomes_match_all() {
        let selector = RuleSelector::from_rule_text("block").unwrap();
        assert_eq!(selector.match_query(), "match");
    }

    #[test]
    fn rejects_empty_and_unknown_targets() {
        assert!(matches!(
            RuleSelector::from_rule_text("   "),
            Err(RuleSyntaxError::EmptyRule)
        ));
        assert!(matches!(
            RuleSelector::from_rule_text("permit id 1:2"),
            Err(RuleSyntaxError::UnknownTarget(_))
        ));
    }
}
