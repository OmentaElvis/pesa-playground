use chrono::{DateTime, Utc};
use schemars::JsonSchema;

use anyhow::Context;
use sea_orm::prelude::DateTimeUtc;
use sea_orm::{
    ColumnTrait, ConnectionTrait, DbErr, EntityTrait, FromQueryResult, QueryFilter, RelationTrait,
};
use serde::{Deserialize, Deserializer, Serialize};
use strum::{Display, EnumString};

use crate::{
    api_keys::ApiKey,
    settings::models::{AppSettings, B2bExpressPromptSettings, StkPromptSettings},
};

pub mod db;
pub mod ui;

#[derive(Serialize, Deserialize, Debug, Clone, JsonSchema)]
pub struct Project {
    pub id: u32,
    pub name: String,
    pub simulation_mode: SimulationMode,
    pub stk_delay: u32,
    pub txn_delay: Option<u32>,
    pub stk_prompt: Option<StkPromptSettings>,
    pub b2b_express_prompt: Option<B2bExpressPromptSettings>,
    pub prefix: Option<String>,
    pub created_at: DateTimeUtc,
}

#[derive(Display, EnumString, Debug, PartialEq, Serialize, Deserialize, Clone, JsonSchema)]
pub enum SimulationMode {
    AlwaysSuccess,
    AlwaysFail,
    Random,
    Realistic,
}

#[derive(Serialize, Deserialize, Debug, Clone, JsonSchema)]
pub struct CreateProject {
    pub business_id: u32,
    pub name: String,
    pub simulation_mode: SimulationMode,
    pub stk_delay: u32,
    #[serde(default)]
    pub txn_delay: Option<u32>,
    #[serde(default)]
    pub stk_prompt: Option<StkPromptSettings>,
    #[serde(default)]
    pub b2b_express_prompt: Option<B2bExpressPromptSettings>,
    pub prefix: Option<String>,
}

/// Optional fixed credentials used by explicit bootstrap provisioning.
#[derive(Debug, Clone, Default)]
pub struct ProjectCredentialOverrides {
    pub consumer_key: Option<String>,
    pub consumer_secret: Option<String>,
    pub passkey: Option<String>,
}

#[derive(Serialize, Deserialize, Debug, Default, Clone, JsonSchema)]
pub struct UpdateProject {
    pub name: Option<String>,
    pub simulation_mode: Option<SimulationMode>,
    pub stk_delay: Option<u32>,
    #[serde(
        default,
        deserialize_with = "deserialize_optional_prompt_override",
        skip_serializing_if = "Option::is_none"
    )]
    #[schemars(with = "Option<u32>")]
    pub txn_delay: Option<Option<u32>>,
    #[serde(
        default,
        deserialize_with = "deserialize_optional_prompt_override",
        skip_serializing_if = "Option::is_none"
    )]
    #[schemars(with = "Option<StkPromptSettings>")]
    pub stk_prompt: Option<Option<StkPromptSettings>>,
    #[serde(
        default,
        deserialize_with = "deserialize_optional_prompt_override",
        skip_serializing_if = "Option::is_none"
    )]
    #[schemars(with = "Option<B2bExpressPromptSettings>")]
    pub b2b_express_prompt: Option<Option<B2bExpressPromptSettings>>,
    pub prefix: Option<String>,
}

fn deserialize_optional_prompt_override<'de, D, T>(
    deserializer: D,
) -> Result<Option<Option<T>>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::<T>::deserialize(deserializer).map(Some)
}

fn parse_prompt_settings<T: serde::de::DeserializeOwned>(value: &Option<String>) -> Option<T> {
    value
        .as_deref()
        .and_then(|serialized| serde_json::from_str(serialized).ok())
}

fn serialize_prompt_settings<T: Serialize>(value: &Option<T>) -> anyhow::Result<Option<String>> {
    value
        .as_ref()
        .map(serde_json::to_string)
        .transpose()
        .context("Failed to serialize project prompt settings")
}

