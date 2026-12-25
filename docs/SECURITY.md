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

## Current status (M3)

- SRT transport now opens UDP sockets through `frame-transport`: a listener
  binds the configured address/port (or an ephemeral port in library tests),
  and a caller connects only to the configured remote IPv4 address/port. No
  media parsing, recording, runtime IPC transport, or credential storage
  exists yet, and the transport is not wired into `frame-runtime`.
- **SRT traffic is currently unencrypted.** No passphrase, key management,
  stream ID, or listener access control exists. Any peer that can reach the
  listener port can complete the SRT handshake. Do not send sensitive media
  over untrusted networks until encryption and authentication are added.
- Transport input validation: `frame-core` bounds latency, port, connect
  timeout, peer idle timeout, reconnect backoff, and reconnect attempts.
  `frame-transport` validates settings again, rejects a caller port of 0 and
  IPv6 with typed errors, and rejects payloads larger than the maximum SRT
  payload (1456 bytes with the default MSS of 1500) before sending.
- Bounded failure handling: connect attempts have a handshake timeout, idle
  connections close after the peer idle timeout, reconnect delays are capped,
  and reconnect attempts are bounded unless explicitly configured unlimited
  (`0`). Connection logs include addresses, states, counts, and errors; they
  never include payload content.
- Pure-Rust crates forbid `unsafe` (`#![forbid(unsafe_code)]` in `frame-core`,
  `frame-ipc`, `frame-transport`, and `frame-runtime`). The only unsafe code is
  the minimal FFI boundary in `crates/frame-native`: extern declarations,
  pointer checks, and handle destruction. Every unsafe block has a `// SAFETY:`
  comment, enforced by `clippy::undocumented_unsafe_blocks = "deny"` and
  `unsafe_op_in_unsafe_fn = "deny".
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

SRT is IPv4-only and unencrypted, with no passphrase or access control yet;
loopback tests cover functional behavior, not hostile-network hardening. Media
parsing, runtime IPC transport and permissions, recording paths, and credential
handling will add their own tests and threat notes in their milestones.
`frame-netprobe` performs outbound TCP checks by design; it must stay a local,
optional diagnostic helper and must never be exposed as a network service
without authentication and rate limits.
