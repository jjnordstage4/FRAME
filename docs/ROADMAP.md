# FRAME Roadmap

Milestones are implemented one at a time. Each milestone must compile, pass
tests, and be documented before the next starts. Current session scope: M0 and
foundational M1 only.

## Status

| Milestone | Title | Status |
| --- | --- | --- |
| M0 | Repository foundation | Done (2026-12-24) |
| M1 | Shared Rust runtime | Foundation done (2026-12-24) |
| M2 | Language integration foundations | Not started |
| M3 | SRT transport | Not started |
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
- Runtime works without Tauri, Go, or C++.

Not yet in M1 (belongs to later milestones): GStreamer pipelines, capture,
encoding, SRT sockets, IPC, GUI.

## M2 — Language integration foundations (not started)

Rust/C++ minimal C ABI and ownership rules; Rust/Go versioned IPC and a small
optional Go utility; Rust/TypeScript command/event contract. The Rust runtime
must keep working without Go or C++ components.

## M3 — SRT transport (not started)

SRT listener and caller, connection lifecycle, reconnection, errors, statistics,
integration tests with real network connections.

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

Versioned IPC, runtime commands, status reporting, graceful shutdown,
persistence, GUI disconnection behavior, process supervision.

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
