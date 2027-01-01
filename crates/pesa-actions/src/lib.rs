use serde::{Deserialize, Serialize};
use serde_json::Value;

pub mod events;
pub mod schema;
pub mod ts;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ActionExposures {
    pub rpc: bool,
    pub ui: bool,
    pub cli: bool,
    pub mcp: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActionDescriptor {
    pub name: String,
    pub description: String,
    pub arg_names: Vec<String>,
    pub args_schema: Value,
    pub result_schema: Value,
    pub context_required: bool,
    pub read_only: bool,
    pub destructive: bool,
    pub ui_only: bool,
    pub exposures: ActionExposures,
    pub mcp_core: bool,
    pub mcp_priority: u16,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EventDescriptor {
    pub name: String,
    pub description: String,
    pub payload_schema: Value,
}

#[derive(Debug, thiserror::Error)]
pub enum ActionError {
    #[error("unknown action: {0}")]
    UnknownAction(String),

    #[error("invalid arguments for action '{action}': {message}")]
    InvalidArgs { action: String, message: String },

    #[error("action '{action}' failed: {source}")]
    Handler {
        action: String,
        #[source]
        source: anyhow::Error,
    },

    #[error("failed to serialize result of action '{action}': {message}")]
    Serialization { action: String, message: String },
}

impl ActionError {
    pub fn handler<E: Into<anyhow::Error>>(action: &str, err: E) -> Self {
        Self::Handler {
            action: action.to_string(),
            source: err.into(),
        }
    }
}

pub fn decode_args<T: serde::de::DeserializeOwned>(
    action: &str,
    params: Value,
) -> Result<T, ActionError> {
    let params = if params.is_null() {
        Value::Object(Default::default())
    } else {
        params
    };

    serde_json::from_value(params).map_err(|err| ActionError::InvalidArgs {
        action: action.to_string(),
        message: err.to_string(),
    })
}

pesa_macros::declare_actions! {
    /// Start a sandbox HTTP server for a project and return its base URL.
    #[mcp_core]
    #[mcp_priority(20)]
    start_sandbox(project_id: u32, host: Option<String>, port: Option<u16>) -> String => pesa_core::sandboxes::ui::start_sandbox,
    /// Stop a running project sandbox.
    #[mcp_core]
    #[mcp_priority(21)]
    stop_sandbox(project_id: u32) -> () => pesa_core::sandboxes::ui::stop_sandbox,
    /// Read the live status of a project sandbox.
    #[read_only]
    #[mcp_core]
    #[mcp_priority(19)]
    sandbox_status(project_id: u32) -> pesa_core::sandboxes::SandboxStatusResult => pesa_core::sandboxes::ui::sandbox_status,
    /// List all sandboxes known to the runtime.
    #[read_only]
    #[mcp_core]
    #[mcp_priority(18)]
    list_running_sandboxes() -> Vec<pesa_core::sandboxes::Status> => pesa_core::sandboxes::ui::list_running_sandboxes,

    /// Create a project under a business.
    #[mcp_core]
    #[mcp_priority(15)]
    create_project(input: pesa_core::projects::CreateProject) -> pesa_core::projects::ProjectDetails => pesa_core::projects::ui::create_project,
    /// Get a project with its credentials.
    #[read_only]
    #[mcp_core]
    #[mcp_priority(14)]
    get_project(id: u32) -> pesa_core::projects::ProjectDetails => pesa_core::projects::ui::get_project,
    /// List all projects.
    #[read_only]
    #[mcp_core]
    #[mcp_priority(13)]
    get_projects() -> Vec<pesa_core::projects::ProjectSummary> => pesa_core::projects::ui::get_projects,
    /// List projects belonging to a business.
    #[read_only]
    get_projects_by_business_id(business_id: u32) -> Vec<pesa_core::projects::ProjectSummary> => pesa_core::projects::ui::get_projects_by_business_id,
    /// Update a project.
    update_project(id: u32, input: pesa_core::projects::UpdateProject) -> Option<pesa_core::projects::Project> => pesa_core::projects::ui::update_project,
    /// Delete a project.
    #[destructive]
    delete_project(id: u32) -> bool => pesa_core::projects::ui::delete_project,

    /// Create a business.
    #[mcp_core]
    #[mcp_priority(12)]
    create_business(input: pesa_core::business::CreateBusiness) -> pesa_core::business::Business => pesa_core::business::ui::create_business,
    /// Get a business summary.
    #[read_only]
    #[mcp_core]
    #[mcp_priority(11)]
    get_business(id: u32) -> pesa_core::business::BusinessSummary => pesa_core::business::ui::get_business,
    /// List all businesses.
    #[read_only]
    #[mcp_core]
    #[mcp_priority(10)]
    get_businesses() -> Vec<pesa_core::business::Business> => pesa_core::business::ui::get_businesses,
    /// Update a business.
    update_business(id: u32, input: pesa_core::business::UpdateBusiness) -> Option<pesa_core::business::Business> => pesa_core::business::ui::update_business,
    /// Delete a business.
    #[destructive]
    delete_business(id: u32) -> bool => pesa_core::business::ui::delete_business,

    /// Create a business operator.
    create_operator(input: pesa_core::business_operators::ui::CreateOperatorPayload) -> pesa_core::business_operators::BusinessOperator => pesa_core::business_operators::ui::create_operator,
    /// List operators for a business.
    #[read_only]
    get_operators_by_business(business_id: u32) -> Vec<pesa_core::business_operators::BusinessOperator> => pesa_core::business_operators::ui::get_operators_by_business,
    /// Delete a business operator.
    #[destructive]
    delete_operator(operator_id: u32) -> bool => pesa_core::business_operators::ui::delete_operator,

    /// List sandbox users.
    #[read_only]
    #[mcp_core]
    #[mcp_priority(16)]
    get_users() -> Vec<pesa_core::accounts::user_profiles::User> => pesa_core::accounts::user_profiles::ui::get_users,
    /// Create a sandbox user.
    #[mcp_core]
    #[mcp_priority(17)]
    create_user(name: String, phone: String, balance: f64, pin: String) -> pesa_core::accounts::user_profiles::User => pesa_core::accounts::user_profiles::ui::create_user,
    /// Disable a sandbox user.
    #[destructive]
    remove_user(user_id: u32) -> () => pesa_core::accounts::user_profiles::ui::remove_user,
    /// Get a sandbox user.
    #[read_only]
    get_user(user_id: u32) -> Option<pesa_core::accounts::user_profiles::User> => pesa_core::accounts::user_profiles::ui::get_user,
    /// Generate an unsaved sample user.
    #[no_context]
    #[read_only]
    generate_user() -> pesa_core::accounts::user_profiles::User => pesa_core::accounts::user_profiles::ui::generate_user,
    /// Generate multiple unsaved sample users.
    #[no_context]
    #[read_only]
    generate_users(count: u32) -> Vec<pesa_core::accounts::user_profiles::User> => pesa_core::accounts::user_profiles::ui::generate_users,
    /// Find a user by phone number.
    #[read_only]
    get_user_by_phone(phone: String) -> Option<pesa_core::accounts::user_profiles::User> => pesa_core::accounts::user_profiles::ui::get_user_by_phone,
    /// Update a user's name, PIN, or phone number.
    update_user(user_id: u32, name: Option<String>, pin: Option<String>, phone: Option<String>) -> () => pesa_core::accounts::user_profiles::ui::update_user,

    /// Create a paybill account.
    create_paybill_account(input: pesa_core::accounts::paybill_accounts::CreatePaybillAccount) -> pesa_core::accounts::paybill_accounts::PaybillAccount => pesa_core::accounts::paybill_accounts::ui::create_paybill_account,
    /// Get a paybill account with balance details.
    #[read_only]
    get_paybill_account(id: u32) -> pesa_core::accounts::paybill_accounts::PaybillAccountDetails => pesa_core::accounts::paybill_accounts::ui::get_paybill_account,
    /// List all paybill accounts.
    #[read_only]
    get_paybill_accounts() -> Vec<pesa_core::accounts::paybill_accounts::PaybillAccountDetails> => pesa_core::accounts::paybill_accounts::ui::get_paybill_accounts,
    /// List paybill accounts for a business.
    #[read_only]
    get_paybill_accounts_by_business_id(business_id: u32) -> Vec<pesa_core::accounts::paybill_accounts::PaybillAccountDetails> => pesa_core::accounts::paybill_accounts::ui::get_paybill_accounts_by_business_id,
    /// Update a paybill account.
    update_paybill_account(id: u32, input: pesa_core::accounts::paybill_accounts::UpdatePaybillAccount) -> Option<pesa_core::accounts::paybill_accounts::PaybillAccount> => pesa_core::accounts::paybill_accounts::ui::update_paybill_account,
    /// Delete a paybill account.
    #[destructive]
    delete_paybill_account(id: u32) -> bool => pesa_core::accounts::paybill_accounts::ui::delete_paybill_account,

    /// Create a till account.
    create_till_account(input: pesa_core::accounts::till_accounts::CreateTillAccount) -> pesa_core::accounts::till_accounts::TillAccount => pesa_core::accounts::till_accounts::ui::create_till_account,
    /// Get a till account.
    #[read_only]
    get_till_account(id: u32) -> pesa_core::accounts::till_accounts::TillAccount => pesa_core::accounts::till_accounts::ui::get_till_account,
    /// List all till accounts.
    #[read_only]
    get_till_accounts() -> Vec<pesa_core::accounts::till_accounts::TillAccount> => pesa_core::accounts::till_accounts::ui::get_till_accounts,
    /// List till accounts for a business.
    #[read_only]
    get_till_accounts_by_business_id(business_id: u32) -> Vec<pesa_core::accounts::till_accounts::TillAccount> => pesa_core::accounts::till_accounts::ui::get_till_accounts_by_business_id,
    /// Update a till account.
    update_till_account(id: u32, input: pesa_core::accounts::till_accounts::UpdateTillAccount) -> Option<pesa_core::accounts::till_accounts::TillAccount> => pesa_core::accounts::till_accounts::ui::update_till_account,
    /// Delete a till account.
    #[destructive]
    delete_till_account(id: u32) -> bool => pesa_core::accounts::till_accounts::ui::delete_till_account,

    /// Get a transaction by ID.
    #[read_only]
    #[mcp_core]
    #[mcp_priority(26)]
    get_transaction(transaction_id: String) -> Option<pesa_core::transactions::Transaction> => pesa_core::transactions::ui::get_transaction,
    /// List transactions matching a filter.
    #[read_only]
    #[mcp_core]
    #[mcp_priority(25)]
    list_transactions(filter: pesa_core::transactions::TransactionFilter) -> Vec<pesa_core::transactions::Transaction> => pesa_core::transactions::ui::list_transactions,
    /// List system transactions.
    #[read_only]
    list_system_transactions(limit: Option<u32>, offset: Option<u32>) -> Vec<pesa_core::transactions::Transaction> => pesa_core::transactions::ui::list_system_transactions,
    /// Count transactions matching a filter.
    #[read_only]
    count_transactions(filter: pesa_core::transactions::TransactionFilter) -> u64 => pesa_core::transactions::ui::count_transactions,
    /// Find a transaction by checkout request ID.
    #[read_only]
    get_transaction_by_checkout_request(checkout_request_id: String) -> Option<pesa_core::transactions::Transaction> => pesa_core::transactions::ui::get_transaction_by_checkout_request,
    /// List transactions sent by a user.
    #[read_only]
    get_user_transactions(user_id: u32, limit: Option<u64>, offset: Option<u64>) -> Vec<pesa_core::transactions::Transaction> => pesa_core::transactions::ui::get_user_transactions,
    /// List the most recent transactions.
    #[read_only]
    #[mcp_core]
    #[mcp_priority(24)]
    get_recent_transactions(limit: Option<u64>) -> Vec<pesa_core::transactions::Transaction> => pesa_core::transactions::ui::get_recent_transactions,
    /// Get aggregate transaction statistics.
    #[read_only]
    get_transaction_stats() -> pesa_core::transactions::ui::TransactionStats => pesa_core::transactions::ui::get_transaction_stats,
    /// Query transaction history with scopes, filters, and sorting.
    #[read_only]
    get_transaction_history(filter: pesa_core::transactions_log::history::HistoryFilter) -> Vec<pesa_core::transactions_log::history::TransactionHistoryEntry> => pesa_core::transactions_log::ui::get_transaction_history,
    /// Transfer funds between ledger accounts.
    transfer(source: Option<u32>, destination: u32, amount: i64, txn_type: pesa_core::transactions::TransactionType, notes: Option<pesa_core::transactions::TransactionNote>) -> pesa_core::transactions::Transaction => pesa_core::transactions::ui::transfer,
    /// Reverse a completed transaction.
    #[destructive]
    reverse(id: String) -> pesa_core::transactions::Transaction => pesa_core::transactions::ui::reverse,
    /// Pay a paybill or till with the C2B simulation flow.
    lipa(args: pesa_core::transactions::ui::LipaArgs) -> () => pesa_core::transactions::ui::lipa,

    /// Get a transaction log entry.
    #[read_only]
    get_transaction_log(transaction_id: u32) -> Option<pesa_core::transactions_log::TransactionLog> => pesa_core::transactions_log::ui::get_transaction_log,
    /// Get a full transaction log entry.
    #[read_only]
    get_full_transaction_log(transaction_log_id: u32) -> Option<pesa_core::transactions_log::FullTransactionLog> => pesa_core::transactions_log::ui::get_full_transaction_log,
    /// List full transaction logs for an account.
    #[read_only]
    list_full_transaction_logs(account_id: i32, limit: Option<u64>, offset: Option<u64>) -> Vec<pesa_core::transactions_log::FullTransactionLog> => pesa_core::transactions_log::ui::list_full_transaction_logs,
    /// List full transaction logs for several accounts.
    #[read_only]
    list_accounts_full_transaction_logs(accounts: Vec<u32>, limit: Option<u64>, offset: Option<u64>) -> Vec<pesa_core::transactions_log::FullTransactionLog> => pesa_core::transactions_log::ui::list_accounts_full_transaction_logs,
    /// Count transaction log entries for accounts.
    #[read_only]
    count_transaction_logs(accounts: Vec<u32>) -> u64 => pesa_core::transactions_log::ui::count_transaction_logs,

    /// Get an API log entry.
    #[read_only]
    get_api_log(log_id: String) -> Option<pesa_core::api_logs::ApiLog> => pesa_core::api_logs::ui::get_api_log,
    /// Get an API log entry with its linked request lifecycle details.
    #[read_only]
    get_api_log_details(log_id: String) -> Option<pesa_core::api_logs::ApiLogDetail> => pesa_core::api_logs::ui::get_api_log_detail,
    /// Update mutable fields of an API log entry.
    update_api_log(log_id: String, request: pesa_core::api_logs::UpdateApiLogRequest) -> Option<pesa_core::api_logs::ApiLog> => pesa_core::api_logs::ui::update_api_log,
    /// Delete an API log entry.
    #[destructive]
    delete_api_log(log_id: String) -> bool => pesa_core::api_logs::ui::delete_api_log,
    /// List API logs matching a filter.
    #[read_only]
    #[mcp_core]
    #[mcp_priority(27)]
    list_api_logs(filter: pesa_core::api_logs::ui::ApiLogFilter) -> Vec<pesa_core::api_logs::ApiLog> => pesa_core::api_logs::ui::list_api_logs,
    /// Count API logs matching filters.
    #[read_only]
    count_api_logs(project_id: Option<i64>, method: Option<String>, path: Option<String>, status_code: Option<i32>) -> usize => pesa_core::api_logs::ui::count_api_logs,
    /// List API logs for a project.
    #[read_only]
    #[mcp_core]
    #[mcp_priority(28)]
    get_project_api_logs(project_id: u32, filter: pesa_core::api_logs::ui::ApiLogFilter) -> Vec<pesa_core::api_logs::ApiLog> => pesa_core::api_logs::ui::get_project_api_logs,
    /// List API logs for a project filtered by HTTP method.
    #[read_only]
    get_api_logs_by_method(project_id: u32, method: String, limit: Option<u64>) -> Vec<pesa_core::api_logs::ApiLog> => pesa_core::api_logs::ui::get_api_logs_by_method,

    /// Create a transaction cost rule.
    create_transaction_cost(data: pesa_core::transaction_costs::ui::TransactionCostData) -> pesa_core::transaction_costs::TransactionCost => pesa_core::transaction_costs::ui::create_transaction_cost,
    /// List transaction cost rules.
    #[read_only]
    list_transaction_costs() -> Vec<pesa_core::transaction_costs::TransactionCost> => pesa_core::transaction_costs::ui::list_transaction_costs,
    /// Update a transaction cost rule.
    update_transaction_cost(id: i32, data: pesa_core::transaction_costs::ui::TransactionCostData) -> pesa_core::transaction_costs::TransactionCost => pesa_core::transaction_costs::ui::update_transaction_cost,
    /// Delete a transaction cost rule.
    #[destructive]
    delete_transaction_cost(id: i32) -> () => pesa_core::transaction_costs::ui::delete_transaction_cost,
    /// Calculate the fee for a transaction type and amount.
    #[read_only]
    calculate_transaction_fee(txn_type: pesa_core::transactions::TransactionType, amount: i64) -> i64 => pesa_core::transaction_costs::ui::calculate_transaction_fee,

    /// Resolve a pending STK push prompt.
    #[mcp_core]
    #[mcp_priority(23)]
    resolve_stk_prompt(checkout_id: String, result: pesa_core::server::api::stkpush::ui::UserResponse) -> bool => pesa_core::server::api::stkpush::ui::resolve_stk_prompt,
    /// List STK push prompts that are still waiting for a response.
    #[read_only]
    #[mcp_core]
    #[mcp_priority(22)]
    list_pending_stk_prompts() -> Vec<pesa_core::server::api::stkpush::ui::PendingStkPrompt> => pesa_core::server::api::stkpush::ui::list_pending_stk_prompts,
    /// Resolve a pending B2B Express Checkout prompt.
    resolve_b2b_express_prompt(request_ref_id: String, result: pesa_core::server::api::b2b_express_checkout::ui::B2bExpressPromptResponse) -> bool => pesa_core::server::api::b2b_express_checkout::ui::resolve_b2b_express_prompt,
    /// List B2B Express Checkout prompts that are still waiting for a response.
    #[read_only]
    list_pending_b2b_express_prompts() -> Vec<pesa_core::server::api::b2b_express_checkout::ui::PendingB2bExpressPrompt> => pesa_core::server::api::b2b_express_checkout::ui::list_pending_b2b_express_prompts,
    /// Get static application metadata.
    #[no_context]
    #[read_only]
    get_app_info() -> pesa_core::info::AppInfo => pesa_core::info::get_app_info,

    /// Read application settings.
    #[read_only]
    get_settings() -> pesa_core::settings::models::AppSettings => pesa_core::settings::ui::get_settings,
    /// Replace application settings.
    set_settings(settings: pesa_core::settings::models::AppSettings) -> () => pesa_core::settings::ui::set_settings,
    /// Generate an encrypted M-Pesa security credential.
    generate_security_credential(password: String) -> String => pesa_core::settings::ui::generate_security_credential,

    /// Get a ledger account.
    #[read_only]
    get_account(id: u32) -> pesa_core::accounts::Account => pesa_core::accounts::ui::get_account,
    /// Create a ledger account.
    create_account(account_type: pesa_core::accounts::AccountType, initial_balance: i64) -> u32 => pesa_core::accounts::ui::create_account,
    /// Clear all application data from the database.
    #[destructive]
    clear_all_data() -> () => pesa_core::system::ui::clear_all_data,

    /// Get a utility account.
    #[read_only]
    get_utility_account(id: u32) -> Option<pesa_core::accounts::utility_accounts::UtilityAccount> => pesa_core::accounts::utility_accounts::ui::get_utility_account,
    /// Get a business's utility account.
    #[read_only]
    get_utility_account_by_business_id(business_id: u32) -> Option<pesa_core::accounts::utility_accounts::UtilityAccount> => pesa_core::accounts::utility_accounts::ui::get_utility_account_by_business_id,
    /// Get an MMF account.
    #[read_only]
    get_mmf_account(id: u32) -> Option<pesa_core::accounts::mmf_accounts::MmfAccount> => pesa_core::accounts::mmf_accounts::ui::get_mmf_account,
    /// Get a business's MMF account.
    #[read_only]
    get_mmf_account_by_business_id(business_id: u32) -> Option<pesa_core::accounts::mmf_accounts::MmfAccount> => pesa_core::accounts::mmf_accounts::ui::get_mmf_account_by_business_id,
    /// Settle business revenue charges.
    revenue_settlement(business_id: u32) -> () => pesa_core::business::ui::revenue_settlement,

    /// Get transaction manager runtime statistics.
    #[read_only]
    get_transaction_manager_stats() -> pesa_core::app::TransactionManagerStats => pesa_core::system::ui::get_transaction_manager_stats,
    /// Run the built-in self-test suite in the background.
    run_self_tests(mode: pesa_core::self_test::TestMode) -> () => pesa_core::self_test::ui::run_self_tests,
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn decode_args_normalizes_null_to_empty_object() {
        let args: __action_args::ActionGetUsersArgs =
            decode_args("get_users", Value::Null).unwrap();
        let _ = args;

        let args: __action_args::ActionGetUsersArgs = decode_args("get_users", json!({})).unwrap();
        let _ = args;
    }

    #[test]
    fn decode_args_accepts_camel_case_wire_keys() {
        let args: __action_args::ActionCreateAccountArgs = decode_args(
            "create_account",
            json!({"accountType": "user", "initialBalance": 500}),
        )
        .unwrap();

        assert_eq!(args.account_type, pesa_core::accounts::AccountType::User);
        assert_eq!(args.initial_balance, 500);
    }

    #[test]
    fn decode_args_rejects_snake_case_keys_and_missing_fields() {
        let err = decode_args::<__action_args::ActionCreateAccountArgs>(
            "create_account",
            json!({"account_type": "user", "initial_balance": 500}),
        )
        .unwrap_err();
        assert!(matches!(
            err,
            ActionError::InvalidArgs { ref action, .. } if action == "create_account"
        ));

        let err = decode_args::<__action_args::ActionGetProjectArgs>("get_project", json!({}))
            .unwrap_err();
        assert!(matches!(
            err,
            ActionError::InvalidArgs { ref action, .. } if action == "get_project"
        ));
    }

    #[test]
    fn decode_args_rejects_wrong_value_types() {
        let err = decode_args::<__action_args::ActionGetProjectArgs>(
            "get_project",
            json!({"id": "not-a-number"}),
        )
        .unwrap_err();

        assert!(matches!(
            err,
            ActionError::InvalidArgs { ref action, .. } if action == "get_project"
        ));
    }
}
