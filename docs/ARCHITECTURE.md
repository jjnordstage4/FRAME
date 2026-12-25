# FRAME Architecture

FRAME is one application. Sender, Receiver, Combined, and Headless modes are not
separate products; they use the same Rust runtime and the same GStreamer media
engine.

Current status: **M0, foundational M1, M2, M3, and the M4 receiver MVP are
implemented.** This document describes the target architecture and marks what
exists now. M4 display/audio output ran with real sinks on macOS, but a human
visual and audible check is still pending.

## Layers

| Layer | Technology | Responsibility | Status |
| --- | --- | --- | --- |
| 1. Desktop interface | Tauri + TypeScript/JavaScript/HTML/CSS | Interface; sends commands and receives events | Contract types and Node test exist (UI is M9) |
| 2. Application runtime | Rust | Lifecycle, configuration, state, IPC, logging, errors, capabilities, device coordination, transport abstraction, pipeline supervision, security | Foundation exists (`frame-core`, `frame-runtime`); transport abstraction exists in `frame-transport` (M3); `--receive` runs the receiver pipeline (M4) |
| 3. Media engine | GStreamer | Sources, capture, encode/decode, demux/mux, parsing, queues, sync, conversion, sinks | Receiver pipeline exists (`frame-media`, M4); sender/capture planned (M5) |
| 4. Transport | SRT first, behind an abstraction | Network media transport | Implemented for SRT (`frame-transport`, M3): caller/listener, IPv4, unencrypted; wired to the M4 receiver pipeline |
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
  `CapabilityReport::current()` stays conservative; `frame-runtime` overrides
  `media_engine` and `srt_transport` to `available` only when its local
  GStreamer element and SRT loopback probes succeed (M4).

`runtime/rust` builds the `frame-runtime` binary:

```text
frame-runtime [--config PATH] [--mode MODE] [--headless] [--check] [--receive]
```

It loads and validates configuration, applies overrides, initializes logging,
probes the native component and local media/transport capabilities, starts the
runtime, prints status and capabilities, and stops the runtime. Without
`--receive` it opens no listening socket and starts no media pipeline. With
`--receive` it starts the M4 receiver pipeline (SRT input and GStreamer decode
to display/audio, or to null sinks with `--headless`) and runs until Ctrl+C or
a pipeline/transport error. IPC servers are not wired into the runtime binary
yet; M3 transport connectivity is used by the M4 receiver pipeline.

Mode semantics: `runtime.mode` selects the configured mode.
`runtime.headless = true` (or `mode = "headless"`) makes the effective runtime
mode `headless`, because the desktop interface is not launched. The media role
of a headless run is taken from the configuration sections. `--receive` checks
the configured mode, not the effective headless mode: configured `sender` is
rejected even with `--headless`, while `receiver`, `combined`, and `headless`
run the receiver pipeline.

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

## Transport abstraction (M3)

`crates/frame-transport` is GUI-independent, forbids `unsafe`, and is the only
crate that knows about an SRT implementation. The runtime-facing API is
transport-neutral:

- `TransportSettings` selects a backend (`Srt(SrtSettings)` for M3) and
  converts from `frame_core::TransportConfig`.
- `TransportListener` has `bind`, `local_addr`, and `accept`.
- `TransportConnection` has `connect` (one attempt),
  `connect_with_reconnect`, `peer_addr`, `state`, `max_payload`, `stats`,
  `send`, `recv`, and `close`.
- Shared types: `ConnectionState` (`connected`, `disconnected`, `failed`),
  `TransportStats`, `ReconnectPolicy`, and `TransportError`.

New transports (for example RTP, UDP, or WebRTC) add enum variants and backend
modules without changing runtime code that uses these types.

### SRT backend (M3)

- Implemented with the pure-Rust `rsrt` 0.4 crate in live mode and tokio. This
  avoids native libsrt, GStreamer, and OS package dependencies in M3; the
  backend interoperates with libsrt (verified locally with FFmpeg/libsrt in
  both directions).
- Caller and listener support, IPv4 only. IPv6 configuration is accepted by
  the generic configuration schema but rejected by the SRT backend with
  `TransportError::UnsupportedAddressFamily`.
