# FRAME Language Responsibilities

FRAME uses multiple languages on purpose, each with one defined responsibility.
Functionality must not be duplicated across languages. Languages are added to
the repository only when a milestone needs them.

## Summary

| Language | Role | Integrated now? |
| --- | --- | --- |
| Rust | Primary runtime, configuration, state, orchestration, IPC, logging, errors | Yes (`frame-core`, `frame-native`, `frame-ipc`, `frame-transport`, `frame-media`, `frame-runtime`) |
| C++ | Justified native integrations behind a C ABI | Yes — minimal C ABI v1 foundation (`native/cpp`, wrapped by `frame-native`) |
| Go | Optional networking services outside the real-time media path | Yes — optional `frame-netprobe` helper; not required by the runtime |
| TypeScript / JavaScript | Tauri desktop interface | Partial — contract types and Node test exist; Tauri UI planned M9 |
| Python | Benchmarks, automated tests, development tools | No |
| C | Native interoperability and low-level APIs | No (C ABI header is C-compatible) |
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
- **Current code:**
  - `crates/frame-core`: modes, config and validation, logging, runtime
    lifecycle/state, capability report skeleton.
  - `crates/frame-native`: safe wrapper around the C++ C ABI, build script.
  - `crates/frame-ipc`: IPC v1 schema and optional Go helper client.
  - `crates/frame-transport`: transport-neutral API and pure-Rust SRT backend
    (`rsrt`) with lifecycle, reconnection, errors, and statistics (M3).
  - `crates/frame-media`: GStreamer receiver pipeline: SRT input via
    `frame-transport`, MPEG-TS demux, H.264/AAC parse/decode, display/audio or
    null sinks, bounded queues, monitoring, and graceful shutdown (M4).
  - `runtime/rust`: `frame-runtime` binary, including the `--receive` receiver
    path (M4).
- **Dependencies and justification:**

  | Crate | Used by | Used for | Justification |
  | --- | --- | --- | --- |
  | `serde` | `frame-core`, `frame-ipc`, `frame-transport`, `frame-media` | Derive serialization for config, status, transport stats, receiver stats, and IPC envelopes | Standard typed (de)serialization; listed in the specification |
  | `serde_json` | `frame-ipc`, `frame-core` and `frame-transport` tests | JSON IPC payloads and JSON serialization tests | IPC wire format is JSON; listed in the specification |
  | `toml` | `frame-core` | TOML configuration parsing | Human-readable configuration format chosen by the specification |
  | `thiserror` | `frame-core`, `frame-native`, `frame-ipc`, `frame-transport`, `frame-media` | Typed error enums | Explicit, descriptive errors without ad-hoc strings |
  | `tracing` | `frame-core`, `frame-transport`, `frame-media`, `frame-runtime` | Structured log events | Structured diagnostics listed in the specification |
  | `tracing-subscriber` | `frame-core` | Log output to stderr | Standard `tracing` subscriber |
  | `rsrt` | `frame-transport` | Pure-Rust SRT caller/listener in live mode | Only SRT backend; MIT OR Apache-2.0; interops with libsrt 1.4.4; avoids native libsrt; IPv4-only and unencrypted limitations are documented |
  | `tokio` | `frame-transport`, `frame-media`, `frame-runtime` | Async runtime, timers, bounded channel, stop signal, and Ctrl+C handling | Required by `rsrt`; M4 uses it for the receiver transport work loop, bounded feed channel, stop watch, and Ctrl+C. Workspace features: `macros`, `rt`, `rt-multi-thread`, `signal`, `sync`, `time` |
  | `gstreamer` | `frame-media` | Safe Rust bindings for GStreamer core, pipeline elements, pads, bus, buffers, and caps | GStreamer owns media processing per the specification; `gstreamer-rs` 0.25 is safe Rust (no `unsafe` in FRAME code), supports GStreamer 1.14+, and links the GStreamer runtime dynamically |
  | `gstreamer-app` | `frame-media` | `AppSrc` binding for feeding SRT payloads into GStreamer | Official `gstreamer-rs` appsrc crate from the same 0.25 release; avoids custom C bindings |
  | `clap` | `frame-runtime` | Command-line flags | Reliable, validated CLI parsing |
  | `cc` (build only) | `frame-native` | Compile the C++ component with the platform compiler | Standard cross-platform build helper for a small C ABI library; avoids OS-specific build scripts |

  `tokio-util` and `anyhow` are not added: typed errors are used throughout.
  `tokio` is required by `rsrt` and is reused for the M4 receiver transport
  loop, bounded feed channel, stop signal, and Ctrl+C handling.
