use schemars::JsonSchema;
use sea_orm::{
    ActiveModelTrait, ActiveValue::Set, ColumnTrait, ConnectionTrait, EntityTrait, QueryFilter,
    QueryOrder, QuerySelect, prelude::DateTimeUtc,
};
use serde::{Deserialize, Serialize};

use crate::utils::identifiers::Identifiers;

pub mod db;
pub mod ui;

#[derive(Debug, Clone, Serialize, Deserialize, Default, JsonSchema)]
pub struct ApiLog {
    pub id: String,
    pub project_id: u32,
    pub method: String,
    pub path: String,
    pub status_code: u16,
    pub request_body: Option<String>,
    pub response_body: Option<String>,
    pub created_at: DateTimeUtc,
    pub error_desc: Option<String>,
    pub duration: u32,
    pub request_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct ApiLogParty {
    pub kind: String,
    pub id: Option<u32>,
    pub name: String,
    pub identifier: Option<String>,
    pub account_id: Option<u32>,
    pub account_type: Option<String>,
    pub balance: Option<i64>,
    pub business_id: Option<u32>,
    pub short_code: Option<String>,
    pub phone: Option<String>,
    pub disabled: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct ApiLogDetail {
    pub log: ApiLog,
    pub request: Option<crate::request_lifecycle::Request>,
    pub external_ids: Vec<crate::request_lifecycle::request_ids::RequestId>,
    pub tasks: Vec<crate::request_lifecycle::RequestTask>,
    pub transactions: Vec<crate::transactions::Transaction>,
    pub callbacks: Vec<crate::callbacks::CallbackLog>,
    pub parties: Vec<ApiLogParty>,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
pub struct CreateApiLogRequest {
    pub project_id: i64,
    pub method: String,
    pub path: String,
    pub status_code: u16,
    pub request_body: Option<String>,
    pub response_body: Option<String>,
    pub duration: u128,
    pub error_desc: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, Default, JsonSchema)]
pub struct UpdateApiLogRequest {
    pub status_code: Option<u16>,
    pub request_body: Option<String>,
    pub response_body: Option<String>,
    pub error_desc: Option<String>,
}

#[derive(Debug, Deserialize, Default, JsonSchema)]
pub struct ApiLogFilter {
    pub project_id: Option<u32>,
    pub method: Option<String>,
    pub path: Option<String>,
    pub status_code: Option<u16>,
    pub limit: Option<u64>,
    pub offset: Option<u64>,
}

// Helper struct for API log statistics
#[derive(serde::Serialize, JsonSchema)]
pub struct ApiLogStats {
    pub total_count: i64,
    pub success_count: i64,
    pub client_error_count: i64,
    pub server_error_count: i64,
}

impl From<db::Model> for ApiLog {
    fn from(value: db::Model) -> Self {
        Self {
            id: value.id,
            project_id: value.project_id,
            method: value.method,
            path: value.path,
            status_code: value.status_code,
            request_body: value.request_body,
            response_body: value.response_body,
            created_at: value.created_at,
            error_desc: value.error_desc,
            duration: value.duration,
            request_id: value.request_id,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct ApiLogBuilder {
    id: Option<String>,
    project_id: Option<u32>,
    method: Option<String>,
    path: Option<String>,
    status_code: Option<u16>,
    request_body: Option<String>,
    response_body: Option<String>,
    created_at: Option<DateTimeUtc>,
    error_desc: Option<String>,
    duration: Option<u32>,
}

impl ApiLogBuilder {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn id<S: Into<String>>(mut self, id: S) -> Self {
        self.id = Some(id.into());
        self
    }

    pub fn project_id(mut self, project_id: u32) -> Self {
        self.project_id = Some(project_id);
        self
    }

    pub fn method<S: Into<String>>(mut self, method: S) -> Self {
        self.method = Some(method.into());
        self
    }

    pub fn path<S: Into<String>>(mut self, path: S) -> Self {
        self.path = Some(path.into());
        self
    }

    pub fn status_code(mut self, status_code: u16) -> Self {
        self.status_code = Some(status_code);
        self
    }

    pub fn request_body<S: Into<String>>(mut self, request_body: S) -> Self {
        self.request_body = Some(request_body.into());
        self
    }

    pub fn response_body<S: Into<String>>(mut self, response_body: S) -> Self {
        self.response_body = Some(response_body.into());
        self
    }

    pub fn created_at(mut self, created_at: DateTimeUtc) -> Self {
        self.created_at = Some(created_at);
        self
    }

    pub fn error_desc<S: Into<String>>(mut self, error_desc: S) -> Self {
        self.error_desc = Some(error_desc.into());
        self
    }

    pub fn duration(mut self, duration: u32) -> Self {
        self.duration = Some(duration);
        self
    }

    pub async fn save<C: ConnectionTrait>(
        self,
        conn: &C,
        ids: &Identifiers,
    ) -> anyhow::Result<ApiLog> {
        let api = ApiLog {
            id: ids.request_id.clone(),
            project_id: self
                .project_id
                .ok_or(ApiLogBuilderError::MissingField("project_id"))?,
            method: self
                .method
                .ok_or(ApiLogBuilderError::MissingField("method"))?,
            path: self.path.ok_or(ApiLogBuilderError::MissingField("path"))?,
            status_code: self
                .status_code
                .ok_or(ApiLogBuilderError::MissingField("status_code"))?,
            request_body: self.request_body.clone(),
            response_body: self.response_body,
            created_at: self
                .created_at
                .ok_or(ApiLogBuilderError::MissingField("created_at"))?,
            error_desc: self.error_desc.clone(),
            duration: self
                .duration
                .ok_or(ApiLogBuilderError::MissingField("duration"))?,
            request_id: ids.is_tracked.then(|| ids.request_id.clone()),
        };

        let create_api = db::ActiveModel {
            id: Set(api.id.clone()),
            project_id: Set(api.project_id),
            method: Set(api.method.clone()),
            path: Set(api.path.clone()),
            status_code: Set(api.status_code),
            request_body: Set(api.request_body.clone()),
            response_body: Set(api.response_body.clone()),
            created_at: Set(api.created_at),
            error_desc: Set(api.error_desc.clone()),
            duration: Set(api.duration),
            request_id: Set(api.request_id.clone()),
        };

        create_api.insert(conn).await?;

        Ok(api)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum ApiLogBuilderError {
    MissingField(&'static str),
}

impl std::fmt::Display for ApiLogBuilderError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ApiLogBuilderError::MissingField(field) => {
                write!(f, "Missing required field: {}", field)
            }
        }
    }
}

impl std::error::Error for ApiLogBuilderError {}

impl ApiLog {
    pub fn builder() -> ApiLogBuilder {
        ApiLogBuilder::new()
    }

    pub async fn read_by_id<C: ConnectionTrait>(
        db: &C,
        id: String,
    ) -> anyhow::Result<Option<ApiLog>> {
        let log = db::Entity::find_by_id(id).one(db).await?;
        Ok(log.map(|l| l.into()))
    }

    pub async fn update<C: ConnectionTrait>(
        db: &C,
        id: String,
        request: UpdateApiLogRequest,
    ) -> anyhow::Result<Option<ApiLog>> {
        let log = db::Entity::find_by_id(id).one(db).await?;

        if log.is_none() {
            return Ok(None);
        }

        let mut log: db::ActiveModel = log.unwrap().into();

        if let Some(status_code) = request.status_code {
            log.status_code = Set(status_code);
        }

        if let Some(body) = &request.request_body {
            log.request_body = Set(Some(body.to_string()));
        }

        if let Some(body) = request.response_body {
            log.response_body = Set(Some(body.to_string()));
        }

        if let Some(desc) = request.error_desc {
            log.error_desc = Set(Some(desc.to_string()));
        }

        let model = log.update(db).await?;

        Ok(Some(model.into()))
    }

    pub async fn delete<C: ConnectionTrait>(db: &C, id: String) -> anyhow::Result<bool> {
        let res = db::Entity::delete_by_id(id).exec(db).await?;
        Ok(res.rows_affected > 0)
    }

    pub async fn find<C: ConnectionTrait>(
        db: &C,
        filter: ApiLogFilter,
    ) -> anyhow::Result<Vec<ApiLog>> {
        let mut q = db::Entity::find().order_by_desc(db::Column::CreatedAt);

        if let Some(project) = filter.project_id {
            q = q.filter(db::Column::ProjectId.eq(project));
        }

        if let Some(method) = filter.method {
            q = q.filter(db::Column::Method.eq(method));
        }

        if let Some(path) = filter.path {
            q = q.filter(db::Column::Path.eq(path));
        }

        if let Some(status) = filter.status_code {
            q = q.filter(db::Column::StatusCode.eq(status));
        }

        if let Some(limit) = filter.limit {
            q = q.limit(Some(limit));
        }

        if let Some(offset) = filter.offset {
            q = q.offset(Some(offset));
        }

        let logs = q.all(db).await?;

        Ok(logs.into_iter().map(|log| log.into()).collect())
    }

    pub async fn count<C: ConnectionTrait>(db: &C, filter: ApiLogFilter) -> anyhow::Result<usize> {
        let mut q = db::Entity::find();

        if let Some(project) = filter.project_id {
            q = q.filter(db::Column::ProjectId.eq(project));
        }

        if let Some(method) = filter.method {
            q = q.filter(db::Column::Method.eq(method));
        }

        if let Some(path) = filter.path {
            q = q.filter(db::Column::Path.eq(path));
        }

        if let Some(status) = filter.status_code {
            q = q.filter(db::Column::StatusCode.eq(status));
        }

        Ok(q.all(db).await?.len())
    }

    pub async fn get_by_request_id<C: ConnectionTrait>(
        db: &C,
        id: &str,
    ) -> anyhow::Result<Option<ApiLog>> {
        let log = crate::api_logs::db::Entity::find()
            .filter(crate::api_logs::db::Column::RequestId.eq(id))
            .one(db)
            .await?;
        Ok(log.map(|l| l.into()))
    }

    pub async fn get_detail<C: ConnectionTrait>(
        db: &C,
        log_id: &str,
    ) -> anyhow::Result<Option<ApiLogDetail>> {
        let Some(log) = Self::read_by_id(db, log_id.to_string()).await? else {
            return Ok(None);
        };

        let request_id = log.request_id.clone().unwrap_or_else(|| log.id.clone());
        let full =
            crate::request_lifecycle::FullRequestView::get_full_request(db, &request_id).await?;

        let detail = match full {
            Some(view) => (
                Some(view.request),
                view.external_ids,
                view.jobs,
                view.transactions,
                view.callbacks,
            ),
            None => (None, Vec::new(), Vec::new(), Vec::new(), Vec::new()),
        };
        let (request, external_ids, jobs, transactions, callbacks) = detail;
        let tasks: Vec<crate::request_lifecycle::RequestTask> =
            jobs.into_iter().map(Into::into).collect();

        let mut parties = Vec::new();
        for transaction in &transactions {
            if let Some(from) = transaction.from {
                add_account_party(db, from, &mut parties).await?;
            }
            add_account_party(db, transaction.to, &mut parties).await?;
        }
        for task in &tasks {
            if let Some(source) = task.source {
                add_account_party(db, source, &mut parties).await?;
            }
            add_account_party(db, task.destination, &mut parties).await?;
        }
        add_request_parties(db, &log, request.as_ref(), &mut parties).await?;

        Ok(Some(ApiLogDetail {
            log,
            request,
            external_ids,
            tasks,
            transactions,
            callbacks,
            parties,
        }))
    }
}

fn push_party(parties: &mut Vec<ApiLogParty>, party: ApiLogParty) {
    let duplicate = parties.iter().any(|existing| {
        existing.kind == party.kind
            && ((existing.id.is_some() && existing.id == party.id)
                || (existing.account_id.is_some() && existing.account_id == party.account_id)
                || (existing.phone.is_some() && existing.phone == party.phone)
                || (existing.short_code.is_some() && existing.short_code == party.short_code))
    });
    if !duplicate {
        parties.push(party);
    }
}

async fn add_account_party<C: ConnectionTrait>(
    db: &C,
    account_id: u32,
    parties: &mut Vec<ApiLogParty>,
) -> anyhow::Result<()> {
    use crate::accounts::AccountType;

    let Some(account) = crate::accounts::Account::get_account(db, account_id).await? else {
        return Ok(());
    };

    match account.account_type {
        AccountType::User => {
            if let Some(user) =
                crate::accounts::user_profiles::User::find_by_id(db, account_id).await?
            {
                push_party(
                    parties,
                    ApiLogParty {
                        kind: "user".to_string(),
                        id: Some(user.account_id),
                        name: user.name,
                        identifier: Some(user.phone.clone()),
                        account_id: Some(account_id),
                        account_type: Some("user".to_string()),
                        balance: Some(account.balance),
                        business_id: None,
                        short_code: None,
                        phone: Some(user.phone),
                        disabled: Some(account.disabled),
                    },
                );
                return Ok(());
            }
        }
        AccountType::Mmf => {
            if let Some(mmf) =
                crate::accounts::mmf_accounts::MmfAccount::find_by_id(db, account_id).await?
                && let Some(business) =
                    crate::business::Business::get_by_id(db, mmf.business_id).await?
            {
                push_party(
                    parties,
                    ApiLogParty {
                        kind: "business".to_string(),
                        id: Some(business.id),
                        name: business.name,
                        identifier: Some(business.short_code.clone()),
                        account_id: Some(account_id),
                        account_type: Some("working".to_string()),
                        balance: Some(account.balance),
                        business_id: Some(business.id),
                        short_code: Some(business.short_code),
                        phone: None,
                        disabled: Some(account.disabled),
                    },
                );
                return Ok(());
            }
        }
        AccountType::Utility => {
            if let Some(utility) =
                crate::accounts::utility_accounts::UtilityAccount::find_by_id(db, account_id)
                    .await?
                && let Some(business) =
                    crate::business::Business::get_by_id(db, utility.business_id).await?
            {
                push_party(
                    parties,
                    ApiLogParty {
                        kind: "business".to_string(),
                        id: Some(business.id),
                        name: business.name,
                        identifier: Some(business.short_code.clone()),
                        account_id: Some(account_id),
                        account_type: Some("utility".to_string()),
                        balance: Some(account.balance),
                        business_id: Some(business.id),
                        short_code: Some(business.short_code),
                        phone: None,
                        disabled: Some(account.disabled),
                    },
                );
                return Ok(());
            }
        }
        AccountType::System => {}
    }

    push_party(
        parties,
        ApiLogParty {
            kind: "account".to_string(),
            id: Some(account.id),
            name: crate::accounts::Account::get_display_name(db, account.id).await?,
            identifier: Some(account.id.to_string()),
            account_id: Some(account.id),
            account_type: Some(account.account_type.to_string()),
            balance: Some(account.balance),
            business_id: None,
            short_code: None,
            phone: None,
            disabled: Some(account.disabled),
        },
    );
    Ok(())
}

fn request_body_value(
    log: &ApiLog,
    request: Option<&crate::request_lifecycle::Request>,
) -> Option<serde_json::Value> {
    if let Some(body) = request.and_then(|request| request.request_body.as_deref())
        && let Ok(value) = serde_json::from_str(body)
    {
        return Some(value);
    }

    let wrapper: serde_json::Value = serde_json::from_str(log.request_body.as_deref()?).ok()?;
    let body = wrapper.get("body")?;
    if let Some(body) = body.as_str() {
        serde_json::from_str(body).ok()
    } else {
        Some(body.clone())
    }
}

fn collect_party_values(value: &serde_json::Value, output: &mut Vec<(String, String)>) {
    let Some(object) = value.as_object() else {
        return;
    };

    for (key, value) in object {
        let lower = key.to_ascii_lowercase();
        let is_party_key = matches!(
            lower.as_str(),
            "partya"
                | "partyb"
                | "shortcode"
                | "businessshortcode"
                | "receiverparty"
                | "phonenumber"
                | "msisdn"
                | "primaryshortcode"
                | "receivershortcode"
                | "cpi"
        );

        match value {
            serde_json::Value::String(text) if is_party_key => {
                output.push((lower.clone(), text.trim().to_string()));
            }
            serde_json::Value::Number(number) if is_party_key => {
                output.push((lower.clone(), number.to_string()));
            }
            serde_json::Value::Object(_) => collect_party_values(value, output),
            _ => {}
        }
    }
}

async fn add_request_parties<C: ConnectionTrait>(
    db: &C,
    log: &ApiLog,
    request: Option<&crate::request_lifecycle::Request>,
    parties: &mut Vec<ApiLogParty>,
) -> anyhow::Result<()> {
    let Some(body) = request_body_value(log, request) else {
        return Ok(());
    };

    let mut values = Vec::new();
    collect_party_values(&body, &mut values);

    for (key, value) in values {
        if value.is_empty() {
            continue;
        }
        match key.as_str() {
            "primaryshortcode" => {
                if let Ok(number) = value.parse::<u32>()
                    && let Some(till) =
                        crate::accounts::till_accounts::TillAccount::get_by_till_number(db, number)
                            .await?
                    && let Some(business) =
                        crate::business::Business::get_by_id(db, till.business_id).await?
                {
                    push_party(
                        parties,
                        ApiLogParty {
                            kind: "business".to_string(),
                            id: Some(business.id),
                            name: business.name,
                            identifier: Some(till.till_number.to_string()),
                            account_id: None,
                            account_type: None,
                            balance: None,
                            business_id: Some(business.id),
                            short_code: Some(business.short_code),
                            phone: None,
                            disabled: None,
                        },
                    );
                }
            }
            "receivershortcode" => {
                if let Ok(number) = value.parse::<u32>()
                    && let Some(paybill) =
                        crate::accounts::paybill_accounts::PaybillAccount::get_by_paybill_number(
                            db, number,
                        )
                        .await?
                    && let Some(business) =
                        crate::business::Business::get_by_id(db, paybill.business_id).await?
                {
                    push_party(
                        parties,
                        ApiLogParty {
                            kind: "business".to_string(),
                            id: Some(business.id),
                            name: business.name,
                            identifier: Some(paybill.paybill_number.to_string()),
                            account_id: None,
                            account_type: None,
                            balance: None,
                            business_id: Some(business.id),
                            short_code: Some(business.short_code),
                            phone: None,
                            disabled: None,
                        },
                    );
                }
            }
            _ => {
                if let Some(user) =
                    crate::accounts::user_profiles::User::get_user_by_phone(db, &value).await?
                {
                    push_party(
                        parties,
                        ApiLogParty {
                            kind: "user".to_string(),
                            id: Some(user.account_id),
                            name: user.name,
                            identifier: Some(user.phone.clone()),
                            account_id: Some(user.account_id),
                            account_type: Some("user".to_string()),
                            balance: Some(user.balance),
                            business_id: None,
                            short_code: None,
                            phone: Some(user.phone),
                            disabled: Some(user.disabled),
                        },
                    );
                    continue;
                }

                let business = if let Some(business) =
                    crate::business::Business::get_by_short_code(db, &value).await?
                {
                    Some(business)
                } else if let Ok(number) = value.parse::<u32>() {
                    if let Some(paybill) =
                        crate::accounts::paybill_accounts::PaybillAccount::get_by_paybill_number(
                            db, number,
                        )
                        .await?
                    {
                        crate::business::Business::get_by_id(db, paybill.business_id).await?
                    } else if let Some(till) =
                        crate::accounts::till_accounts::TillAccount::get_by_till_number(db, number)
                            .await?
                    {
                        crate::business::Business::get_by_id(db, till.business_id).await?
                    } else {
                        None
                    }
                } else {
                    None
                };

                if let Some(business) = business {
                    push_party(
                        parties,
                        ApiLogParty {
                            kind: "business".to_string(),
                            id: Some(business.id),
                            name: business.name,
                            identifier: Some(business.short_code.clone()),
                            account_id: None,
                            account_type: None,
                            balance: None,
                            business_id: Some(business.id),
                            short_code: Some(business.short_code),
                            phone: None,
                            disabled: None,
                        },
                    );
                }
            }
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::business::{Business, CreateBusiness};
    use crate::projects::{CreateProject, Project, SimulationMode};
    use crate::tests::TestDb;
    use chrono::Utc;

    async fn setup_test_project(db: &TestDb) -> u32 {
        let business_input = CreateBusiness {
            name: "Test Business".to_string(),
            short_code: "999999".to_string(),
            initial_working_balance: 1000.0,
            initial_utility_balance: 500.0,
        };
        let business = Business::create(&db.conn, business_input).await.unwrap();

        let project_input = CreateProject {
            business_id: business.id,
            name: "Test Project".to_string(),
            simulation_mode: SimulationMode::Realistic,
            stk_delay: 0,
            txn_delay: Some(0),
            stk_prompt: None,
            b2b_express_prompt: None,
            prefix: None,
        };
        let project = Project::create(&db.conn, project_input).await.unwrap();
        project.id
    }

    async fn setup_test_request(db: &TestDb, identifiers: &Identifiers, project_id: u32) {
        use crate::request_lifecycle::{RequestLifecycleManager, RequestType};
        let manager = RequestLifecycleManager::new(db.conn.clone());
        manager
            .create_system_request(
                identifiers,
                "test",
                RequestType::StkPush,
                Some(project_id),
                None,
                None,
            )
            .await
            .unwrap();
    }

    fn create_test_log_builder(project_id: u32) -> ApiLogBuilder {
        ApiLog::builder()
            .project_id(project_id)
            .method("POST")
            .path("/stkpush")
            .status_code(200)
            .created_at(Utc::now().to_utc())
            .duration(150)
    }

    #[tokio::test]
    async fn test_create_api_log() {
        let db = TestDb::in_memory().await.unwrap();
        let project_id = setup_test_project(&db).await;
        let mut ids = Identifiers::new();
        ids.request_id = "test-req-id".to_string();
        setup_test_request(&db, &ids, project_id).await;
        ids.is_tracked = true;

        let result = create_test_log_builder(project_id)
            .save(&db.conn, &ids)
            .await;

        assert!(result.is_ok());
        let log = result.unwrap();
        assert_eq!(log.id, "test-req-id");
        assert_eq!(log.project_id, project_id);
    }

    #[tokio::test]
    async fn test_read_api_log_by_id() {
        let db = TestDb::in_memory().await.unwrap();
        let project_id = setup_test_project(&db).await;
        let mut ids = Identifiers::new();
        ids.request_id = "test-req-id".to_string();
        setup_test_request(&db, &ids, project_id).await;
        ids.is_tracked = true;

        create_test_log_builder(project_id)
            .save(&db.conn, &ids)
            .await
            .unwrap();

        let result = ApiLog::read_by_id(&db.conn, "test-req-id".to_string())
            .await
            .unwrap();
        assert!(result.is_some());
        assert_eq!(result.unwrap().method, "POST");
    }

    #[tokio::test]
    async fn test_update_api_log() {
        let db = TestDb::in_memory().await.unwrap();
        let project_id = setup_test_project(&db).await;
        let mut ids = Identifiers::new();
        ids.request_id = "test-req-id".to_string();
        setup_test_request(&db, &ids, project_id).await;
        ids.is_tracked = true;

        create_test_log_builder(project_id)
            .save(&db.conn, &ids)
            .await
            .unwrap();

        let update = UpdateApiLogRequest {
            status_code: Some(400),
            error_desc: Some("Bad Request".to_string()),
            ..Default::default()
        };

        let result = ApiLog::update(&db.conn, "test-req-id".to_string(), update)
            .await
            .unwrap();
        assert!(result.is_some());
        let updated = result.unwrap();
        assert_eq!(updated.status_code, 400);
        assert_eq!(updated.error_desc, Some("Bad Request".to_string()));
    }

    #[tokio::test]
    async fn test_delete_api_log() {
        let db = TestDb::in_memory().await.unwrap();
        let project_id = setup_test_project(&db).await;
        let mut ids = Identifiers::new();
        ids.request_id = "test-req-id".to_string();
        setup_test_request(&db, &ids, project_id).await;
        ids.is_tracked = true;

        create_test_log_builder(project_id)
            .save(&db.conn, &ids)
            .await
            .unwrap();

        let result = ApiLog::delete(&db.conn, "test-req-id".to_string())
            .await
            .unwrap();
        assert!(result);

        let verify = ApiLog::read_by_id(&db.conn, "test-req-id".to_string())
            .await
            .unwrap();
        assert!(verify.is_none());
    }

    #[tokio::test]
    async fn test_find_api_logs() {
        let db = TestDb::in_memory().await.unwrap();
        let project_id = setup_test_project(&db).await;

        for i in 1..=3 {
            let mut ids = Identifiers::new();
            ids.request_id = format!("req-{}", i);
            setup_test_request(&db, &ids, project_id).await;
            ids.is_tracked = true;
            create_test_log_builder(project_id)
                .save(&db.conn, &ids)
                .await
                .unwrap();
        }

        let filter = ApiLogFilter {
            project_id: Some(project_id),
            ..Default::default()
        };
        let logs = ApiLog::find(&db.conn, filter).await.unwrap();
        assert_eq!(logs.len(), 3);
    }

    #[tokio::test]
    async fn test_count_api_logs() {
        let db = TestDb::in_memory().await.unwrap();
        let project_id = setup_test_project(&db).await;

        for i in 1..=5 {
            let mut ids = Identifiers::new();
            ids.request_id = format!("req-{}", i);
            setup_test_request(&db, &ids, project_id).await;
            ids.is_tracked = true;
            create_test_log_builder(project_id)
                .save(&db.conn, &ids)
                .await
                .unwrap();
        }

        let filter = ApiLogFilter {
            project_id: Some(project_id),
            ..Default::default()
        };
        let count = ApiLog::count(&db.conn, filter).await.unwrap();
        assert_eq!(count, 5);
    }

    #[tokio::test]
    async fn test_api_log_detail_includes_linked_request_artifacts() {
        use crate::callbacks::{CallbackLog, CallbackType, CreateCallbackParams, DispatchOutcome};
        use crate::transaction_jobs::{JobPayload, TransactionJob};
        use crate::transactions::TransactionType;
        use serde_json::json;

        let db = TestDb::in_memory().await.unwrap();
        let project_id = setup_test_project(&db).await;
        let mut ids = Identifiers::new();
        ids.request_id = "detail-req-id".to_string();
        setup_test_request(&db, &ids, project_id).await;
        ids.is_tracked = true;

        let manager = crate::request_lifecycle::RequestLifecycleManager::new(db.conn.clone());
        manager
            .add_external_id(&ids.request_id, "checkout_request_id", "ws_CO_detail")
            .await
            .unwrap();

        crate::accounts::user_profiles::User::create_from(
            &db.conn,
            "254700000111".to_string(),
            "Alice".to_string(),
            "1234".to_string(),
            500,
        )
        .await
        .unwrap();

        create_test_log_builder(project_id)
            .request_body(
                json!({
                    "headers": {},
                    "body": {
                        "BusinessShortCode": "999999",
                        "PhoneNumber": "254700000111"
                    }
                })
                .to_string(),
            )
            .save(&db.conn, &ids)
            .await
            .unwrap();

        let callback = CallbackLog::create(
            &db.conn,
            CreateCallbackParams {
                project_id,
                callback_type: CallbackType::StkPush,
                url: "http://127.0.0.1/callback".to_string(),
                conversation_id: ids.conversation_id.clone(),
                originator_id: ids.originator_conversation_id.clone(),
                payload: json!({"ResultCode": 0}),
                transaction_id: Some(ids.transaction_id.clone()),
                request_id: Some(ids.request_id.clone()),
            },
        )
        .await
        .unwrap();
        let callback = callback
            .update_dispatch_status(
                &db.conn,
                DispatchOutcome::Delivered {
                    status_code: 200,
                    headers: json!({}),
                    body: "OK".to_string(),
                },
            )
            .await
            .unwrap();
        assert_eq!(
            callback.request_id.as_deref(),
            Some(ids.request_id.as_str())
        );

        TransactionJob::create(
            &db.conn,
            &ids,
            Utc::now(),
            JobPayload {
                source: None,
                destination: 1,
                amount: 100,
                txn_type: TransactionType::B2bPayment,
                notes: None,
            },
        )
        .await
        .unwrap();

        let detail = ApiLog::get_detail(&db.conn, &ids.request_id)
            .await
            .unwrap()
            .expect("log detail");
        assert_eq!(detail.log.id, ids.request_id);
        assert_eq!(detail.request.expect("linked request").id, ids.request_id);
        assert!(
            detail
                .external_ids
                .iter()
                .any(|entry| entry.id_type == "checkout_request_id"
                    && entry.external_id == "ws_CO_detail")
        );
        assert_eq!(detail.tasks.len(), 1);
        assert_eq!(detail.tasks[0].transaction_id, ids.transaction_id);
        assert_eq!(detail.callbacks.len(), 1);
        assert_eq!(
            detail.callbacks[0].request_id.as_deref(),
            Some("detail-req-id")
        );
        assert!(
            detail
                .parties
                .iter()
                .any(|party| party.kind == "business"
                    && party.short_code.as_deref() == Some("999999"))
        );
        assert!(detail.parties.iter().any(|party| party.kind == "user"
            && party.phone.as_deref() == Some("254700000111")
            && party.name == "Alice"));
    }
}
