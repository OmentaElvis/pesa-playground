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