#[derive(Serialize, Debug)]
pub struct ProjectCredentials {
    pub consumer_key: String,
    pub consumer_secret: String,
    pub project_id: i64,
}

#[derive(Serialize, Deserialize, Debug, JsonSchema)]
pub struct ProjectDetails {
    pub id: u32,
    pub name: String,
    pub simulation_mode: SimulationMode,
    pub business_id: u32,
    pub stk_delay: u32,
    pub txn_delay: Option<u32>,
    pub stk_prompt: Option<StkPromptSettings>,
    pub b2b_express_prompt: Option<B2bExpressPromptSettings>,
    pub prefix: Option<String>,
    pub created_at: DateTime<Utc>,
    pub consumer_key: String,
    pub consumer_secret: String,
    pub passkey: String,
}

#[derive(Serialize, Deserialize, Debug, Default, FromQueryResult, JsonSchema)]
pub struct ProjectSummary {
    pub id: u32,
    pub name: String,
    pub simulation_mode: String,
    pub business_id: u32,
    pub business_name: String,
    pub created_at: DateTime<Utc>,
    pub short_code: String,
}

#[derive(Debug, Clone, Default)]
pub struct ProjectFilter {
    pub name: Option<String>,
    pub simulation_mode: Option<SimulationMode>,
    pub created_after: Option<i64>,
    pub created_before: Option<i64>,
    pub limit: Option<u64>,
    pub offset: Option<u64>,
}

impl Project {
    pub async fn get_by_id<C>(db: &C, id: u32) -> Result<Option<Project>, DbErr>
    where
        C: ConnectionTrait,
    {
        let project = db::Entity::find_by_id(id).one(db).await?;
        Ok(project.as_ref().map(|p| p.into()))
    }

    pub async fn get_by_name<C>(db: &C, name: &str) -> Result<Option<Project>, DbErr>
    where
        C: ConnectionTrait,
    {
        let project = db::Entity::find()
            .filter(db::Column::Name.eq(name))
            .one(db)
            .await?;
        Ok(project.as_ref().map(|p| p.into()))
    }

    pub async fn create<C>(db: &C, input: CreateProject) -> anyhow::Result<ProjectDetails>
    where
        C: ConnectionTrait,
    {
        Self::create_with_credentials(db, input, ProjectCredentialOverrides::default()).await
    }

    pub async fn create_with_credentials<C>(
        db: &C,
        input: CreateProject,
        credentials: ProjectCredentialOverrides,
    ) -> anyhow::Result<ProjectDetails>
    where
        C: ConnectionTrait,
    {
        use sea_orm::ActiveModelTrait;
        use sea_orm::ActiveValue::Set;

        let business = crate::business::Business::get_by_id(db, input.business_id)
            .await?
            .ok_or_else(|| anyhow::anyhow!("Business with ID {} not found", input.business_id))?;
        if business.short_code == crate::business::KRA_SHORT_CODE {
            return Err(anyhow::anyhow!(
                "Projects cannot be created for business shortcode {}",
                crate::business::KRA_SHORT_CODE
            ));
        }

        let stk_prompt = serialize_prompt_settings(&input.stk_prompt)?;
        let b2b_express_prompt = serialize_prompt_settings(&input.b2b_express_prompt)?;

        let create = db::ActiveModel {
            business_id: Set(input.business_id),
            name: Set(input.name.clone()),
            prefix: Set(input.prefix),
            simulation_mode: Set(input.simulation_mode.to_string()),
            stk_delay: Set(input.stk_delay),
            txn_delay: Set(input.txn_delay),
            stk_prompt: Set(stk_prompt),
            b2b_express_prompt: Set(b2b_express_prompt),
            created_at: Set(Utc::now().to_utc()),
            ..Default::default()
        };

        let project = create
            .insert(db)
            .await
            .context("Failed to create project")?;

        let mut key = crate::api_keys::ApiKey::generate(project.id);
        if let Some(consumer_key) = credentials.consumer_key {
            key.consumer_key = consumer_key;
        }
        if let Some(consumer_secret) = credentials.consumer_secret {
            key.consumer_secret = consumer_secret;
        }
        if let Some(passkey) = credentials.passkey {
            key.passkey = passkey;
        }
        let key = ApiKey::create(db, key)
            .await
            .context("Failed to create api keys")?;

        Ok(ProjectDetails {
            id: project.id,
            name: project.name,
            simulation_mode: input.simulation_mode,
            stk_delay: project.stk_delay,
            txn_delay: project.txn_delay,
            stk_prompt: parse_prompt_settings(&project.stk_prompt),
            b2b_express_prompt: parse_prompt_settings(&project.b2b_express_prompt),
            prefix: project.prefix,
            created_at: project.created_at,
            consumer_key: key.consumer_key,
            consumer_secret: key.consumer_secret,
            passkey: key.passkey,
            business_id: project.business_id,
        })
    }

