//! GStreamer media engine for FRAME.
//!
//! M4 receiver MVP: receives SRT media through `frame-transport`, feeds the
//! MPEG-TS byte stream into GStreamer, demuxes and decodes H.264 video and AAC
//! audio, and sends decoded media to display/audio sinks (or null sinks for
//! headless validation). Media processing stays in GStreamer; Rust owns the
//! transport, lifecycle, validation, monitoring, and shutdown.

#![forbid(unsafe_code)]

pub mod receiver;

pub use receiver::{
    probe_capabilities, CapabilityProbe, MediaError, ReceiverOutput, ReceiverPipeline,
    ReceiverStats,
};
