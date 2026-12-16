use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

use crate::{AppEventManager, events::AppEvent};

use super::context::TestMode;

// Re-export this so it's in one place
pub use super::context::SELF_TEST_PROGRESS_LOG;
pub use super::runner::{SELF_TEST_FINISH, SELF_TEST_PLAN, SELF_TEST_START, SELF_TEST_STEP_UPDATE};

#[derive(Serialize, Deserialize, JsonSchema, Clone, Debug)]
#[serde(rename_all = "snake_case")]
pub enum TestStatus {
    Pending,
    Running,
    Passed,
    Failed,
    Panicked,
    TimedOut,
}

#[derive(Serialize, Deserialize, JsonSchema, Clone, Debug)]
pub struct TestStartPayload {
    pub mode: TestMode,
    pub working_dir: String,
}

#[derive(Serialize, Deserialize, JsonSchema, Clone, Debug)]
pub struct TestStepInfo {
    pub name: String,
    pub description: String,
}

#[derive(Serialize, Deserialize, JsonSchema, Clone, Debug)]
pub struct TestPlanPayload {
    pub steps: Vec<TestStepInfo>,
}

#[derive(Serialize, Deserialize, JsonSchema, Clone, Debug)]
pub struct TestStepUpdatePayload {
    pub index: usize,
    pub name: String,
    pub status: TestStatus,
    pub message: String,
}

#[derive(Serialize, Deserialize, JsonSchema, Clone, Debug)]
pub struct TestFinishPayload {
    pub status: TestStatus,
}

#[derive(Serialize, Deserialize, JsonSchema, Clone, Debug)]
pub struct TestProgressLogPayload {
    pub name: String,
    pub index: usize,
    pub message: String,
    pub runner: bool,
}

#[derive(Clone)]
pub struct MainUiEmitter {
    emitter: Arc<dyn AppEventManager + Send + Sync>,
}

impl MainUiEmitter {
    pub fn new(emitter: Arc<dyn AppEventManager + Send + Sync>) -> Self {
        Self { emitter }
    }

    fn emit(&self, event: AppEvent) -> anyhow::Result<()> {
        self.emitter.emit(&event)
    }

    pub fn emit_start(&self, payload: &TestStartPayload) -> anyhow::Result<()> {
        self.emit(AppEvent::SelfTestStarted(payload.clone()))
    }

    pub fn emit_plan(&self, payload: &TestPlanPayload) -> anyhow::Result<()> {
        self.emit(AppEvent::SelfTestPlan(payload.clone()))
    }

    pub fn emit_step_update(&self, payload: &TestStepUpdatePayload) -> anyhow::Result<()> {
        self.emit(AppEvent::SelfTestStepUpdated(payload.clone()))
    }

    pub fn emit_finish(&self, payload: &TestFinishPayload) -> anyhow::Result<()> {
        self.emit(AppEvent::SelfTestFinished(payload.clone()))
    }

    pub fn log_runner(&self, message: &str) {
        let _ = self.emit(AppEvent::SelfTestProgressLog(TestProgressLogPayload {
            name: "main".to_string(),
            index: 0,
            message: message.to_string(),
            runner: true,
        }));
    }

    pub fn log_step(&self, index: usize, name: &str, message: &str) {
        let _ = self.emit(AppEvent::SelfTestProgressLog(TestProgressLogPayload {
            name: name.to_string(),
            index,
            message: message.to_string(),
            runner: false,
        }));
    }
}
