use anyhow::Context;
use rsa::RsaPrivateKey;
use rsa::pkcs8::{EncodePrivateKey, EncodePublicKey};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Serialize, Deserialize, Debug, Clone, JsonSchema)]
pub struct EncryptionKeys {
    pub public_key: String,
    pub private_key: String,
}

pub const DEFAULT_PROMPT_TIMEOUT_SECS: u32 = 30;

fn default_prompt_timeout_secs() -> u32 {
    DEFAULT_PROMPT_TIMEOUT_SECS
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum AutoStkResponse {
    Accepted { pin: String },
    Cancelled,
    Offline,
    Timeout,
    Failed(String),
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, JsonSchema)]
pub struct StkPromptSettings {
    #[serde(default = "default_prompt_timeout_secs")]
    pub timeout_secs: u32,
    #[serde(default)]
    pub auto_response: Option<AutoStkResponse>,
    #[serde(default)]
    pub auto_response_delay_secs: u32,
}

impl Default for StkPromptSettings {
    fn default() -> Self {
        Self {
            timeout_secs: DEFAULT_PROMPT_TIMEOUT_SECS,
            auto_response: None,
            auto_response_delay_secs: 0,
        }
    }
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum AutoB2bExpressResponse {
    Accepted { operator_id: String, pin: String },
    Cancelled,
    Timeout,
    MissingNominatedNumber,
    MerchantKycFail,
    NetworkError,
    UssdException,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, JsonSchema)]
pub struct B2bExpressPromptSettings {
    #[serde(default = "default_prompt_timeout_secs")]
    pub timeout_secs: u32,
    #[serde(default)]
    pub auto_response: Option<AutoB2bExpressResponse>,
    #[serde(default)]
    pub auto_response_delay_secs: u32,
}

impl Default for B2bExpressPromptSettings {
    fn default() -> Self {
        Self {
            timeout_secs: DEFAULT_PROMPT_TIMEOUT_SECS,
            auto_response: None,
            auto_response_delay_secs: 0,
        }
    }
}

#[derive(Serialize, Deserialize, Debug, Clone, JsonSchema)]
pub struct AppSettings {
    #[serde(default = "default_theme")]
    pub theme: Theme,
    #[serde(default)]
    pub server_log_level: LogLevel,
    pub encryption_keys: Option<EncryptionKeys>,
    pub custom_keymaps: Option<HashMap<String, String>>,
    #[serde(default)]
    pub mcp_enabled: bool,
    #[serde(default)]
    pub stk_prompt: StkPromptSettings,
    #[serde(default)]
    pub b2b_express_prompt: B2bExpressPromptSettings,
    #[serde(default)]
    pub txn_delay: u32,
}

fn default_theme() -> Theme {
    Theme::System
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            theme: default_theme(),
            server_log_level: LogLevel::Info,
            encryption_keys: None,
            custom_keymaps: None,
            mcp_enabled: false,
            stk_prompt: StkPromptSettings::default(),
            b2b_express_prompt: B2bExpressPromptSettings::default(),
            txn_delay: 0,
        }
    }
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, JsonSchema)]
pub enum LogLevel {
    Trace,
    Debug,
    Info,
    Warn,
    Error,
}

impl Default for LogLevel {
    fn default() -> Self {
        Self::Info
    }
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, Default, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    Dark,
    Light,
    #[default]
    System,
}

impl EncryptionKeys {
    pub fn init() -> anyhow::Result<Self> {
        let mut rng = rand::thread_rng();
        let private_key =
            RsaPrivateKey::new(&mut rng, 2048).context("Failed to generate private key")?;
        let public_key = private_key.to_public_key();

        let public_key = public_key
            .to_public_key_pem(rsa::pkcs8::LineEnding::LF)
            .context("Failed to encode public key")?;

        let private_key = private_key
            .to_pkcs8_der()
            .context("Failed to encode private key")?
            .to_pem("PRIVATE KEY", rsa::pkcs8::LineEnding::LF)
            .context("Failed to encode private key to PEM")?
            .to_string();

        Ok(Self {
            public_key,
            private_key,
        })
    }
}
