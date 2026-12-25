//! Typed configuration loading and validation.
//!
//! FRAME uses TOML for human-readable configuration. Every setting is parsed
//! into a typed value and validated before a [`Runtime`](crate::Runtime) can be
//! created. Unknown keys are rejected so typos never silently fall back to
//! defaults.

use std::fs;
use std::net::{IpAddr, Ipv4Addr};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::logging::LogLevel;
use crate::mode::ApplicationMode;

/// Default application name written to logs and status output.
pub const DEFAULT_APPLICATION_NAME: &str = "FRAME";

/// Maximum accepted length of `application.name`, in characters.
pub const MAX_APPLICATION_NAME_LEN: usize = 128;

/// Bounds for `transport.latency_ms` (SRT latency).
pub const MIN_SRT_LATENCY_MS: u32 = 20;
/// Upper bound for `transport.latency_ms`.
pub const MAX_SRT_LATENCY_MS: u32 = 8000;

/// Bounds for `transport.connect_timeout_ms`.
pub const MIN_CONNECT_TIMEOUT_MS: u32 = 100;
/// Upper bound for `transport.connect_timeout_ms`.
pub const MAX_CONNECT_TIMEOUT_MS: u32 = 60_000;

/// Bounds for `transport.peer_idle_timeout_ms`.
pub const MIN_PEER_IDLE_TIMEOUT_MS: u32 = 1000;
/// Upper bound for `transport.peer_idle_timeout_ms`.
pub const MAX_PEER_IDLE_TIMEOUT_MS: u32 = 60_000;

/// Bounds for `transport.reconnect_initial_ms` and `transport.reconnect_max_ms`.
pub const MIN_RECONNECT_BACKOFF_MS: u32 = 50;
/// Upper bound for `transport.reconnect_initial_ms` and `transport.reconnect_max_ms`.
pub const MAX_RECONNECT_BACKOFF_MS: u32 = 60_000;
/// Maximum accepted `transport.reconnect_max_attempts`. Zero means unlimited.
pub const MAX_RECONNECT_ATTEMPTS: u32 = 1000;

/// Minimum width and height accepted for video.
pub const MIN_VIDEO_DIMENSION: u32 = 16;
/// Maximum accepted video width.
pub const MAX_VIDEO_WIDTH: u32 = 7680;
/// Maximum accepted video height.
pub const MAX_VIDEO_HEIGHT: u32 = 4320;

/// Bounds for `video.fps`.
pub const MIN_FPS: u32 = 1;
/// Upper bound for `video.fps`.
pub const MAX_FPS: u32 = 240;

/// Bounds for `video.encoder.bitrate_kbps`.
pub const MIN_BITRATE_KBPS: u32 = 100;
/// Upper bound for `video.encoder.bitrate_kbps`.
pub const MAX_BITRATE_KBPS: u32 = 100_000;

/// Top-level FRAME configuration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub struct FrameConfig {
    /// `[application]` settings.
    pub application: ApplicationConfig,
    /// `[runtime]` settings.
    pub runtime: RuntimeConfig,
    /// `[transport]` settings.
    pub transport: TransportConfig,
    /// `[video]` settings.
    pub video: VideoConfig,
    /// `[audio]` settings.
    pub audio: AudioConfig,
    /// `[recording]` settings.
    pub recording: RecordingConfig,
}

/// `[application]` settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ApplicationConfig {
    /// Application name shown in logs and status output.
    pub name: String,
    /// Maximum log level written to stderr.
    pub log_level: LogLevel,
}

impl Default for ApplicationConfig {
    fn default() -> Self {
        Self {
            name: DEFAULT_APPLICATION_NAME.to_owned(),
            log_level: LogLevel::Info,
        }
    }
}

/// `[runtime]` settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct RuntimeConfig {
    /// Configured application mode.
    pub mode: ApplicationMode,
    /// Run without the desktop interface.
    pub headless: bool,
}

impl Default for RuntimeConfig {
    fn default() -> Self {
        Self {
            mode: ApplicationMode::Receiver,
            headless: false,
        }
    }
}

