//! Versioned IPC schema and optional Go service client for FRAME.
//!
//! See `docs/PROTOCOL.md` for the wire contract. This crate is safe Rust only.
//! The optional `frame-netprobe` Go helper is a separate, optional process that
//! speaks JSON Lines on standard input and standard output; FRAME's runtime
//! does not depend on it.

#![forbid(unsafe_code)]

pub mod go_netprobe;
pub mod protocol;

pub use go_netprobe::{GoNetprobe, IpcError};
pub use protocol::{
    error_codes, CommandEnvelope, ErrorBody, EventEnvelope, PingParams, PingResult,
    ResponseEnvelope, TcpCheckParams, TcpCheckResult, DEFAULT_TCP_TIMEOUT_MS, IPC_PROTOCOL_VERSION,
};
