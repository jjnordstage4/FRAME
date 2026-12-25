# FRAME Protocol

This document covers the control protocol between FRAME components (desktop
interface, runtime, optional services) and notes the media transport boundary.

**Current status: no IPC is implemented in M1.** The runtime has no listening
socket or named pipe. The message names below are proposed and may change
before M8.

## Control plane: planned versioned IPC

- The desktop interface must not control GStreamer internals directly. It sends
  commands to the Rust runtime and receives events.
- Planned carriers: Unix domain sockets on Linux/macOS; Windows named pipes on
  Windows; one documented, versioned message format shared by all components.
- Every command is validated by the runtime before it runs.
- Local IPC must use appropriate access permissions (user-only). No
  unauthenticated remote control is exposed. Remote control, if added later,
  needs a separate security design.
- Version negotiation must be explicit; unknown or incompatible message versions
  are rejected.

## Proposed message names

These are proposed names, not a requirement to expose every command immediately:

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

## Minimum envelope (proposal)

Every message will carry a protocol version, a request or event identifier, a
typed payload, and a structured error on failure. Serialization format, exact
field names, and error codes will be fixed and documented before M8 starts.

## Security

- Never put stream keys or credentials in logs, status, or error messages.
- Restrict IPC permissions to the current user.
- Reject malformed, oversized, or unknown messages.
- Do not expose network IPC without authentication; this protocol is local-only
  by design.

## Media transport boundary

Network media uses SRT first, behind a transport abstraction in the Rust
runtime. SRT is not the control protocol: connection and statistics messages
are separate from media packets. Future transports may include RTP, UDP, TCP,
WebRTC, and RTMP/RTMPS, but only SRT is required for the MVP.
