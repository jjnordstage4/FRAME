//! Process-independent runtime lifecycle and state.

use std::fmt;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::capability::CapabilityReport;
use crate::config::{ConfigError, FrameConfig};
use crate::mode::ApplicationMode;

/// The lifecycle state of a [`Runtime`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum LifecycleState {
    /// Constructed and validated, not started.
    #[default]
    Created,
    /// Running.
    Running,
    /// Stopped after a start.
    Stopped,
}

impl fmt::Display for LifecycleState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Created => "created",
            Self::Running => "running",
            Self::Stopped => "stopped",
        })
    }
}

/// Error returned by runtime lifecycle operations.
#[derive(Debug, Error)]
pub enum RuntimeError {
    /// The supplied configuration is invalid.
    #[error("configuration error: {0}")]
    Config(#[from] ConfigError),
    /// Start was requested while the runtime was already running.
    #[error("runtime is already running")]
    AlreadyRunning,
    /// Stop was requested while the runtime was not running.
    #[error("runtime is not running")]
    NotRunning,
}

/// A snapshot of runtime state for status reports and IPC.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuntimeStatus {
    /// Current lifecycle state.
    pub state: LifecycleState,
    /// Effective mode: `headless` when the desktop interface is disabled.
    pub mode: ApplicationMode,
    /// Whether the runtime runs without the desktop interface.
    pub headless: bool,
    /// Runtime version.
    pub version: String,
}

/// The shared FRAME runtime.
///
/// M1 provides lifecycle, state, configuration, and capability reporting only.
/// Media pipelines are added by later milestones behind this same runtime.
#[derive(Debug)]
pub struct Runtime {
    config: FrameConfig,
    state: LifecycleState,
}

impl Runtime {
    /// Validate the configuration and create a runtime in `Created` state.
    pub fn new(config: FrameConfig) -> Result<Self, RuntimeError> {
        config.validate()?;
        Ok(Self {
            config,
            state: LifecycleState::Created,
        })
    }

    /// The validated configuration.
    #[must_use]
    pub fn config(&self) -> &FrameConfig {
        &self.config
    }

    /// Current lifecycle state.
    #[must_use]
    pub fn state(&self) -> LifecycleState {
        self.state
    }

    /// Effective application mode.
    #[must_use]
    pub fn mode(&self) -> ApplicationMode {
        self.config.runtime.effective_mode()
    }

    /// Whether the runtime runs without the desktop interface.
    #[must_use]
    pub fn is_headless(&self) -> bool {
        self.config.runtime.is_headless()
    }

    /// A snapshot of current runtime state.
    #[must_use]
    pub fn status(&self) -> RuntimeStatus {
        RuntimeStatus {
            state: self.state,
            mode: self.mode(),
            headless: self.is_headless(),
            version: env!("CARGO_PKG_VERSION").to_owned(),
        }
    }

    /// Capability report for this runtime build.
    #[must_use]
    pub fn capabilities(&self) -> CapabilityReport {
        CapabilityReport::current()
    }

    /// Start the runtime.
    ///
    /// In M1 this moves the lifecycle state to `Running` and logs the
    /// transition. No media pipeline exists yet.
    pub fn start(&mut self) -> Result<(), RuntimeError> {
        if self.state == LifecycleState::Running {
            return Err(RuntimeError::AlreadyRunning);
        }
        self.state = LifecycleState::Running;
        tracing::info!(
            mode = %self.mode(),
            headless = self.is_headless(),
            state = %self.state,
            "runtime started"
        );
        Ok(())
    }

