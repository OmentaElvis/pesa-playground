use std::str::FromStr;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum McpProfile {
    Core,
    Full,
}

impl McpProfile {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Core => "core",
            Self::Full => "full",
        }
    }
}

impl FromStr for McpProfile {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value.to_ascii_lowercase().as_str() {
            "core" => Ok(Self::Core),
            "full" => Ok(Self::Full),
            other => Err(format!(
                "invalid MCP profile '{other}': expected 'core' or 'full'"
            )),
        }
    }
}

impl std::fmt::Display for McpProfile {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct McpOptions {
    pub profile: McpProfile,
    pub read_only: bool,
}

impl Default for McpOptions {
    fn default() -> Self {
        Self {
            profile: McpProfile::Core,
            read_only: false,
        }
    }
}

#[derive(Debug, Clone)]
pub struct McpHostConfig {
    pub enabled: bool,
    pub follow_settings: bool,
    pub options: McpOptions,
}

impl Default for McpHostConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            follow_settings: false,
            options: McpOptions::default(),
        }
    }
}

impl McpHostConfig {
    pub fn disabled() -> Self {
        Self::default()
    }

    pub fn enabled(options: McpOptions) -> Self {
        Self {
            enabled: true,
            follow_settings: false,
            options,
        }
    }

    pub fn follow_settings(options: McpOptions) -> Self {
        Self {
            enabled: false,
            follow_settings: true,
            options,
        }
    }
}

#[derive(Clone)]
pub struct McpGate {
    enabled: Arc<AtomicBool>,
    options: McpOptions,
}

impl McpGate {
    pub fn new(enabled: bool, options: McpOptions) -> Self {
        Self {
            enabled: Arc::new(AtomicBool::new(enabled)),
            options,
        }
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled.load(Ordering::SeqCst)
    }

    pub fn set_enabled(&self, enabled: bool) {
        self.enabled.store(enabled, Ordering::SeqCst);
    }

    pub fn options(&self) -> McpOptions {
        self.options
    }

    pub fn status(&self, control_url: &str) -> McpStatus {
        let enabled = self.is_enabled();
        McpStatus {
            enabled,
            url: enabled.then(|| format!("{}/mcp", control_url.trim_end_matches('/'))),
            profile: self.options.profile.to_string(),
            read_only: self.options.read_only,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct McpStatus {
    pub enabled: bool,
    pub url: Option<String>,
    pub profile: String,
    pub read_only: bool,
}
