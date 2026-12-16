use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::events::event_contract;
use crate::{ActionDescriptor, describe_actions};

pub const CONTRACT_VERSION: u32 = 1;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActionContract {
    pub version: u32,
    pub actions: Vec<ActionDescriptor>,
}

pub fn action_contract() -> ActionContract {
    ActionContract {
        version: CONTRACT_VERSION,
        actions: describe_actions(),
    }
}

pub fn action_contract_json() -> Value {
    serde_json::to_value(action_contract()).expect("failed to serialize action contract")
}

pub fn event_contract_json() -> Value {
    serde_json::to_value(event_contract()).expect("failed to serialize event contract")
}
