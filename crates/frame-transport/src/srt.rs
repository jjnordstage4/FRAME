//! Pure-Rust SRT backend built on `rsrt`.
//!
//! SRT is operated in live mode. The backend currently supports IPv4 only and
//! does not expose passphrase encryption yet; both are tracked as limitations
//! in `docs/ARCHITECTURE.md`.

use std::fmt;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, SocketAddrV4};
use std::time::Duration;

use frame_core::{TransportConfig, TransportRole};
use rsrt::{SrtError, SrtOptions, SrtSocket};

use crate::types::{
    ConnectionState, ReconnectPolicy, TransportError, TransportStats, SRT_DEFAULT_MAX_PAYLOAD,
};

/// Validated settings for the SRT backend.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SrtSettings {
    /// Connection role.
    pub role: TransportRole,
    /// IPv4 address to bind (listener) or connect to (caller).
    pub address: Ipv4Addr,
    /// Port. A listener may use `0` to let the OS choose a port; a caller must
    /// use 1–65535.
    pub port: u16,
    /// Requested receiver TSBPD latency.
    pub latency: Duration,
    /// Handshake timeout for one connection attempt.
    pub connect_timeout: Duration,
    /// Close the connection after this long without any packet from the peer.
    pub peer_idle_timeout: Duration,
    /// Caller reconnect strategy.
    pub reconnect: ReconnectPolicy,
}

impl SrtSettings {
    /// Convert and validate runtime configuration for the SRT backend.
    ///
    /// # Errors
    ///
    /// Returns [`TransportError::UnsupportedAddressFamily`] for an IPv6
    /// address, and [`TransportError::InvalidSettings`] when settings fail
    /// validation.
    pub fn from_transport_config(config: &TransportConfig) -> Result<Self, TransportError> {
        let address = match config.address {
            IpAddr::V4(address) => address,
            IpAddr::V6(address) => {
                return Err(TransportError::UnsupportedAddressFamily(IpAddr::V6(
                    address,
                )));
            }
        };
        let settings = Self {
            role: config.role,
            address,
            port: config.port,
            latency: Duration::from_millis(u64::from(config.latency_ms)),
            connect_timeout: Duration::from_millis(u64::from(config.connect_timeout_ms)),
            peer_idle_timeout: Duration::from_millis(u64::from(config.peer_idle_timeout_ms)),
            reconnect: ReconnectPolicy {
                initial_backoff: Duration::from_millis(u64::from(config.reconnect_initial_ms)),
                max_backoff: Duration::from_millis(u64::from(config.reconnect_max_ms)),
                max_attempts: config.reconnect_max_attempts,
            },
        };
        settings.validate()?;
        Ok(settings)
    }

    /// Validate these settings.
    pub fn validate(&self) -> Result<(), TransportError> {
        if self.latency.is_zero() {
            return Err(TransportError::InvalidSettings(
                "latency must be greater than zero".to_owned(),
            ));
        }
        if self.connect_timeout.is_zero() {
            return Err(TransportError::InvalidSettings(
                "connect_timeout must be greater than zero".to_owned(),
            ));
        }
        if self.peer_idle_timeout.is_zero() {
            return Err(TransportError::InvalidSettings(
                "peer_idle_timeout must be greater than zero".to_owned(),
            ));
        }
        if self.role == TransportRole::Caller && self.port == 0 {
            return Err(TransportError::InvalidSettings(
                "caller port must be between 1 and 65535".to_owned(),
            ));
        }
        self.reconnect.validate()?;
        Ok(())
    }

    fn options(&self) -> SrtOptions {
        SrtOptions::default()
            .latency(self.latency)
            .connect_timeout(self.connect_timeout)
            .peer_idle_timeout(self.peer_idle_timeout)
    }

    fn socket_addr(&self) -> SocketAddrV4 {
        SocketAddrV4::new(self.address, self.port)
    }

    fn max_payload(&self) -> usize {
        self.options().max_payload()
    }
}

/// An established SRT connection (caller or accepted by a listener).
pub struct SrtConnection {
    socket: SrtSocket,
    state: ConnectionState,
    max_payload: usize,
}

impl fmt::Debug for SrtConnection {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SrtConnection")
            .field("peer", &self.peer_addr())
            .field("state", &self.state)
            .field("max_payload", &self.max_payload)
            .finish()
    }
}