    pub async fn ensure_credentials<C>(
        db: &C,
        project_id: u32,
        credentials: ProjectCredentialOverrides,
    ) -> anyhow::Result<ProjectDetails>
    where
        C: ConnectionTrait,
    {
        let mut key = crate::api_keys::ApiKey::read_by_project_id(db, project_id)
            .await
            .context("Failed to read project API keys")?
            .ok_or_else(|| anyhow::anyhow!("API keys for project {project_id} not found"))?;
        let mut changed = false;
        if let Some(consumer_key) = credentials.consumer_key {
            if key.consumer_key != consumer_key {
                key.consumer_key = consumer_key;
                changed = true;
            }
        }
        if let Some(consumer_secret) = credentials.consumer_secret {
            if key.consumer_secret != consumer_secret {
                key.consumer_secret = consumer_secret;
                changed = true;
            }
        }
        if let Some(passkey) = credentials.passkey {
            if key.passkey != passkey {
                key.passkey = passkey;
                changed = true;
            }
        }
        if changed {
            crate::api_keys::ApiKey::update(db, &key)
                .await
                .context("Failed to update project API keys")?;
        }
        Self::get_details(db, project_id).await
    }

    pub async fn get_all<C>(db: &C) -> anyhow::Result<Vec<ProjectSummary>>
    where
        C: ConnectionTrait,
    {
        use sea_orm::{JoinType, QuerySelect};

        let projects = db::Entity::find()
            .join(JoinType::InnerJoin, db::Relation::Business.def())
            .select_only()
            .column(db::Column::Id)
            .column(db::Column::Name)
            .column(db::Column::SimulationMode)
            .column(db::Column::CreatedAt)
            .column(db::Column::BusinessId)
            .column(db::Column::StkDelay)
            .column(crate::business::db::Column::ShortCode)
            .column_as(crate::business::db::Column::Name, "business_name")
            .into_model::<ProjectSummary>()
            .all(db)
            .await
            .context("Failed to fetch projects")?;

        Ok(projects)
    }

    pub async fn get_by_business_id<C>(
        db: &C,
        business_id: u32,
    ) -> anyhow::Result<Vec<ProjectSummary>>
    where
        C: ConnectionTrait,
    {
        use sea_orm::{JoinType, QueryFilter, QuerySelect};

        let projects = db::Entity::find()
            .filter(db::Column::BusinessId.eq(business_id))
            .join(JoinType::InnerJoin, db::Relation::Business.def())
            .select_only()
            .column(db::Column::Id)
            .column(db::Column::Name)
            .column(db::Column::SimulationMode)
            .column(db::Column::CreatedAt)
            .column(db::Column::BusinessId)
            .column_as(crate::business::db::Column::Name, "business_name")
            .column(crate::business::db::Column::ShortCode)
            .into_model::<ProjectSummary>()
            .all(db)
            .await
            .context(format!(
                "Failed to fetch projects for business {}",
                business_id
            ))?;

        Ok(projects)
    }