- Settings: `role`, IPv4 `address`, `port` (a listener may use `0` through the
  library for an ephemeral port; configuration still requires 1–65535 and a
  caller rejects `0`), `latency` (TSBPD), `connect_timeout`,
  `peer_idle_timeout`, and `reconnect` policy.
- Default MSS is 1500 bytes, so one send accepts at most 1456 payload bytes.
  Larger payloads return `PayloadTooLarge` before touching the socket.
- Lifecycle: `bind` -> `accept` or `connect` -> `Connected`. A clean peer
  shutdown makes `recv` return `Ok(None)` and moves state to `Disconnected`;
  `Closed` errors map to `Disconnected` and other I/O errors map to `Failed`.
  `close` consumes the connection and performs a graceful SRT shutdown.
- Reconnection: `connect_with_reconnect` retries a failed caller connection
  with delay `min(initial_ms * 2^(attempt - 1), max_ms)` and a bounded attempt
  count (attempts include the first; `0` means unlimited, maximum 1000 from
  configuration). It returns `(connection, attempts)` on success and
  `ReconnectExhausted { attempts, last_error }` when all attempts fail. After
  an established connection drops, calling `connect_with_reconnect` again
  reconnects; no background auto-reconnect task exists until pipeline
  supervision (M4/M5).
- Statistics: `TransportStats` exposes packets/bytes sent and received,
  retransmitted packets, sender/receiver drops, receive loss, RTT, RTT
  variance, RTT sampled flag, and negotiated TSBPD latency.
- Error reporting: `TransportError` covers invalid settings, unsupported
  address family, bind failure, connect timeout, peer rejection with SRT code,
  connect failure, closed connection, transport I/O, oversized payload, and
  exhausted reconnect attempts. Lifecycle logs include addresses, states, and
  errors, never payload content.
- Validation: `SrtSettings::validate` rejects zero latency/timeouts, a caller
  port of 0, invalid reconnect bounds, and more than 1000 reconnect attempts.
  `frame-core` validates the same bounds from TOML before transport settings
  are created, plus `reconnect_max_ms >= reconnect_initial_ms`.
- Tests: unit tests for settings conversion, IPv6 rejection, backoff schedule,
  and validation; integration tests with real loopback SRT connections for
  bidirectional payload flow (20 x 1316-byte messages, byte-for-byte checks,
  statistics), connect timeout, retry until listener start, reconnect after
  peer close, retry exhaustion, bind failure, and role mismatch. Optional
  ignored tests stream real MPEG-TS video between FRAME and FFmpeg/libsrt in
  both directions.
- Limitations: IPv4 only, live mode only, no passphrase encryption, access
  control, or stream ID configuration yet. At the end of M3 it was not yet
  wired into the runtime binary or GStreamer pipelines; M4 uses it in the
  receiver pipeline below. See [ADR 0003](ADR/0003-srt-transport-implementation.md).

## Receiver MVP (M4)

`crates/frame-media` is the GStreamer media engine layer for M4. It forbids
`unsafe` and uses the safe `gstreamer` 0.25 and `gstreamer-app` 0.25 bindings
(the bindings support GStreamer 1.14+). The receiver pipeline is:

```text
SRT listener/caller (frame-transport, rsrt, tokio thread)
  -> bounded tokio channel (64 payloads)
  -> feeder thread -> appsrc (live, time format, do-timestamp, block, max 2,000,000 bytes / 2 s)
  -> tsdemux
       video/x-h264 -> queue (64 buffers / 2,000,000 bytes / 1 s) -> h264parse
                    -> avdec_h264 | vtdec | openh264dec -> videoconvert -> autovideosink | fakesink
       audio/mpeg (AAC, audio.enabled=true)
                    -> queue (same bounds) -> aacparse -> avdec_aac | faad
                    -> audioconvert -> audioresample -> autoaudiosink | fakesink
       other pads, or audio when disabled -> fakesink drain
```

- `ReceiverOutput::DisplayAndAudio` uses the GStreamer auto-selected platform
  sinks; `ReceiverOutput::Null` uses `fakesink(sync=false, async=false)` for
  headless runs and tests. `frame-runtime --receive` selects `Null` when the
  runtime is headless and `DisplayAndAudio` otherwise.
