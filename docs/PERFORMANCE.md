# FRAME Performance

Performance claims must be measured, not assumed. **No performance benchmark has
been run as of M3.** There are no media pipelines yet. `frame-transport`
exposes SRT statistics (packets/bytes sent and received, retransmissions,
sender/receiver drops, receive loss, RTT, RTT variance, and negotiated TSBPD
latency) for later measurements, but no throughput or latency numbers have
been measured; do not quote any.

## Initial targets (goals, not guarantees)

| Target | Scope |
| --- | --- |
| 1080p60 | Capable systems |
| 720p30 | Practical low-resource testing target |
| 480p30 | Fallback testing profile |
| Bounded memory | All modes, long-running sessions |
| Low idle CPU | No active media work |
| Minimal frame copies | Capture to encode to transport path |
| Stable long connections | Reconnects without leaking resources |

A sub-100 ms glass-to-glass target may be explored on suitable hardware and
networks. It must never be advertised as guaranteed.

## Hardware acceleration policy

- Discover capabilities at runtime. Potential backends: VideoToolbox, Media
  Foundation, NVENC, VA-API, and other GStreamer hardware elements.
- A listed encoder does not prove it works. A backend is available only after
  successful initialization and a successful test operation.
- On failure: report the exact error, identify the backend, offer an explicit
  fallback when available and allowed, and never silently pretend hardware
  acceleration is active.

## Measurements to collect (from M4 onward)

Resource: CPU usage, memory usage, encoder and decoder utilization where
exposed, frames received, displayed, and dropped, encoding bitrate, network
bitrate, connection latency, jitter, packet loss where exposed, pipeline state,
and reconnection count. Never invent measurements the platform cannot provide.

Latency: capture, encoding, network, receiver buffering, decoding, and display.

Tests: CPU, GPU, memory, throughput, latency, jitter, frame drops,
encoder/decoder performance, long-duration stability, reconnections, malformed
input, device removal, and resource exhaustion. Results must be reproducible and
include hardware, OS, build profile, and settings.
