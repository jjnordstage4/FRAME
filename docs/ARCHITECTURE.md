# FRAME Architecture

FRAME is one application. Sender, Receiver, Combined, and Headless modes are not
separate products; they use the same Rust runtime and the same GStreamer media
engine.

Current status: **M0, foundational M1, and M2 complete.** This document
describes the target architecture and marks what exists now.

## Layers

| Layer | Technology | Responsibility | Status |
| --- | --- | --- | --- |
| 1. Desktop interface | Tauri + TypeScript/JavaScript/HTML/CSS | Interface; sends commands and receives events | Contract types and Node test exist (UI is M9) |
| 2. Application runtime | Rust | Lifecycle, configuration, state, IPC, logging, errors, capabilities, device coordination, transport abstraction, pipeline supervision, security | Foundation exists (`frame-core`, `frame-runtime`) |
| 3. Media engine | GStreamer | Sources, capture, encode/decode, demux/mux, parsing, queues, sync, conversion, sinks | Planned (M4/M5) |
| 4. Transport | SRT first, behind an abstraction | Network media transport | Planned (M3) |
| 5. Platform integrations | C++ and native APIs | Native capture, hardware acceleration, device enumeration | Minimal C ABI foundation exists (`native/cpp`, `frame-native`); capture/acceleration planned |
| 6. Supporting services | Go services, Python tools | Optional networking services, tests, benchmarks | Optional Go `frame-netprobe` helper exists |

### Media pipeline concept

Sender:

```text
Desktop capture -> video processing -> video encoder -> video parser ─┐
Audio capture   -> audio encoder   -> audio parser ───────────────────┼-> muxer -> SRT transport
```

Receiver:

```text
SRT input -> MPEG-TS demuxer -> video parser -> video decoder -> display
                            └-> audio parser -> audio decoder -> audio output
                            └-> recording branch (optional, independent)
                            └-> passthrough/forward branch (optional, independent)
```

These are conceptual. Real pipelines must adapt to negotiated caps, available
GStreamer plugins, codecs, and platform capabilities. Media queues are bounded
and use explicit backpressure. Independent branches (display, playback,
recording, passthrough) must not take each other down: a recording or forwarding
failure must not stop display. Forwarding compatible streams should preserve the
encoded stream where possible instead of decoding and re-encoding.

## Runtime foundation (M1)

`crates/frame-core` is GUI-independent and does not depend on Tauri, Go, C++,
GStreamer, or async runtimes.

Modules:

- `mode.rs`: `ApplicationMode` with `sender`, `receiver`, `combined`, and
  `headless`.
- `config.rs`: typed TOML configuration, defaults, strict parsing, and
  validation.
- `logging.rs`: `LogLevel` and structured logging init via `tracing` /
  `tracing-subscriber` to stderr.
- `runtime.rs`: `Runtime`, `LifecycleState` (`created` -> `running` ->
  `stopped`), `RuntimeStatus`, and `RuntimeError`.
- `capability.rs`: `CapabilityReport` skeleton; a capability is `available`
  only after real verification, never because a library claims support.

`runtime/rust` builds the `frame-runtime` binary:

```text
frame-runtime [--config PATH] [--mode MODE] [--headless] [--check]
```

It loads and validates configuration, applies overrides, initializes logging,
probes the native component, starts the runtime, prints status and the
capability skeleton, and stops the runtime. IPC servers, listening sockets, and
media pipelines do not exist yet.

Mode semantics: `runtime.mode` selects the configured mode.
`runtime.headless = true` (or `mode = "headless"`) makes the effective runtime
mode `headless`, because the desktop interface is not launched. The media role
of a headless run is taken from the configuration sections.

## Cross-language integration foundations (M2)

### Rust / C++ native boundary

- `native/cpp/include/frame_native.h` declares C ABI version 1:
  `frame_native_abi_version`, `frame_native_backend_name`,
  `frame_native_context_create`, `frame_native_context_abi_version`, and
  `frame_native_context_destroy`.
- Ownership rules are documented in the header. The backend name is a borrowed
  static string valid for the process lifetime. The context is an opaque handle
  owned by the caller; `frame_native_context_create` returns `NULL` on an ABI
  mismatch or allocation failure. No Rust-allocated pointers cross the boundary,
  and C++ exceptions must not cross it.
- `native/cpp/src/frame_native.cpp` implements the component with no
  third-party C++ dependencies. `crates/frame-native/build.rs` compiles it with
  C++17 using the `cc` build crate.
- `crates/frame-native` is the only crate allowed to contain `unsafe`. It checks
  the ABI version, converts null handles into `NativeError`, and destroys the
  context exactly once in `Drop`. Every `unsafe` block has a `// SAFETY:`
  comment.
- `frame-runtime` creates a native context, prints the backend name and ABI
  version, and drops the context on exit. `frame-native` unit tests call the
  native functions directly, including the invalid-ABI path.

### Versioned IPC schema and optional Go helper