impl SrtConnection {
    /// Try one caller connection attempt.
    ///
    /// # Errors
    ///
    /// Returns invalid-settings errors, or a connect error mapped from the SRT
    /// backend (`ConnectTimeout`, `ConnectRejected`, `Connect`).
    pub async fn connect(settings: &SrtSettings) -> Result<Self, TransportError> {
        settings.validate()?;
        if settings.role != TransportRole::Caller {
            return Err(TransportError::InvalidSettings(
                "caller connection requires role = caller".to_owned(),
            ));
        }
        let address = settings.socket_addr();
        tracing::info!(
            remote = %address,
            latency_ms = settings.latency.as_millis() as u64,
            "connecting SRT caller"
        );
        let socket = SrtSocket::connect(SocketAddr::V4(address), settings.options())
            .await
            .map_err(|error| map_connect_error(address, &error))?;
        tracing::info!(peer = %socket.peer_addr(), "SRT caller connected");
        Ok(Self {
            socket,
            state: ConnectionState::Connected,
            max_payload: settings.max_payload(),
        })
    }

    /// Connect with the configured reconnect policy.
    ///
    /// Attempts use exponential backoff between failures. Returns the
    /// established connection and the number of attempts used.
    ///
    /// # Errors
    ///
    /// Returns [`TransportError::ReconnectExhausted`] after the final allowed
    /// attempt fails, or a settings error before any attempt starts.
    pub async fn connect_with_reconnect(
        settings: &SrtSettings,
    ) -> Result<(Self, u32), TransportError> {
        settings.validate()?;
        if settings.role != TransportRole::Caller {
            return Err(TransportError::InvalidSettings(
                "caller connection requires role = caller".to_owned(),
            ));
        }
        let policy = settings.reconnect;
        let mut attempt: u32 = 0;
        loop {
            attempt = attempt.saturating_add(1);
            match Self::connect(settings).await {
                Ok(connection) => {
                    if attempt > 1 {
                        tracing::info!(
                            attempts = attempt,
                            peer = %connection.peer_addr(),
                            "SRT caller reconnected"
                        );
                    }
                    return Ok((connection, attempt));
                }
                Err(error) => {
                    let can_retry = policy.max_attempts == 0 || attempt < policy.max_attempts;
                    if !can_retry {
                        tracing::warn!(
                            attempts = attempt,
                            error = %error,
                            "SRT reconnect attempts exhausted"
                        );
                        return Err(TransportError::ReconnectExhausted {
                            attempts: attempt,
                            last_error: error.to_string(),
                        });
                    }
                    let delay = policy.delay_for_attempt(attempt);
                    tracing::warn!(
                        attempt,
                        delay_ms = delay.as_millis() as u64,
                        error = %error,
                        "SRT connect failed; retrying"
                    );
                    tokio::time::sleep(delay).await;
                }
            }
        }
    }

    /// Peer address of this connection.
    #[must_use]
    pub fn peer_addr(&self) -> SocketAddr {
        SocketAddr::V4(self.socket.peer_addr())
    }

    /// Current lifecycle state.
    #[must_use]
    pub fn state(&self) -> ConnectionState {
        self.state
    }

    /// Maximum payload size for one message.
    #[must_use]
    pub fn max_payload(&self) -> usize {
        self.max_payload
    }

    /// Current connection statistics snapshot.
    #[must_use]
    pub fn stats(&self) -> TransportStats {
        let stats = self.socket.stats();
        TransportStats {
            packets_sent: stats.pkts_sent,
            packets_received: stats.pkts_recv,
            bytes_sent: stats.bytes_sent,
            bytes_received: stats.bytes_recv,
            packets_retransmitted: stats.pkts_retransmitted,
            packets_received_retransmitted: stats.pkts_recv_retransmitted,
            packets_send_dropped: stats.pkts_send_dropped,
            packets_received_dropped: stats.pkts_recv_dropped,
            packets_received_lost: stats.pkts_recv_lost,
            rtt_micros: stats.rtt_us,
            rtt_variance_micros: stats.rtt_var_us,
            rtt_sampled: stats.rtt_sampled,
            negotiated_latency_micros: stats.rcv_latency_us,
        }
    }

