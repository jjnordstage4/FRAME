//! Transport-neutral state, statistics, reconnection, and error types.

use std::fmt;
use std::net::{IpAddr, SocketAddr};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use thiserror::Error;

pub use frame_core::config::MAX_RECONNECT_ATTEMPTS;

/// Maximum SRT payload for the default MSS of 1500 bytes.
pub const SRT_DEFAULT_MAX_PAYLOAD: usize = 1456;

/// Lifecycle state of a transport connection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConnectionState {
    /// The connection is established and can carry messages.
    Connected,
    /// The connection ended cleanly or the peer disconnected.
    Disconnected,
    /// The connection failed with an error and must not be used.
    Failed,
}

impl fmt::Display for ConnectionState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Connected => "connected",
            Self::Disconnected => "disconnected",
            Self::Failed => "failed",
        })
    }
}

/// Cumulative statistics snapshot for one transport connection.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct TransportStats {
    /// Data packets sent, including retransmissions.
    pub packets_sent: u64,
    /// Data packets received, including retransmissions and duplicates.
    pub packets_received: u64,
    /// Payload bytes sent, excluding headers.
    pub bytes_sent: u64,
    /// Payload bytes received, excluding headers.
    pub bytes_received: u64,
    /// Packets retransmitted on NAK.
    pub packets_retransmitted: u64,
    /// Received packets that arrived as retransmissions.
    pub packets_received_retransmitted: u64,
    /// Sender drops (too late or buffer overflow).
    pub packets_send_dropped: u64,
    /// Receiver drops (too late to deliver and undecryptable packets).
    pub packets_received_dropped: u64,
    /// Receiver gaps entered into the loss list.
    pub packets_received_lost: u64,
    /// Smoothed round-trip time in microseconds.
    pub rtt_micros: u32,
    /// Round-trip time variance in microseconds.
    pub rtt_variance_micros: u32,
    /// Whether the RTT value is a real sample rather than the startup seed.
    pub rtt_sampled: bool,
    /// Negotiated TSBPD latency in microseconds.
    pub negotiated_latency_micros: u64,
}

/// Caller reconnection strategy with exponential backoff and a bounded attempt
/// count.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReconnectPolicy {
    /// Delay before the first retry and the base of the exponential backoff.
    pub initial_backoff: Duration,
    /// Maximum delay between attempts.
    pub max_backoff: Duration,
    /// Total connection attempts, including the first. `0` means unlimited.
    pub max_attempts: u32,
}

impl Default for ReconnectPolicy {
    fn default() -> Self {
        Self {
            initial_backoff: Duration::from_millis(500),
            max_backoff: Duration::from_millis(8000),
            max_attempts: 5,
        }
    }
}

impl ReconnectPolicy {
    /// Validate the reconnect policy.
    pub fn validate(&self) -> Result<(), TransportError> {
        if self.initial_backoff.is_zero() {
            return Err(TransportError::InvalidSettings(
                "reconnect initial_backoff must be greater than zero".to_owned(),
            ));
        }
        if self.max_backoff < self.initial_backoff {
            return Err(TransportError::InvalidSettings(
                "reconnect max_backoff must be greater than or equal to initial_backoff".to_owned(),
            ));
        }
        if self.max_attempts > MAX_RECONNECT_ATTEMPTS {
            return Err(TransportError::InvalidSettings(format!(
                "reconnect max_attempts must be between 0 and {MAX_RECONNECT_ATTEMPTS}"
            )));
        }
        Ok(())
    }

    /// Delay after failed attempt `attempt` (1-based) before the next attempt.
    ///
    /// The delay is `min(initial_backoff * 2^(attempt - 1), max_backoff)`.
    #[must_use]
    pub fn delay_for_attempt(&self, attempt: u32) -> Duration {
        let exponent = attempt.saturating_sub(1).min(31);
        let multiplier = 1u32 << exponent;
        self.initial_backoff
            .checked_mul(multiplier)
            .unwrap_or(self.max_backoff)
            .min(self.max_backoff)
    }
}