- `crates/frame-ipc` defines protocol version 1: `CommandEnvelope`,
  `ResponseEnvelope`, `EventEnvelope`, `ErrorBody`, and typed payloads for the
  Go helper methods. The wire format is UTF-8 JSON Lines with snake_case fields
  and explicit `protocol_version`.
- `services/go/netprobe` is the optional Go helper `frame-netprobe`. It reads
  one JSON command per line from stdin and writes one JSON response per line to
  stdout. It supports `netprobe.ping` and `netprobe.tcp_check`. It is not
  required for the basic operation of FRAME and is never in the real-time media
  path.
- `frame-ipc::GoNetprobe` spawns, uses, and shuts down the helper. Spawn
  failure, closed pipes, invalid JSON, protocol mismatches, remote error
  responses, and non-zero exits each return typed `IpcError` values. Dropping
  the client closes stdin and stops a still-running child.
- The Rust integration test builds `frame-netprobe` with the local Go toolchain
  and verifies a ping round trip and a TCP reachability check on loopback. The
  test skips with a message when Go is absent. `frame-runtime` does not depend
  on Go or `frame-ipc`.

### Rust / TypeScript frontend contract

- `apps/desktop/src/contract.ts` defines the TypeScript side of protocol v1:
  modes, lifecycle states, `RuntimeStatus`, `CapabilityReport`, command and
  event envelopes, response unions, error codes, and proposed command names.
- `apps/desktop/test/contract.test.ts` runs with the Node.js 24 built-in test
  runner and confirms that the JSON shapes match the Rust serialization. No npm
  dependencies are used. The Tauri interface is planned for M9.

See [PROTOCOL.md](PROTOCOL.md) for the exact wire contract, error conventions,
and limits.

## Transport abstraction

SRT is the first transport. The runtime accesses transports through an
abstraction so RTP, UDP, TCP, WebRTC, or RTMP/RTMPS can be added later without
redesigning the application. Only SRT is required for the MVP and no transport
code exists yet.

SRT MVP requirements: caller mode, listener mode, connection status, connection
timeout, reconnection strategy, disconnect handling, error reporting, latency
configuration, stream statistics, input validation, configurable address and
port. A successful socket connection does not prove that media flows; tests
must verify real media.

## IPC (contract exists; runtime transport planned for M8)

The desktop interface never controls GStreamer internals directly. It sends
validated, versioned commands to the Rust runtime and subscribes to events.
Protocol v1 is defined now, and the optional Go helper uses it over stdio.
Planned runtime transports: Unix domain sockets on Linux/macOS and Windows named
pipes on Windows, user-only permissions, using the same envelopes. No runtime
IPC server exists yet.

## Configuration reference

Configuration is TOML. Missing keys use defaults; unknown keys are rejected.
Validation errors name the dotted field.

| Key | Type | Default | Accepted values |
| --- | --- | --- | --- |
| `application.name` | string | `"FRAME"` | Non-empty, at most 128 characters, no control characters |
| `application.log_level` | string | `"info"` | `trace`, `debug`, `info`, `warn`, `error` |
| `runtime.mode` | string | `"receiver"` | `sender`, `receiver`, `combined`, `headless` |
| `runtime.headless` | boolean | `false` | `true` or `false`; `true` forces the effective mode to `headless` |
| `transport.protocol` | string | `"srt"` | `srt` (only protocol in the MVP) |
| `transport.role` | string | `"listener"` | `listener`, `caller` |
| `transport.address` | IP address | `"0.0.0.0"` | Valid IPv4 or IPv6 address; a caller cannot use an unspecified address |
| `transport.port` | integer | `9000` | 1–65535 |
| `transport.latency_ms` | integer | `120` | 20–8000 |
| `video.width` | integer | `1280` | 16–7680, even |
| `video.height` | integer | `720` | 16–4320, even |
| `video.fps` | integer | `30` | 1–240 |
| `video.codec` | string | `"h264"` | `h264` (only codec in the MVP) |
| `video.encoder.preference` | string | `"auto"` | `auto`, `hardware`, `software` |
| `video.encoder.bitrate_kbps` | integer | `2500` | 100–100000 |
| `video.encoder.allow_software_fallback` | boolean | `true` | Must be `true` before any software fallback is allowed; fallback must be reported |
| `audio.enabled` | boolean | `true` | `true` or `false` |
| `audio.codec` | string | `"aac"` | `aac` (only codec in the MVP) |
| `recording.enabled` | boolean | `false` | `true` or `false` |

These bounds are conservative implementation limits. Change them only with tests
and documentation. Sensitive values (stream keys, credentials) must not be
placed in ordinary configuration; see [SECURITY.md](SECURITY.md).

## Resource and performance rules

- Prefer bounded queues and explicit backpressure; never unbounded memory
  growth.
- Measure performance; never assume or advertise unmeasured performance.
- Hardware acceleration is `available` only after initialization and a
  successful test operation. On failure, report the backend, report the exact
  error, and fall back only when allowed. See [PERFORMANCE.md](PERFORMANCE.md).
