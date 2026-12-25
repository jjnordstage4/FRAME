# ADR 0003: SRT Transport Implementation

- Status: Accepted
- Date: 2026-12-24

## Context

M3 requires reliable SRT caller/listener connectivity independent of the GUI:
connection lifecycle, reconnect strategy, disconnect handling, typed error
reporting, latency configuration, stream statistics, input validation, and
integration tests over real network connections with actual payload flow. The
specification requires SRT to sit behind a transport abstraction instead of
tying the application to SRT-specific APIs.

The development host has no libsrt, GStreamer, pkg-config, or Homebrew, and
operating-system packages must not be installed without user approval. CI runs
on Linux, macOS, and Windows; native libraries would add build and packaging
dependencies before the media engine (M4/M5) needs GStreamer.

## Decision

1. **Pure-Rust SRT backend.** Use `rsrt` 0.4 (MIT OR Apache-2.0), a pure-Rust
   SRT implementation with caller/listener modes, live mode, TSBPD latency,
   timeouts, and protocol statistics. It interoperates with libsrt 1.4.4 and
   needs no C/C++ library, pkg-config, or OS package. It uses tokio.
2. **Transport abstraction.** Add `crates/frame-transport` with
   `#![forbid(unsafe_code)]` and a transport-neutral public surface:
   `TransportSettings` (initially `Srt(SrtSettings)`), `TransportListener`
   (`bind`, `local_addr`, `accept`), `TransportConnection` (`connect`,
   `connect_with_reconnect`, `peer_addr`, `state`, `max_payload`, `stats`,
   `send`, `recv`, `close`), `ConnectionState`, `ReconnectPolicy`,
   `TransportStats`, and `TransportError`. New transports add enum variants and
   backend modules without changing runtime-facing APIs.
3. **Async runtime scope.** Add `tokio` only to `frame-transport`, with the
   `macros`, `rt`, `rt-multi-thread`, `sync`, and `time` features. `frame-core`
   stays synchronous and async-free.
4. **Configuration.** Extend `frame_core::transport` with validated
   `connect_timeout_ms` (100–60000, default 3000), `peer_idle_timeout_ms`
   (1000–60000, default 5000), `reconnect_initial_ms` and `reconnect_max_ms`
   (50–60000, default 500 and 8000, max >= initial), and
   `reconnect_max_attempts` (0–1000, default 5, `0` unlimited).
   `SrtSettings::from_transport_config` converts them and rejects IPv6 with
   `TransportError::UnsupportedAddressFamily`.
5. **Lifecycle and reconnection.** A connection starts `Connected`; clean
   peer shutdown makes `recv` return `Ok(None)` and moves state to
   `Disconnected`; closed errors map to `Disconnected` and other I/O errors to
   `Failed`; `close` performs a graceful SRT shutdown. `connect_with_reconnect`
   retries with delay `min(initial * 2^(attempt - 1), max)`, reports attempts
   used, and returns `ReconnectExhausted` after the last allowed attempt.
   After an established connection drops, the caller invokes
   `connect_with_reconnect` again; automatic background reconnection waits for
   pipeline supervision in M4/M5.
6. **Validation and statistics.** `SrtSettings::validate` checks timeouts,
   caller port, and reconnect bounds; `send` rejects payloads above the SRT
   maximum (1456 bytes at MSS 1500) before I/O. `TransportStats` maps SRT
   counters for packets/bytes, retransmissions, drops, loss, RTT, and
   negotiated latency. Logs contain addresses, states, counts, and errors, not
   payload content.
7. **Tests.** Unit tests cover conversion, validation, backoff schedule, and
   IPv6 rejection. Integration tests open real loopback SRT connections and
   verify bidirectional payload flow (20 x 1316-byte MPEG-TS-sized messages)
   with byte-for-byte checks and statistics, connect timeout, retry until a
   listener starts, reconnect after peer close, retry exhaustion, bind failure,
   and role mismatch. Two ignored tests stream real MPEG-TS video between FRAME
   and FFmpeg/libsrt in both directions and pass locally when `FRAME_FFMPEG`
   points to an FFmpeg build with libsrt.

## Limitations

- `rsrt` is IPv4-only and live-mode only. IPv6 config is accepted by the
  generic schema but rejected by the SRT backend with a typed error.
- No passphrase encryption, access control, or stream ID configuration yet;
  M3 traffic is unencrypted.
- The transport is not wired into `frame-runtime`, GStreamer pipelines, or IPC.
- Reconnect after an established disconnect is a caller action; no supervisor
  task exists yet.

## Consequences

- M3 adds no native libsrt/GStreamer dependency and no OS package requirement;
  the workspace builds with the existing Rust and C++ toolchains.
- `rsrt` pulls cryptography crates (AES, SHA, HMAC, PBKDF2, `zeroize`)
  transitively even though encryption is not exposed yet; this is accepted for
  now and the dependency surface stays inside `frame-transport`.
- Async I/O enters the Rust runtime layer earlier than the GStreamer
  milestones, limited to `frame-transport`; typed errors remain the rule.
- When M4/M5 integrates GStreamer `srtsrc`/`srtsink` or adds encrypted or IPv6
  SRT, keep runtime code on the `frame-transport` abstraction or replace this
  ADR with a superseding decision and new interop tests.
