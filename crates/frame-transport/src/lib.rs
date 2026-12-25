//! Transport abstraction and SRT implementation for FRAME.
//!
//! The runtime talks to [`TransportListener`] and [`TransportConnection`], not
//! to a transport backend directly. SRT is the first backend; future transports
//! add variants here without changing application code.
//!
//! M3 status: SRT caller and listener over IPv4, connection lifecycle,
//! exponential-backoff reconnection, structured errors, and statistics. Media
//! pipeline integration arrives in later milestones.

#![forbid(unsafe_code)]

pub mod srt;
pub mod types;

use std::net::SocketAddr;

use frame_core::{config::TransportProtocol, TransportConfig, TransportRole};

pub use srt::{SrtConnection, SrtListener, SrtSettings};
pub use types::{
    ConnectionState, ReconnectPolicy, TransportError, TransportStats, SRT_DEFAULT_MAX_PAYLOAD,
};

/// Transport-neutral settings for every supported backend.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TransportSettings {
    /// SRT transport.
    Srt(SrtSettings),
}

impl TransportSettings {
    /// Build validated settings from runtime configuration.
    pub fn from_transport_config(config: &TransportConfig) -> Result<Self, TransportError> {
        match config.protocol {
            TransportProtocol::Srt => Ok(Self::Srt(SrtSettings::from_transport_config(config)?)),
        }
    }

    /// Configured connection role.
    #[must_use]
    pub fn role(&self) -> TransportRole {
        match self {
            Self::Srt(settings) => settings.role,
        }
    }

    /// Configured transport protocol.
    #[must_use]
    pub fn protocol(&self) -> TransportProtocol {
        TransportProtocol::Srt
    }
}

impl TryFrom<&TransportConfig> for TransportSettings {
    type Error = TransportError;

    fn try_from(config: &TransportConfig) -> Result<Self, Self::Error> {
        Self::from_transport_config(config)
    }
}

/// An established connection from any supported transport.
#[derive(Debug)]
pub enum TransportConnection {
    /// Established SRT connection.
    Srt(SrtConnection),
}

impl TransportConnection {
    /// Try one connection attempt as a caller.
    pub async fn connect(settings: &TransportSettings) -> Result<Self, TransportError> {
        match settings {
            TransportSettings::Srt(settings) => {
                Ok(Self::Srt(SrtConnection::connect(settings).await?))
            }
        }
    }

    /// Connect with the configured reconnect policy and return the connection
    /// plus the number of attempts used (1 means the first attempt succeeded).
    pub async fn connect_with_reconnect(
        settings: &TransportSettings,
    ) -> Result<(Self, u32), TransportError> {
        match settings {
            TransportSettings::Srt(settings) => {
                let (connection, attempts) =
                    SrtConnection::connect_with_reconnect(settings).await?;
                Ok((Self::Srt(connection), attempts))
            }
        }
    }

    /// Peer address of this connection.
    #[must_use]
    pub fn peer_addr(&self) -> SocketAddr {
        match self {
            Self::Srt(connection) => connection.peer_addr(),
        }
    }

    /// Current lifecycle state.
    #[must_use]
    pub fn state(&self) -> ConnectionState {
        match self {
            Self::Srt(connection) => connection.state(),
        }
    }

    /// Maximum payload size for one message.
    #[must_use]
    pub fn max_payload(&self) -> usize {
        match self {
            Self::Srt(connection) => connection.max_payload(),
        }
    }

    /// Current connection statistics snapshot.
    #[must_use]
    pub fn stats(&self) -> TransportStats {
        match self {
            Self::Srt(connection) => connection.stats(),
        }
    }

    /// Send one media message.
    pub async fn send(&mut self, payload: &[u8]) -> Result<(), TransportError> {
        match self {
            Self::Srt(connection) => connection.send(payload).await,
        }
    }

    /// Receive one media message; `Ok(None)` means a clean end of stream.
    pub async fn recv(&mut self) -> Result<Option<Vec<u8>>, TransportError> {
        match self {
            Self::Srt(connection) => connection.recv().await,
        }
    }

    /// Close the connection gracefully.
    pub async fn close(self) -> Result<(), TransportError> {
        match self {
            Self::Srt(connection) => connection.close().await,
        }
    }
}

/// A listener for any supported transport.
#[derive(Debug)]
pub enum TransportListener {
    /// SRT listener.
    Srt(SrtListener),
}

impl TransportListener {
    /// Bind a listener using the supplied settings.
    pub async fn bind(settings: &TransportSettings) -> Result<Self, TransportError> {
        match settings {
            TransportSettings::Srt(settings) => Ok(Self::Srt(SrtListener::bind(settings).await?)),
        }
    }

    /// Local address the listener is bound to.
    #[must_use]
    pub fn local_addr(&self) -> SocketAddr {
        match self {
            Self::Srt(listener) => listener.local_addr(),
        }
    }

    /// Wait for the next incoming caller connection.
    pub async fn accept(&mut self) -> Result<TransportConnection, TransportError> {
        match self {
            Self::Srt(listener) => Ok(TransportConnection::Srt(listener.accept().await?)),
        }
    }
}