    /// Stop the runtime.
    ///
    /// In M1 this moves the lifecycle state to `Stopped` and logs the
    /// transition. No media pipeline exists yet.
    pub fn stop(&mut self) -> Result<(), RuntimeError> {
        if self.state != LifecycleState::Running {
            return Err(RuntimeError::NotRunning);
        }
        self.state = LifecycleState::Stopped;
        tracing::info!(mode = %self.mode(), state = %self.state, "runtime stopped");
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::capability::CapabilityStatus;

    #[test]
    fn lifecycle_starts_created_then_running_then_stopped() {
        let mut runtime = Runtime::new(FrameConfig::default()).expect("default config is valid");
        assert_eq!(runtime.state(), LifecycleState::Created);
        assert_eq!(runtime.mode(), ApplicationMode::Receiver);
        assert!(!runtime.is_headless());

        runtime.start().expect("start must succeed");
        assert_eq!(runtime.state(), LifecycleState::Running);

        let error = runtime.start().expect_err("second start must fail");
        assert!(matches!(error, RuntimeError::AlreadyRunning));

        runtime.stop().expect("stop must succeed");
        assert_eq!(runtime.state(), LifecycleState::Stopped);

        let error = runtime.stop().expect_err("second stop must fail");
        assert!(matches!(error, RuntimeError::NotRunning));

        runtime.start().expect("restart must succeed");
        assert_eq!(runtime.state(), LifecycleState::Running);
    }

    #[test]
    fn stop_before_start_is_an_error() {
        let mut runtime = Runtime::new(FrameConfig::default()).expect("default config is valid");
        let error = runtime.stop().expect_err("stop before start must fail");
        assert!(matches!(error, RuntimeError::NotRunning));
    }

    #[test]
    fn invalid_config_is_rejected_at_construction() {
        let mut config = FrameConfig::default();
        config.transport.port = 0;
        let error = Runtime::new(config).expect_err("invalid config must fail");
        assert!(matches!(
            error,
            RuntimeError::Config(ConfigError::Validation { .. })
        ));
    }

    #[test]
    fn status_reports_effective_mode_and_headless_flag() {
        let mut config = FrameConfig::default();
        config.runtime.mode = ApplicationMode::Sender;
        let runtime = Runtime::new(config).expect("valid config");
        let status = runtime.status();
        assert_eq!(status.state, LifecycleState::Created);
        assert_eq!(status.mode, ApplicationMode::Sender);
        assert!(!status.headless);
        assert_eq!(status.version, env!("CARGO_PKG_VERSION"));

        let mut headless_config = FrameConfig::default();
        headless_config.runtime.headless = true;
        let headless_runtime = Runtime::new(headless_config).expect("valid config");
        let status = headless_runtime.status();
        assert_eq!(status.mode, ApplicationMode::Headless);
        assert!(status.headless);
    }

    #[test]
    fn capability_report_is_conservative() {
        let capabilities = CapabilityReport::current();
        assert_eq!(capabilities.runtime_version, env!("CARGO_PKG_VERSION"));
        assert_eq!(capabilities.modes, ApplicationMode::ALL.to_vec());
        assert_eq!(capabilities.media_engine, CapabilityStatus::NotImplemented);
        assert_eq!(capabilities.srt_transport, CapabilityStatus::NotImplemented);
        assert_eq!(
            capabilities.hardware_acceleration,
            CapabilityStatus::NotImplemented
        );
    }

    #[test]
    fn status_and_capabilities_serialize_to_json() {
        let runtime = Runtime::new(FrameConfig::default()).expect("valid config");
        let status = serde_json::to_value(runtime.status()).expect("serialize status");
        assert_eq!(status["state"], "created");
        assert_eq!(status["mode"], "receiver");
        assert_eq!(status["headless"], false);

        let capabilities =
            serde_json::to_value(runtime.capabilities()).expect("serialize capabilities");
        assert_eq!(capabilities["media_engine"], "not_implemented");
        assert_eq!(capabilities["srt_transport"], "not_implemented");
        assert_eq!(capabilities["hardware_acceleration"], "not_implemented");
        assert_eq!(
            capabilities["modes"],
            serde_json::json!(["sender", "receiver", "combined", "headless"])
        );
    }
}
