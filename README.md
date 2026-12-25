# FRAME

FRAME is a cross-platform network media transmission and receiving application.
One installation captures, encodes, sends, receives, decodes, displays,
records, and forwards media over a network. Sender, Receiver, Combined, and
Headless modes are parts of the same application and share one runtime and one
media engine.

**Status: M0, foundational M1, M2, and M3 complete.** The repository has the
runtime foundation, verified cross-language integration foundations, and a
GUI-independent SRT transport library. Media pipelines, runtime integration of
the transport, native capture, hardware acceleration, IPC transport, and the
Tauri interface are not implemented yet.

## Architecture at a glance

| Layer | Planned technology | Responsibility | Current state |
| --- | --- | --- | --- |
| Desktop interface | Tauri + TypeScript | UI; sends commands to the runtime | Contract types + Node test only (UI is M9) |
| Application runtime | Rust | Lifecycle, configuration, state, IPC, media orchestration | M1 foundation present |
| Media engine | GStreamer | Capture, encode/decode, demux/mux, sync, output | Not started (M4+) |
| Transport | SRT first, behind an abstraction | Network media transport | SRT caller/listener library + loopback tests (`frame-transport`, M3); not yet wired to media pipelines |
| Platform integrations | C++ / native APIs | Capture and hardware acceleration | Minimal C ABI foundation (`native/cpp`, `frame-native`) |
| Supporting services | Go, Python | Optional network tools, tests, benchmarks | Optional Go `frame-netprobe` helper exists |

See [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) for the full design.

## Repository layout (current)

```text
FRAME/
├── AGENTS.md                  Rules for agents working in this repository
├── Cargo.toml                 Cargo workspace
├── clippy.toml                Clippy configuration
├── rustfmt.toml               Formatting configuration
├── rust-toolchain.toml        Pinned Rust toolchain (1.98.1)
├── LICENSE-MIT / LICENSE-APACHE
├── native/
│   └── cpp/                   C++ native component with a versioned C ABI
├── crates/
│   ├── frame-core/            Shared runtime library (M1)
│   ├── frame-native/          Safe Rust wrapper + build script for native/cpp (M2)
│   ├── frame-ipc/             Versioned IPC schema + optional Go client (M2)
│   └── frame-transport/       Transport abstraction + pure-Rust SRT backend (M3)
├── runtime/
│   └── rust/                  GUI-independent runtime binary (frame-runtime)
├── services/
│   └── go/
│       └── netprobe/          Optional Go network diagnostics helper (M2)
├── apps/
│   └── desktop/               TypeScript contract types + Node test (UI is M9)
├── docs/
│   ├── ARCHITECTURE.md
│   ├── LANGUAGES.md
│   ├── PERFORMANCE.md
│   ├── PROTOCOL.md
│   ├── ROADMAP.md
│   ├── SECURITY.md
│   └── ADR/
│       ├── 0001-unified-runtime-and-language-boundaries.md
│       ├── 0002-cross-language-integration-foundations.md
│       └── 0003-srt-transport-implementation.md
└── .github/workflows/ci.yml   Format, lint, build, and tests on Linux, macOS, Windows
```

The structure grows only when a milestone adds real code. Empty crates and
directories from the long-term plan are not created in advance.

## What works

### M1 — shared Rust runtime

- Typed configuration with defaults from the project specification, strict
  unknown-field rejection, and validation of every setting (address, port,
  latency, video size, frame rate, bitrate, and more).
- Application mode model with all four modes: `sender`, `receiver`,
  `combined`, and `headless`.
- Runtime lifecycle: `created` -> `running` -> `stopped`, with explicit errors
  for invalid transitions.
- Structured logging configuration via `tracing` / `tracing-subscriber`.
- Conservative capability report skeleton that reports media, SRT, and hardware
  acceleration as `not_implemented`.

### M2 — cross-language integration foundations

