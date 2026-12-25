//! # frame-core
//!
//! The shared, GUI-independent runtime foundation for FRAME.
//!
//! FRAME is a single application for capturing, sending, receiving, decoding,
//! displaying, recording, and forwarding media over a network. This crate owns
//! the pieces every mode shares: typed configuration and validation, the
//! application mode model, lifecycle state, structured logging setup, and the
//! capability report skeleton.
//!
//! M1 status: runtime lifecycle and configuration are implemented. Media
//! pipelines, SRT transport, and IPC are planned for later milestones.

#![forbid(unsafe_code)]

pub mod capability;
pub mod config;
pub mod logging;
pub mod mode;
pub mod runtime;

pub use capability::{CapabilityReport, CapabilityStatus};
pub use config::{
    ApplicationConfig, AudioCodec, AudioConfig, ConfigError, EncoderConfig, EncoderPreference,
    FrameConfig, RecordingConfig, RuntimeConfig, TransportConfig, TransportProtocol, TransportRole,
    VideoCodec, VideoConfig,
};
pub use logging::{init_logging, LogLevel, LoggingError, ParseLogLevelError};
pub use mode::{ApplicationMode, ParseApplicationModeError};
pub use runtime::{LifecycleState, Runtime, RuntimeError, RuntimeStatus};
