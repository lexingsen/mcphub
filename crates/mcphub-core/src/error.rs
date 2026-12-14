use serde::{Deserialize, Serialize};
use serde_json::Value;

/// 稳定错误码枚举（只增不改），序列化为 SCREAMING_SNAKE_CASE。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ErrorCode {
    PlanExpired,
    FileChanged,
    FileLocked,
    ConfigParseError,
    ConfigUnsupportedLayout,
    UnsupportedTransport,
    UnsupportedScope,
    EnvMissing,
    EnvPatternMismatch,
    EnvRefUnsupported,
    PlaceholderUnknown,
    RuntimeMissing,
    NoVariantForPlatform,
    ServerKeyConflict,
    ServerKeyInvalid,
    PolicyViolation,
    SecretStoreUnavailable,
    TooLarge,
    SymlinkEscape,
    IoError,
    NotFound,
    InvalidInput,
    Unauthorized,
    Forbidden,
    Internal,
    UnknownCommand,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Action {
    pub kind: String,
    pub label: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
}

impl Action {
    pub fn new(kind: &str, label: &str) -> Self {
        Self { kind: kind.into(), label: label.into(), value: None }
    }
    pub fn with_value(kind: &str, label: &str, value: impl Into<String>) -> Self {
        Self { kind: kind.into(), label: label.into(), value: Some(value.into()) }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApiError {
    pub code: ErrorCode,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<Value>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub remediation: Vec<Action>,
}

impl ApiError {
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self { code, message: message.into(), detail: None, remediation: Vec::new() }
    }
    pub fn detail(mut self, detail: Value) -> Self {
        self.detail = Some(detail);
        self
    }
    pub fn action(mut self, action: Action) -> Self {
        self.remediation.push(action);
        self
    }
}

impl std::fmt::Display for ApiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:?}: {}", self.code, self.message)
    }
}

impl std::error::Error for ApiError {}

pub type ApiResult<T> = Result<T, ApiError>;
