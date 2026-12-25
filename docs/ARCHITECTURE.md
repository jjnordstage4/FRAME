# FRAME Architecture

FRAME is one application. Sender, Receiver, Combined, and Headless modes are not
separate products; they use the same Rust runtime and the same GStreamer media
engine.

Current status: **M0 complete, foundational M1 complete.** This document
describes the target architecture and marks what exists now.

## Layers

| Layer | Technology | Responsibility | Status |
| --- | --- | --- | --- |
| 1. Desktop interface | Tauri + TypeScript/JavaScript/HTML/CSS | Interface; sends commands and receives events | Planned (M9) |
| 2. Application runtime | Rust | Lifecycle, configuration, state, IPC, logging, errors, capabilities, device coordination, transport abstraction, pipeline supervision, security | Foundation exists (`frame-core`, `frame-runtime`) |
| 3. Media engine | GStreamer | Sources, capture, encode/decode, demux/mux, parsing, queues, sync, conversion, sinks | Planned (M4/M5) |
| 4. Transport | SRT first, behind an abstraction | Network media transport | Planned (M3) |
| 5. Platform integrations | C++ and native APIs | Native capture, hardware acceleration, device enumeration | Planned (M2/M5/M7/M10) |
| 6. Supporting services | Go services, Python tools | Optional networking services, tests, benchmarks | Planned (M2+) |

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
GStreamer, or async runtimes in M1.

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
starts the runtime, prints status and the capability skeleton, and stops the
runtime. IPC, listening sockets, and media pipelines do not exist yet.

Mode semantics: `runtime.mode` selects the configured mode.
`runtime.headless = true` (or `mode = "headless"`) makes the effective runtime
mode `headless`, because the desktop interface is not launched. The media role
of a headless run is taken from the configuration sections.

## Transport abstraction

SRT is the first transport. The runtime accesses transports through an
abstraction so RTP, UDP, TCP, WebRTC, or RTMP/RTMPS can be added later without
redesigning the application. Only SRT is required for the MVP and no transport
code exists in M1.

SRT MVP requirements: caller mode, listener mode, connection status, connection
timeout, reconnection strategy, disconnect handling, error reporting, latency
configuration, stream statistics, input validation, configurable address and
port. A successful socket connection does not prove that media flows; tests
must verify real media.

## IPC (planned)

The desktop interface never controls GStreamer internals directly. It sends
validated, versioned commands to the Rust runtime and subscribes to events.
Planned transports: Unix domain sockets on Linux/macOS and Windows named pipes
on Windows, using one documented message schema. See
[PROTOCOL.md](PROTOCOL.md). No IPC exists in M1.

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

These bounds are conservative M1 implementation limits. Change them only with
tests and documentation. Sensitive values (stream keys, credentials) must not be
placed in ordinary configuration; see [SECURITY.md](SECURITY.md).

## Resource and performance rules

- Prefer bounded queues and explicit backpressure; never unbounded memory
  growth.
- Measure performance; never assume or advertise unmeasured performance.
- Hardware acceleration is `available` only after initialization and a
  successful test operation. On failure, report the backend, report the exact
  error, and fall back only when allowed. See
  [PERFORMANCE.md](PERFORMANCE.md).