- **Communication interfaces:** in-process Rust library APIs (`frame-media`
  exposes `ReceiverPipeline`, `ReceiverOutput`, `ReceiverStats`, `MediaError`,
  and `probe_capabilities`; `frame-runtime --receive` uses them); the
  transport-neutral listener/connection API in `frame-transport` (SRT backend)
  for network media; the C ABI in `native/cpp/include/frame_native.h` for the
  C++ component; JSON Lines IPC v1 for the optional Go helper; matching JSON
  contract types for the future TypeScript frontend.
- **Build requirements:** Rust 1.98.1 with `rustfmt` and `clippy`; a C++17
  compiler (Apple clang, GCC, or MSVC) for `frame-native`; GStreamer 1.14+
  development files and runtime plugins from base, good, bad, and libav plus
  `pkg-config`/`pkgconf` to build `frame-media` and run receiver tests. CI
  installs GStreamer on Ubuntu (apt), macOS (`brew install gstreamer`), and
  Windows (official 1.26.11 MSVC runtime and development MSIs); local M4
  verification used the official 1.26.11 packages extracted under gitignored
  `.toolchains` with a locally built `pkgconf`, so no host OS packages were
  installed. The SRT transport uses pure-Rust `rsrt`, so libsrt is not required.
  Go 1.27+ is needed only for the optional Go helper test, Node.js 24+ only for
  the TypeScript contract test, and FFmpeg with libsrt only for the ignored
  interoperability tests and manual receiver checks.
- **Failure behavior:** invalid configuration returns a typed `ConfigError`
  naming the field; invalid lifecycle transitions return `RuntimeError`
  (`already running` or `not running`); logging initialization returns
  `LoggingError`; native boundary failures return `NativeError` (ABI mismatch,
  null handle, invalid backend name); IPC failures return `IpcError` (spawn, I/O,
  closed pipe, JSON, protocol, remote error, helper exit); transport failures
  return `TransportError` (invalid settings, IPv6 unsupported, bind, connect
  timeout, peer rejection, connect failure, closed, I/O, oversized payload,
  exhausted reconnect attempts) and update `ConnectionState`. Media failures
  return `MediaError` (GStreamer init, missing element, pipeline, state,
  transport, already running, not running, thread); receiver bus and transport
  errors are recorded in `ReceiverStats::error` and stop the runtime loop.
- **Platform compatibility:** pure-Rust crates are portable and forbid
  `unsafe`; only `frame-native` contains unsafe FFI blocks with `// SAFETY:`
  comments. SRT uses pure-Rust `rsrt` + `tokio` and runs loopback integration
  tests on Linux, macOS, and Windows in CI. M4 receiver integration tests use
  GStreamer null sinks and run on all three CI platforms; real display/audio
  output was exercised only on the macOS development host and needs human
  confirmation plus M10 cross-platform validation.

## C++ — native integrations

- **Why used:** access to native platform APIs and existing media libraries
  where Rust bindings are insufficient.
- **Current integration (M2):** `native/cpp/include/frame_native.h` and
  `native/cpp/src/frame_native.cpp` implement C ABI v1: ABI version, static
  backend name, and an owned opaque `FrameNativeContext` handle with create,
  read, and destroy functions. The safe wrapper is `crates/frame-native`;
  `frame-runtime` calls it at startup and includes the backend name/ABI in its
  output. Unit tests call the ABI directly, including the invalid-ABI path.
- **Responsibilities (planned):** native media backend integration, platform
  capture (Windows Graphics Capture, Desktop Duplication, Media Foundation;
  macOS ScreenCaptureKit, CoreAudio, VideoToolbox; Linux PipeWire, XDG Desktop
  Portal, VA-API), hardware acceleration, device enumeration,
  performance-critical native components, and interoperability with existing
  native libraries. Use existing GStreamer functionality first. C++ must not
  become a second application runtime.
- **Dependencies:** only the Rust `cc` build-dependency and a C++17 compiler at
  build time. The C++ component itself uses only the C++ standard library.
- **Communication interface:** the C ABI in `frame_native.h`. Rules: C ABI only,
  opaque handles, explicit ownership rules documented in the header, versioned
  interface (`FRAME_NATIVE_ABI_VERSION`), null/zero error returns, no C++
  exceptions across the boundary, no Rust-allocated pointers passed to C++, and
  no complex C++ objects across the boundary. The Rust wrapper checks the ABI
  version before creating a context and calls the destroy function exactly once
  from `Drop`.
- **Build requirements:** C++17 compiler (Apple clang, GCC, or MSVC); `cargo
  build` invokes the compiler through `frame-native/build.rs`. No OS packages or
  third-party C++ libraries are required.
- **Failure behavior:** ABI mismatch or allocation failure returns `NULL` from
  creation and maps to `NativeError`; a null or invalid backend name maps to an
  error; destroying a context is idempotent for `NULL`. No exceptions are thrown
  across the ABI (`std::nothrow` is used for the context).
