# FRAME

FRAME is a cross-platform network media transmission and receiving application.
One installation captures, encodes, sends, receives, decodes, displays,
records, and forwards media over a network. Sender, Receiver, Combined, and
Headless modes are parts of the same application and share one runtime and one
media engine.

**Status: M0, foundational M1, M2, M3, and the M4 receiver MVP are implemented.**
The repository has the runtime foundation, cross-language integration
foundations, a GUI-independent SRT transport, and a GStreamer receiver pipeline
that receives SRT MPEG-TS, decodes H.264/AAC, and displays video and plays
audio. The receiver display/audio path was exercised with real sinks on macOS,
but a human visual and audible check is still pending. The sender, capture,
encoding, recording, forwarding, hardware acceleration, runtime IPC transport,
and the Tauri interface are not implemented yet.

## Architecture at a glance

| Layer | Planned technology | Responsibility | Current state |
| --- | --- | --- | --- |
| Desktop interface | Tauri + TypeScript | UI; sends commands to the runtime | Contract types + Node test only (UI is M9) |
| Application runtime | Rust | Lifecycle, configuration, state, IPC, media orchestration | M1 foundation + receiver CLI path (`--receive`, M4) |
| Media engine | GStreamer | Capture, encode/decode, demux/mux, sync, output | Receiver pipeline exists (`frame-media`, M4); sender/capture planned M5 |
| Transport | SRT first, behind an abstraction | Network media transport | SRT caller/listener library + loopback tests (`frame-transport`, M3); wired to the M4 receiver pipeline |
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
│   ├── frame-transport/       Transport abstraction + pure-Rust SRT backend (M3)
│   └── frame-media/           GStreamer receiver pipeline (M4)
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
│       ├── 0003-srt-transport-implementation.md
│       └── 0004-gstreamer-receiver-pipeline.md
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
- Conservative capability report skeleton that defaults media, SRT, and
  hardware acceleration to `not_implemented`; `frame-runtime` now probes
  GStreamer receiver elements and an SRT loopback bind and reports them
  `available` only when the probe succeeds (M4).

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
- Limitations at the end of M3: the SRT backend supports IPv4 only and sends
  unencrypted SRT without passphrase or stream ID configuration. It was not
  yet connected to `frame-runtime`, media pipelines, or IPC; reconnect after a
  drop is a caller action. M4 now uses this transport in the receiver pipeline.

### M4 — receiver MVP

- New crate `crates/frame-media` using safe GStreamer bindings (`gstreamer`
  and `gstreamer-app` 0.25; GStreamer 1.14+ supported, built and tested locally
  with GStreamer 1.26.11).
- Receiver pipeline: SRT input through `frame-transport` (listener or
  reconnecting caller) -> MPEG-TS demux (`tsdemux`) -> H.264 parser/decoder
  (`h264parse`, preferring `avdec_h264`, then `vtdec`, `openh264dec`) ->
  `videoconvert` -> display; AAC audio (`aacparse`, `avdec_aac`/`faad`) ->
  `audioconvert` -> `audioresample` -> audio output. `ReceiverOutput` selects
  `DisplayAndAudio` (`autovideosink`, `autoaudiosink`) or `Null` (`fakesink`)
  for headless and tests. Disabled audio and unsupported streams are drained to
  `fakesink`.
- SRT bytes cross from a dedicated transport thread through a bounded tokio
  channel (64 payloads) into a feeder thread and a live-blocking `appsrc`
  capped at 2,000,000 bytes / 2 s. Each media branch has an explicit bounded
  queue (64 buffers, 2,000,000 bytes, 1 s). Backpressure propagates to the
  transport instead of growing memory.
- Monitoring: `ReceiverStats` reports decoded video frames, audio buffers,
  decoded dimensions, sample rate and channels, SRT statistics, EOS, and the
  first pipeline or transport error. Bus errors/warnings are drained; decoder
  source pad probes collect counts and caps.
- Lifecycle: `ReceiverPipeline::new`, `start`, `stats`, and `stop`; typed
  `MediaError` values; double start/stop return errors. `stop` stops the
  transport, drains briefly, sends EOS, sets the pipeline to `Null`, and joins
  worker threads. Dropping a running pipeline stops it. The receiver stays
  active after a caller ends and waits for the next caller.
- Runtime integration: `frame-runtime --receive` runs the receiver with
  `DisplayAndAudio` output, or `Null` output with `--headless`; it prints a
  status line each second and stops gracefully on Ctrl+C. It rejects the
  configured sender mode (also when `--headless` is passed). `probe_capabilities`
  checks required GStreamer elements and binds a loopback SRT listener, and the
  runtime reports `media_engine` and `srt_transport` as `available` only when
  that probe succeeds.
- Tests: a 2-second MPEG-TS fixture (320x180 30 fps H.264 + 48 kHz mono AAC)
  carried over real loopback SRT verifies listener and caller receiver paths,
  decoding frames and audio, and statistics. Additional tests cover IPv6
  rejection, capability probing, and invalid lifecycle transitions. Locally,
  an FFmpeg/libsrt sender streamed live synthetic media to `frame-runtime
  --receive` for both `null` and display/audio output.
- Verified limits: the receiver requires GStreamer development files and
  plugins base/good/bad/libav to build and test; CI installs them on Ubuntu,
  macOS, and Windows. Automated tests use null sinks; the display/audio path
  was run with real sinks on macOS (`autovideosink` selected `glimagesink`,
  `autoaudiosink` selected `osxaudiosink`) and must still be confirmed
  visually and audibly by a person. The macOS CLI GL sink warns that
  `NSApplication` should run on the main thread; the desktop shell arrives in
  M9. H.264/AAC MPEG-TS is the only supported input, SRT remains IPv4-only and
  unencrypted, and recording, forwarding, hardware acceleration, and the
  sender do not exist yet. See [ADR 0004](docs/ADR/0004-gstreamer-receiver-pipeline.md).

