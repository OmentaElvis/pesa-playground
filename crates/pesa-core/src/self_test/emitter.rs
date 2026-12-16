use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

use crate::{EventEmitter, events::AppEvent};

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

/// Typed sink for self-test progress events.
///
/// Self-test code depends only on this interface, not on UI transport or the
/// application event enum. Any `EventEmitter` gets this implementation through
/// the blanket bridge below.
pub trait SelfTestEventSink: Send + Sync {
    fn emit_start(&self, payload: &TestStartPayload) -> anyhow::Result<()>;
    fn emit_plan(&self, payload: &TestPlanPayload) -> anyhow::Result<()>;
    fn emit_step_update(&self, payload: &TestStepUpdatePayload) -> anyhow::Result<()>;
    fn emit_finish(&self, payload: &TestFinishPayload) -> anyhow::Result<()>;
    fn log_progress(&self, payload: &TestProgressLogPayload) -> anyhow::Result<()>;
}

impl<T: EventEmitter + ?Sized> SelfTestEventSink for T {
    fn emit_start(&self, payload: &TestStartPayload) -> anyhow::Result<()> {
        self.emit(&AppEvent::SelfTestStarted(payload.clone()))
    }

    fn emit_plan(&self, payload: &TestPlanPayload) -> anyhow::Result<()> {
        self.emit(&AppEvent::SelfTestPlan(payload.clone()))
    }

    fn emit_step_update(&self, payload: &TestStepUpdatePayload) -> anyhow::Result<()> {
        self.emit(&AppEvent::SelfTestStepUpdated(payload.clone()))
    }

    fn emit_finish(&self, payload: &TestFinishPayload) -> anyhow::Result<()> {
        self.emit(&AppEvent::SelfTestFinished(payload.clone()))
    }

    fn log_progress(&self, payload: &TestProgressLogPayload) -> anyhow::Result<()> {
        self.emit(&AppEvent::SelfTestProgressLog(payload.clone()))
    }
}

/// Bridges a core event emitter into the typed self-test sink.
#[derive(Clone)]
pub struct EventEmitterSink {
    emitter: Arc<dyn EventEmitter + Send + Sync>,
}

impl EventEmitterSink {
    pub fn new(emitter: Arc<dyn EventEmitter + Send + Sync>) -> Self {
        Self { emitter }
    }
}

impl SelfTestEventSink for EventEmitterSink {
    fn emit_start(&self, payload: &TestStartPayload) -> anyhow::Result<()> {
        self.emitter
            .emit(&AppEvent::SelfTestStarted(payload.clone()))
    }

    fn emit_plan(&self, payload: &TestPlanPayload) -> anyhow::Result<()> {
        self.emitter.emit(&AppEvent::SelfTestPlan(payload.clone()))
    }

    fn emit_step_update(&self, payload: &TestStepUpdatePayload) -> anyhow::Result<()> {
        self.emitter
            .emit(&AppEvent::SelfTestStepUpdated(payload.clone()))
    }

    fn emit_finish(&self, payload: &TestFinishPayload) -> anyhow::Result<()> {
        self.emitter
            .emit(&AppEvent::SelfTestFinished(payload.clone()))
    }

    fn log_progress(&self, payload: &TestProgressLogPayload) -> anyhow::Result<()> {
        self.emitter
            .emit(&AppEvent::SelfTestProgressLog(payload.clone()))
    }
}

#[derive(Clone)]
pub struct MainUiEmitter {
    sink: Arc<dyn SelfTestEventSink>,
}

impl MainUiEmitter {
    pub fn new(sink: Arc<dyn SelfTestEventSink>) -> Self {
        Self { sink }
    }

    pub fn from_event_emitter(emitter: Arc<dyn EventEmitter + Send + Sync>) -> Self {
        Self::new(Arc::new(EventEmitterSink::new(emitter)))
    }

    pub fn emit_start(&self, payload: &TestStartPayload) -> anyhow::Result<()> {
        self.sink.emit_start(payload)
    }

    pub fn emit_plan(&self, payload: &TestPlanPayload) -> anyhow::Result<()> {
        self.sink.emit_plan(payload)
    }

    pub fn emit_step_update(&self, payload: &TestStepUpdatePayload) -> anyhow::Result<()> {
        self.sink.emit_step_update(payload)
    }

    pub fn emit_finish(&self, payload: &TestFinishPayload) -> anyhow::Result<()> {
        self.sink.emit_finish(payload)
    }

    pub fn log_runner(&self, message: &str) {
        let _ = self.sink.log_progress(&TestProgressLogPayload {
            name: "main".to_string(),
            index: 0,
            message: message.to_string(),
            runner: true,
        });
    }

    pub fn log_step(&self, index: usize, name: &str, message: &str) {
        let _ = self.sink.log_progress(&TestProgressLogPayload {
            name: name.to_string(),
            index,
            message: message.to_string(),
            runner: false,
        });
    }
}
