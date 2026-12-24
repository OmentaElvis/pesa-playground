use std::collections::HashSet;
use std::path::Path;

use anyhow::{Context, Result, bail};
use pesa_core::{
    accounts::{
        paybill_accounts::{CreatePaybillAccount, PaybillAccount},
        till_accounts::{CreateTillAccount, TillAccount, UpdateTillAccount},
        user_profiles::{User, ui::create_user},
    },
    business::{Business, CreateBusiness, UpdateBusiness, ui::create_business},
    projects::{
        CreateProject, Project, ProjectCredentialOverrides, ProjectDetails, SimulationMode,
        UpdateProject,
    },
    server::api::c2b::ResponseType,
    system::ui::clear_all_data,
};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

use crate::Runtime;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BootstrapConfig {
    #[serde(default)]
    pub business: Option<BusinessBootstrap>,
    #[serde(default)]
    pub project: Option<ProjectBootstrap>,
    #[serde(default)]
    pub sandbox: Option<SandboxBootstrap>,
    #[serde(default)]
    pub users: Option<UsersBootstrap>,
    #[serde(default)]
    pub reset: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BusinessBootstrap {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default, deserialize_with = "de_opt_string")]
    pub short_code: Option<String>,
    #[serde(default)]
    pub working_balance: Option<f64>,
    #[serde(default)]
    pub utility_balance: Option<f64>,
    #[serde(default)]
    pub paybill: Option<PaybillBootstrap>,
    #[serde(default)]
    pub till: Option<TillBootstrap>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PaybillBootstrap {
    #[serde(default)]
    pub response_type: Option<String>,
    #[serde(default)]
    pub validation_url: Option<String>,
    #[serde(default)]
    pub confirmation_url: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TillBootstrap {
    #[serde(default, deserialize_with = "de_opt_string")]
    pub number: Option<String>,
    #[serde(default)]
    pub response_type: Option<String>,
    #[serde(default)]
    pub validation_url: Option<String>,
    #[serde(default)]
    pub confirmation_url: Option<String>,
    #[serde(default)]
    pub location_description: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProjectBootstrap {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub callback_url: Option<String>,
    #[serde(default)]
    pub prefix: Option<String>,
    #[serde(default)]
    pub simulation_mode: Option<String>,
    #[serde(default)]
    pub stk_delay: Option<u32>,
    #[serde(default)]
    pub txn_delay: Option<u32>,
    #[serde(default)]
    pub credentials: Option<CredentialsBootstrap>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CredentialsBootstrap {
    #[serde(default)]
    pub consumer_key: Option<String>,
    #[serde(default)]
    pub consumer_secret: Option<String>,
    #[serde(default)]
    pub passkey: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SandboxBootstrap {
    #[serde(default)]
    pub host: Option<String>,
    #[serde(
        default,
        alias = "firstPort",
        alias = "firstSandboxPort",
        deserialize_with = "de_opt_u16"
    )]
    pub port: Option<u16>,
    #[serde(default, alias = "autostart")]
    pub auto_start: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct UsersBootstrap {
    #[serde(default, deserialize_with = "de_opt_u32")]
    pub count: Option<u32>,
    #[serde(default, deserialize_with = "de_opt_string")]
    pub first_phone: Option<String>,
    #[serde(default)]
    pub balance: Option<f64>,
    #[serde(default, deserialize_with = "de_opt_string")]
    pub pin: Option<String>,
    #[serde(default)]
    pub explicit: Option<Vec<UserBootstrap>>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct UserBootstrap {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default, deserialize_with = "de_opt_string")]
    pub phone: Option<String>,
    #[serde(default)]
    pub balance: Option<f64>,
    #[serde(default, deserialize_with = "de_opt_string")]
    pub pin: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct BootstrapResult {
    pub business: BootstrapBusinessResult,
    pub project: BootstrapProjectResult,
    pub credentials: BootstrapCredentialsResult,
    pub sandbox: Option<BootstrapSandboxResult>,
    pub users: Vec<BootstrapUserResult>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct BootstrapBusinessResult {
    pub id: u32,
    pub name: String,
    pub short_code: String,
    pub charges_amount: i64,
    pub working_balance: f64,
    pub utility_balance: f64,
    pub till: Option<BootstrapTillResult>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct BootstrapTillResult {
    pub id: u32,
    pub business_id: u32,
    pub till_number: u32,
    pub response_type: Option<String>,
    pub validation_url: Option<String>,
    pub confirmation_url: Option<String>,
    pub location_description: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct BootstrapProjectResult {
    pub id: u32,
    pub name: String,
    pub business_id: u32,
    pub callback_url: Option<String>,
    pub prefix: Option<String>,
    pub simulation_mode: String,
    pub stk_delay: u32,
    pub txn_delay: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct BootstrapCredentialsResult {
    pub consumer_key: String,
    pub consumer_secret: String,
    pub passkey: String,
    pub short_code: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub till_number: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct BootstrapSandboxResult {
    pub host: String,
    pub port: u16,
    pub url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct BootstrapUserResult {
    pub id: u32,
    pub name: String,
    pub phone: String,
    pub balance: f64,
    pub pin: String,
}

fn de_opt_string<'de, D>(deserializer: D) -> Result<Option<String>, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Option::<Value>::deserialize(deserializer)?;
    match value {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(value)) => Ok(Some(value)),
        Some(Value::Number(value)) => Ok(Some(value.to_string())),
        Some(other) => Err(serde::de::Error::custom(format!(
            "expected a string or number, got {other}"
        ))),
    }
}

fn de_opt_u16<'de, D>(deserializer: D) -> Result<Option<u16>, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Option::<Value>::deserialize(deserializer)?;
    match value {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Number(number)) => number
            .as_u64()
            .and_then(|value| u16::try_from(value).ok())
            .map(Some)
            .ok_or_else(|| serde::de::Error::custom("port must be a valid u16")),
        Some(Value::String(value)) => value
            .parse::<u16>()
            .map(Some)
            .map_err(|_| serde::de::Error::custom("port must be a valid u16")),
        Some(other) => Err(serde::de::Error::custom(format!(
            "expected a port number, got {other}"
        ))),
    }
}

fn de_opt_u32<'de, D>(deserializer: D) -> Result<Option<u32>, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Option::<Value>::deserialize(deserializer)?;
    match value {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Number(number)) => number
            .as_u64()
            .and_then(|value| u32::try_from(value).ok())
            .map(Some)
            .ok_or_else(|| serde::de::Error::custom("value must be a valid u32")),
        Some(Value::String(value)) => value
            .parse::<u32>()
            .map(Some)
            .map_err(|_| serde::de::Error::custom("value must be a valid u32")),
        Some(other) => Err(serde::de::Error::custom(format!(
            "expected a number, got {other}"
        ))),
    }
}

impl BootstrapConfig {
    pub fn from_env() -> Result<Option<Self>> {
        Self::from_lookup(|key| std::env::var(key).ok())
    }

    pub fn from_lookup<F>(lookup: F) -> Result<Option<Self>>
    where
        F: Fn(&str) -> Option<String>,
    {
        let get = |key: &str| -> Option<String> {
            lookup(key)
                .map(|value| value.trim().to_string())
                .filter(|value| !value.is_empty())
        };

        let inline = get("PESA_BOOTSTRAP");
        let file = get("PESA_BOOTSTRAP_FILE");
        if inline.is_some() && file.is_some() {
            bail!("PESA_BOOTSTRAP and PESA_BOOTSTRAP_FILE cannot both be set");
        }

        let base_present = inline.is_some() || file.is_some();
        let mut config = if let Some(inline) = inline {
            serde_json::from_str::<BootstrapConfig>(&inline)
                .context("Failed to parse PESA_BOOTSTRAP JSON")?
        } else if let Some(file) = file {
            let source = std::fs::read_to_string(Path::new(&file))
                .with_context(|| format!("Failed to read PESA_BOOTSTRAP_FILE at {file}"))?;
            serde_json::from_str::<BootstrapConfig>(&source)
                .with_context(|| format!("Failed to parse bootstrap JSON in {file}"))?
        } else {
            BootstrapConfig::default()
        };

        let mut flat_present = false;

        if let Some(value) = get("PESA_BUSINESS_NAME") {
            config.business.get_or_insert_default().name = Some(value);
            flat_present = true;
        }
        if let Some(value) = get("PESA_SHORTCODE") {
            config.business.get_or_insert_default().short_code = Some(value);
            flat_present = true;
        }
        macro_rules! f64_business {
            ($name:expr, $field:ident) => {
                if let Some(value) = get($name) {
                    config.business.get_or_insert_default().$field = Some(
                        value
                            .parse::<f64>()
                            .with_context(|| format!("Invalid value for {}: {value}", $name))?,
                    );
                    flat_present = true;
                }
            };
        }
        f64_business!("PESA_WORKING_BALANCE", working_balance);
        f64_business!("PESA_UTILITY_BALANCE", utility_balance);

        if let Some(value) = get("PESA_PAYBILL_RESPONSE_TYPE") {
            config
                .business
                .get_or_insert_default()
                .paybill
                .get_or_insert_default()
                .response_type = Some(value);
            flat_present = true;
        }
        if let Some(value) = get("PESA_PAYBILL_VALIDATION_URL") {
            config
                .business
                .get_or_insert_default()
                .paybill
                .get_or_insert_default()
                .validation_url = Some(value);
            flat_present = true;
        }
        if let Some(value) = get("PESA_PAYBILL_CONFIRMATION_URL") {
            config
                .business
                .get_or_insert_default()
                .paybill
                .get_or_insert_default()
                .confirmation_url = Some(value);
            flat_present = true;
        }
        if let Some(value) = get("PESA_TILL_NUMBER") {
            config
                .business
                .get_or_insert_default()
                .till
                .get_or_insert_default()
                .number = Some(value);
            flat_present = true;
        }
        if let Some(value) = get("PESA_TILL_RESPONSE_TYPE") {
            config
                .business
                .get_or_insert_default()
                .till
                .get_or_insert_default()
                .response_type = Some(value);
            flat_present = true;
        }
        if let Some(value) = get("PESA_TILL_VALIDATION_URL") {
            config
                .business
                .get_or_insert_default()
                .till
                .get_or_insert_default()
                .validation_url = Some(value);
            flat_present = true;
        }
        if let Some(value) = get("PESA_TILL_CONFIRMATION_URL") {
            config
                .business
                .get_or_insert_default()
                .till
                .get_or_insert_default()
                .confirmation_url = Some(value);
            flat_present = true;
        }
        if let Some(value) = get("PESA_TILL_LOCATION_DESCRIPTION") {
            config
                .business
                .get_or_insert_default()
                .till
                .get_or_insert_default()
                .location_description = Some(value);
            flat_present = true;
        }

        if let Some(value) = get("PESA_PROJECT_NAME") {
            config.project.get_or_insert_default().name = Some(value);
            flat_present = true;
        }
        if let Some(value) = get("PESA_CALLBACK_URL") {
            config.project.get_or_insert_default().callback_url = Some(value);
            flat_present = true;
        }
        if let Some(value) = get("PESA_PROJECT_PREFIX") {
            config.project.get_or_insert_default().prefix = Some(value);
            flat_present = true;
        }
        if let Some(value) = get("PESA_SIMULATION_MODE") {
            config.project.get_or_insert_default().simulation_mode = Some(value);
            flat_present = true;
        }
        if let Some(value) = get("PESA_STK_DELAY") {
            config.project.get_or_insert_default().stk_delay = Some(
                value
                    .parse::<u32>()
                    .with_context(|| format!("Invalid value for PESA_STK_DELAY: {value}"))?,
            );
            flat_present = true;
        }
        if let Some(value) = get("PESA_TXN_DELAY") {
            config.project.get_or_insert_default().txn_delay = Some(
                value
                    .parse::<u32>()
                    .with_context(|| format!("Invalid value for PESA_TXN_DELAY: {value}"))?,
            );
            flat_present = true;
        }
        if let Some(value) = get("PESA_CONSUMER_KEY") {
            config
                .project
                .get_or_insert_default()
                .credentials
                .get_or_insert_default()
                .consumer_key = Some(value);
            flat_present = true;
        }
        if let Some(value) = get("PESA_CONSUMER_SECRET") {
            config
                .project
                .get_or_insert_default()
                .credentials
                .get_or_insert_default()
                .consumer_secret = Some(value);
            flat_present = true;
        }
        if let Some(value) = get("PESA_PASSKEY") {
            config
                .project
                .get_or_insert_default()
                .credentials
                .get_or_insert_default()
                .passkey = Some(value);
            flat_present = true;
        }

        if let Some(value) = get("PESA_SANDBOX_HOST") {
            config.sandbox.get_or_insert_default().host = Some(value);
            flat_present = true;
        }
        if let Some(value) = get("PESA_SANDBOX_PORT") {
            config.sandbox.get_or_insert_default().port = Some(
                value
                    .parse::<u16>()
                    .with_context(|| format!("Invalid value for PESA_SANDBOX_PORT: {value}"))?,
            );
            flat_present = true;
        }
        if let Some(value) = get("PESA_SANDBOX_AUTO_START") {
            let parsed = match value.to_ascii_lowercase().as_str() {
                "1" | "true" | "yes" | "on" => true,
                "0" | "false" | "no" | "off" => false,
                _ => bail!("Invalid value for PESA_SANDBOX_AUTO_START: {value}"),
            };
            config.sandbox.get_or_insert_default().auto_start = Some(parsed);
            flat_present = true;
        }

        if let Some(value) = get("PESA_USER_COUNT") {
            config.users.get_or_insert_default().count = Some(
                value
                    .parse::<u32>()
                    .with_context(|| format!("Invalid value for PESA_USER_COUNT: {value}"))?,
            );
            flat_present = true;
        }
        if let Some(value) = get("PESA_FIRST_USER_PHONE") {
            config.users.get_or_insert_default().first_phone = Some(value);
            flat_present = true;
        }
        if let Some(value) = get("PESA_USER_BALANCE") {
            config.users.get_or_insert_default().balance = Some(
                value
                    .parse::<f64>()
                    .with_context(|| format!("Invalid value for PESA_USER_BALANCE: {value}"))?,
            );
            flat_present = true;
        }
        if let Some(value) = get("PESA_USER_PIN") {
            config.users.get_or_insert_default().pin = Some(value);
            flat_present = true;
        }
        if let Some(value) = get("PESA_USERS_JSON") {
            let users = serde_json::from_str::<Vec<UserBootstrap>>(&value)
                .context("Failed to parse PESA_USERS_JSON")?;
            config.users.get_or_insert_default().explicit = Some(users);
            flat_present = true;
        }
        if let Some(value) = get("PESA_BOOTSTRAP_RESET") {
            let parsed = match value.to_ascii_lowercase().as_str() {
                "1" | "true" | "yes" | "on" => true,
                "0" | "false" | "no" | "off" => false,
                _ => bail!("Invalid value for PESA_BOOTSTRAP_RESET: {value}"),
            };
            config.reset = Some(parsed);
            flat_present = true;
        }

        let override_present = get("PESA_BOOTSTRAP_OVERRIDE");
        if let Some(value) = override_present.as_ref() {
            let overrides = serde_json::from_str::<BootstrapConfig>(value)
                .context("Failed to parse PESA_BOOTSTRAP_OVERRIDE")?;
            config.overlay(overrides);
        }

        if !base_present && !flat_present && override_present.is_none() {
            return Ok(None);
        }

        config.validate()?;
        Ok(Some(config))
    }

    pub fn overlay(&mut self, other: BootstrapConfig) {
        if let Some(business) = other.business {
            self.business.get_or_insert_default().overlay(business);
        }
        if let Some(project) = other.project {
            self.project.get_or_insert_default().overlay(project);
        }
        if let Some(sandbox) = other.sandbox {
            self.sandbox.get_or_insert_default().overlay(sandbox);
        }
        if let Some(users) = other.users {
            self.users = Some(users);
        }
        if let Some(reset) = other.reset {
            self.reset = Some(reset);
        }
    }

    pub fn validate(&self) -> Result<()> {
        if let Some(business) = &self.business {
            if let Some(short_code) = &business.short_code {
                if short_code.is_empty() {
                    bail!("business.shortCode cannot be empty");
                }
                short_code
                    .parse::<u32>()
                    .with_context(|| format!("business.shortCode must be numeric: {short_code}"))?;
            }
            if let Some(paybill) = &business.paybill {
                if let Some(response_type) = &paybill.response_type {
                    parse_response_type(response_type)?;
                }
            }
            if let Some(till) = &business.till {
                if let Some(number) = &till.number {
                    number.parse::<u32>().with_context(|| {
                        format!("business.till.number must be numeric: {number}")
                    })?;
                }
                if let Some(response_type) = &till.response_type {
                    parse_response_type(response_type)?;
                }
            }
        }
        if let Some(project) = &self.project {
            if let Some(mode) = &project.simulation_mode {
                parse_simulation_mode(mode)?;
            }
            if let Some(credentials) = &project.credentials {
                for (name, value) in [
                    ("consumerKey", &credentials.consumer_key),
                    ("consumerSecret", &credentials.consumer_secret),
                    ("passkey", &credentials.passkey),
                ] {
                    if value.as_deref().is_some_and(str::is_empty) {
                        bail!("project.credentials.{name} cannot be empty");
                    }
                }
            }
        }
        if let Some(users) = &self.users {
            let default_pin = users.pin.clone().unwrap_or_else(|| "1234".to_string());
            if default_pin.is_empty() {
                bail!("users.pin cannot be empty");
            }
            if let Some(explicit) = &users.explicit {
                let mut seen = HashSet::new();
                for (index, user) in explicit.iter().enumerate() {
                    let Some(phone) = user.phone.as_deref().filter(|phone| !phone.is_empty())
                    else {
                        bail!("users.explicit[{index}].phone is required");
                    };
                    if !seen.insert(phone.to_string()) {
                        bail!("Duplicate user phone in bootstrap config: {phone}");
                    }
                    if user.pin.as_deref().is_some_and(str::is_empty) {
                        bail!("users.explicit[{index}].pin cannot be empty");
                    }
                }
                if let Some(count) = users.count.filter(|count| *count > 0) {
                    let first_phone = users
                        .first_phone
                        .clone()
                        .unwrap_or_else(|| "254700000001".to_string());
                    for index in 0..count {
                        let phone = next_phone(&first_phone, index)?;
                        if !seen.insert(phone.clone()) {
                            bail!("Duplicate user phone in bootstrap config: {phone}");
                        }
                    }
                }
            } else if let Some(count) = users.count.filter(|count| *count > 0) {
                let first_phone = users
                    .first_phone
                    .clone()
                    .unwrap_or_else(|| "254700000001".to_string());
                for index in 0..count {
                    next_phone(&first_phone, index)?;
                }
            }
        }
        Ok(())
    }
}

impl BusinessBootstrap {
    fn overlay(&mut self, other: BusinessBootstrap) {
        if other.name.is_some() {
            self.name = other.name;
        }
        if other.short_code.is_some() {
            self.short_code = other.short_code;
        }
        if other.working_balance.is_some() {
            self.working_balance = other.working_balance;
        }
        if other.utility_balance.is_some() {
            self.utility_balance = other.utility_balance;
        }
        if let Some(paybill) = other.paybill {
            self.paybill.get_or_insert_default().overlay(paybill);
        }
        if let Some(till) = other.till {
            self.till.get_or_insert_default().overlay(till);
        }
    }
}

impl PaybillBootstrap {
    fn overlay(&mut self, other: PaybillBootstrap) {
        if other.response_type.is_some() {
            self.response_type = other.response_type;
        }
        if other.validation_url.is_some() {
            self.validation_url = other.validation_url;
        }
        if other.confirmation_url.is_some() {
            self.confirmation_url = other.confirmation_url;
        }
    }
}

impl TillBootstrap {
    fn overlay(&mut self, other: TillBootstrap) {
        if other.number.is_some() {
            self.number = other.number;
        }
        if other.response_type.is_some() {
            self.response_type = other.response_type;
        }
        if other.validation_url.is_some() {
            self.validation_url = other.validation_url;
        }
        if other.confirmation_url.is_some() {
            self.confirmation_url = other.confirmation_url;
        }
        if other.location_description.is_some() {
            self.location_description = other.location_description;
        }
    }
}

impl ProjectBootstrap {
    fn overlay(&mut self, other: ProjectBootstrap) {
        if other.name.is_some() {
            self.name = other.name;
        }
        if other.callback_url.is_some() {
            self.callback_url = other.callback_url;
        }
        if other.prefix.is_some() {
            self.prefix = other.prefix;
        }
        if other.simulation_mode.is_some() {
            self.simulation_mode = other.simulation_mode;
        }
        if other.stk_delay.is_some() {
            self.stk_delay = other.stk_delay;
        }
        if other.txn_delay.is_some() {
            self.txn_delay = other.txn_delay;
        }
        if let Some(credentials) = other.credentials {
            self.credentials
                .get_or_insert_default()
                .overlay(credentials);
        }
    }
}

impl CredentialsBootstrap {
    fn overlay(&mut self, other: CredentialsBootstrap) {
        if other.consumer_key.is_some() {
            self.consumer_key = other.consumer_key;
        }
        if other.consumer_secret.is_some() {
            self.consumer_secret = other.consumer_secret;
        }
        if other.passkey.is_some() {
            self.passkey = other.passkey;
        }
    }
}

impl SandboxBootstrap {
    fn overlay(&mut self, other: SandboxBootstrap) {
        if other.host.is_some() {
            self.host = other.host;
        }
        if other.port.is_some() {
            self.port = other.port;
        }
        if other.auto_start.is_some() {
            self.auto_start = other.auto_start;
        }
    }
}

fn parse_response_type(value: &str) -> Result<ResponseType> {
    match value.to_ascii_lowercase().as_str() {
        "completed" => Ok(ResponseType::Completed),
        "cancelled" | "canceled" => Ok(ResponseType::Cancelled),
        _ => bail!("Invalid response type: {value}. Expected Completed or Cancelled"),
    }
}

fn parse_simulation_mode(value: &str) -> Result<SimulationMode> {
    match value.to_ascii_lowercase().as_str() {
        "alwayssuccess" | "always_success" => Ok(SimulationMode::AlwaysSuccess),
        "alwaysfail" | "always_fail" => Ok(SimulationMode::AlwaysFail),
        "random" => Ok(SimulationMode::Random),
        "realistic" => Ok(SimulationMode::Realistic),
        _ => bail!(
            "Invalid simulation mode: {value}. Expected AlwaysSuccess, AlwaysFail, Random, or Realistic"
        ),
    }
}

fn next_phone(first_phone: &str, index: u32) -> Result<String> {
    let base = first_phone
        .parse::<u64>()
        .with_context(|| format!("First user phone must be numeric: {first_phone}"))?;
    let value = base
        .checked_add(index as u64)
        .context("Generated user phone overflowed")?;
    Ok(format!("{value:0width$}", width = first_phone.len()))
}

fn credential_overrides(credentials: Option<&CredentialsBootstrap>) -> ProjectCredentialOverrides {
    match credentials {
        Some(credentials) => ProjectCredentialOverrides {
            consumer_key: credentials.consumer_key.clone(),
            consumer_secret: credentials.consumer_secret.clone(),
            passkey: credentials.passkey.clone(),
        },
        None => ProjectCredentialOverrides::default(),
    }
}

impl Runtime {
    pub async fn apply_bootstrap(&self, config: &BootstrapConfig) -> Result<BootstrapResult> {
        let reset = config.reset.unwrap_or(false);
        self.apply_bootstrap_with_reset(config, reset).await
    }

    pub async fn reset_and_bootstrap(&self, config: &BootstrapConfig) -> Result<BootstrapResult> {
        self.apply_bootstrap_with_reset(config, true).await
    }

    async fn apply_bootstrap_with_reset(
        &self,
        config: &BootstrapConfig,
        reset: bool,
    ) -> Result<BootstrapResult> {
        config.validate()?;
        let context = self.context();

        if reset {
            clear_all_data(context).await?;
        }

        let business_config = config.business.clone().unwrap_or_default();
        let business_name = business_config
            .name
            .clone()
            .unwrap_or_else(|| "Test Business".to_string());
        let short_code = business_config
            .short_code
            .clone()
            .unwrap_or_else(|| "600000".to_string());
        let working_balance = business_config.working_balance.unwrap_or(1000.0);
        let utility_balance = business_config.utility_balance.unwrap_or(100.0);

        let business = match Business::get_by_short_code(&context.db, &short_code).await? {
            Some(existing) => {
                if business_config.name.is_some() && existing.name != business_name {
                    pesa_core::business::ui::update_business(
                        context,
                        existing.id,
                        UpdateBusiness {
                            name: Some(business_name.clone()),
                            short_code: None,
                        },
                    )
                    .await?;
                    Business {
                        id: existing.id,
                        name: business_name,
                        short_code: existing.short_code,
                        charges_amount: existing.charges_amount,
                    }
                } else {
                    existing
                }
            }
            None => {
                create_business(
                    context,
                    CreateBusiness {
                        name: business_name,
                        short_code: short_code.clone(),
                        initial_working_balance: working_balance,
                        initial_utility_balance: utility_balance,
                    },
                )
                .await?
            }
        };

        if let Some(paybill_config) = &business_config.paybill {
            let paybill_number = short_code.parse::<u32>()?;
            let response_type = paybill_config
                .response_type
                .as_deref()
                .map(parse_response_type)
                .transpose()?;
            match PaybillAccount::get_by_paybill_number(&context.db, paybill_number).await? {
                Some(existing) => {
                    pesa_core::accounts::paybill_accounts::ui::update_paybill_account(
                        context,
                        existing.id,
                        pesa_core::accounts::paybill_accounts::UpdatePaybillAccount {
                            business_id: None,
                            paybill_number: None,
                            validation_url: paybill_config.validation_url.clone(),
                            confirmation_url: paybill_config.confirmation_url.clone(),
                            response_type,
                        },
                    )
                    .await?;
                }
                None => {
                    pesa_core::accounts::paybill_accounts::ui::create_paybill_account(
                        context,
                        CreatePaybillAccount {
                            business_id: business.id,
                            paybill_number,
                            response_type: response_type.or(Some(ResponseType::Completed)),
                            validation_url: paybill_config.validation_url.clone(),
                            confirmation_url: paybill_config.confirmation_url.clone(),
                        },
                    )
                    .await?;
                }
            }
        }

        let till = if let Some(till_config) = &business_config.till {
            let till_number = till_config
                .number
                .clone()
                .unwrap_or_else(|| short_code.clone())
                .parse::<u32>()
                .with_context(|| format!("Till number must be numeric: {short_code}"))?;
            let response_type = till_config
                .response_type
                .as_deref()
                .map(parse_response_type)
                .transpose()?;
            match TillAccount::get_by_till_number(&context.db, till_number).await? {
                Some(existing) => {
                    pesa_core::accounts::till_accounts::ui::update_till_account(
                        context,
                        existing.id,
                        UpdateTillAccount {
                            business_id: None,
                            till_number: None,
                            location_description: till_config.location_description.clone(),
                            response_type,
                            validation_url: till_config.validation_url.clone(),
                            confirmation_url: till_config.confirmation_url.clone(),
                        },
                    )
                    .await?
                }
                None => Some(
                    pesa_core::accounts::till_accounts::ui::create_till_account(
                        context,
                        CreateTillAccount {
                            business_id: business.id,
                            till_number,
                            response_type: response_type.or(Some(ResponseType::Completed)),
                            validation_url: till_config.validation_url.clone(),
                            confirmation_url: till_config.confirmation_url.clone(),
                            location_description: till_config.location_description.clone(),
                        },
                    )
                    .await?,
                ),
            }
        } else {
            None
        };

        let project_config = config.project.clone().unwrap_or_default();
        let project_name = project_config
            .name
            .clone()
            .unwrap_or_else(|| "Test Project".to_string());
        let simulation_mode = project_config
            .simulation_mode
            .as_deref()
            .map(parse_simulation_mode)
            .transpose()?
            .unwrap_or(SimulationMode::Realistic);
        let credentials = credential_overrides(project_config.credentials.as_ref());

        let existing_project = Project::get_by_business_id(&context.db, business.id)
            .await?
            .into_iter()
            .find(|project| project.name == project_name);

        let project: ProjectDetails = match existing_project {
            Some(existing) => {
                let update = UpdateProject {
                    name: None,
                    callback_url: project_config.callback_url.clone(),
                    simulation_mode: project_config
                        .simulation_mode
                        .as_deref()
                        .map(parse_simulation_mode)
                        .transpose()?,
                    stk_delay: project_config.stk_delay,
                    txn_delay: project_config.txn_delay,
                    prefix: project_config.prefix.clone(),
                };
                if update.callback_url.is_some()
                    || update.simulation_mode.is_some()
                    || update.stk_delay.is_some()
                    || update.txn_delay.is_some()
                    || update.prefix.is_some()
                {
                    Project::update(&context.db, existing.id, update).await?;
                }
                Project::ensure_credentials(&context.db, existing.id, credentials).await?
            }
            None => {
                Project::create_with_credentials(
                    &context.db,
                    CreateProject {
                        business_id: business.id,
                        name: project_name,
                        callback_url: project_config.callback_url.clone(),
                        simulation_mode,
                        stk_delay: project_config.stk_delay.unwrap_or(0),
                        txn_delay: project_config.txn_delay.unwrap_or(0),
                        prefix: project_config.prefix.clone(),
                    },
                    credentials,
                )
                .await?
            }
        };

        let sandbox_config = config.sandbox.clone().unwrap_or_default();
        let sandbox = if sandbox_config.auto_start.unwrap_or(true) {
            let host = sandbox_config
                .host
                .clone()
                .unwrap_or_else(|| "127.0.0.1".to_string());
            let url = pesa_core::sandboxes::ui::start_sandbox(
                context,
                project.id,
                Some(host.clone()),
                sandbox_config.port,
            )
            .await?;
            let status = pesa_core::sandboxes::ui::sandbox_status(context, project.id).await?;
            Some(BootstrapSandboxResult {
                host,
                port: status.port,
                url,
            })
        } else {
            None
        };

        let users_config = config.users.clone().unwrap_or_default();
        let default_balance = users_config.balance.unwrap_or(1000.0);
        let default_pin = users_config
            .pin
            .clone()
            .unwrap_or_else(|| "1234".to_string());
        let mut seeds = Vec::new();
        if let Some(explicit) = &users_config.explicit {
            for (index, user) in explicit.iter().enumerate() {
                seeds.push((
                    user.name
                        .clone()
                        .unwrap_or_else(|| format!("Test User {}", index + 1)),
                    user.phone
                        .clone()
                        .context("Explicit user phone is required")?,
                    user.balance.unwrap_or(default_balance),
                    user.pin.clone().unwrap_or_else(|| default_pin.clone()),
                ));
            }
        }
        if let Some(count) = users_config.count {
            let first_phone = users_config
                .first_phone
                .clone()
                .unwrap_or_else(|| "254700000001".to_string());
            let offset = seeds.len();
            for index in 0..count {
                seeds.push((
                    format!("Test User {}", offset + index as usize + 1),
                    next_phone(&first_phone, index)?,
                    default_balance,
                    default_pin.clone(),
                ));
            }
        }

        let mut users = Vec::with_capacity(seeds.len());
        for (name, phone, balance, pin) in seeds {
            let user = match User::get_user_by_phone(&context.db, &phone).await? {
                Some(existing) => existing,
                None => create_user(context, name, phone, balance, pin).await?,
            };
            users.push(BootstrapUserResult {
                id: user.account_id,
                name: user.name,
                phone: user.phone,
                balance: user.balance as f64 / 100.0,
                pin: user.pin,
            });
        }

        let summary = pesa_core::business::ui::get_business(context, business.id).await?;
        let till_number = till.as_ref().map(|till| till.till_number);
        let till_result = till.map(|till| BootstrapTillResult {
            id: till.id,
            business_id: till.business_id,
            till_number: till.till_number,
            response_type: till.response_type.map(|value| value.to_string()),
            validation_url: till.validation_url,
            confirmation_url: till.confirmation_url,
            location_description: till.location_description,
            created_at: till.created_at.to_rfc3339(),
        });
        let result = BootstrapResult {
            business: BootstrapBusinessResult {
                id: summary.id,
                name: summary.name,
                short_code: summary.short_code.clone(),
                charges_amount: summary.charges_amount,
                working_balance: summary.mmf_account.balance as f64 / 100.0,
                utility_balance: summary.utility_account.balance as f64 / 100.0,
                till: till_result,
            },
            project: BootstrapProjectResult {
                id: project.id,
                name: project.name,
                business_id: project.business_id,
                callback_url: project.callback_url,
                prefix: project.prefix,
                simulation_mode: project.simulation_mode.to_string(),
                stk_delay: project.stk_delay,
                txn_delay: project.txn_delay,
            },
            credentials: BootstrapCredentialsResult {
                consumer_key: project.consumer_key,
                consumer_secret: project.consumer_secret,
                passkey: project.passkey,
                short_code: summary.short_code,
                till_number,
            },
            sandbox,
            users,
        };
        write_manifest_if_configured(&result)?;
        Ok(result)
    }
}

pub fn write_manifest_if_configured(result: &BootstrapResult) -> Result<Option<String>> {
    let Some(path) = std::env::var("PESA_BOOTSTRAP_OUT")
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
    else {
        return Ok(None);
    };
    let json = serde_json::to_string_pretty(result)?;
    std::fs::write(&path, json)
        .with_context(|| format!("Failed to write bootstrap manifest to {path}"))?;
    Ok(Some(path))
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;
    use crate::RuntimeConfig;

    fn lookup(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
        let map: HashMap<String, String> = pairs
            .iter()
            .map(|(key, value)| (key.to_string(), value.to_string()))
            .collect();
        move |key| map.get(key).cloned()
    }

    #[test]
    fn from_lookup_returns_none_without_bootstrap_vars() {
        let config =
            BootstrapConfig::from_lookup(lookup(&[("PESA_CONTROL_URL", "http://127.0.0.1:3000")]))
                .unwrap();
        assert!(config.is_none());
    }

    #[test]
    fn loads_flat_env_and_override_precedence() {
        let config = BootstrapConfig::from_lookup(lookup(&[
            ("PESA_SHORTCODE", "600111"),
            ("PESA_PROJECT_NAME", "Env Project"),
            ("PESA_SANDBOX_PORT", "8100"),
            ("PESA_USER_COUNT", "2"),
            ("PESA_FIRST_USER_PHONE", "254700000110"),
            (
                "PESA_USERS_JSON",
                r#"[{"name":"Explicit","phone":"254700000100","balance":50,"pin":"9999"}]"#,
            ),
            (
                "PESA_BOOTSTRAP_OVERRIDE",
                r#"{"project":{"name":"Option Project"},"users":{"count":1}}"#,
            ),
        ]))
        .unwrap()
        .expect("bootstrap config");

        assert_eq!(
            config.business.unwrap().short_code.as_deref(),
            Some("600111")
        );
        assert_eq!(
            config.project.as_ref().unwrap().name.as_deref(),
            Some("Option Project")
        );
        let sandbox = config.sandbox.unwrap();
        assert_eq!(sandbox.port, Some(8100));
        let users = config.users.unwrap();
        assert_eq!(users.count, Some(1));
        assert!(users.explicit.is_none());
    }

    #[test]
    fn rejects_inline_and_file_together() {
        let err = BootstrapConfig::from_lookup(lookup(&[
            ("PESA_BOOTSTRAP", "{}"),
            ("PESA_BOOTSTRAP_FILE", "/tmp/bootstrap.json"),
        ]))
        .unwrap_err();
        assert!(err.to_string().contains("cannot both be set"));
    }

    #[test]
    fn loads_inline_json_and_json_file_configs() {
        let inline =
            BootstrapConfig::from_lookup(lookup(&[("PESA_BOOTSTRAP", r#"{"reset":true}"#)]))
                .unwrap()
                .unwrap();
        assert_eq!(inline.reset, Some(true));

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("bootstrap.json");
        std::fs::write(
            &path,
            r#"{"business":{"name":"File Business","shortCode":"600555"}}"#,
        )
        .unwrap();
        let path_string = path.to_string_lossy().to_string();
        let from_file =
            BootstrapConfig::from_lookup(lookup(&[("PESA_BOOTSTRAP_FILE", &path_string)]))
                .unwrap()
                .unwrap();
        assert_eq!(
            from_file.business.unwrap().name.as_deref(),
            Some("File Business")
        );
    }

    #[test]
    fn validates_duplicate_explicit_and_generated_phones() {
        let err = BootstrapConfig::from_lookup(lookup(&[
            ("PESA_FIRST_USER_PHONE", "254700000111"),
            ("PESA_USER_COUNT", "1"),
            (
                "PESA_USERS_JSON",
                r#"[{"name":"Alice","phone":"254700000111"}]"#,
            ),
        ]))
        .unwrap_err();
        assert!(err.to_string().contains("Duplicate user phone"));
    }

    #[tokio::test]
    async fn provisions_explicit_credentials_users_and_callbacks() {
        let mut runtime = Runtime::start(RuntimeConfig::memory()).await.unwrap();
        let config: BootstrapConfig = serde_json::from_value(serde_json::json!({
            "business": {
                "name": "Boot Business",
                "shortCode": "600123",
                "workingBalance": 500.0,
                "utilityBalance": 50.0,
                "paybill": {
                    "validationUrl": "http://example.test/c2b/validate",
                    "confirmationUrl": "http://example.test/c2b/confirm"
                },
                "till": {
                    "number": "600124",
                    "locationDescription": "Nairobi"
                }
            },
            "project": {
                "name": "Boot Project",
                "callbackUrl": "http://example.test/callback",
                "prefix": "boot_",
                "simulationMode": "AlwaysSuccess",
                "credentials": {
                    "consumerKey": "fixed-consumer-key",
                    "consumerSecret": "fixed-consumer-secret",
                    "passkey": "fixed-passkey"
                }
            },
            "sandbox": { "host": "127.0.0.1", "port": 0 },
            "users": {
                "balance": 200.0,
                "pin": "1234",
                "count": 1,
                "firstPhone": "254700000201",
                "explicit": [
                    {
                        "name": "Alice",
                        "phone": "254700000111",
                        "balance": 500.0,
                        "pin": "4321"
                    }
                ]
            }
        }))
        .unwrap();

        let result = runtime.apply_bootstrap(&config).await.unwrap();
        assert_eq!(result.business.name, "Boot Business");
        assert_eq!(result.business.short_code, "600123");
        assert_eq!(result.business.working_balance, 500.0);
        assert_eq!(result.business.utility_balance, 50.0);
        assert_eq!(result.business.till.as_ref().unwrap().till_number, 600124);
        assert_eq!(result.credentials.consumer_key, "fixed-consumer-key");
        assert_eq!(result.credentials.short_code, "600123");
        assert_eq!(result.credentials.till_number, Some(600124));
        assert_eq!(result.project.name, "Boot Project");
        assert_eq!(result.project.simulation_mode, "AlwaysSuccess");
        assert_eq!(
            result.project.callback_url.as_deref(),
            Some("http://example.test/callback")
        );
        let sandbox = result.sandbox.unwrap();
        assert!(sandbox.port > 0);
        assert_eq!(result.users.len(), 2);
        assert_eq!(result.users[0].phone, "254700000111");
        assert_eq!(result.users[0].balance, 500.0);
        assert_eq!(result.users[0].pin, "4321");
        assert_eq!(result.users[1].phone, "254700000201");
        assert_eq!(result.users[1].balance, 200.0);

        let again = runtime.apply_bootstrap(&config).await.unwrap();
        assert_eq!(again.business.id, result.business.id);
        assert_eq!(again.project.id, result.project.id);
        assert_eq!(again.users.len(), 2);

        let extra = runtime
            .dispatch(
                "create_user",
                serde_json::json!({
                    "name": "Extra",
                    "phone": "254700000999",
                    "balance": 10.0,
                    "pin": "1111"
                }),
            )
            .await
            .unwrap();
        assert_eq!(extra["phone"], "254700000999");
        let reset = runtime.reset_and_bootstrap(&config).await.unwrap();
        assert_eq!(reset.users.len(), 2);
        assert_eq!(reset.credentials.consumer_key, "fixed-consumer-key");

        runtime.shutdown().await.unwrap();
    }

    #[tokio::test]
    async fn generates_deterministic_users_from_count() {
        let mut runtime = Runtime::start(RuntimeConfig::memory()).await.unwrap();
        let config = BootstrapConfig::from_lookup(lookup(&[
            ("PESA_SANDBOX_AUTO_START", "false"),
            ("PESA_USER_COUNT", "3"),
            ("PESA_FIRST_USER_PHONE", "254700000301"),
            ("PESA_USER_BALANCE", "75"),
            ("PESA_USER_PIN", "2468"),
        ]))
        .unwrap()
        .unwrap();

        let result = runtime.apply_bootstrap(&config).await.unwrap();
        assert!(result.sandbox.is_none());
        let phones: Vec<String> = result.users.iter().map(|user| user.phone.clone()).collect();
        assert_eq!(
            phones,
            vec![
                "254700000301".to_string(),
                "254700000302".to_string(),
                "254700000303".to_string()
            ]
        );
        assert!(result.users.iter().all(|user| user.balance == 75.0));
        assert!(result.users.iter().all(|user| user.pin == "2468"));
        runtime.shutdown().await.unwrap();
    }
}