impl RuntimeConfig {
    /// Whether the runtime runs without the desktop interface.
    ///
    /// `headless = true` or `mode = "headless"` both select a headless runtime.
    #[must_use]
    pub const fn is_headless(&self) -> bool {
        self.headless || matches!(self.mode, ApplicationMode::Headless)
    }

    /// The mode the runtime actually runs in.
    #[must_use]
    pub const fn effective_mode(&self) -> ApplicationMode {
        if self.is_headless() {
            ApplicationMode::Headless
        } else {
            self.mode
        }
    }
}

/// Network transport protocol. SRT is the only protocol in the initial MVP.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum TransportProtocol {
    /// Secure Reliable Transport.
    #[default]
    Srt,
}

/// Whether FRAME initiates or accepts the transport connection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum TransportRole {
    /// Wait for a sender to connect.
    #[default]
    Listener,
    /// Connect to a listener.
    Caller,
}

/// `[transport]` settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct TransportConfig {
    /// Transport protocol.
    pub protocol: TransportProtocol,
    /// Connection role.
    pub role: TransportRole,
    /// Local bind address or remote destination address.
    pub address: IpAddr,
    /// Local bind port or remote destination port.
    pub port: u16,
    /// SRT latency in milliseconds.
    pub latency_ms: u32,
    /// Caller handshake timeout per connection attempt, in milliseconds.
    pub connect_timeout_ms: u32,
    /// Close the connection after this long without any packet from the peer.
    pub peer_idle_timeout_ms: u32,
    /// Delay before the first reconnect retry and the base of the exponential
    /// backoff, in milliseconds.
    pub reconnect_initial_ms: u32,
    /// Maximum reconnect delay between attempts, in milliseconds.
    pub reconnect_max_ms: u32,
    /// Total connection attempts, including the first. `0` means unlimited.
    pub reconnect_max_attempts: u32,
}

impl Default for TransportConfig {
    fn default() -> Self {
        Self {
            protocol: TransportProtocol::Srt,
            role: TransportRole::Listener,
            address: IpAddr::V4(Ipv4Addr::UNSPECIFIED),
            port: 9000,
            latency_ms: 120,
            connect_timeout_ms: 3000,
            peer_idle_timeout_ms: 5000,
            reconnect_initial_ms: 500,
            reconnect_max_ms: 8000,
            reconnect_max_attempts: 5,
        }
    }
}

/// Video codec. H.264 is the only codec in the initial MVP.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum VideoCodec {
    /// H.264 / AVC.
    #[default]
    H264,
}

/// Encoder selection preference.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum EncoderPreference {
    /// Use the best encoder the runtime can verify.
    #[default]
    Auto,
    /// Prefer a hardware encoder. Software is used only when
    /// `allow_software_fallback` is true and the fallback is reported.
    Hardware,
    /// Force software encoding.
    Software,
}

/// `[video.encoder]` settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct EncoderConfig {
    /// Encoder selection preference.
    pub preference: EncoderPreference,
    /// Target video bitrate in kilobits per second.
    pub bitrate_kbps: u32,
    /// Allow explicit fallback to software when hardware encoding fails.
    pub allow_software_fallback: bool,
}

impl Default for EncoderConfig {
    fn default() -> Self {
        Self {
            preference: EncoderPreference::Auto,
            bitrate_kbps: 2500,
            allow_software_fallback: true,
        }
    }
}

/// `[video]` settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct VideoConfig {
    /// Frame width in pixels.
    pub width: u32,
    /// Frame height in pixels.
    pub height: u32,
    /// Target frames per second.
    pub fps: u32,
    /// Video codec.
    pub codec: VideoCodec,
    /// Encoder settings.
    pub encoder: EncoderConfig,
}

impl Default for VideoConfig {
    fn default() -> Self {
        Self {
            width: 1280,
            height: 720,
            fps: 30,
            codec: VideoCodec::H264,
            encoder: EncoderConfig::default(),
        }
    }
}

/// Audio codec. AAC is the only codec in the initial MVP.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum AudioCodec {
    /// AAC-LC.
    #[default]
    Aac,
}

