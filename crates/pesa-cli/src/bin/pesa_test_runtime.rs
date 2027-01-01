use std::sync::Arc;

use anyhow::Result;
use pesa_actions::ActionError;
use pesa_runtime::{BootstrapConfig, Runtime, RuntimeConfig, RuntimeEvent};
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, BufWriter, Stdout};
use tokio::sync::{Mutex, broadcast};

const FRAME_PREFIX: &str = "@@PPG@@ ";
const PROTOCOL_VERSION: u32 = 1;

#[derive(Debug, Deserialize)]
struct Request {
    #[serde(default)]
    id: Value,
    method: String,
    #[serde(default)]
    action: Option<String>,
    #[serde(default)]
    params: Value,
}

async fn send_frame(writer: &Arc<Mutex<BufWriter<Stdout>>>, value: Value) -> Result<()> {
    let line = serde_json::to_string(&value)?;
    let mut output = writer.lock().await;
    output.write_all(FRAME_PREFIX.as_bytes()).await?;
    output.write_all(line.as_bytes()).await?;
    output.write_all(b"\n").await?;
    output.flush().await?;
    Ok(())
}

fn action_error(err: ActionError) -> Value {
    let kind = match &err {
        ActionError::UnknownAction(_) => "unknown_action",
        ActionError::InvalidArgs { .. } => "invalid_args",
        ActionError::Handler { .. } => "handler",
        ActionError::Serialization { .. } => "serialization",
    };
    json!({
        "type": "error",
        "id": Value::Null,
        "error": {
            "kind": kind,
            "message": err.to_string(),
        }
    })
}

fn event_frame(event: RuntimeEvent) -> Value {
    json!({
        "type": "event",
        "seq": event.seq,
        "event": event.event,
        "payload": event.payload,
        "version": event.version,
        "emitted_at": event.emitted_at,
    })
}

#[tokio::main]
async fn main() -> Result<()> {
    let writer = Arc::new(Mutex::new(BufWriter::new(tokio::io::stdout())));
    let mut runtime = match Runtime::start(RuntimeConfig::memory()).await {
        Ok(runtime) => runtime,
        Err(err) => {
            eprintln!("Failed to start Pesa Playground test runtime: {err:?}");
            std::process::exit(1);
        }
    };

    let bootstrap_config = match BootstrapConfig::from_env() {
        Ok(config) => config,
        Err(err) => {
            eprintln!("Invalid Pesa Playground bootstrap configuration: {err:?}");
            std::process::exit(1);
        }
    };
    let bootstrap_result = if let Some(config) = &bootstrap_config {
        match runtime.apply_bootstrap(config).await {
            Ok(result) => Some(result),
            Err(err) => {
                eprintln!("Failed to apply Pesa Playground bootstrap configuration: {err:?}");
                std::process::exit(1);
            }
        }
    } else {
        None
    };

    send_frame(
        &writer,
        json!({
            "type": "ready",
            "protocol": PROTOCOL_VERSION,
            "version": env!("CARGO_PKG_VERSION"),
            "runtime_kind": "test-runtime",
            "storage": "memory",
            "bootstrap": bootstrap_result,
        }),
    )
    .await?;

    let mut events = runtime.events().subscribe_live();
    let event_writer = Arc::clone(&writer);
    let event_task = tokio::spawn(async move {
        loop {
            match events.recv().await {
                Ok(event) => {
                    if send_frame(&event_writer, event_frame(event)).await.is_err() {
                        break;
                    }
                }
                Err(broadcast::error::RecvError::Lagged(_)) => continue,
                Err(broadcast::error::RecvError::Closed) => break,
            }
        }
    });

    let stdin = tokio::io::stdin();
    let mut lines = BufReader::new(stdin).lines();

    while let Some(line) = lines.next_line().await? {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }

        let request = match serde_json::from_str::<Request>(line) {
            Ok(request) => request,
            Err(err) => {
                send_frame(
                    &writer,
                    json!({
                        "type": "error",
                        "id": Value::Null,
                        "error": {
                            "kind": "protocol",
                            "message": format!("invalid request: {err}"),
                        }
                    }),
                )
                .await?;
                continue;
            }
        };

        match request.method.as_str() {
            "action" => {
                let Some(action) = request.action else {
                    send_frame(
                        &writer,
                        json!({
                            "type": "error",
                            "id": request.id,
                            "error": {
                                "kind": "protocol",
                                "message": "action request is missing action name",
                            }
                        }),
                    )
                    .await?;
                    continue;
                };
                match runtime.dispatch(&action, request.params).await {
                    Ok(result) => {
                        send_frame(
                            &writer,
                            json!({
                                "type": "response",
                                "id": request.id,
                                "result": result,
                            }),
                        )
                        .await?;
                    }
                    Err(err) => {
                        let mut frame = action_error(err);
                        frame["id"] = request.id;
                        send_frame(&writer, frame).await?;
                    }
                }
            }
            "health" => {
                send_frame(
                    &writer,
                    json!({
                        "type": "response",
                        "id": request.id,
                        "result": {
                            "status": "ok",
                            "service": "pesa-control",
                            "version": env!("CARGO_PKG_VERSION"),
                            "runtime_kind": "test-runtime",
                            "storage": "memory",
                            "event_cursor": runtime.events().cursor(),
                            "events": runtime.events().capacity(),
                        },
                    }),
                )
                .await?;
            }
            "status" => match runtime.idle_status().await {
                Ok(status) => {
                    send_frame(
                        &writer,
                        json!({
                            "type": "response",
                            "id": request.id,
                            "result": status,
                        }),
                    )
                    .await?;
                }
                Err(err) => {
                    send_frame(
                        &writer,
                        json!({
                            "type": "error",
                            "id": request.id,
                            "error": {
                                "kind": "runtime",
                                "message": err.to_string(),
                            }
                        }),
                    )
                    .await?;
                }
            },
            "reset" => {
                let result: anyhow::Result<Value> = if let Some(config) = &bootstrap_config {
                    runtime
                        .reset_and_bootstrap(config)
                        .await
                        .map(|result| json!(result))
                } else {
                    pesa_core::system::ui::clear_all_data(runtime.context())
                        .await
                        .map(|_| Value::Null)
                };
                match result {
                    Ok(value) => {
                        send_frame(
                            &writer,
                            json!({
                                "type": "response",
                                "id": request.id,
                                "result": value,
                            }),
                        )
                        .await?;
                    }
                    Err(err) => {
                        send_frame(
                            &writer,
                            json!({
                                "type": "error",
                                "id": request.id,
                                "error": {
                                    "kind": "runtime",
                                    "message": err.to_string(),
                                }
                            }),
                        )
                        .await?;
                    }
                }
            }
            "shutdown" => {
                send_frame(
                    &writer,
                    json!({
                        "type": "response",
                        "id": request.id,
                        "result": null,
                    }),
                )
                .await?;
                break;
            }
            other => {
                send_frame(
                    &writer,
                    json!({
                        "type": "error",
                        "id": request.id,
                        "error": {
                            "kind": "unknown_method",
                            "message": format!("unknown protocol method: {other}"),
                        }
                    }),
                )
                .await?;
            }
        }
    }

    event_task.abort();
    let _ = runtime.shutdown().await;
    Ok(())
}