Not implemented yet: sender capture/encoding/muxing, recording and forwarding,
hardware acceleration, runtime IPC transport and headless command API, or GUI.

## Requirements (current)

- Rust 1.98.1 with `rustfmt` and `clippy` (installed by `rustup`; pinned in
  `rust-toolchain.toml`).
- A C++17 compiler (Apple clang, GCC, or MSVC) to build the native component.
- Optional: Go 1.27+ to build and test the optional `frame-netprobe` helper.
- Optional: Node.js 24+ to run the TypeScript contract test.
- GStreamer 1.14+ development files plus `pkg-config`/`pkgconf` (required to
  build `frame-media` through `gstreamer-sys`) and GStreamer runtime plugins
  from base, good, bad, and libav (required to run the receiver: `appsrc`,
  `tsdemux`, `h264parse`, `aacparse`, `avdec_h264`/`vtdec`/`openh264dec`,
  `avdec_aac`/`faad`, `queue`, `videoconvert`, `audioconvert`,
  `audioresample`, `autovideosink`, `autoaudiosink`, `fakesink`).
  - Debian/Ubuntu: `sudo apt-get install pkg-config libgstreamer1.0-dev
    libgstreamer-plugins-base1.0-dev gstreamer1.0-plugins-base
    gstreamer1.0-plugins-good gstreamer1.0-plugins-bad gstreamer1.0-libav`.
  - macOS: `brew install gstreamer` (ensure `pkg-config`/`pkgconf` is on
    `PATH`).
  - Windows: install the GStreamer 1.26.11 MSVC x86_64 runtime and development
    MSI installers from gstreamer.freedesktop.org and add its `bin` directory
    (with `pkg-config.exe`) to `PATH`.
  - The workspace was verified locally with the official GStreamer 1.26.11
    runtime and development files extracted into the gitignored `.toolchains`
    directory; CI installs GStreamer packages on each runner.
- Optional: FFmpeg built with libsrt to run the ignored SRT interoperability
  tests (`FRAME_FFMPEG=/path/to/ffmpeg`) and to send test streams to
  `frame-runtime --receive`.
- The SRT transport uses the pure-Rust `rsrt` crate, so libsrt is not required
  to build or run FRAME.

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

GStreamer development files and `pkg-config` are required for build, Clippy,
and tests (see Requirements). On this machine the gitignored
`.toolchains/gst-env.sh` sets `PATH`, `PKG_CONFIG`, `DYLD_FALLBACK_LIBRARY_PATH`,
and plugin paths for the project-local GStreamer 1.26.11 toolchain: run
`source .toolchains/gst-env.sh` before Cargo commands. The fallback path keeps
system and MacPorts tools such as `git` working; an earlier `DYLD_LIBRARY_PATH`
version made them load the bundled `libintl` and crash. The receiver tests in
`frame-media` fail with a missing-element error if the required GStreamer
plugins are absent.

The Rust/Go integration test looks for `go` on `PATH` and skips with a message
when Go is absent. Set `FRAME_GO` to point at a specific Go executable if needed.

## Run the runtime

```bash
# Validate the built-in default configuration
cargo run -p frame-runtime -- --check

# Validate a configuration file
cargo run -p frame-runtime -- --config path/to/frame.toml --check

# Start and stop the runtime with overrides (no media pipeline)
cargo run -p frame-runtime -- --mode receiver
cargo run -p frame-runtime -- --mode combined --headless

# Run the M4 receiver pipeline until Ctrl+C
cargo run -p frame-runtime -- --config path/to/frame.toml --receive

# Headless receiver: decode to null sinks, no display or audio output
cargo run -p frame-runtime -- --config path/to/frame.toml --receive --headless
```

Without `--receive`, `frame-runtime` loads and validates configuration, probes
the native component and capabilities, prints status, and stops; it does not
listen on the network. With `--receive` it starts the M4 receiver pipeline using
the `[runtime]`, `[transport]`, `[audio]`, and `[video]` settings, prints status
and statistics once per second, and stops gracefully on Ctrl+C. The receiver
role comes from `transport.role` (listener by default, or caller) and its
address/port; `runtime.mode = "sender"` is rejected with `--receive`.
`--headless` (or `runtime.headless = true`) selects null decode sinks.

Example test sender (FFmpeg with libsrt) to a listener configured for
`127.0.0.1:9000`:

```bash
ffmpeg -re -f lavfi -i "testsrc2=size=320x180:rate=30" \
  -f lavfi -i "sine=frequency=440:sample_rate=48000" -t 10 \
  -c:v libx264 -preset ultrafast -tune zerolatency -pix_fmt yuv420p -g 30 \
  -c:a aac -b:a 96k -f mpegts \
  "srt://127.0.0.1:9000?mode=caller&latency=120"
```

The receiver stays active after a caller ends and waits for the next caller;
press Ctrl+C to stop it. Capability output reports `media_engine` and
`srt_transport` as `available` only when the local GStreamer element probe and
SRT loopback bind succeed. Other runtime features (sender, recording, IPC
commands, GUI) are not implemented yet.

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
- [docs/ADR/0004-gstreamer-receiver-pipeline.md](docs/ADR/0004-gstreamer-receiver-pipeline.md)
- [AGENTS.md](AGENTS.md) — mandatory rules for agents working in FRAME

## License

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE))
- MIT license ([LICENSE-MIT](LICENSE-MIT))

at your option.
