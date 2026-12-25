//! Client and process supervision for the optional `frame-netprobe` Go helper.

use std::ffi::OsStr;
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use serde::de::DeserializeOwned;
use serde::Serialize;
use thiserror::Error;

use crate::protocol::{
    CommandEnvelope, PingParams, PingResult, ResponseEnvelope, TcpCheckParams, TcpCheckResult,
    IPC_PROTOCOL_VERSION,
};

/// Error returned by the IPC client.
#[derive(Debug, Error)]
pub enum IpcError {
    /// The helper process could not be started.
    #[error("failed to start helper '{program}': {source}")]
    Spawn {
        /// Program name passed to [`GoNetprobe::spawn`].
        program: String,
        /// Underlying process spawn error.
        #[source]
        source: std::io::Error,
    },
    /// Reading or writing the helper pipes failed.
    #[error("failed to {action}: {source}")]
    Io {
        /// Operation that failed.
        action: &'static str,
        /// Underlying I/O error.
        #[source]
        source: std::io::Error,
    },
    /// The helper closed its output before sending a response.
    #[error("helper closed its output before sending a response")]
    Closed,
    /// A message could not be parsed or encoded as JSON.
    #[error("invalid JSON from helper: {0}")]
    Json(#[from] serde_json::Error),
    /// The helper broke the wire contract.
    #[error("protocol error: {0}")]
    Protocol(String),
    /// The helper returned a structured error response.
    #[error("helper rejected request ({code}): {message}")]
    Remote {
        /// Stable error code from the helper.
        code: String,
        /// Human-readable message from the helper.
        message: String,
    },
    /// The helper exited with a non-zero status.
    #[error("helper exited with status {0:?}")]
    HelperExited(Option<i32>),
}

/// A supervised `frame-netprobe` helper process.
///
/// The helper is optional. FRAME's runtime does not create or require this
/// process; callers opt in and own the supervision through this type. Dropping
/// the client closes the helper's input and stops a still-running child.
pub struct GoNetprobe {
    child: Child,
    stdin: Option<ChildStdin>,
    stdout: BufReader<ChildStdout>,
    next_id: u32,
}

impl GoNetprobe {
    /// Start the helper process with piped standard input and output.
    pub fn spawn(program: impl AsRef<OsStr>) -> Result<Self, IpcError> {
        let program = program.as_ref();
        let mut child = Command::new(program)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .map_err(|source| IpcError::Spawn {
                program: program.to_string_lossy().into_owned(),
                source,
            })?;

        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| IpcError::Protocol("helper stdin was not piped".to_owned()))?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| IpcError::Protocol("helper stdout was not piped".to_owned()))?;

        Ok(Self {
            child,
            stdin: Some(stdin),
            stdout: BufReader::new(stdout),
            next_id: 1,
        })
    }

    /// Send `netprobe.ping` and return the reply.
    pub fn ping(&mut self, nonce: &str) -> Result<PingResult, IpcError> {
        let params = PingParams {
            nonce: nonce.to_owned(),
        };
        self.request("netprobe.ping", &params)
    }

    /// Send `netprobe.tcp_check` and return the reply.
    pub fn tcp_check(&mut self, params: &TcpCheckParams) -> Result<TcpCheckResult, IpcError> {
        self.request("netprobe.tcp_check", params)
    }

    /// Send a command and decode its typed result.
    pub fn request<P: Serialize, R: DeserializeOwned>(
        &mut self,
        method: &str,
        params: &P,
    ) -> Result<R, IpcError> {
        let id = self.next_id;
        self.next_id = self.next_id.checked_add(1).unwrap_or(1);
        let params = serde_json::to_value(params)?;
        let command = CommandEnvelope::new(id, method, params);
        let response = self.exchange(&command)?;

        if response.ok {
            let result = response.result.ok_or_else(|| {
                IpcError::Protocol(format!("response {id} has ok=true but no result"))
            })?;
            Ok(serde_json::from_value(result)?)
        } else {
            let error = response.error.ok_or_else(|| {
                IpcError::Protocol(format!("response {id} has ok=false but no error"))
            })?;
            Err(IpcError::Remote {
                code: error.code,
                message: error.message,
            })
        }
    }

    fn exchange(&mut self, command: &CommandEnvelope) -> Result<ResponseEnvelope, IpcError> {
        let stdin = self
            .stdin
            .as_mut()
            .ok_or_else(|| IpcError::Protocol("helper stdin is closed".to_owned()))?;

        let mut line = serde_json::to_string(command)?;
        line.push('\n');
        stdin
            .write_all(line.as_bytes())
            .map_err(|source| IpcError::Io {
                action: "write request",
                source,
            })?;
        stdin.flush().map_err(|source| IpcError::Io {
            action: "flush request",
            source,
        })?;

        let mut response_line = String::new();
        let bytes = self
            .stdout
            .read_line(&mut response_line)
            .map_err(|source| IpcError::Io {
                action: "read response",
                source,
            })?;
        if bytes == 0 {
            return Err(IpcError::Closed);
        }

        let response: ResponseEnvelope = serde_json::from_str(&response_line)?;
        if response.protocol_version != IPC_PROTOCOL_VERSION {
            return Err(IpcError::Protocol(format!(
                "helper replied with protocol version {}; expected {IPC_PROTOCOL_VERSION}",
                response.protocol_version
            )));
        }
        if response.id != command.id {
            return Err(IpcError::Protocol(format!(
                "response id {} does not match request id {}",
                response.id, command.id
            )));
        }
        Ok(response)
    }

    /// Close the helper's input and wait for a clean exit.
    pub fn shutdown(mut self) -> Result<(), IpcError> {
        self.stdin.take();
        let status = self.child.wait().map_err(|source| IpcError::Io {
            action: "wait for helper exit",
            source,
        })?;
        if status.success() {
            Ok(())
        } else {
            Err(IpcError::HelperExited(status.code()))
        }
    }
}

impl Drop for GoNetprobe {
    fn drop(&mut self) {
        self.stdin.take();
        match self.child.try_wait() {
            Ok(Some(_)) => {}
            _ => {
                let _ = self.child.kill();
                let _ = self.child.wait();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spawning_missing_helper_returns_spawn_error() {
        let result = GoNetprobe::spawn("frame-netprobe-definitely-missing");
        assert!(matches!(result, Err(IpcError::Spawn { .. })));
    }
}
