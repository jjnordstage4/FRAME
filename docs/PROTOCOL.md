# FRAME Protocol

This document defines FRAME's control protocol version 1 (IPC schema), the error
reporting conventions, and the media transport boundary.

**Status**

- Protocol v1 is defined in `crates/frame-ipc/src/protocol.rs`. Matching
  TypeScript types are in `apps/desktop/src/contract.ts`; Go wire types are in
  `services/go/netprobe/main.go`.
- The optional Go helper `frame-netprobe` implements v1 over stdio and is tested
  from Rust. See `native/cpp` and `frame-native` for the Rust/C++ boundary.
- The desktop-to-runtime transport (Unix domain socket on Linux/macOS, Windows
  named pipe on Windows) is not implemented yet; it is planned for M8. No
  runtime command below is reachable over IPC yet.
- Media transport (M3/M4): `frame-transport` provides the transport-neutral
  listener/connection API and the SRT backend; `frame-media` and
  `frame-runtime --receive` use it for the receiver media pipeline. SRT is not
  the control protocol and has no IPC messages yet. Monitoring is local for now
  (`ReceiverStats`, printed by `frame-runtime --receive`); no stats event is
  emitted over IPC yet.

## Wire format

- UTF-8 JSON (RFC 8259), one JSON object per line (JSON Lines), with no extra
  bytes between messages. A line is one complete request, response, or event.
- All field names use snake_case.
- Every command, response, and event carries `protocol_version`. Version 1 is
  the current version. A receiver that sees another version rejects the message
  with error code `unsupported_protocol_version`.
- Requests and responses are correlated by `id`, an unsigned 32-bit integer
  chosen by the caller and echoed in the response. The Rust and Go clients start
  at 1. `id` 0 appears only when an incoming line could not be parsed as a
  request.
- Numbers must be finite JSON numbers. Booleans, strings, arrays, objects, and
  `null` follow the field definitions below.
- Unknown fields are ignored for forward compatibility unless a field is a
  parameter whose value is invalid.

## Message envelopes

### Command

```json
{"protocol_version":1,"id":42,"method":"runtime.status","params":{}}
```

| Field | Type | Required | Meaning |
| --- | --- | --- | --- |
| `protocol_version` | integer | yes | Must be `1` |
| `id` | integer (u32) | yes | Correlates the response |
| `method` | string | yes | Dotted command name |
| `params` | object | no | Command parameters; defaults to `null` when omitted |

### Success response

```json
{"protocol_version":1,"id":42,"ok":true,"result":{"state":"running","mode":"receiver","headless":false,"version":"0.1.0"}}
```

### Error response

```json
{"protocol_version":1,"id":42,"ok":false,"error":{"code":"not_running","message":"runtime is not running"}}
```

| Field | Type | Required | Meaning |
| --- | --- | --- | --- |
| `protocol_version` | integer | yes | Must be `1` |
| `id` | integer (u32) | yes | Echo of the request id |
| `ok` | boolean | yes | `true` for success, `false` for failure |
| `result` | any JSON | when `ok` is `true` | Command result |
| `error` | object | when `ok` is `false` | `{ "code": string, "message": string }` |

A successful response never carries `error`; an error response never carries
`result`.

### Event

Events are unsolicited messages from a runtime to an interface or service:

```json
{"protocol_version":1,"event":"runtime.state_changed","payload":{"status":{"state":"running","mode":"receiver","headless":false,"version":"0.1.0"}}}
```

| Field | Type | Required | Meaning |
| --- | --- | --- | --- |
| `protocol_version` | integer | yes | Must be `1` |
| `event` | string | yes | Dotted event name |
| `payload` | any JSON | yes | Event payload |

Proposed event names (not yet emitted by any transport):

| Event | Payload |
| --- | --- |
| `runtime.state_changed` | `{ "status": RuntimeStatus }` |
| `stats.snapshot` | Statistics snapshot; proposed. M4 defines the internal Rust `ReceiverStats` snapshot (`video_frames`, `audio_buffers`, `video_width`, `video_height`, `audio_sample_rate`, `audio_channels`, `transport`, `eos`, `error`); it is not yet emitted over IPC. |
| `runtime.error` | `{ "code": string, "message": string }` |

`RuntimeStatus` serializes as `{ "state": "created" | "running" | "stopped",
"mode": "sender" | "receiver" | "combined" | "headless", "headless": boolean,
"version": string }`. `CapabilityReport` serializes as `{ "runtime_version":
string, "modes": ApplicationMode[], "media_engine": "available" |
"not_implemented", "srt_transport": "available" | "not_implemented",
"hardware_acceleration": "available" | "not_implemented" }`. `frame-runtime`
reports `media_engine` and `srt_transport` as `available` only when its local
GStreamer element probe and SRT loopback listener bind succeed; otherwise the
conservative `not_implemented` value remains.

## Error reporting conventions

- `error.code` is a stable snake_case identifier. Clients must handle unknown
  codes generically and must not crash.
- `error.message` is human-readable English for diagnostics. It must never
  contain stream keys, passwords, tokens, or other secrets.