- **Platform compatibility:** built and tested by CI on Linux, macOS, and
  Windows runners with their native compilers.

## Go — optional networking services

- **Why used:** where the Go standard library and concurrency model give a
  measurable advantage.
- **Current integration (M2):** `services/go/netprobe` is the optional helper
  `frame-netprobe` (module
  `github.com/jjnordstage4/frame/services/go/netprobe`, Go 1.27+, standard
  library only). It implements protocol v1 over JSON Lines on stdin/stdout:
  `netprobe.ping` echoes a nonce with service/version info; `netprobe.tcp_check`
  dials a host/port with a bounded timeout (1–10000 ms, default 1000 ms) and
  reports reachability. Input lines are capped at 1 MiB; invalid requests return
  structured error responses.
- **Responsibilities (planned):** network discovery, connection coordination,
  relay utilities, network diagnostics, optional standalone services, concurrent
  connection monitoring, and future distributed functionality.
- **Constraints:** Go must not duplicate the Rust lifecycle or be required for
  basic operation. Do not insert Go process boundaries into the real-time media
  path. `frame-runtime` does not depend on Go or `frame-ipc`.
- **Communication:** versioned IPC (`frame-ipc::GoNetprobe` spawns the helper,
  sends typed commands, validates protocol version and request id, maps remote
  errors, shuts down cleanly, and kills a leftover child in `Drop`). The helper
  listens on no socket; its only channels are stdin/stdout/stderr.
- **Dependencies:** Go standard library only; no third-party modules and no
  `go.sum`.
- **Build requirements:** Go 1.27+ (`cd services/go/netprobe && go build -o
  frame-netprobe .`). The Rust integration test runs `go build` automatically
  when Go is available (`FRAME_GO` overrides the executable) and skips with a
  message otherwise.
- **Failure behavior:** a missing helper returns `IpcError::Spawn`; closed output
  returns `Closed`; malformed messages return `Json` or `Protocol`; structured
  remote errors map to `IpcError::Remote`; a non-zero helper exit maps to
  `HelperExited`. The Rust runtime keeps working when the helper is absent.
- **Platform compatibility:** pure standard-library Go; CI installs the Go
  version declared in `services/go/netprobe/go.mod` (1.27.x) and runs
  `go test ./...` plus the Rust/Go integration test on Linux, macOS, and
  Windows. Go 1.27+ is required because older Go linkers produced helper
  binaries that `macos-26-arm64` dyld rejects with a missing `LC_UUID` error.

## TypeScript and JavaScript — desktop interface

- **Why used:** Tauri desktop frontend.
- **Current integration (M2):** `apps/desktop/src/contract.ts` defines protocol
  v1 types: application modes, lifecycle states, `RuntimeStatus`,
  `CapabilityReport`, command/response/event envelopes, error codes, and proposed
  command names. `apps/desktop/test/contract.test.ts` runs with the Node.js 24
  built-in test runner (TypeScript type stripping, no npm dependencies) and
  checks JSON shapes. No Tauri GUI is built yet; M9 owns it.
- **Responsibilities (planned):** application interface, sender and receiver
  controls, connection configuration, device selection, resolution, frame-rate
  and encoder settings, connection monitoring, live statistics, error
  notifications, preferences, session history, and runtime controls.
- **Constraints:** never perform real-time media processing; no pipeline
  ownership; lightweight with minimal frameworks and dependencies. Communicates
  with Rust only through the documented command/event interface.
- **Communication interface:** JSON protocol v1 (see `docs/PROTOCOL.md`), UTF-8
  JSON objects with snake_case fields, typed request/response envelopes, event
  envelopes, and stable error codes. Error conventions: `ok: false` carries a
  structured `error` object; error codes are stable snake_case strings; messages
  are human-readable and contain no secrets; unknown error codes are handled
  generically.
- **Build requirements (current):** Node.js 24+ to run the contract test
  (`node --test apps/desktop/test/contract.test.ts`); no package installation is
  required. The Tauri toolchain arrives with M9.
- **Failure behavior:** the frontend contract treats runtime rejections as
  structured `ErrorResponse` values; transport errors and UI behavior will be
  defined with the Tauri layer (M9).
- **Platform compatibility:** the contract test uses only Node.js built-ins and
  runs on CI for Linux, macOS, and Windows.

## Supporting languages

Python (benchmarking, automated tests, development tools), C (native
interoperability and low-level APIs; the C ABI header is C-compatible), Bash
and PowerShell (automation), SQL (session history and structured persistence),
and HTML/CSS (interface). None are runtime dependencies yet and none have code
in the repository.

## Non-duplication rule

If a behavior belongs to one language, implement it there once. Rust
coordinates; GStreamer processes media; C++ bridges native APIs; Go provides
optional services; TypeScript renders the interface.
