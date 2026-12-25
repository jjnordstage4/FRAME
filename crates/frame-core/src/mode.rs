//! Application mode model.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// The operating mode of a FRAME runtime.
///
/// FRAME is one application. Every mode shares the same runtime and media
/// engine; the mode only selects what the runtime composes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ApplicationMode {
    /// Capture and transmit media.
    Sender,
    /// Receive, decode, display, and optionally record or forward media.
    #[default]
    Receiver,
    /// Run sender and receiver pipelines at the same time.
    Combined,
    /// Run the same runtime without the desktop interface.
    Headless,
}

impl ApplicationMode {
    /// Every mode defined by the runtime model, in display order.
    pub const ALL: [Self; 4] = [Self::Sender, Self::Receiver, Self::Combined, Self::Headless];

    /// Lowercase name used in configuration files and IPC messages.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Sender => "sender",
            Self::Receiver => "receiver",
            Self::Combined => "combined",
            Self::Headless => "headless",
        }
    }
}

impl fmt::Display for ApplicationMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for ApplicationMode {
    type Err = ParseApplicationModeError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value.trim().to_ascii_lowercase().as_str() {
            "sender" => Ok(Self::Sender),
            "receiver" => Ok(Self::Receiver),
            "combined" => Ok(Self::Combined),
            "headless" => Ok(Self::Headless),
            _ => Err(ParseApplicationModeError {
                value: value.to_owned(),
            }),
        }
    }
}

/// Error returned when a mode name is not valid.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("invalid application mode '{value}'; expected sender, receiver, combined, or headless")]
pub struct ParseApplicationModeError {
    value: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_modes_have_stable_names() {
        let names: Vec<String> = ApplicationMode::ALL
            .iter()
            .map(|mode| mode.to_string())
            .collect();
        assert_eq!(names, ["sender", "receiver", "combined", "headless"]);
    }

    #[test]
    fn parses_mode_names_case_insensitively() {
        assert_eq!(
            "sender".parse::<ApplicationMode>().expect("sender"),
            ApplicationMode::Sender
        );
        assert_eq!(
            "Receiver".parse::<ApplicationMode>().expect("receiver"),
            ApplicationMode::Receiver
        );
        assert_eq!(
            "COMBINED".parse::<ApplicationMode>().expect("combined"),
            ApplicationMode::Combined
        );
        assert_eq!(
            " headless ".parse::<ApplicationMode>().expect("headless"),
            ApplicationMode::Headless
        );
    }

    #[test]
    fn rejects_unknown_mode() {
        let error = "both"
            .parse::<ApplicationMode>()
            .expect_err("unknown mode must fail");
        assert!(error
            .to_string()
            .contains("invalid application mode 'both'"));
    }
}
