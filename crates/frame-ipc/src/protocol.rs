//! Versioned FRAME IPC schema (protocol version 1).
//!
//! Wire format: UTF-8 JSON objects, one object per line (JSON Lines). Field
//! names are snake_case. Requests and responses are correlated by `id`, and
//! every message carries `protocol_version`.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Current IPC protocol version.
pub const IPC_PROTOCOL_VERSION: u32 = 1;

/// Default TCP reachability check timeout in milliseconds.
pub const DEFAULT_TCP_TIMEOUT_MS: u32 = 1000;

/// Stable wire error codes.
///
/// Messages are human-readable and must never contain secrets. Keep these
/// values in sync with `services/go/netprobe` and
/// `apps/desktop/src/contract.ts`.
pub mod error_codes {
    /// The message carried an unsupported `protocol_version`.
    pub const UNSUPPORTED_PROTOCOL_VERSION: &str = "unsupported_protocol_version";
    /// The line was not valid JSON.
    pub const INVALID_JSON: &str = "invalid_json";
    /// A required request field was missing or malformed.
    pub const INVALID_REQUEST: &str = "invalid_request";
    /// The method name is not supported by this service.
    pub const UNKNOWN_METHOD: &str = "unknown_method";
    /// A parameter was missing, malformed, or outside accepted bounds.
    pub const INVALID_PARAMS: &str = "invalid_params";
    /// A start request arrived while the runtime was already running.
    pub const ALREADY_RUNNING: &str = "already_running";
    /// A stop request arrived while the runtime was not running.
    pub const NOT_RUNNING: &str = "not_running";
    /// Configuration validation failed.
    pub const CONFIG_INVALID: &str = "config_invalid";
    /// The service failed for an internal reason.
    pub const INTERNAL_ERROR: &str = "internal_error";
}

/// A command sent to a FRAME service.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CommandEnvelope {
    /// Must equal [`IPC_PROTOCOL_VERSION`].
    pub protocol_version: u32,
    /// Request identifier chosen by the caller; echoed in the response.
    pub id: u32,
    /// Dotted command name, for example `runtime.status`.
    pub method: String,
    /// Command parameters. Defaults to `null` when omitted.
    #[serde(default)]
    pub params: Value,
}

impl CommandEnvelope {
    /// Build a command using the current protocol version.
    #[must_use]
    pub fn new(id: u32, method: impl Into<String>, params: Value) -> Self {
        Self {
            protocol_version: IPC_PROTOCOL_VERSION,
            id,
            method: method.into(),
            params,
        }
    }
}

/// A structured error in a response.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ErrorBody {
    /// Stable snake_case error code. See [`error_codes`].
    pub code: String,
    /// Human-readable message. Must never contain secrets.
    pub message: String,
}

/// A response to a [`CommandEnvelope`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ResponseEnvelope {
    /// Must equal [`IPC_PROTOCOL_VERSION`].
    pub protocol_version: u32,
    /// Echo of the request identifier.
    pub id: u32,
    /// `true` when the request succeeded and `result` is present.
    pub ok: bool,
    /// Present when `ok` is `true`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    /// Present when `ok` is `false`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<ErrorBody>,
}

/// An unsolicited event sent by a FRAME runtime to an interface or service.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EventEnvelope {
    /// Must equal [`IPC_PROTOCOL_VERSION`].
    pub protocol_version: u32,
    /// Dotted event name, for example `runtime.state_changed`.
    pub event: String,
    /// Event payload.
    #[serde(default)]
    pub payload: Value,
}

/// Parameters for `netprobe.ping`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PingParams {
    /// Caller-chosen value echoed in the result.
    pub nonce: String,
}

/// Result of `netprobe.ping`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PingResult {
    /// Echo of the caller's nonce.
    pub nonce: String,
    /// Helper service name.
    pub service: String,
    /// Helper service version.
    pub version: String,
}

const fn default_tcp_timeout_ms() -> u32 {
    DEFAULT_TCP_TIMEOUT_MS
}

/// Parameters for `netprobe.tcp_check`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TcpCheckParams {
    /// Host name or IP address to dial.
    pub address: String,
    /// TCP port to dial, 1–65535.
    pub port: u16,
    /// Timeout in milliseconds, 1–10000. Defaults to 1000.
    #[serde(default = "default_tcp_timeout_ms")]
    pub timeout_ms: u32,
}

/// Result of `netprobe.tcp_check`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TcpCheckResult {
    /// `true` when a TCP connection completed.
    pub reachable: bool,
    /// Diagnostic message when `reachable` is `false`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_envelope_uses_protocol_version_one() {
        let command = CommandEnvelope::new(1, "netprobe.ping", serde_json::json!({"nonce": "a"}));
        let json = serde_json::to_value(&command).expect("serialize command");
        assert_eq!(json["protocol_version"], 1);
        assert_eq!(json["id"], 1);
        assert_eq!(json["method"], "netprobe.ping");
        assert_eq!(json["params"]["nonce"], "a");
    }

    #[test]
    fn response_envelope_round_trip() {
        let response = ResponseEnvelope {
            protocol_version: IPC_PROTOCOL_VERSION,
            id: 7,
            ok: false,
            result: None,
            error: Some(ErrorBody {
                code: error_codes::INVALID_PARAMS.to_owned(),
                message: "bad port".to_owned(),
            }),
        };
        let text = serde_json::to_string(&response).expect("serialize response");
        let parsed: ResponseEnvelope = serde_json::from_str(&text).expect("parse response");
        assert_eq!(parsed, response);
        let value: Value = serde_json::from_str(&text).expect("json value");
        assert!(value.get("result").is_none());
    }

    #[test]
    fn event_envelope_round_trip() {
        let event = EventEnvelope {
            protocol_version: IPC_PROTOCOL_VERSION,
            event: "runtime.state_changed".to_owned(),
            payload: serde_json::json!({"state": "running"}),
        };
        let text = serde_json::to_string(&event).expect("serialize event");
        let parsed: EventEnvelope = serde_json::from_str(&text).expect("parse event");
        assert_eq!(parsed, event);
    }

    #[test]
    fn tcp_check_timeout_defaults() {
        let params: TcpCheckParams =
            serde_json::from_value(serde_json::json!({"address": "127.0.0.1", "port": 9000}))
                .expect("parse params");
        assert_eq!(params.timeout_ms, DEFAULT_TCP_TIMEOUT_MS);
    }
}
