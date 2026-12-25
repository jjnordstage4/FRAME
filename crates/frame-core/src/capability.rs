//! Runtime capability reporting skeleton.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::mode::ApplicationMode;

/// Whether a capability is available in this build.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CapabilityStatus {
    /// The feature is part of the design but is not implemented in this build.
    NotImplemented,
    /// The feature has been probed and works on this machine.
    Available,
}

impl fmt::Display for CapabilityStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NotImplemented => "not implemented",
            Self::Available => "available",
        })
    }
}

/// What this runtime build can do.
///
/// The report is deliberately conservative: a capability is `Available` only
/// after the runtime has verified it. In the M1 foundation every media,
/// transport, and acceleration capability is `NotImplemented`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CapabilityReport {
    /// The runtime version that produced this report.
    pub runtime_version: String,
    /// Application modes the runtime model supports.
    pub modes: Vec<ApplicationMode>,
    /// GStreamer media pipeline engine.
    pub media_engine: CapabilityStatus,
    /// SRT transport.
    pub srt_transport: CapabilityStatus,
    /// Hardware-accelerated encoding or decoding.
    pub hardware_acceleration: CapabilityStatus,
}

impl CapabilityReport {
    /// Build the report for the current runtime build.
    #[must_use]
    pub fn current() -> Self {
        Self {
            runtime_version: env!("CARGO_PKG_VERSION").to_owned(),
            modes: ApplicationMode::ALL.to_vec(),
            media_engine: CapabilityStatus::NotImplemented,
            srt_transport: CapabilityStatus::NotImplemented,
            hardware_acceleration: CapabilityStatus::NotImplemented,
        }
    }
}
