# FRAME Roadmap

Milestones are implemented one at a time. Each milestone must compile, pass
tests, and be documented before the next starts. Completed through M3. M4 has
not started and needs user authorization.

## Status

| Milestone | Title | Status |
| --- | --- | --- |
| M0 | Repository foundation | Done (2026-12-24) |
| M1 | Shared Rust runtime | Foundation done (2026-12-24) |
| M2 | Language integration foundations | Done (2026-12-24) |
| M3 | SRT transport | Done (2026-12-24) |
| M4 | Receiver MVP | Not started |
| M5 | Sender MVP | Not started |
| M6 | Recording and forwarding | Not started |
| M7 | Hardware acceleration | Not started |
| M8 | Headless runtime and IPC | Not started |
| M9 | Unified Tauri interface | Not started |
| M10 | Cross-platform support | Not started |
| M11 | Optimization and release | Not started |

## M0 — Repository foundation (done)

Created: Git repository, Cargo workspace, pinned Rust toolchain, README,
AGENTS.md, architecture, roadmap, language, protocol, performance, and security
documents, ADR 0001, MIT and Apache-2.0 licenses, rustfmt and clippy
configuration, and the CI workflow (format, clippy, build, test on Linux, macOS,
and Windows).

## M1 — Shared Rust runtime (foundation done)

Done in `frame-core` and `frame-runtime`:

- Runtime lifecycle (`created` -> `running` -> `stopped`) with explicit errors.
- Typed configuration loading from TOML, defaults, strict unknown-key
  rejection, and validation of every setting.
- Structured logging via `tracing`.
- Runtime state and status snapshot.
- Application modes: sender, receiver, combined, headless.
- Capability-report skeleton (media, SRT, hardware acceleration reported as
  `not_implemented`).
- Error handling with typed errors and unit tests.
- Runtime works without Tauri, Go, or C++ at this stage.

## M2 — Language integration foundations (done)

- **Rust/C++:** `native/cpp` provides a minimal C ABI v1 (version, backend name,
  opaque context handle) with ownership rules in `frame_native.h`.
  `frame-native` compiles it with C++17 via the `cc` build crate, checks the ABI
  version, wraps the handle in safe Rust, and tests native calls, including the
  invalid-ABI path. `frame-runtime` probes the native component at startup.
  Build requirements are documented in `docs/LANGUAGES.md` and `README.md`.
- **Rust/Go:** `frame-ipc` defines protocol v1 envelopes, error codes, and
  typed payloads (JSON Lines, UTF-8, snake_case). `services/go/netprobe` builds
  the optional `frame-netprobe` helper with `netprobe.ping` and
  `netprobe.tcp_check` using only the Go standard library. A Rust integration
  test starts the helper, checks a ping round trip and a loopback TCP check, and
  verifies clean shutdown. The Rust runtime does not depend on Go; the test
  skips when Go is absent.
- **Rust/TypeScript:** `apps/desktop/src/contract.ts` defines the frontend
  command/event contract, serialization shapes, and error conventions, with a
  Node.js 24 contract test. No Tauri GUI is built yet.
- ADR 0002 records the integration decisions. CI runs Rust, Go, and Node checks
  on Linux, macOS, and Windows.

At the end of M2, GStreamer pipelines, capture, encoding, SRT sockets, runtime
IPC transport, and the GUI were not implemented.

## M3 — SRT transport (done)

- Added `crates/frame-transport` with a transport-neutral API
  (`TransportSettings`, `TransportListener`, `TransportConnection`,
  `ConnectionState`, `ReconnectPolicy`, `TransportStats`, `TransportError`)
  and a pure-Rust SRT backend (`rsrt`) so M3 needs no libsrt, GStreamer, or
  native dependencies.
- Implemented SRT listener bind/accept and caller connect with configurable
  IPv4 address, port, latency, connect timeout, peer idle timeout, and
  reconnect strategy (exponential backoff, bounded attempts, `0` unlimited).
- Implemented lifecycle states, graceful close/shutdown, disconnect detection,
  typed error reporting, payload-size validation, and SRT statistics.
- Extended `frame-core` transport configuration with validated
  `connect_timeout_ms`, `peer_idle_timeout_ms`, `reconnect_initial_ms`,
  `reconnect_max_ms`, and `reconnect_max_attempts` settings and tests.
- Added real loopback SRT integration tests covering bidirectional 1316-byte
  payload flow with statistics, connect timeout, retries until a listener
  starts, reconnect after peer close, retry exhaustion, bind failure, and role
  mismatch. Locally verified MPEG-TS streaming against FFmpeg/libsrt in both
  directions with ignored tests.
- Known M3 limitations: SRT is IPv4-only and unencrypted (no passphrase or
  stream ID yet); transport is not yet wired into `frame-runtime` or media
  pipelines; caller reconnect after a drop is invoked by caller code.
- ADR 0003 records the transport implementation decision.

Not implemented at the end of M3: media pipelines, runtime SRT wiring, runtime
IPC transport, GUI.

## M4 — Receiver MVP (not started)

SRT input, MPEG-TS demux, H.264/audio parsing and decoding, display, audio
playback, monitoring, graceful shutdown. Validate real displayed video and
audible audio.

## M5 — Sender MVP (not started)

Capture abstraction, screen and audio capture, encoding, MPEG-TS muxing, SRT
transmission, statistics. Start with one reference platform.

## M6 — Recording and forwarding (not started)

Recording, output configuration, passthrough, optional transcoding, independent
output branches, error handling, storage validation.

## M7 — Hardware acceleration (not started)

Runtime discovery and real test encode/decode for supported backends, failure
reporting, explicit software fallback, measurements.

## M8 — Headless runtime and IPC (not started)

Versioned IPC transport (Unix domain socket / Windows named pipe), runtime
commands, status reporting, graceful shutdown, persistence, GUI disconnection
behavior, process supervision.

## M9 — Unified Tauri interface (not started)

One desktop interface with Dashboard, Mode selection, Sender, Receiver,
Connections, Devices, Encoding, Recording, Statistics, Settings, Diagnostics.
The interface does not own the pipelines.

## M10 — Cross-platform validation (not started)

Validate Windows, macOS, and Linux with real tests; do not claim support merely
because code compiles.

## M11 — Optimization and release (not started)

Measure CPU, GPU, memory, throughput, latency, jitter, drops, encoder/decoder
performance, and long-duration stability. Test reconnections, malformed input,
device removal, and resource exhaustion. Produce reproducible benchmarks and
packaging.