/// `[audio]` settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct AudioConfig {
    /// Send or receive audio.
    pub enabled: bool,
    /// Audio codec.
    pub codec: AudioCodec,
}

impl Default for AudioConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            codec: AudioCodec::Aac,
        }
    }
}

/// `[recording]` settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub struct RecordingConfig {
    /// Record received or sent media.
    pub enabled: bool,
}

/// Configuration loading or validation error.
#[derive(Debug, Error)]
pub enum ConfigError {
    /// The configuration file could not be read.
    #[error("failed to read configuration file '{path}': {source}")]
    Read {
        /// File that could not be read.
        path: PathBuf,
        /// Underlying I/O error.
        #[source]
        source: std::io::Error,
    },
    /// The TOML text is malformed or does not match the schema.
    #[error("failed to parse TOML configuration: {0}")]
    Parse(#[from] toml::de::Error),
    /// A setting is syntactically valid but outside the accepted bounds.
    #[error("invalid setting '{field}': {message}")]
    Validation {
        /// Dotted setting name, for example `transport.port`.
        field: &'static str,
        /// Why the value is rejected.
        message: String,
    },
}

impl FrameConfig {
    /// Parse and validate TOML configuration text.
    ///
    /// Missing sections and keys use documented defaults. Unknown keys are
    /// rejected.
    pub fn from_toml_str(text: &str) -> Result<Self, ConfigError> {
        let config: Self = toml::from_str(text)?;
        config.validate()?;
        Ok(config)
    }

    /// Read, parse, and validate a TOML configuration file.
    pub fn load(path: impl AsRef<Path>) -> Result<Self, ConfigError> {
        let path = path.as_ref();
        let text = fs::read_to_string(path).map_err(|source| ConfigError::Read {
            path: path.to_path_buf(),
            source,
        })?;
        Self::from_toml_str(&text)
    }

    /// Validate every setting in this configuration.
    ///
    /// Returns the first invalid setting with its dotted field name.
    pub fn validate(&self) -> Result<(), ConfigError> {
        self.validate_application()?;
        self.validate_transport()?;
        self.validate_video()?;
        Ok(())
    }

    fn validate_application(&self) -> Result<(), ConfigError> {
        let name = &self.application.name;
        if name.trim().is_empty() {
            return Err(ConfigError::Validation {
                field: "application.name",
                message: "must not be empty".to_owned(),
            });
        }
        if name.chars().count() > MAX_APPLICATION_NAME_LEN {
            return Err(ConfigError::Validation {
                field: "application.name",
                message: format!("must be at most {MAX_APPLICATION_NAME_LEN} characters"),
            });
        }
        if name.chars().any(char::is_control) {
            return Err(ConfigError::Validation {
                field: "application.name",
                message: "must not contain control characters".to_owned(),
            });
        }
        Ok(())
    }