- **Rust/C++:** a minimal C++ component (`native/cpp`) with a versioned C ABI
  (v1) and an opaque context handle. `frame-native` compiles it with `cc`, checks
  the ABI version, and owns the handle through `Drop`. Every `unsafe` operation
  is confined to that crate and has a `// SAFETY:` comment.
- **Rust/Go:** protocol v1 is defined in `frame-ipc` (JSON Lines envelopes with
  version, id, typed results, and structured errors). The optional Go helper
  `frame-netprobe` implements `netprobe.ping` and `netprobe.tcp_check` over
  standard input/output. A Rust integration test builds the helper and talks to
  it when Go is available. The runtime does not depend on Go.
- **Rust/TypeScript:** the desktop command/event contract is defined as
  TypeScript types in `apps/desktop/src/contract.ts`, with matching JSON shapes,
  error codes, and a Node test. No GUI exists yet.
- `frame-runtime` probes the native component at startup and prints its backend
  name and ABI version alongside runtime status and capabilities.

### M3 — SRT transport

- New crate `crates/frame-transport` with a transport-neutral API:
  `TransportSettings`, `TransportListener`, and `TransportConnection`, plus
  shared `ConnectionState`, `ReconnectPolicy`, `TransportStats`, and typed
  `TransportError` values. SRT is the first backend; later transports add
  variants without renaming the application-facing API.
- SRT backend on the pure-Rust `rsrt` crate (no libsrt, GStreamer, or native
  library in M3): listener `bind`/`accept`, caller `connect` and
  `connect_with_reconnect`, configurable latency, connect timeout, peer idle
  timeout, IPv4 address, and port.
- Connection lifecycle states (`connected`, `disconnected`, `failed`),
  graceful close that sends SRT `SHUTDOWN`, clean end-of-stream handling, and
  structured logs for connect, accept, reconnect, and receive failures.
- Reconnection strategy: exponential backoff
  `min(initial * 2^(attempt - 1), max)` with a bounded attempt count (`0`
  means unlimited). `connect_with_reconnect` reports how many attempts were
  used; after an established connection drops, calling it again reconnects.
- Typed errors: invalid settings, unsupported address family (IPv6),
  bind failure, connect timeout, peer rejection, connect failure, closed
  connection, transport I/O, payload too large, and exhausted reconnect
  attempts.
- Statistics snapshot from SRT: packets and bytes sent/received,
  retransmissions, sender/receiver drops, packet loss, RTT, RTT variance, RTT
  sampled flag, and negotiated TSBPD latency.
- Validation: new `[transport]` keys for connect timeout, peer idle timeout,
  reconnect initial/max backoff, and reconnect max attempts. Payloads larger
  than the SRT maximum (1456 bytes with the default MSS of 1500) are rejected
  before sending; caller port `0` is rejected; listeners may use `0` only
  through the library for an ephemeral test port.
- Integration tests use real loopback SRT connections: 20 payloads of 1316
  bytes in each direction with byte-for-byte checks and statistics, connect
  timeout, retry until a listener starts, reconnect after the peer closes,
  retry exhaustion, bind failure, and role mismatch. Optional ignored tests
  exchange real MPEG-TS video with FFmpeg/libsrt in both directions.
- Limitations: the SRT backend supports IPv4 only and currently sends
  unencrypted SRT without passphrase or stream ID configuration. It is not
  yet connected to `frame-runtime`, media pipelines, or IPC; reconnect after a
  drop is a caller action until the pipeline supervision milestones wire it
  in.

Not implemented yet: any media pipeline, capture, encoding, decoding, runtime
integration of the SRT transport, runtime IPC transport, recording, hardware
acceleration, or GUI.

## Requirements (current)

- Rust 1.98.1 with `rustfmt` and `clippy` (installed by `rustup`; pinned in
  `rust-toolchain.toml`).
