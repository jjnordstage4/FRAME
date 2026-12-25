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

## Current status (M4)

- The M4 receiver opens SRT sockets through `frame-transport` (listener bind
  or caller connect to the configured IPv4 address/port) and feeds the
  received bytes into GStreamer. `frame-runtime --receive` exposes this path.
  No recording, runtime IPC transport, or credential storage exists yet. The
  runtime capability probe binds an ephemeral listener on `127.0.0.1:0`.
- **Untrusted media parsing is now live.** MPEG-TS demux (`tsdemux`), H.264/AAC
  parsing, and decoding run in GStreamer on network input. FRAME code does not
  hand-parse codecs; it validates required GStreamer elements before use and
  maps missing elements or pipeline/bus errors to typed `MediaError` values or
  `ReceiverStats::error`. A GStreamer codec/plugin vulnerability is in scope,
  so keep GStreamer and its plugins updated and test malformed streams before
  hostile-network use. Malformed-input and fuzz testing are not implemented
  yet (planned for M11).
- **Bounded media buffering:** receiver SRT payloads cross a bounded tokio
  channel (64 payloads) into a live-blocking `appsrc` capped at 2,000,000
  bytes / 2 s; each media branch queue is capped at 64 buffers, 2,000,000
  bytes, and 1 s. Unsupported streams and disabled audio are drained to
  `fakesink`. Backpressure slows the transport; queues do not grow without
  bound.
- **Graceful shutdown:** Ctrl+C or `stop()` signals the transport, drains
  briefly (800 ms), sends EOS (waiting up to 800 ms), sets the pipeline to
  `Null`, and joins worker threads. `frame-runtime --receive` rejects the
  configured sender mode, including when `--headless` is set.
- **SRT traffic is currently unencrypted.** No passphrase, key management,
  stream ID, or listener access control exists. Any peer that can reach the
  listener port can complete the SRT handshake and feed media to the receiver.
  Do not send sensitive media over untrusted networks until encryption and
  authentication are added.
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
  `frame-ipc`, `frame-transport`, `frame-media`, and `frame-runtime`). The only
  unsafe code is the minimal FFI boundary in `crates/frame-native`: extern
  declarations, pointer checks, and handle destruction. Every unsafe block has
  a `// SAFETY:` comment, enforced by `clippy::undocumented_unsafe_blocks =
  "deny"` and `unsafe_op_in_unsafe_fn = "deny". `frame-media` uses the safe
  `gstreamer`/`gstreamer-app` bindings.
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

SRT is IPv4-only and unencrypted, with no passphrase, stream ID, or access
control yet; any peer that completes the handshake can send media to the
receiver. Loopback tests cover functional behavior, not hostile-network
hardening. GStreamer decodes network media with plugins whose security depends
on keeping the GStreamer runtime and plugins updated; malformed-stream, fuzz,
and resource-exhaustion tests are not implemented yet. Runtime IPC transport
and permissions, recording paths, and credential handling will add their own
tests and threat notes in later milestones (M8, M11).
`frame-netprobe` performs outbound TCP checks by design; it must stay a local,
optional diagnostic helper and must never be exposed as a network service
without authentication and rate limits.