    pub async fn get_details<C>(db: &C, id: u32) -> anyhow::Result<ProjectDetails>
    where
        C: ConnectionTrait,
    {
        let project = db::Entity::find_by_id(id)
            .one(db)
            .await
            .context(format!("Failed to fetch project with ID {}", id))?
            .ok_or_else(|| anyhow::anyhow!("Project with ID {} not found", id))?;

        let api_key = crate::api_keys::ApiKey::read_by_project_id(db, project.id as u32)
            .await
            .context(format!(
                "Failed to fetch API keys for project {}",
                project.id
            ))?
            .ok_or_else(|| {
                anyhow::anyhow!("Failed to fetch API keys for project {}", project.id)
            })?;

        Ok(ProjectDetails {
            id: project.id,
            name: project.name,
            stk_delay: project.stk_delay,
            txn_delay: project.txn_delay,
            stk_prompt: parse_prompt_settings(&project.stk_prompt),
            b2b_express_prompt: parse_prompt_settings(&project.b2b_express_prompt),
            created_at: project.created_at,
            simulation_mode: project
                .simulation_mode
                .parse()
                .unwrap_or(SimulationMode::Realistic),
            prefix: project.prefix,
            consumer_key: api_key.consumer_key,
            consumer_secret: api_key.consumer_secret,
            passkey: api_key.passkey,
            business_id: project.business_id,
        })
    }

    pub async fn update<C>(db: &C, id: u32, input: UpdateProject) -> anyhow::Result<Option<Project>>
    where
        C: ConnectionTrait,
    {
        use sea_orm::{ActiveModelTrait, ActiveValue::Set};

        let project = db::Entity::find_by_id(id)
            .one(db)
            .await
            .context(format!("Failed to fetch project with ID {}", id))?
            .ok_or_else(|| anyhow::anyhow!("Project with ID {} not found", id))?;

        let mut active_model: db::ActiveModel = project.into();

        if let Some(name) = input.name {
            active_model.name = Set(name);
        }
        if let Some(simulation_mode) = input.simulation_mode {
            active_model.simulation_mode = Set(simulation_mode.to_string());
        }
        if let Some(stk_delay) = input.stk_delay {
            active_model.stk_delay = Set(stk_delay);
        }
        if let Some(txn_delay) = input.txn_delay {
            active_model.txn_delay = Set(txn_delay);
        }
        if let Some(stk_prompt) = input.stk_prompt {
            active_model.stk_prompt = Set(serialize_prompt_settings(&stk_prompt)?);
        }
        if let Some(b2b_express_prompt) = input.b2b_express_prompt {
            active_model.b2b_express_prompt = Set(serialize_prompt_settings(&b2b_express_prompt)?);
        }
        if let Some(prefix) = input.prefix {
            active_model.prefix = Set(Some(prefix));
        }

        let updated_project = active_model
            .update(db)
            .await
            .context(format!("Failed to update project {}", id))?;

        Ok(Some(Project {
            id: updated_project.id,
            name: updated_project.name,
            simulation_mode: updated_project
                .simulation_mode
                .parse()
                .unwrap_or(SimulationMode::Realistic),
            stk_delay: updated_project.stk_delay,
            txn_delay: updated_project.txn_delay,
            stk_prompt: parse_prompt_settings(&updated_project.stk_prompt),
            b2b_express_prompt: parse_prompt_settings(&updated_project.b2b_express_prompt),
            prefix: updated_project.prefix,
            created_at: updated_project.created_at,
        }))
    }

    pub async fn delete<C>(db: &C, id: u32) -> anyhow::Result<bool>
    where
        C: ConnectionTrait,
    {
        let result = db::Entity::delete_by_id(id)
            .exec(db)
            .await
            .context(format!("Failed to delete project with ID {}", id))?;

        Ok(result.rows_affected > 0)
    }
}

