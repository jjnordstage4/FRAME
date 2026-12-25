# FRAME Language Responsibilities

FRAME uses multiple languages on purpose, each with one defined responsibility.
Functionality must not be duplicated across languages. Currently only Rust is
integrated; other languages are added only when a milestone needs them.

## Summary

| Language | Role | Integrated now? |
| --- | --- | --- |
| Rust | Primary runtime, configuration, state, orchestration, IPC, logging, errors | Yes (`frame-core`, `frame-runtime`) |
| C++ | Justified native integrations behind a C ABI | No (planned M2/M5/M7) |
| Go | Optional networking services outside the real-time media path | No (planned M2+) |
| TypeScript / JavaScript | Tauri desktop interface | No (planned M9) |
| Python | Benchmarks, automated tests, development tools | No |
| C | Native interoperability and low-level APIs | No |
| Bash / PowerShell | Linux/macOS and Windows automation | No |
| SQL | Session history and persistent structured data | No |
| HTML / CSS | Desktop interface | No (planned M9) |

## Rust — primary application runtime

- **Why used:** memory-safe systems language with strong typing, explicit error
  handling, good cross-platform support, and direct GStreamer bindings. It
  coordinates the whole application.
- **Responsibilities:** application lifecycle, runtime management, media
  orchestration, configuration, state, connection management, IPC, logging and
  diagnostics, error handling, capability detection, device coordination,
  transport abstraction, pipeline supervision, resource management,
  application-level security, and cross-platform business logic. Rust does not
  reimplement codecs or replace GStreamer.
- **Current code:** `crates/frame-core` (modes, config, logging, runtime,
  capabilities) and `runtime/rust` (`frame-runtime` binary).
- **Dependencies (M1) and justification:**

  | Crate | Used for | Justification |
  | --- | --- | --- |
  | `serde` | Derive serialization for configuration and status | Standard typed (de)serialization; listed in the specification |
  | `toml` | TOML configuration parsing | Human-readable configuration format chosen by the specification |
  | `thiserror` | Typed error enums | Explicit, descriptive errors without ad-hoc strings |
  | `tracing` | Structured log events | Structured diagnostics listed in the specification |
  | `tracing-subscriber` | Log output to stderr | Standard `tracing` subscriber |
  | `clap` | Command-line flags for `frame-runtime` | Reliable, validated CLI parsing |
  | `serde_json` (dev only) | Status and capability serialization tests | Verifies JSON output shape for future IPC; not a runtime dependency |

  `tokio`, `tokio-util`, and `anyhow` are deliberately not added yet: M1 is
  synchronous and uses typed errors. Add them only when a milestone needs them.
- **Communication interface:** in-process Rust library API (`frame_core`) today;
  future desktop and service boundaries use versioned IPC (see `PROTOCOL.md`).
- **Build requirements:** Rust 1.98.1 with `rustfmt` and `clippy`; no GStreamer,
  C++, Go, or Node.js for M0/M1. Later milestones will need GStreamer
  development libraries on the build host.
- **Failure behavior:** invalid configuration returns a typed `ConfigError`
  naming the field; invalid lifecycle transitions return `RuntimeError`
  (`already running` or `not running`); logging initialization returns
  `LoggingError`. No media or network failure policy exists yet.
- **Platform compatibility:** pure Rust with no unsafe code in M1; CI runs
  format, clippy, build, and tests on Linux, macOS, and Windows.

## C++ — native integrations

- **Why used:** access to native platform APIs and existing media libraries
  where Rust bindings are insufficient.
- **Responsibilities (planned):** native media backend integration, platform
  capture (Windows Graphics Capture, Desktop Duplication, Media Foundation;
  macOS ScreenCaptureKit, CoreAudio, VideoToolbox; Linux PipeWire, XDG Desktop
  Portal, VA-API), hardware acceleration, device enumeration,
  performance-critical native components, and interoperability with existing
  native libraries.
- **Constraints:** use existing GStreamer functionality first. C++ must not
  become a second application runtime.
- **Interface rules:** C ABI, opaque handles, explicit ownership rules,
  versioned interfaces, defined error codes, no uncontrolled cross-language
  memory ownership, and no complex C++ objects across the boundary.
- **Current status:** not present. No C++ build requirements exist yet. Build
  requirements will be documented with the first component (M2).
- **Failure behavior and platform compatibility:** defined when the first
  component is added; ownership and error codes will be documented in
  `PROTOCOL.md` or a dedicated interface document.

## Go — optional networking services

- **Why used:** where the Go standard library and concurrency model give a
  measurable advantage.
- **Responsibilities (planned):** network discovery, connection coordination,
  relay utilities, network diagnostics, optional standalone services, concurrent
  connection monitoring, and future distributed functionality.
- **Constraints:** Go must not duplicate the Rust lifecycle or be required for
  basic operation. Do not insert Go process boundaries into the real-time media
  path.
- **Communication:** versioned IPC with defined message schemas, HTTP or local
  RPC when justified, and explicit process supervision.
- **Current status:** not present. Go is not installed on the reference
  development host; M0/M1 does not need it.
- **Failure behavior and platform compatibility:** documented with the first
  service (M2+). The Rust runtime must keep working when the Go component is
  absent or has failed.

## TypeScript and JavaScript — desktop interface

- **Why used:** Tauri desktop frontend.
- **Responsibilities (planned):** application interface, sender and receiver
  controls, connection configuration, device selection, resolution, frame-rate
  and encoder settings, connection monitoring, live statistics, error
  notifications, preferences, session history, and runtime controls.
- **Constraints:** never perform real-time media processing; no pipeline
  ownership; lightweight with minimal frameworks and dependencies. Communicates
  with Rust only through the documented command/event interface.
- **Current status:** not present. Node.js and npm are installed on the
  reference host, but no frontend is created yet; M9 owns the Tauri interface.
- **Failure behavior and platform compatibility:** to be defined with the
  frontend contract (M2/M9).

## Supporting languages

Python (benchmarking, automated tests, development tools), C (native
interoperability and low-level APIs), Bash and PowerShell (automation), SQL
(session history and structured persistence), and HTML/CSS (interface). None are
runtime dependencies yet and none are present in the repository.

## Non-duplication rule

If a behavior belongs to one language, implement it there once. Rust
coordinates; GStreamer processes media; C++ bridges native APIs; Go provides
optional services; TypeScript renders the interface.
