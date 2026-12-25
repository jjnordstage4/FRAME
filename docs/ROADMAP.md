# FRAME Roadmap

Milestones are implemented one at a time. Each milestone must compile, pass
tests, and be documented before the next starts. Completed through M4. M5 has
not started and needs user authorization.

## Status

| Milestone | Title | Status |
| --- | --- | --- |
| M0 | Repository foundation | Done (2026-12-24) |
| M1 | Shared Rust runtime | Foundation done (2026-12-24) |
| M2 | Language integration foundations | Done (2026-12-24) |
| M3 | SRT transport | Done (2026-12-24) |
| M4 | Receiver MVP | Implemented (2026-12-24); human display/audio check pending |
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

## M4 — Receiver MVP (implemented; display/audio check pending)

- Added `crates/frame-media` with safe GStreamer bindings (`gstreamer` and
  `gstreamer-app` 0.25): SRT input through `frame-transport` (listener or
  reconnecting caller), MPEG-TS demux (`tsdemux`), H.264 parser/decoder
  (`h264parse`, preferring `avdec_h264`, then `vtdec`, `openh264dec`), AAC
  parser/decoder (`aacparse`, `avdec_aac`/`faad`), `videoconvert`,
  `audioconvert`, `audioresample`, and `autovideosink`/`autoaudiosink` for
  display and playback or `fakesink` for headless/test output. Disabled audio
  and unsupported streams are drained to `fakesink`.
- Added bounded paths: 64-payload tokio channel, live-blocking `appsrc` capped
  at 2,000,000 bytes / 2 s, and per-branch queues capped at 64 buffers,
  2,000,000 bytes, and 1 s.
- Added `ReceiverPipeline` (`new`, `start`, `stats`, `stop`, `Drop`),
  `ReceiverOutput`, `ReceiverStats`, `MediaError`, and `probe_capabilities`.
  Monitoring counts decoded video frames and audio buffers, reads decoded
  dimensions and audio format from caps, includes SRT transport statistics,
  and records EOS and the first pipeline/transport error.
- Added `--receive` to `frame-runtime`: runs the receiver pipeline with
  display/audio or null output, prints status and statistics each second,
  rejects configured sender mode, and stops gracefully on Ctrl+C. Capability
  output reports media engine and SRT transport as available only when the
  local GStreamer element and SRT loopback probes succeed.
- Added a synthetic 2-second 320x180 H.264 + 48 kHz mono AAC MPEG-TS fixture
  and five integration tests: listener receiver decode, retrying caller
  receiver decode, IPv6 rejection, capability probe, and lifecycle errors,
  plus two `frame-runtime` unit tests for output selection and sender-mode
  rejection. Locally, FFmpeg/libsrt streamed live synthetic media to `frame-runtime
  --receive` for both null output (6 s: 180 video frames, 283 audio buffers)
  and display/audio output (3 s run: both sinks selected and consumed frames
  and audio; clean shutdown).
- Limitations and pending verification: H.264/AAC MPEG-TS only; SRT is
  IPv4-only and unencrypted; the listener waits for the next caller without
  resetting the display session; there is no sender, recording, forwarding,
  hardware acceleration, runtime IPC, or GUI. Automated tests use null sinks.
  The real display/audio run selected `glimagesink` and `osxaudiosink` on
  macOS and decoded media without bus errors, but the window was not visually
  inspected and the tone was not heard by a person; the macOS CLI GL sink also
  warns that `NSApplication` should run on the main thread. A human display and
  audio check is still required before treating the M4 validation as fully
  confirmed. ADR 0004 records the design; CI installs GStreamer on Ubuntu,
  macOS, and Windows.

## M5 — Sender MVP (not started; needs user authorization)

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