    /// Send one media message.
    ///
    /// # Errors
    ///
    /// Returns [`TransportError::PayloadTooLarge`] before touching the socket,
    /// or a closed/I/O error from the SRT backend.
    pub async fn send(&mut self, payload: &[u8]) -> Result<(), TransportError> {
        let peer = self.peer_addr();
        if self.state != ConnectionState::Connected {
            return Err(TransportError::Closed {
                peer,
                reason: format!("connection state is {}", self.state),
            });
        }
        if payload.len() > self.max_payload {
            return Err(TransportError::PayloadTooLarge {
                size: payload.len(),
                max: self.max_payload,
            });
        }
        match self.socket.send(payload).await {
            Ok(()) => Ok(()),
            Err(error) => {
                let mapped = map_connection_error(peer, &error);
                self.update_state_from_error(&mapped);
                tracing::warn!(peer = %peer, state = %self.state, error = %mapped, "SRT send failed");
                Err(mapped)
            }
        }
    }

    /// Receive one media message in delivery order.
    ///
    /// `Ok(None)` means the peer shut down cleanly. Errors set the connection
    /// state to `Disconnected` (closed) or `Failed` (other errors).
    ///
    /// # Errors
    ///
    /// Returns a closed or I/O error from the SRT backend.
    pub async fn recv(&mut self) -> Result<Option<Vec<u8>>, TransportError> {
        let peer = self.peer_addr();
        if self.state != ConnectionState::Connected {
            return match self.state {
                ConnectionState::Disconnected => Ok(None),
                _ => Err(TransportError::Closed {
                    peer,
                    reason: format!("connection state is {}", self.state),
                }),
            };
        }
        match self.socket.recv().await {
            Ok(Some(bytes)) => Ok(Some(bytes.to_vec())),
            Ok(None) => {
                self.state = ConnectionState::Disconnected;
                tracing::info!(peer = %peer, "SRT connection ended by peer");
                Ok(None)
            }
            Err(error) => {
                let mapped = map_connection_error(peer, &error);
                self.update_state_from_error(&mapped);
                tracing::warn!(peer = %peer, state = %self.state, error = %mapped, "SRT receive failed");
                Err(mapped)
            }
        }
    }

    /// Close the connection gracefully.
    ///
    /// # Errors
    ///
    /// Returns an I/O error from the SRT backend, except that an already
    /// closed connection is treated as a successful shutdown.
    pub async fn close(mut self) -> Result<(), TransportError> {
        self.state = ConnectionState::Disconnected;
        let peer = self.peer_addr();
        match self.socket.close().await {
            Ok(()) => Ok(()),
            Err(SrtError::Closed(_)) => Ok(()),
            Err(error) => Err(map_connection_error(peer, &error)),
        }
    }

    fn update_state_from_error(&mut self, error: &TransportError) {
        self.state = match error {
            TransportError::Closed { .. } => ConnectionState::Disconnected,
            _ => ConnectionState::Failed,
        };
    }
}

/// An SRT listener bound to a local UDP socket.
pub struct SrtListener {
    listener: rsrt::SrtListener,
    max_payload: usize,
}

impl fmt::Debug for SrtListener {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SrtListener")
            .field("local_addr", &self.local_addr())
            .finish()
    }
}

impl SrtListener {
    /// Bind an SRT listener using the supplied settings.
    ///
    /// # Errors
    ///
    /// Returns invalid-settings errors, or [`TransportError::Bind`] when the
    /// UDP socket cannot be bound.
    pub async fn bind(settings: &SrtSettings) -> Result<Self, TransportError> {
        settings.validate()?;
        if settings.role != TransportRole::Listener {
            return Err(TransportError::InvalidSettings(
                "listener requires role = listener".to_owned(),
            ));
        }
        let address = settings.socket_addr();
        let options = settings.options();
        let max_payload = options.max_payload();
        let listener = rsrt::SrtListener::bind(SocketAddr::V4(address), options)
            .await
            .map_err(|error| TransportError::Bind {
                address: SocketAddr::V4(address),
                reason: error.to_string(),
            })?;
        tracing::info!(
            local = %listener.local_addr(),
            latency_ms = settings.latency.as_millis() as u64,
            "SRT listener bound"
        );
        Ok(Self {
            listener,
            max_payload,
        })
    }

    /// Local address the listener is bound to.
    #[must_use]
    pub fn local_addr(&self) -> SocketAddr {
        SocketAddr::V4(self.listener.local_addr())
    }