    fn validate_transport(&self) -> Result<(), ConfigError> {
        let transport = &self.transport;
        if transport.port == 0 {
            return Err(ConfigError::Validation {
                field: "transport.port",
                message: "must be between 1 and 65535".to_owned(),
            });
        }
        if !(MIN_SRT_LATENCY_MS..=MAX_SRT_LATENCY_MS).contains(&transport.latency_ms) {
            return Err(ConfigError::Validation {
                field: "transport.latency_ms",
                message: format!("must be between {MIN_SRT_LATENCY_MS} and {MAX_SRT_LATENCY_MS}"),
            });
        }
        validate_u32_range(
            "transport.connect_timeout_ms",
            transport.connect_timeout_ms,
            MIN_CONNECT_TIMEOUT_MS,
            MAX_CONNECT_TIMEOUT_MS,
        )?;
        validate_u32_range(
            "transport.peer_idle_timeout_ms",
            transport.peer_idle_timeout_ms,
            MIN_PEER_IDLE_TIMEOUT_MS,
            MAX_PEER_IDLE_TIMEOUT_MS,
        )?;
        validate_u32_range(
            "transport.reconnect_initial_ms",
            transport.reconnect_initial_ms,
            MIN_RECONNECT_BACKOFF_MS,
            MAX_RECONNECT_BACKOFF_MS,
        )?;
        validate_u32_range(
            "transport.reconnect_max_ms",
            transport.reconnect_max_ms,
            MIN_RECONNECT_BACKOFF_MS,
            MAX_RECONNECT_BACKOFF_MS,
        )?;
        if transport.reconnect_max_ms < transport.reconnect_initial_ms {
            return Err(ConfigError::Validation {
                field: "transport.reconnect_max_ms",
                message: "must be greater than or equal to transport.reconnect_initial_ms"
                    .to_owned(),
            });
        }
        if transport.reconnect_max_attempts > MAX_RECONNECT_ATTEMPTS {
            return Err(ConfigError::Validation {
                field: "transport.reconnect_max_attempts",
                message: format!("must be between 0 and {MAX_RECONNECT_ATTEMPTS}"),
            });
        }
        if transport.role == TransportRole::Caller && transport.address.is_unspecified() {
            return Err(ConfigError::Validation {
                field: "transport.address",
                message: "caller destination must not be an unspecified address".to_owned(),
            });
        }
        Ok(())
    }

