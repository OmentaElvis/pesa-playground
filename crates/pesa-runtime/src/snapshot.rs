use pesa_core::{
    AppContext,
    accounts::user_profiles::User,
    api_logs::{ApiLog, ApiLogFilter},
    business::Business,
    projects::ProjectSummary,
    sandboxes::Status,
    server::api::{
        b2b_express_checkout::ui::PendingB2bExpressPrompt, stkpush::ui::PendingStkPrompt,
    },
    settings::models::AppSettings,
};
use serde::Serialize;

use crate::RuntimeEventBus;

/// Initial UI state plus the event cursor needed to resume from the live stream.
#[derive(Serialize)]
pub struct RuntimeSnapshot {
    pub cursor: u64,
    pub settings: AppSettings,
    pub businesses: Vec<Business>,
    pub projects: Vec<ProjectSummary>,
    pub users: Vec<User>,
    pub sandboxes: Vec<Status>,
    pub pending_stk_prompts: Vec<PendingStkPrompt>,
    pub pending_b2b_express_prompts: Vec<PendingB2bExpressPrompt>,
    pub api_logs: Vec<ApiLog>,
}

pub async fn build_snapshot(
    context: &AppContext,
    events: &RuntimeEventBus,
) -> anyhow::Result<RuntimeSnapshot> {
    // Capture the cursor before reading state so any event published while the
    // snapshot is being assembled is replayed after it.
    let cursor = events.cursor();
    let settings = context.settings.get().await;
    let businesses = pesa_core::business::ui::get_businesses(context).await?;
    let projects = pesa_core::projects::ui::get_projects(context).await?;
    let users = pesa_core::accounts::user_profiles::ui::get_users(context).await?;
    let sandboxes = pesa_core::sandboxes::ui::list_running_sandboxes(context).await?;
    let pending_stk_prompts =
        pesa_core::server::api::stkpush::ui::list_pending_stk_prompts(context).await?;
    let pending_b2b_express_prompts =
        pesa_core::server::api::b2b_express_checkout::ui::list_pending_b2b_express_prompts(context)
            .await?;
    let api_logs = pesa_core::api_logs::ui::list_api_logs(
        context,
        ApiLogFilter {
            limit: Some(50),
            ..Default::default()
        },
    )
    .await?;

    Ok(RuntimeSnapshot {
        cursor,
        settings,
        businesses,
        projects,
        users,
        sandboxes,
        pending_stk_prompts,
        pending_b2b_express_prompts,
        api_logs,
    })
}
