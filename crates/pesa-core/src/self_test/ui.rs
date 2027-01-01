use crate::AppContext;

use super::TestMode;

/// Runs the full self-test suite.
///
/// It sets up the test environment, executes all steps, and reports progress via events.
#[cfg(feature = "self-test")]
pub async fn run_self_tests(app_ctx: &AppContext, mode: TestMode) -> anyhow::Result<()> {
    use std::sync::Arc;
    use tokio::time::Duration;

    use super::{
        emitter::{EventEmitterSink, MainUiEmitter, SelfTestEventSink},
        runner::TestRunner,
    };

    // Bridge the runtime event emitter into the typed self-test sink.
    let event_sink: Arc<dyn SelfTestEventSink> =
        Arc::new(EventEmitterSink::new(app_ctx.events.clone()));
    let app_root = app_ctx.app_root.clone();

    // Spawn a background task to run the tests to avoid blocking the caller
    tokio::spawn(async move {
        let runner = TestRunner::new(Duration::from_secs(60), Duration::from_secs(30));
        let emitter = MainUiEmitter::new(event_sink.clone());

        match runner.run_suite(mode, event_sink, app_root).await {
            Ok(_) => {
                tracing::info!("Self-test completed successfully.");
            }
            Err(e) => {
                tracing::error!("Self-test failed: {:?}", e);
                emitter.log_runner(&format!("Self test failed: {:?}", e));
            }
        }
    });

    Ok(())
}

/// Self-test support is compiled out in slim runtime builds.
#[cfg(not(feature = "self-test"))]
pub async fn run_self_tests(_app_ctx: &AppContext, _mode: TestMode) -> anyhow::Result<()> {
    anyhow::bail!("self-test is not available in this runtime build")
}