/// Errors reported by the transport layer.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum TransportError {
    /// The settings are invalid or do not match the requested operation.
    #[error("invalid transport settings: {0}")]
    InvalidSettings(String),
    /// The SRT backend currently accepts IPv4 addresses only.
    #[error("SRT transport supports IPv4 only; got {0}")]
    UnsupportedAddressFamily(IpAddr),
    /// Binding a listener failed.
    #[error("failed to bind listener on {address}: {reason}")]
    Bind {
        /// Address the listener tried to bind.
        address: SocketAddr,
        /// Error reported by the transport backend.
        reason: String,
    },
    /// The caller handshake did not finish within the connect timeout.
    #[error("connect to {address} timed out")]
    ConnectTimeout {
        /// Remote address of the attempt.
        address: SocketAddr,
    },
    /// The listener rejected the caller handshake.
    #[error("connect to {address} was rejected by the peer (code {code})")]
    ConnectRejected {
        /// Remote address of the attempt.
        address: SocketAddr,
        /// SRT rejection code.
        code: u32,
    },
    /// The connection attempt failed for another reason.
    #[error("connect to {address} failed: {reason}")]
    Connect {
        /// Remote address of the attempt.
        address: SocketAddr,
        /// Error reported by the transport backend.
        reason: String,
    },
    /// The connection is closed and cannot carry data.
    #[error("connection {peer} closed: {reason}")]
    Closed {
        /// Peer address of the closed connection.
        peer: SocketAddr,
        /// Why the connection closed.
        reason: String,
    },
    /// A transport operation failed.
    #[error("transport I/O failed during {operation}: {reason}")]
    Io {
        /// Operation that failed, for example `send`, `recv`, or `accept`.
        operation: &'static str,
        /// Error reported by the transport backend.
        reason: String,
    },
    /// A message exceeds the maximum payload size for one send.
    #[error("payload is {size} bytes; maximum is {max} bytes")]
    PayloadTooLarge {
        /// Supplied payload size.
        size: usize,
        /// Maximum accepted payload size.
        max: usize,
    },
    /// All configured connection attempts failed.
    #[error("reconnect stopped after {attempts} attempt(s): {last_error}")]
    ReconnectExhausted {
        /// Number of attempts made.
        attempts: u32,
        /// Error from the final attempt.
        last_error: String,
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reconnect_backoff_grows_and_caps() {
        let policy = ReconnectPolicy {
            initial_backoff: Duration::from_millis(100),
            max_backoff: Duration::from_millis(350),
            max_attempts: 5,
        };
        assert_eq!(policy.delay_for_attempt(1), Duration::from_millis(100));
        assert_eq!(policy.delay_for_attempt(2), Duration::from_millis(200));
        assert_eq!(policy.delay_for_attempt(3), Duration::from_millis(350));
        assert_eq!(policy.delay_for_attempt(10), Duration::from_millis(350));
    }

    #[test]
    fn reconnect_policy_rejects_invalid_values() {
        let zero_initial = ReconnectPolicy {
            initial_backoff: Duration::ZERO,
            max_backoff: Duration::from_millis(10),
            max_attempts: 1,
        };
        assert!(matches!(
            zero_initial.validate(),
            Err(TransportError::InvalidSettings(_))
        ));

        let max_below_initial = ReconnectPolicy {
            initial_backoff: Duration::from_millis(100),
            max_backoff: Duration::from_millis(50),
            max_attempts: 1,
        };
        assert!(matches!(
            max_below_initial.validate(),
            Err(TransportError::InvalidSettings(_))
        ));

        let too_many_attempts = ReconnectPolicy {
            initial_backoff: Duration::from_millis(100),
            max_backoff: Duration::from_millis(100),
            max_attempts: MAX_RECONNECT_ATTEMPTS + 1,
        };
        assert!(matches!(
            too_many_attempts.validate(),
            Err(TransportError::InvalidSettings(_))
        ));
    }

    #[test]
    fn history_connection_state_serializes_as_snake_case() {
        assert_eq!(
            serde_json::to_value(ConnectionState::Disconnected).expect("serialize state"),
            "disconnected"
        );
    }
}