impl From<&db::Model> for Project {
    fn from(value: &db::Model) -> Self {
        Self {
            id: value.id,
            name: value.name.to_string(),
            simulation_mode: value
                .simulation_mode
                .parse()
                .unwrap_or(SimulationMode::Realistic),
            stk_delay: value.stk_delay,
            txn_delay: value.txn_delay,
            stk_prompt: parse_prompt_settings(&value.stk_prompt),
            b2b_express_prompt: parse_prompt_settings(&value.b2b_express_prompt),
            prefix: value.prefix.clone(),
            created_at: value.created_at,
        }
    }
}

impl Project {
    pub fn effective_txn_delay(&self, settings: &AppSettings) -> u32 {
        self.txn_delay.unwrap_or(settings.txn_delay)
    }

    pub fn effective_stk_prompt(&self, settings: &AppSettings) -> StkPromptSettings {
        self.stk_prompt
            .clone()
            .unwrap_or_else(|| settings.stk_prompt.clone())
    }

    pub fn effective_b2b_express_prompt(
        &self,
        settings: &AppSettings,
    ) -> B2bExpressPromptSettings {
        self.b2b_express_prompt
            .clone()
            .unwrap_or_else(|| settings.b2b_express_prompt.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::business::{Business, CreateBusiness};
    use crate::tests::TestDb;

    async fn setup_test_business(db: &TestDb) -> Business {
        let input = CreateBusiness {
            name: "Test Business".to_string(),
            short_code: "999999".to_string(),
            initial_working_balance: 1000.0,
            initial_utility_balance: 500.0,
        };
        Business::create(&db.conn, input).await.unwrap()
    }

    fn create_test_project_input(business_id: u32) -> CreateProject {
        CreateProject {
            business_id,
            name: "Test Project".to_string(),
            simulation_mode: SimulationMode::Realistic,
            stk_delay: 1000,
            txn_delay: Some(0),
            stk_prompt: None,
            b2b_express_prompt: None,
            prefix: Some("TEST".to_string()),
        }
    }

    #[tokio::test]
    async fn test_create_project_success() {
        let db = TestDb::in_memory().await.unwrap();
        let business = setup_test_business(&db).await;

        let input = create_test_project_input(business.id);
        let result = Project::create(&db.conn, input).await;

        assert!(result.is_ok());
        let project = result.unwrap();
        assert_eq!(project.name, "Test Project");
        assert_eq!(project.business_id, business.id);
        assert_eq!(project.simulation_mode, SimulationMode::Realistic);
        assert!(!project.consumer_key.is_empty());
        assert!(!project.consumer_secret.is_empty());
        assert!(!project.passkey.is_empty());
    }

    #[tokio::test]
    async fn test_create_project_creates_api_keys() {
        let db = TestDb::in_memory().await.unwrap();
        let business = setup_test_business(&db).await;

        let input = create_test_project_input(business.id);
        let project = Project::create(&db.conn, input).await.unwrap();

        // Verify API keys exist
        let api_key = crate::api_keys::ApiKey::read_by_project_id(&db.conn, project.id)
            .await
            .unwrap();
        assert!(api_key.is_some());
        let key = api_key.unwrap();
        assert_eq!(key.consumer_key, project.consumer_key);
    }

    #[tokio::test]
    async fn test_get_project_by_id_not_found() {
        let db = TestDb::in_memory().await.unwrap();

        let result = Project::get_by_id(&db.conn, 9999).await.unwrap();

        assert!(result.is_none());
    }

    #[tokio::test]
    async fn test_get_project_details_not_found() {
        let db = TestDb::in_memory().await.unwrap();

        let result = Project::get_details(&db.conn, 9999).await;

        assert!(result.is_err());
    }

    #[tokio::test]
    async fn test_get_project_by_name_not_found() {
        let db = TestDb::in_memory().await.unwrap();

        let result = Project::get_by_name(&db.conn, "NonExistent").await.unwrap();

        assert!(result.is_none());
    }

    #[tokio::test]
    async fn test_get_all_projects_empty() {
        let db = TestDb::in_memory().await.unwrap();

        let result = Project::get_all(&db.conn).await.unwrap();

        assert!(result.is_empty());
    }

    #[tokio::test]
    async fn test_get_all_projects() {
        let db = TestDb::in_memory().await.unwrap();
        let business = setup_test_business(&db).await;

        Project::create(&db.conn, create_test_project_input(business.id))
            .await
            .unwrap();

        let result = Project::get_all(&db.conn).await.unwrap();

        assert_eq!(result.len(), 1);
        assert_eq!(result[0].name, "Test Project");
    }

    #[tokio::test]
    async fn test_get_projects_by_business_id() {
        let db = TestDb::in_memory().await.unwrap();
        let business = setup_test_business(&db).await;

        Project::create(&db.conn, create_test_project_input(business.id))
            .await
            .unwrap();

        let result = Project::get_by_business_id(&db.conn, business.id)
            .await
            .unwrap();

        assert_eq!(result.len(), 1);
    }

    #[tokio::test]
    async fn test_update_project_name() {
        let db = TestDb::in_memory().await.unwrap();
        let business = setup_test_business(&db).await;

        let created = Project::create(&db.conn, create_test_project_input(business.id))
            .await
            .unwrap();

        let update_input = UpdateProject {
            name: Some("Updated Project".to_string()),
            ..Default::default()
        };

        let result = Project::update(&db.conn, created.id, update_input)
            .await
            .unwrap();

        assert!(result.is_some());
        assert_eq!(result.unwrap().name, "Updated Project");
    }

    #[tokio::test]
    async fn test_update_project_simulation_mode() {
        let db = TestDb::in_memory().await.unwrap();
        let business = setup_test_business(&db).await;

        let created = Project::create(&db.conn, create_test_project_input(business.id))
            .await
            .unwrap();

        let update_input = UpdateProject {
            simulation_mode: Some(SimulationMode::AlwaysFail),
            ..Default::default()
        };

        let result = Project::update(&db.conn, created.id, update_input)
            .await
            .unwrap();

        assert!(result.is_some());
        assert_eq!(result.unwrap().simulation_mode, SimulationMode::AlwaysFail);
    }

    #[tokio::test]
    async fn test_update_project_not_found() {
        let db = TestDb::in_memory().await.unwrap();

        let update_input = UpdateProject {
            name: Some("Test".to_string()),
            ..Default::default()
        };

        let result = Project::update(&db.conn, 9999, update_input).await;

        assert!(result.is_err());
    }

    #[tokio::test]
    async fn test_delete_project() {
        let db = TestDb::in_memory().await.unwrap();
        let business = setup_test_business(&db).await;

        let created = Project::create(&db.conn, create_test_project_input(business.id))
            .await
            .unwrap();

        let result = Project::delete(&db.conn, created.id).await.unwrap();

        assert!(result);

        // Verify deleted
        let verify = Project::get_by_id(&db.conn, created.id).await.unwrap();
        assert!(verify.is_none());
    }

    #[tokio::test]
    async fn test_delete_project_not_found() {
        let db = TestDb::in_memory().await.unwrap();

        let result = Project::delete(&db.conn, 9999).await.unwrap();

        assert!(!result);
    }

    #[tokio::test]
    async fn test_update_project_prompt_overrides_and_clear() {
        use crate::settings::models::{
            AutoB2bExpressResponse, AutoStkResponse, B2bExpressPromptSettings, StkPromptSettings,
        };

        let db = TestDb::in_memory().await.unwrap();
        let business = setup_test_business(&db).await;
        let created = Project::create(&db.conn, create_test_project_input(business.id))
            .await
            .unwrap();
        assert!(created.stk_prompt.is_none());
        assert!(created.b2b_express_prompt.is_none());

        let stk_prompt = StkPromptSettings {
            timeout_secs: 12,
            auto_response: Some(AutoStkResponse::Accepted {
                pin: "4321".to_string(),
            }),
            auto_response_delay_secs: 2,
        };
        let b2b_prompt = B2bExpressPromptSettings {
            timeout_secs: 15,
            auto_response: Some(AutoB2bExpressResponse::Cancelled),
            auto_response_delay_secs: 1,
        };
        let updated = Project::update(
            &db.conn,
            created.id,
            UpdateProject {
                stk_prompt: Some(Some(stk_prompt.clone())),
                b2b_express_prompt: Some(Some(b2b_prompt.clone())),
                ..Default::default()
            },
        )
        .await
        .unwrap()
        .unwrap();
        assert_eq!(updated.stk_prompt, Some(stk_prompt.clone()));
        assert_eq!(updated.b2b_express_prompt, Some(b2b_prompt.clone()));

        let clear: UpdateProject = serde_json::from_str(r#"{"stk_prompt": null}"#).unwrap();
        assert_eq!(clear.stk_prompt, Some(None));
        let clear_delay: UpdateProject = serde_json::from_str(r#"{"txn_delay": null}"#).unwrap();
        assert_eq!(clear_delay.txn_delay, Some(None));
        let unchanged: UpdateProject = serde_json::from_str("{}").unwrap();
        assert_eq!(unchanged.stk_prompt, None);
        assert_eq!(unchanged.txn_delay, None);

        let mut global = AppSettings::default();
        global.txn_delay = 7;
        let updated = Project::update(
            &db.conn,
            created.id,
            UpdateProject {
                txn_delay: Some(Some(4)),
                ..Default::default()
            },
        )
        .await
        .unwrap()
        .unwrap();
        assert_eq!(updated.txn_delay, Some(4));
        assert_eq!(updated.effective_txn_delay(&global), 4);

        let updated = Project::update(
            &db.conn,
            created.id,
            UpdateProject {
                txn_delay: Some(None),
                ..Default::default()
            },
        )
        .await
        .unwrap()
        .unwrap();
        assert_eq!(updated.txn_delay, None);
        assert_eq!(updated.effective_txn_delay(&global), 7);
        assert_eq!(updated.effective_stk_prompt(&global), stk_prompt);
        assert_eq!(updated.effective_b2b_express_prompt(&global), b2b_prompt);

        let updated = Project::update(
            &db.conn,
            created.id,
            UpdateProject {
                stk_prompt: Some(None),
                b2b_express_prompt: Some(None),
                ..Default::default()
            },
        )
        .await
        .unwrap()
        .unwrap();
        assert!(updated.stk_prompt.is_none());
        assert!(updated.b2b_express_prompt.is_none());
        assert_eq!(
            updated.effective_stk_prompt(&global),
            global.stk_prompt.clone()
        );
        assert_eq!(
            updated.effective_b2b_express_prompt(&global),
            global.b2b_express_prompt.clone()
        );
    }

    #[tokio::test]
    async fn test_project_simulation_modes() {
        let db = TestDb::in_memory().await.unwrap();
        let business = setup_test_business(&db).await;

        for mode in &[
            SimulationMode::AlwaysSuccess,
            SimulationMode::AlwaysFail,
            SimulationMode::Random,
            SimulationMode::Realistic,
        ] {
            let input = CreateProject {
                business_id: business.id,
                name: format!("{:?} Project", mode),
                simulation_mode: mode.clone(),
                stk_delay: 0,
                txn_delay: Some(0),
                stk_prompt: None,
                b2b_express_prompt: None,
                prefix: None,
            };
            let project = Project::create(&db.conn, input).await.unwrap();
            assert_eq!(project.simulation_mode, *mode);
        }
    }
}
