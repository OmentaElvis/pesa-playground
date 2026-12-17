use std::fmt;

use serde_json::{Value, json};

#[derive(Debug, Clone)]
pub enum CliError {
    Usage(String),
    UnknownAction(String),
    InvalidArgs(String),
    Timeout(String),
    Transport(String),
    NoRuntime(String),
    Handler { action: String, message: String },
    Serialization(String),
    Runtime(String),
    SelfTestFailed(String),
}

impl CliError {
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Usage(_) => "usage",
            Self::UnknownAction(_) => "unknown_action",
            Self::InvalidArgs(_) => "invalid_args",
            Self::Timeout(_) => "timeout",
            Self::Transport(_) => "transport",
            Self::NoRuntime(_) => "no_runtime",
            Self::Handler { .. } => "handler",
            Self::Serialization(_) => "serialization",
            Self::Runtime(_) => "runtime",
            Self::SelfTestFailed(_) => "self_test_failed",
        }
    }

    pub fn exit_code(&self) -> i32 {
        match self {
            Self::Usage(_) | Self::UnknownAction(_) | Self::InvalidArgs(_) => 2,
            Self::Transport(_) => 3,
            Self::Timeout(_) => 4,
            Self::Handler { .. }
            | Self::Serialization(_)
            | Self::Runtime(_)
            | Self::NoRuntime(_)
            | Self::SelfTestFailed(_) => 1,
        }
    }

    pub fn message(&self) -> String {
        self.to_string()
    }

    pub fn to_json(&self) -> Value {
        json!({
            "error": {
                "kind": self.kind(),
                "message": self.message(),
                "exit_code": self.exit_code(),
            }
        })
    }
}

impl fmt::Display for CliError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Usage(message) => write!(f, "{message}"),
            Self::UnknownAction(message) => write!(f, "{message}"),
            Self::InvalidArgs(message) => write!(f, "{message}"),
            Self::Timeout(message) => write!(f, "{message}"),
            Self::Transport(message) => write!(f, "{message}"),
            Self::NoRuntime(message) => write!(f, "{message}"),
            Self::Handler { action, message } if action.is_empty() => write!(f, "{message}"),
            Self::Handler { action, message } => write!(f, "action '{action}' failed: {message}"),
            Self::Serialization(message) => write!(f, "{message}"),
            Self::Runtime(message) => write!(f, "{message}"),
            Self::SelfTestFailed(message) => write!(f, "{message}"),
        }
    }
}

impl std::error::Error for CliError {}

impl From<pesa_actions::ActionError> for CliError {
    fn from(err: pesa_actions::ActionError) -> Self {
        match err {
            pesa_actions::ActionError::UnknownAction(message) => Self::UnknownAction(message),
            pesa_actions::ActionError::InvalidArgs { action, message } => Self::InvalidArgs(
                format!("invalid arguments for action '{action}': {message}"),
            ),
            pesa_actions::ActionError::Handler { action, source } => Self::Handler {
                action,
                message: source.to_string(),
            },
            pesa_actions::ActionError::Serialization { action, message } => Self::Serialization(
                format!("failed to serialize result of action '{action}': {message}"),
            ),
        }
    }
}

impl From<pesa_runtime::ControlError> for CliError {
    fn from(err: pesa_runtime::ControlError) -> Self {
        match err {
            pesa_runtime::ControlError::UnknownAction(message) => Self::UnknownAction(message),
            pesa_runtime::ControlError::InvalidArgs(message) => Self::InvalidArgs(message),
            pesa_runtime::ControlError::Timeout(message) => Self::Timeout(message),
            pesa_runtime::ControlError::Transport(message) => Self::Transport(message),
            pesa_runtime::ControlError::Handler { action, message } => {
                Self::Handler { action, message }
            }
            pesa_runtime::ControlError::Serialization(message) => Self::Serialization(message),
            pesa_runtime::ControlError::Runtime(message) => Self::Runtime(message),
        }
    }
}
