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

## Current status (M2)

- No network listening sockets, media parsing, recording, runtime IPC transport,
  or credential storage exist yet.
- Pure-Rust crates forbid `unsafe` (`#![forbid(unsafe_code)]` in `frame-core`,
  `frame-ipc`, and `frame-runtime`). The only unsafe code is the minimal FFI
  boundary in `crates/frame-native`: extern declarations, pointer checks, and
  handle destruction. Every unsafe block has a `// SAFETY:` comment, enforced by
  `clippy::undocumented_unsafe_blocks = "deny"` and
  `unsafe_op_in_unsafe_fn = "deny"`.
- The C++ component in `native/cpp` exposes C ABI v1 only: opaque handle,
  versioned interface, `NULL`/zero error returns, no exceptions across the
  boundary, and ownership rules documented in `frame_native.h`. The Rust wrapper
  checks the ABI version and destroys the handle exactly once.
- Configuration is parsed into typed values with unknown keys rejected. Invalid
  addresses, ports, dimensions, frame rates, bitrates, and latency values are
  rejected with a field name.
- Logging is configured to stderr. Ordinary configuration has no secret fields;
  do not add stream keys or passwords to it. Future sensitive settings must use
  a separate protected store (for example the OS keychain on macOS) and must be
  redacted from logs, status, and errors.
- `application.name` rejects control characters to avoid log injection through
  configuration.
- IPC v1 validation: `frame-netprobe` caps input lines at 1 MiB, validates
  protocol version, method names, and parameter bounds, and returns structured
  errors without closing the connection. Rust enforces bounded timeouts through
  parameter validation and typed decoding. `netprobe.tcp_check` only dials the
  caller-supplied target with a timeout up to 10 seconds and opens no listener.
  The helper is optional; `frame-runtime` does not depend on it.
- The TypeScript contract in `apps/desktop/src/contract.ts` is type-only code
  with no runtime dependencies and no access to media pipelines.

## Known limitations

There are no media or network-facing security-sensitive features to test yet.
SRT, media parsing, runtime IPC transport and permissions, recording paths, and
credential handling will add their own tests and threat notes in their
milestones. `frame-netprobe` performs outbound TCP checks by design; it must
stay a local, optional diagnostic helper and must never be exposed as a network
service without authentication and rate limits.