- A C++17 compiler (Apple clang, GCC, or MSVC) to build the native component.
- Optional: Go 1.27+ to build and test the optional `frame-netprobe` helper.
- Optional: Node.js 24+ to run the TypeScript contract test.
- Optional: FFmpeg built with libsrt to run the ignored SRT interoperability
  tests (`FRAME_FFMPEG=/path/to/ffmpeg`).
- The M3 SRT transport uses the pure-Rust `rsrt` crate. GStreamer and libsrt
  are not needed yet; GStreamer arrives with the media engine milestones.

## Build, test, and lint

```bash
export PATH="$HOME/.cargo/bin:$PATH"   # if cargo is not on your PATH

cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo build --workspace --all-targets
cargo test --workspace                 # includes the Rust/Go test when Go is found

# Go helper tests (optional component)
(cd services/go/netprobe && go test ./...)

# TypeScript contract test (Node.js 24+)
node --test apps/desktop/test/contract.test.ts

# Optional FFmpeg/libsrt interoperability tests (ignored by default)
FRAME_FFMPEG=/path/to/ffmpeg cargo test -p frame-transport --test srt -- --ignored
```

The Rust/Go integration test looks for `go` on `PATH` and skips with a message
when Go is absent. Set `FRAME_GO` to point at a specific Go executable if needed.

## Run the runtime foundation

```bash
# Validate the built-in default configuration
cargo run -p frame-runtime -- --check

# Validate a configuration file
cargo run -p frame-runtime -- --config path/to/frame.toml --check

# Start and stop the runtime with overrides
cargo run -p frame-runtime -- --mode receiver
cargo run -p frame-runtime -- --mode combined --headless
```

The `frame-runtime` binary does not listen on the network or process media yet.
It prints its mode, state, native backend/ABI, and capability skeleton so later
milestones can build on one shared runtime. The M3 SRT transport is a library
(`frame-transport`) and is not wired into runtime modes yet.

## Configuration

FRAME uses TOML. Every setting is validated in
`crates/frame-core/src/config.rs`; unknown keys are rejected. Example:

```toml
[application]
name = "FRAME"
log_level = "info"

[runtime]
mode = "receiver"
headless = false

[transport]
protocol = "srt"
role = "listener"
address = "0.0.0.0"
port = 9000
latency_ms = 120
connect_timeout_ms = 3000
peer_idle_timeout_ms = 5000
reconnect_initial_ms = 500
reconnect_max_ms = 8000
reconnect_max_attempts = 5

[video]
width = 1280
height = 720
fps = 30
codec = "h264"

[video.encoder]
preference = "auto"
bitrate_kbps = 2500
allow_software_fallback = true

[audio]
enabled = true
codec = "aac"

[recording]
enabled = false
```

The full validation reference is in
[docs/ARCHITECTURE.md](docs/ARCHITECTURE.md#configuration-reference).

## Documentation

- [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) — layers, modes, pipelines, integration boundaries, configuration
- [docs/ROADMAP.md](docs/ROADMAP.md) — milestones M0–M11 and current status
- [docs/LANGUAGES.md](docs/LANGUAGES.md) — language responsibilities, dependencies, and interfaces
- [docs/PROTOCOL.md](docs/PROTOCOL.md) — IPC schema v1, commands, events, error conventions
- [docs/PERFORMANCE.md](docs/PERFORMANCE.md) — targets and measurement plan
- [docs/SECURITY.md](docs/SECURITY.md) — security requirements and current status
- [docs/ADR/0001-unified-runtime-and-language-boundaries.md](docs/ADR/0001-unified-runtime-and-language-boundaries.md)
- [docs/ADR/0002-cross-language-integration-foundations.md](docs/ADR/0002-cross-language-integration-foundations.md)
- [docs/ADR/0003-srt-transport-implementation.md](docs/ADR/0003-srt-transport-implementation.md)
- [AGENTS.md](AGENTS.md) — mandatory rules for agents working in FRAME

## License

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE))
- MIT license ([LICENSE-MIT](LICENSE-MIT))

at your option.