- Errors must not include a `result`.
- Unknown methods, unknown versions, malformed JSON, and invalid parameter
  values all return an error response; the service does not close the
  connection for a bad request.
- Internal failures return `internal_error` without leaking stack traces or
  secret values.

| Code | Meaning |
| --- | --- |
| `unsupported_protocol_version` | `protocol_version` is not supported by this service |
| `invalid_json` | The request line was not valid JSON |
| `invalid_request` | A required request field was missing or malformed |
| `unknown_method` | The method is not supported by this service |
| `invalid_params` | A parameter was missing, malformed, or outside accepted bounds |
| `already_running` | Reserved for runtime start when already running |
| `not_running` | Reserved for runtime stop when not running |
| `config_invalid` | Reserved for configuration validation failures |
| `internal_error` | The service failed for an internal reason |

## Implemented helper methods (frame-netprobe)

The optional Go helper `frame-netprobe` speaks v1 on stdin/stdout. It ignores
blank lines, reads at most 1 MiB per line, writes one response per request, and
exits when stdin closes.

### `netprobe.ping`

Request params: `{ "nonce": string }`.

Result: `{ "nonce": string, "service": "frame-netprobe", "version": "0.1.0" }`.
The nonce is echoed unchanged.

### `netprobe.tcp_check`

Request params:

| Field | Type | Required | Bounds |
| --- | --- | --- | --- |
| `address` | string | yes | Non-empty host name or IP address; no NUL, CR, or LF |
| `port` | integer | yes | 1–65535 |
| `timeout_ms` | integer | no | 1–10000; default 1000 |

Result: `{ "reachable": boolean, "error"?: string }`. When the TCP connection
completes, `reachable` is `true` and `error` is omitted. When it fails,
`reachable` is `false` and `error` describes the dial failure.

Example:

```json
{"protocol_version":1,"id":2,"method":"netprobe.tcp_check","params":{"address":"127.0.0.1","port":9000,"timeout_ms":1000}}
{"protocol_version":1,"id":2,"ok":true,"result":{"reachable":true}}
```

## Proposed runtime commands

These names come from the project specification. None are implemented over IPC
yet; M8 will add the runtime transport and handlers:

```text
runtime.start
runtime.stop
runtime.status

mode.set
sender.start
sender.stop

receiver.start
receiver.stop

connection.connect
connection.disconnect

device.list
device.select

encoder.list
encoder.select

stats.subscribe
config.get
config.update
```

## Framing and limits

- `frame-netprobe` transport: stdin/stdout, JSON Lines, 1 MiB maximum line.
  Standard error is used only for fatal helper diagnostics.
- Planned runtime IPC transport (M8): Unix domain sockets on Linux/macOS and
  Windows named pipes on Windows, user-only permissions, same JSON Lines
  envelopes. Never expose the control protocol on a network interface without a
  separate authenticated design.
- Malformed, oversized, or unknown messages must be rejected with an error
  response or safely closed; they must never crash a service.

## Security

- Never put stream keys, credentials, or tokens in logs, status, events, or
  error messages. Ordinary configuration has no secret fields; sensitive values
  need a separate protected store.
- Restrict local IPC permissions to the current user.
- Validate every command and parameter before acting on it; enforce message size
  limits.
- Do not expose unauthenticated remote control. Remote control, if added later,
  needs a separate security design.
- `frame-netprobe` opens outbound TCP connections only to the target requested
  by its caller, with a bounded timeout, and listens on no socket.

## Media transport boundary

Network media uses SRT first, behind the transport abstraction in
`crates/frame-transport` (M3). The abstraction exposes transport-neutral
`TransportSettings`, `TransportListener`, and `TransportConnection` APIs plus
shared state, reconnect, statistics, and error types; SRT is the only backend
so far. The SRT backend is live-mode, IPv4-only, and currently unencrypted.
M4 connects it to `crates/frame-media` and the `frame-runtime --receive` CLI
path: SRT payloads feed GStreamer `appsrc` -> `tsdemux` -> H.264/AAC decode ->
display/audio (or null sinks). It is not connected to IPC commands yet; the
only control surface is CLI flags and TOML configuration. SRT is not the
control protocol: connection and statistics messages are separate from media
packets. `ReceiverStats` is a local Rust snapshot (serializable, not yet an IPC
event). Future transports may include RTP, UDP, TCP, WebRTC, and RTMP/RTMPS,
but only SRT is required for the MVP. Sending media (M5) is not implemented.

## Related decisions

- [ADR 0001](ADR/0001-unified-runtime-and-language-boundaries.md) — one runtime,
  one application, language boundaries.
- [ADR 0002](ADR/0002-cross-language-integration-foundations.md) — C ABI,
  versioned JSON Lines IPC, optional Go helper, TypeScript contract.
- [ADR 0003](ADR/0003-srt-transport-implementation.md) — transport-neutral
  abstraction and pure-Rust SRT backend (`rsrt`), limitations.
- [ADR 0004](ADR/0004-gstreamer-receiver-pipeline.md) — GStreamer receiver
  pipeline, bounded queues, output modes, runtime `--receive`, limitations.
