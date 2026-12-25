//! Structured logging setup.

use std::fmt;
use std::io::IsTerminal;
use std::str::FromStr;

use serde::{Deserialize, Serialize};
use thiserror::Error;
use tracing::level_filters::LevelFilter;

/// Log level accepted in configuration.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum LogLevel {
    /// Most verbose level, for development.
    Trace,
    /// Diagnostic level.
    Debug,
    /// Normal operational level.
    #[default]
    Info,
    /// Warnings and errors only.
    Warn,
    /// Errors only.
    Error,
}

impl LogLevel {
    /// Lowercase name used in configuration files.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Trace => "trace",
            Self::Debug => "debug",
            Self::Info => "info",
            Self::Warn => "warn",
            Self::Error => "error",
        }
    }

    /// Convert to a tracing level filter.
    #[must_use]
    pub const fn to_level_filter(self) -> LevelFilter {
        match self {
            Self::Trace => LevelFilter::TRACE,
            Self::Debug => LevelFilter::DEBUG,
            Self::Info => LevelFilter::INFO,
            Self::Warn => LevelFilter::WARN,
            Self::Error => LevelFilter::ERROR,
        }
    }
}

impl fmt::Display for LogLevel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for LogLevel {
    type Err = ParseLogLevelError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value.trim().to_ascii_lowercase().as_str() {
            "trace" => Ok(Self::Trace),
            "debug" => Ok(Self::Debug),
            "info" => Ok(Self::Info),
            "warn" => Ok(Self::Warn),
            "error" => Ok(Self::Error),
            _ => Err(ParseLogLevelError {
                value: value.to_owned(),
            }),
        }
    }
}

/// Error returned when a log level name is invalid.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("invalid log level '{value}'; expected trace, debug, info, warn, or error")]
pub struct ParseLogLevelError {
    value: String,
}

/// Error returned when logging cannot be initialized.
#[derive(Debug, Error)]
#[error("failed to initialize logging: {0}")]
pub struct LoggingError(String);

/// Initialize structured logging to stderr at the given level.
///
/// Call this at most once per process. Returns [`LoggingError`] if a global
/// subscriber is already installed.
pub fn init_logging(level: LogLevel) -> Result<(), LoggingError> {
    let ansi = std::io::stderr().is_terminal();
    tracing_subscriber::fmt()
        .with_max_level(level.to_level_filter())
        .with_writer(std::io::stderr)
        .with_ansi(ansi)
        .with_target(true)
        .try_init()
        .map_err(|error| LoggingError(error.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_log_levels_case_insensitively() {
        assert_eq!("trace".parse::<LogLevel>().expect("trace"), LogLevel::Trace);
        assert_eq!(
            " DEBUG ".parse::<LogLevel>().expect("debug"),
            LogLevel::Debug
        );
        assert_eq!("Info".parse::<LogLevel>().expect("info"), LogLevel::Info);
        assert_eq!("warn".parse::<LogLevel>().expect("warn"), LogLevel::Warn);
        assert_eq!("error".parse::<LogLevel>().expect("error"), LogLevel::Error);
    }

    #[test]
    fn rejects_unknown_log_level() {
        let error = "verbose"
            .parse::<LogLevel>()
            .expect_err("unknown level must fail");
        assert_eq!(
            error.to_string(),
            "invalid log level 'verbose'; expected trace, debug, info, warn, or error"
        );
    }

    #[test]
    fn formats_and_maps_log_levels() {
        assert_eq!(LogLevel::Info.to_string(), "info");
        assert_eq!(LogLevel::Trace.to_level_filter(), LevelFilter::TRACE);
        assert_eq!(LogLevel::Error.to_level_filter(), LevelFilter::ERROR);
    }

    #[test]
    fn second_logging_initialization_is_an_error() {
        assert!(init_logging(LogLevel::Info).is_ok());
        assert!(init_logging(LogLevel::Info).is_err());
    }
}
