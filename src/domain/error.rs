use thiserror::Error;

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum BackendError {
    #[error("USBGuard D-Bus service is unavailable: {0}")]
    Unavailable(String),
    #[error("permission denied: {0}")]
    PermissionDenied(String),
    #[error("D-Bus protocol error: {0}")]
    Protocol(String),
    #[error("invalid rule or device data: {0}")]
    InvalidData(String),
    #[error("event subscription failed: {0}")]
    Subscription(String),
    #[error("operation timed out: {0}")]
    Timeout(String),
    #[error("internal backend error: {0}")]
    Internal(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum RuleSyntaxError {
    #[error("empty rule")]
    EmptyRule,
    #[error("unknown rule target")]
    UnknownTarget(String),
    #[error("unterminated quoted string")]
    UnterminatedQuote,
    #[error("missing value after field")]
    MissingValue(String),
    #[error("expected a word")]
    ExpectedWord(String),
    #[error("unsupported field or condition")]
    UnsupportedField(String),
    #[error("missing required field `{0}`")]
    MissingField(&'static str),
    #[error("unexpected token")]
    UnexpectedToken(String),
    #[error("unterminated set")]
    UnterminatedSet,
}