    fn validate_video(&self) -> Result<(), ConfigError> {
        let video = &self.video;
        validate_dimension("video.width", video.width, MAX_VIDEO_WIDTH)?;
        validate_dimension("video.height", video.height, MAX_VIDEO_HEIGHT)?;
        if !(MIN_FPS..=MAX_FPS).contains(&video.fps) {
            return Err(ConfigError::Validation {
                field: "video.fps",
                message: format!("must be between {MIN_FPS} and {MAX_FPS}"),
            });
        }
        if !(MIN_BITRATE_KBPS..=MAX_BITRATE_KBPS).contains(&video.encoder.bitrate_kbps) {
            return Err(ConfigError::Validation {
                field: "video.encoder.bitrate_kbps",
                message: format!("must be between {MIN_BITRATE_KBPS} and {MAX_BITRATE_KBPS}"),
            });
        }
        Ok(())
    }
}

fn validate_u32_range(
    field: &'static str,
    value: u32,
    min: u32,
    max: u32,
) -> Result<(), ConfigError> {
    if !(min..=max).contains(&value) {
        return Err(ConfigError::Validation {
            field,
            message: format!("must be between {min} and {max}"),
        });
    }
    Ok(())
}

fn validate_dimension(field: &'static str, value: u32, max: u32) -> Result<(), ConfigError> {
    if !(MIN_VIDEO_DIMENSION..=max).contains(&value) {
        return Err(ConfigError::Validation {
            field,
            message: format!("must be between {MIN_VIDEO_DIMENSION} and {max}"),
        });
    }
    if !value.is_multiple_of(2) {
        return Err(ConfigError::Validation {
            field,
            message: "must be an even number of pixels".to_owned(),
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const EXAMPLE_CONFIG: &str = r#"
[application]
name = "FRAME"
log_level = "info"

[runtime]
mode = "receiver"
headless = false

[transport]
protocol = "srt"
role = "listener"
address = "0.0.0.0"
port = 9000
latency_ms = 120

[video]
width = 1280
height = 720
fps = 30
codec = "h264"

[video.encoder]
preference = "auto"
bitrate_kbps = 2500
allow_software_fallback = true

[audio]
enabled = true
codec = "aac"

[recording]
enabled = false
"#;

    fn parse(text: &str) -> Result<FrameConfig, ConfigError> {
        FrameConfig::from_toml_str(text)
    }

    fn validation_field(error: ConfigError) -> &'static str {
        match error {
            ConfigError::Validation { field, .. } => field,
            other => panic!("expected validation error, got: {other}"),
        }
    }

    #[test]
    fn default_config_is_valid() {
        let config = FrameConfig::default();
        assert!(config.validate().is_ok());
        assert_eq!(config.application.name, "FRAME");
        assert_eq!(config.application.log_level, LogLevel::Info);
        assert_eq!(config.runtime.mode, ApplicationMode::Receiver);
        assert!(!config.runtime.headless);
        assert_eq!(config.transport.protocol, TransportProtocol::Srt);
        assert_eq!(config.transport.role, TransportRole::Listener);
        assert_eq!(config.transport.address, IpAddr::V4(Ipv4Addr::UNSPECIFIED));
        assert_eq!(config.transport.port, 9000);
        assert_eq!(config.transport.latency_ms, 120);
        assert_eq!(config.transport.connect_timeout_ms, 3000);
        assert_eq!(config.transport.peer_idle_timeout_ms, 5000);
        assert_eq!(config.transport.reconnect_initial_ms, 500);
        assert_eq!(config.transport.reconnect_max_ms, 8000);
        assert_eq!(config.transport.reconnect_max_attempts, 5);
        assert_eq!(config.video.width, 1280);
        assert_eq!(config.video.height, 720);
        assert_eq!(config.video.fps, 30);
        assert_eq!(config.video.codec, VideoCodec::H264);
        assert_eq!(config.video.encoder.preference, EncoderPreference::Auto);
        assert_eq!(config.video.encoder.bitrate_kbps, 2500);
        assert!(config.video.encoder.allow_software_fallback);
        assert!(config.audio.enabled);
        assert_eq!(config.audio.codec, AudioCodec::Aac);
        assert!(!config.recording.enabled);
    }

    #[test]
    fn example_toml_loads_and_validates() {
        let config = parse(EXAMPLE_CONFIG).expect("the specification example must load");
        assert_eq!(config, FrameConfig::default());
    }

    #[test]
    fn partial_toml_uses_defaults() {
        let config = parse("[video]\nfps = 60\n").expect("partial config must load");
        assert_eq!(config.video.fps, 60);
        assert_eq!(config.video.width, 1280);
        assert_eq!(config.video.height, 720);
        assert_eq!(config.transport.port, 9000);
        assert_eq!(config.runtime.mode, ApplicationMode::Receiver);
    }

    #[test]
    fn empty_toml_uses_defaults() {
        let config = parse("").expect("empty config must load with defaults");
        assert_eq!(config, FrameConfig::default());
    }

    #[test]
    fn caller_with_loopback_address_is_valid() {
        let config = parse("[transport]\nrole = \"caller\"\naddress = \"127.0.0.1\"\n")
            .expect("loopback caller config must load");
        assert_eq!(config.transport.role, TransportRole::Caller);
    }

    #[test]
    fn caller_cannot_use_unspecified_address() {
        let error =
            parse("[transport]\nrole = \"caller\"\n").expect_err("caller with 0.0.0.0 must fail");
        assert_eq!(validation_field(error), "transport.address");
    }

    #[test]
    fn rejects_unknown_keys() {
        let error = parse("[video]\nwidht = 100\n").expect_err("unknown key must fail");
        assert!(matches!(error, ConfigError::Parse(_)), "got: {error}");
    }

    #[test]
    fn rejects_invalid_address() {
        let error = parse("[transport]\naddress = \"not an address\"\n")
            .expect_err("bad address must fail");
        assert!(matches!(error, ConfigError::Parse(_)), "got: {error}");
    }

    #[test]
    fn rejects_invalid_port() {
        let zero_port = parse("[transport]\nport = 0\n").expect_err("port 0 must fail");
        assert_eq!(validation_field(zero_port), "transport.port");

        let too_large = parse("[transport]\nport = 70000\n").expect_err("port 70000 must fail");
        assert!(
            matches!(too_large, ConfigError::Parse(_)),
            "got: {too_large}"
        );
    }

    #[test]
    fn rejects_latency_outside_bounds() {
        for latency in [MIN_SRT_LATENCY_MS - 1, MAX_SRT_LATENCY_MS + 1] {
            let text = format!("[transport]\nlatency_ms = {latency}\n");
            let error = parse(&text).expect_err("latency out of bounds must fail");
            assert_eq!(validation_field(error), "transport.latency_ms");
        }
    }

    #[test]
    fn accepts_latency_bounds() {
        for latency in [MIN_SRT_LATENCY_MS, MAX_SRT_LATENCY_MS] {
            let text = format!("[transport]\nlatency_ms = {latency}\n");
            assert!(parse(&text).is_ok(), "latency {latency} must be accepted");
        }
    }

    #[test]
    fn rejects_invalid_transport_timeouts_and_backoff() {
        let cases = [
            (
                "connect_timeout_ms",
                MIN_CONNECT_TIMEOUT_MS - 1,
                "transport.connect_timeout_ms",
            ),
            (
                "connect_timeout_ms",
                MAX_CONNECT_TIMEOUT_MS + 1,
                "transport.connect_timeout_ms",
            ),
            (
                "peer_idle_timeout_ms",
                MIN_PEER_IDLE_TIMEOUT_MS - 1,
                "transport.peer_idle_timeout_ms",
            ),
            (
                "peer_idle_timeout_ms",
                MAX_PEER_IDLE_TIMEOUT_MS + 1,
                "transport.peer_idle_timeout_ms",
            ),
            (
                "reconnect_initial_ms",
                MIN_RECONNECT_BACKOFF_MS - 1,
                "transport.reconnect_initial_ms",
            ),
            (
                "reconnect_initial_ms",
                MAX_RECONNECT_BACKOFF_MS + 1,
                "transport.reconnect_initial_ms",
            ),
            (
                "reconnect_max_ms",
                MIN_RECONNECT_BACKOFF_MS - 1,
                "transport.reconnect_max_ms",
            ),
            (
                "reconnect_max_ms",
                MAX_RECONNECT_BACKOFF_MS + 1,
                "transport.reconnect_max_ms",
            ),
        ];
        for (key, value, field) in cases {
            let text = format!("[transport]\n{key} = {value}\n");
            let error = parse(&text).expect_err("out-of-bounds value must fail");
            assert_eq!(validation_field(error), field);
        }
    }

    #[test]
    fn rejects_reconnect_max_below_initial() {
        let text = "[transport]\nreconnect_initial_ms = 8000\nreconnect_max_ms = 500\n";
        let error = parse(text).expect_err("max below initial must fail");
        assert_eq!(validation_field(error), "transport.reconnect_max_ms");
    }

    #[test]
    fn accepts_reconnect_boundaries_and_unlimited_attempts() {
        let text = "[transport]\nreconnect_initial_ms = 50\nreconnect_max_ms = 50\nreconnect_max_attempts = 0\n";
        let config = parse(text).expect("boundary values must be accepted");
        assert_eq!(config.transport.reconnect_initial_ms, 50);
        assert_eq!(config.transport.reconnect_max_ms, 50);
        assert_eq!(config.transport.reconnect_max_attempts, 0);

        let max = MAX_RECONNECT_BACKOFF_MS;
        let text = format!(
            "[transport]\nreconnect_initial_ms = {max}\nreconnect_max_ms = {max}\nreconnect_max_attempts = {MAX_RECONNECT_ATTEMPTS}\n"
        );
        assert!(parse(&text).is_ok());
    }

    #[test]
    fn rejects_too_many_reconnect_attempts() {
        let text = format!(
            "[transport]\nreconnect_max_attempts = {}\n",
            MAX_RECONNECT_ATTEMPTS + 1
        );
        let error = parse(&text).expect_err("too many attempts must fail");
        assert_eq!(validation_field(error), "transport.reconnect_max_attempts");
    }

    #[test]
    fn rejects_invalid_video_width() {
        for width in [0, MIN_VIDEO_DIMENSION - 1, 17, MAX_VIDEO_WIDTH + 1] {
            let text = format!("[video]\nwidth = {width}\n");
            let error = parse(&text).expect_err("bad width must fail");
            assert_eq!(validation_field(error), "video.width");
        }
    }

    #[test]
    fn rejects_invalid_video_height() {
        for height in [0, MIN_VIDEO_DIMENSION - 1, 721, MAX_VIDEO_HEIGHT + 1] {
            let text = format!("[video]\nheight = {height}\n");
            let error = parse(&text).expect_err("bad height must fail");
            assert_eq!(validation_field(error), "video.height");
        }
    }

    #[test]
    fn rejects_invalid_fps() {
        for fps in [0, MAX_FPS + 1] {
            let text = format!("[video]\nfps = {fps}\n");
            let error = parse(&text).expect_err("bad fps must fail");
            assert_eq!(validation_field(error), "video.fps");
        }
    }

    #[test]
    fn rejects_invalid_bitrate() {
        for bitrate in [MIN_BITRATE_KBPS - 1, MAX_BITRATE_KBPS + 1] {
            let text = format!("[video.encoder]\nbitrate_kbps = {bitrate}\n");
            let error = parse(&text).expect_err("bad bitrate must fail");
            assert_eq!(validation_field(error), "video.encoder.bitrate_kbps");
        }
    }

    #[test]
    fn rejects_bad_application_name() {
        for name in ["", "   ", "FRAME\nINJECT"] {
            let text = format!("[application]\nname = {name:?}\n");
            let error = parse(&text).expect_err("bad name must fail");
            assert_eq!(validation_field(error), "application.name");
        }

        let long_name = "A".repeat(MAX_APPLICATION_NAME_LEN + 1);
        let text = format!("[application]\nname = \"{long_name}\"\n");
        let error = parse(&text).expect_err("too long name must fail");
        assert_eq!(validation_field(error), "application.name");
    }

    #[test]
    fn rejects_invalid_enum_values() {
        let cases = [
            ("[runtime]\nmode = \"streamer\"\n", "mode"),
            ("[application]\nlog_level = \"loud\"\n", "log_level"),
            ("[transport]\nprotocol = \"rtmp\"\n", "protocol"),
            ("[transport]\nrole = \"server\"\n", "role"),
            ("[video]\ncodec = \"vp9\"\n", "codec"),
            ("[video.encoder]\npreference = \"magic\"\n", "preference"),
            ("[audio]\ncodec = \"mp3\"\n", "codec"),
        ];

        for (text, setting) in cases {
            let error = parse(text).expect_err("invalid enum value must fail");
            assert!(
                matches!(error, ConfigError::Parse(_)),
                "setting {setting}: {error}"
            );
        }
    }

    #[test]
    fn load_reports_missing_file() {
        let missing = std::env::temp_dir().join("frame-config-that-does-not-exist.toml");
        let error = FrameConfig::load(&missing).expect_err("missing file must fail");
        assert!(matches!(error, ConfigError::Read { .. }), "got: {error}");
    }

    #[test]
    fn load_reads_valid_file() {
        let path =
            std::env::temp_dir().join(format!("frame-config-test-{}.toml", std::process::id()));
        fs::write(&path, EXAMPLE_CONFIG).expect("write temporary config");
        let loaded = FrameConfig::load(&path);
        let _ = fs::remove_file(&path);
        assert_eq!(
            loaded.expect("temporary config must load"),
            FrameConfig::default()
        );
    }

    #[test]
    fn runtime_config_resolves_headless_mode() {
        let mut runtime = RuntimeConfig::default();
        assert!(!runtime.is_headless());
        assert_eq!(runtime.effective_mode(), ApplicationMode::Receiver);

        runtime.mode = ApplicationMode::Sender;
        assert_eq!(runtime.effective_mode(), ApplicationMode::Sender);

        runtime.headless = true;
        assert!(runtime.is_headless());
        assert_eq!(runtime.effective_mode(), ApplicationMode::Headless);

        let explicit = RuntimeConfig {
            mode: ApplicationMode::Headless,
            headless: false,
        };
        assert!(explicit.is_headless());
        assert_eq!(explicit.effective_mode(), ApplicationMode::Headless);
    }

    #[test]
    fn serializes_and_deserializes_round_trip() {
        let toml_text = toml::to_string(&FrameConfig::default()).expect("serialize default config");
        let parsed: FrameConfig = toml::from_str(&toml_text).expect("deserialize default config");
        assert_eq!(parsed, FrameConfig::default());
    }
}