    /// Wait for the next incoming caller connection.
    ///
    /// # Errors
    ///
    /// Returns an I/O error if accepting fails.
    pub async fn accept(&mut self) -> Result<SrtConnection, TransportError> {
        let (socket, peer) = self
            .listener
            .accept()
            .await
            .map_err(|error| TransportError::Io {
                operation: "accept",
                reason: error.to_string(),
            })?;
        tracing::info!(peer = %peer, "SRT caller accepted");
        Ok(SrtConnection {
            socket,
            state: ConnectionState::Connected,
            max_payload: self.max_payload,
        })
    }
}

fn map_connect_error(address: SocketAddrV4, error: &SrtError) -> TransportError {
    let address = SocketAddr::from(address);
    match error {
        SrtError::ConnectTimeout => TransportError::ConnectTimeout { address },
        SrtError::Rejected(code) => TransportError::ConnectRejected {
            address,
            code: *code,
        },
        other => TransportError::Connect {
            address,
            reason: other.to_string(),
        },
    }
}

fn map_connection_error(peer: SocketAddr, error: &SrtError) -> TransportError {
    match error {
        SrtError::Closed(_) => TransportError::Closed {
            peer,
            reason: error.to_string(),
        },
        SrtError::PayloadTooLarge(size) => TransportError::PayloadTooLarge {
            size: *size,
            max: SRT_DEFAULT_MAX_PAYLOAD,
        },
        other => TransportError::Io {
            operation: "connection",
            reason: other.to_string(),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn listener_settings(address: Ipv4Addr, port: u16) -> SrtSettings {
        SrtSettings {
            role: TransportRole::Listener,
            address,
            port,
            latency: Duration::from_millis(120),
            connect_timeout: Duration::from_millis(500),
            peer_idle_timeout: Duration::from_millis(3000),
            reconnect: ReconnectPolicy::default(),
        }
    }

    #[test]
    fn from_transport_config_maps_defaults() {
        let config = TransportConfig::default();
        let settings = SrtSettings::from_transport_config(&config).expect("default config");
        assert_eq!(settings.role, TransportRole::Listener);
        assert_eq!(settings.address, Ipv4Addr::UNSPECIFIED);
        assert_eq!(settings.port, 9000);
        assert_eq!(settings.latency, Duration::from_millis(120));
        assert_eq!(settings.connect_timeout, Duration::from_millis(3000));
        assert_eq!(settings.peer_idle_timeout, Duration::from_millis(5000));
        assert_eq!(
            settings.reconnect,
            ReconnectPolicy {
                initial_backoff: Duration::from_millis(500),
                max_backoff: Duration::from_millis(8000),
                max_attempts: 5,
            }
        );
    }

    #[test]
    fn rejects_ipv6_address() {
        let config = TransportConfig {
            address: "::1".parse().expect("ipv6 address"),
            ..TransportConfig::default()
        };
        let error = SrtSettings::from_transport_config(&config).expect_err("IPv6 must fail");
        assert!(matches!(error, TransportError::UnsupportedAddressFamily(_)));
    }

    #[test]
    fn caller_port_zero_is_invalid() {
        let settings = SrtSettings {
            role: TransportRole::Caller,
            ..listener_settings(Ipv4Addr::LOCALHOST, 0)
        };
        assert!(matches!(
            settings.validate(),
            Err(TransportError::InvalidSettings(_))
        ));
    }

    #[test]
    fn listener_port_zero_is_allowed_for_ephemeral_binding() {
        let settings = listener_settings(Ipv4Addr::LOCALHOST, 0);
        assert!(settings.validate().is_ok());
    }

    #[test]
    fn rejects_zero_timeouts() {
        let mut settings = listener_settings(Ipv4Addr::LOCALHOST, 9000);
        settings.connect_timeout = Duration::ZERO;
        assert!(settings.validate().is_err());

        let mut settings = listener_settings(Ipv4Addr::LOCALHOST, 9000);
        settings.peer_idle_timeout = Duration::ZERO;
        assert!(settings.validate().is_err());

        let mut settings = listener_settings(Ipv4Addr::LOCALHOST, 9000);
        settings.latency = Duration::ZERO;
        assert!(settings.validate().is_err());
    }
}
