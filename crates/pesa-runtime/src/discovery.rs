use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

pub const APP_IDENTIFIER: &str = "net.omenta.pesaplayground";
pub const RUNTIME_DESCRIPTOR_FILE: &str = "runtime.json";
pub const RUNTIME_DESCRIPTOR_VERSION: u32 = 1;
pub const CONTROL_SERVICE_NAME: &str = "pesa-control";

/// Which kind of application is hosting the control server.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum RuntimeKind {
    Desktop,
    Cli,
    Axum,
}

impl RuntimeKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Desktop => "desktop",
            Self::Cli => "cli",
            Self::Axum => "axum",
        }
    }
}

impl std::fmt::Display for RuntimeKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Location shared by all Pesa processes that use persistent file storage.
pub fn default_data_dir() -> PathBuf {
    if let Some(mut dir) = dirs::data_dir() {
        dir.push(APP_IDENTIFIER);
        dir
    } else {
        PathBuf::from(".")
    }
}

pub fn runtime_descriptor_path(data_dir: &Path) -> PathBuf {
    data_dir.join(RUNTIME_DESCRIPTOR_FILE)
}

/// Metadata written by a running control server so other clients can attach
/// without guessing ports or remembering URLs.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RuntimeDescriptor {
    pub version: u32,
    pub service: String,
    pub kind: RuntimeKind,
    pub url: String,
    pub host: String,
    pub port: u16,
    pub pid: u32,
    pub storage: String,
    pub data_dir: Option<String>,
    pub started_at: DateTime<Utc>,
}

impl RuntimeDescriptor {
    pub fn new(
        kind: RuntimeKind,
        url: String,
        host: String,
        port: u16,
        storage: impl Into<String>,
        data_dir: Option<String>,
    ) -> Self {
        Self {
            version: RUNTIME_DESCRIPTOR_VERSION,
            service: CONTROL_SERVICE_NAME.to_string(),
            kind,
            url,
            host,
            port,
            pid: std::process::id(),
            storage: storage.into(),
            data_dir,
            started_at: Utc::now(),
        }
    }
}

pub fn write_runtime_descriptor(data_dir: &Path, descriptor: &RuntimeDescriptor) -> Result<()> {
    fs::create_dir_all(data_dir)
        .with_context(|| format!("Failed to create data directory {}", data_dir.display()))?;

    let path = runtime_descriptor_path(data_dir);
    let temp_path = data_dir.join(format!(
        ".{RUNTIME_DESCRIPTOR_FILE}.{}.tmp",
        std::process::id()
    ));
    let serialized =
        serde_json::to_vec_pretty(descriptor).context("Failed to serialize runtime descriptor")?;
    fs::write(&temp_path, serialized)
        .with_context(|| format!("Failed to write runtime descriptor {}", temp_path.display()))?;

    if path.exists() {
        fs::remove_file(&path)
            .with_context(|| format!("Failed to replace runtime descriptor {}", path.display()))?;
    }
    fs::rename(&temp_path, &path)
        .with_context(|| format!("Failed to publish runtime descriptor {}", path.display()))?;
    Ok(())
}

pub fn read_runtime_descriptor(data_dir: &Path) -> Result<Option<RuntimeDescriptor>> {
    let path = runtime_descriptor_path(data_dir);
    let bytes = match fs::read(&path) {
        Ok(bytes) => bytes,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(err) => {
            return Err(err)
                .with_context(|| format!("Failed to read runtime descriptor {}", path.display()));
        }
    };

    let descriptor = serde_json::from_slice(&bytes)
        .with_context(|| format!("Failed to parse runtime descriptor {}", path.display()))?;
    Ok(Some(descriptor))
}

/// Remove the discovery file only if it still belongs to the expected process.
pub fn remove_runtime_descriptor_if_matches(
    data_dir: &Path,
    expected_url: &str,
    expected_pid: u32,
) -> Result<bool> {
    let Some(descriptor) = read_runtime_descriptor(data_dir)? else {
        return Ok(false);
    };
    if descriptor.url != expected_url || descriptor.pid != expected_pid {
        return Ok(false);
    }

    let path = runtime_descriptor_path(data_dir);
    match fs::remove_file(&path) {
        Ok(()) => Ok(true),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(err) => Err(err)
            .with_context(|| format!("Failed to remove runtime descriptor {}", path.display())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn descriptor_round_trips_and_removes_only_matching_owner() {
        let temp = tempfile::tempdir().unwrap();
        let descriptor = RuntimeDescriptor::new(
            RuntimeKind::Cli,
            "http://127.0.0.1:4321".to_string(),
            "127.0.0.1".to_string(),
            4321,
            "file",
            Some(temp.path().to_string_lossy().to_string()),
        );

        write_runtime_descriptor(temp.path(), &descriptor).unwrap();
        let loaded = read_runtime_descriptor(temp.path()).unwrap().unwrap();
        assert_eq!(loaded, descriptor);

        assert!(
            !remove_runtime_descriptor_if_matches(
                temp.path(),
                "http://127.0.0.1:9999",
                descriptor.pid
            )
            .unwrap()
        );
        assert!(runtime_descriptor_path(temp.path()).exists());

        assert!(
            remove_runtime_descriptor_if_matches(
                temp.path(),
                &descriptor.url,
                descriptor.pid
            )
            .unwrap()
        );
        assert!(read_runtime_descriptor(temp.path()).unwrap().is_none());
    }
}