- Required elements are validated before pipeline construction; missing
  elements return `MediaError::MissingElement`. Transport settings errors map
  to `MediaError::Transport`.
- Backpressure is explicit: `appsrc` blocks when its byte/time limits are
  reached, the bounded tokio channel slows the SRT receive loop, and branch
  queues apply GStreamer backpressure. Payloads are received SRT packets of at
  most 1456 bytes with the default MSS.
- `ReceiverStats` reports `video_frames`, `audio_buffers`, decoded
  `video_width`/`video_height`, `audio_sample_rate`/`audio_channels`, a
  `TransportStats` snapshot, `eos`, and `error`. Pad probes on decoder source
  pads count buffers and read caps; the bus is drained for errors, EOS, and
  warnings. `frame-runtime --receive` prints status and counts each second.
- Lifecycle: `ReceiverPipeline::new(config, output)`, `start()`, `stats()`, and
  `stop()`. `MediaError` has variants for initialization, missing element,
  pipeline, state, transport, already running, not running, and thread errors.
  `stop()` signals the transport watch channel, waits up to 800 ms for worker
  threads, drains EOS up to 800 ms, sets the pipeline to `Null`, and joins
  threads. `Drop` stops a running pipeline. `frame-runtime --receive` installs
  a Ctrl+C handler and stops gracefully.
- Listener behavior: after a caller ends or disconnects, the transport returns
  to `accept` and waits for the next caller while the GStreamer pipeline stays
  alive. Caller behavior: `connect_with_reconnect` retries with configured
  backoff and reconnects after a drop. The transport loop reports errors
  through `ReceiverStats::error` and stops the runtime.
- Capability probe: `probe_capabilities(audio_enabled, output)` initializes
  GStreamer, checks the required receiver elements, and binds an ephemeral SRT
  listener on `127.0.0.1:0`. `frame-runtime` reports `media_engine` and
  `srt_transport` as `available` only when those checks succeed.
- Verification: the 2-second MPEG-TS fixture (`receiver_2s.ts`: 320x180 30 fps
  H.264, 48 kHz mono AAC) is carried over real loopback SRT in tests for both
  listener and caller receivers with `ReceiverOutput::Null`. Further tests
  cover IPv6 rejection, capability probing, and invalid lifecycle transitions.
  Locally, FFmpeg/libsrt sent live synthetic streams to `frame-runtime
  --receive` with null and display/audio outputs. Automated tests do not verify
  pixels or sound: the macOS display/audio run selected `glimagesink` and
  `osxaudiosink` and consumed media without bus errors, but a human check is
  still required. On macOS, `autovideosink` warns that `NSApplication` should
  run on the main thread; window/event-loop ownership belongs to the desktop
  shell (M9). `osxvideosink` was not used because a bare pipeline without
  `prepare-xwindow-id` handling stalled.
- Limitations: H.264/AAC MPEG-TS only; SRT is IPv4-only and unencrypted; no
  per-session pipeline reset after a listener peer ends; no recording,
  forwarding, sender, hardware acceleration, IPC commands, or GUI; no malformed
  input/fuzz testing yet. See
  [ADR 0004](ADR/0004-gstreamer-receiver-pipeline.md).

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
| `transport.address` | IP address | `"0.0.0.0"` | Valid IPv4 or IPv6 address; a caller cannot use an unspecified address. The M3 SRT backend accepts IPv4 only and rejects IPv6 with a typed transport error |
| `transport.port` | integer | `9000` | 1–65535 |
| `transport.latency_ms` | integer | `120` | 20–8000 |
| `transport.connect_timeout_ms` | integer | `3000` | 100–60000; handshake timeout per caller attempt |
| `transport.peer_idle_timeout_ms` | integer | `5000` | 1000–60000; close the connection after this long without a peer packet |
| `transport.reconnect_initial_ms` | integer | `500` | 50–60000; delay before the first retry and base of the exponential backoff |
| `transport.reconnect_max_ms` | integer | `8000` | 50–60000; must be >= `transport.reconnect_initial_ms` |
| `transport.reconnect_max_attempts` | integer | `5` | 0–1000; total caller attempts including the first; `0` means unlimited |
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
