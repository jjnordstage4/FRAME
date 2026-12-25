# FRAME

FRAME is a cross-platform network media transmission and receiving application.
One installation captures, encodes, sends, receives, decodes, displays,
records, and forwards media over a network. Sender, Receiver, Combined, and
Headless modes are parts of the same application and share one runtime and one
media engine.

**Status: M0 + foundational M1.** The repository foundation and the
GUI-independent Rust runtime foundation exist. Media pipelines, SRT transport,
native integrations, and the Tauri desktop interface are not implemented yet.

## Architecture at a glance

| Layer | Planned technology | Responsibility | Current state |
| --- | --- | --- | --- |
| Desktop interface | Tauri + TypeScript | UI; sends commands to the runtime | Not started (M9) |
| Application runtime | Rust | Lifecycle, configuration, state, IPC, media orchestration | M1 foundation present |
| Media engine | GStreamer | Capture, encode/decode, demux/mux, sync, output | Not started (M2+) |
| Transport | SRT first, behind an abstraction | Network media transport | Not started (M3) |
| Platform integrations | C++ / native APIs | Capture and hardware acceleration | Not started (M2/M5/M7) |
| Supporting services | Go, Python | Optional network tools, tests, benchmarks | Not started (M2+) |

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
├── crates/
│   └── frame-core/            Shared runtime library (M1 foundation)
│       └── src/
│           ├── capability.rs  Capability report skeleton
│           ├── config.rs      Typed TOML configuration and validation
│           ├── logging.rs     Structured logging setup (tracing)
│           ├── mode.rs        Application mode model
│           ├── runtime.rs     Lifecycle state and runtime status
│           └── lib.rs
├── runtime/
│   └── rust/                  GUI-independent runtime binary (frame-runtime)
├── docs/
│   ├── ARCHITECTURE.md
│   ├── LANGUAGES.md
│   ├── PERFORMANCE.md
│   ├── PROTOCOL.md
│   ├── ROADMAP.md
│   ├── SECURITY.md
│   └── ADR/
│       └── 0001-unified-runtime-and-language-boundaries.md
└── .github/workflows/ci.yml   Format, clippy, build, and test on Linux, macOS, Windows
```

The structure grows only when a milestone adds real code. Empty crates and
directories from the long-term plan are not created in advance.

## What works in M1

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
- `frame-runtime` binary that loads and validates configuration, initializes
  logging, starts and stops the runtime, and prints status.

Not implemented yet: any media pipeline, capture, encoding, decoding, SRT
networking, IPC socket, recording, hardware acceleration, or GUI.

## Requirements (current)

- Rust 1.98.1 with `rustfmt` and `clippy` (installed by `rustup`; pinned in
  `rust-toolchain.toml`).
- Nothing else: M0/M1 does not need GStreamer, C++, Go, Node.js, or system
  packages.

## Build, test, and lint

```bash
export PATH="$HOME/.cargo/bin:$PATH"   # if cargo is not on your PATH

cargo build --workspace
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all -- --check
```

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

The M1 runtime does not listen on the network or process media. It reports its
mode, state, and capability skeleton so later milestones can build on one
shared runtime.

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

- [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) — layers, modes, pipelines, transport, configuration
- [docs/ROADMAP.md](docs/ROADMAP.md) — milestones M0–M11 and current status
- [docs/LANGUAGES.md](docs/LANGUAGES.md) — language responsibilities and dependencies
- [docs/PROTOCOL.md](docs/PROTOCOL.md) — planned IPC contract
- [docs/PERFORMANCE.md](docs/PERFORMANCE.md) — targets and measurement plan
- [docs/SECURITY.md](docs/SECURITY.md) — security requirements and current status
- [AGENTS.md](AGENTS.md) — mandatory rules for agents working in FRAME

## License

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE))
- MIT license ([LICENSE-MIT](LICENSE-MIT))

at your option.
