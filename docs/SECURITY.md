# FRAME Security

FRAME processes network input and must treat it as untrusted. Security-sensitive
features need dedicated tests.

## Required properties

- Validate network configuration (addresses, ports, latency, roles).
- Avoid unsafe parsing shortcuts; handle malformed media streams safely.
- Protect stream keys and credentials; do not log secrets or write them into
  ordinary configuration.
- Restrict local IPC permissions; do not expose unauthenticated remote control.
  Remote control needs a separate security design.
- Validate file paths before recording; avoid arbitrary command execution.
- Keep dependencies updated and audit native unsafe code.
- Use secure defaults.

## Current status (M1)

- No network sockets, no media parsing, no recording, no IPC, and no credential
  storage exist yet.
- Rust crates forbid `unsafe` (`#![forbid(unsafe_code)]` and the workspace lint
  `unsafe_code = "forbid"`).
- Configuration is parsed into typed values with unknown keys rejected. Invalid
  addresses, ports, dimensions, frame rates, bitrates, and latency values are
  rejected with a field name.
- Logging is configured to stderr. Ordinary configuration has no secret fields;
  do not add stream keys or passwords to it. Future sensitive settings must use
  a separate protected store (for example the OS keychain on macOS) and must be
  redacted from logs, status, and errors.
- `application.name` rejects control characters to avoid log injection through
  configuration.

## Known limitations

There are no security-sensitive features to test yet. SRT, media parsing, IPC,
recording paths, and credential handling will add their own tests and threat
notes in their milestones.
