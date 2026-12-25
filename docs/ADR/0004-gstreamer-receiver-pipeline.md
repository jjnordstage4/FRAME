# ADR 0004: GStreamer Receiver Pipeline

- Status: Accepted
- Date: 2026-12-24

## Context

M4 requires a receiver MVP: SRT input, MPEG-TS demux, H.264/audio parsing and
decoding, video display, audio playback, monitoring, graceful shutdown, and
validation with real display and audio output. The specification assigns all
media processing to GStreamer and keeps the Rust runtime in control of
lifecycle, configuration, queues, errors, and monitoring. M3 already provides
a transport-neutral SRT listener/caller library (`frame-transport` on `rsrt`),
including reconnection and statistics.

The development host had no GStreamer, pkg-config, or Homebrew, and installing
operating-system packages on the host requires user approval. Official
GStreamer binary packages can be extracted into a project-local directory
without changing system configuration, and CI can install GStreamer on
ephemeral runners.

## Decision

1. **Add `crates/frame-media` using `gstreamer` 0.25 and `gstreamer-app` 0.25.**
   These are the safe Rust bindings for GStreamer; the crate forbids `unsafe`.
   The bindings support GStreamer 1.14 and newer; the workspace was built and
   tested locally with the official GStreamer 1.26.11 runtime and development
   packages. CI installs GStreamer on Ubuntu, macOS, and Windows runners.
2. **Keep SRT on the `frame-transport` abstraction.** Do not use GStreamer
   `srtsrc` for the receiver. A dedicated thread runs a current-thread tokio
   runtime and the M3 listener or reconnecting caller, so reconnection policy,
   latency, idle timeout, error mapping, and statistics stay in one backend.
   Payloads move through a bounded tokio channel (capacity 64) to a feeder
   thread that pushes them into a live `appsrc` (`is-live=true`,
   `format=time`, `do-timestamp=true`, `block=true`, max 2,000,000 bytes and
   2 s). Backpressure from GStreamer slows the transport instead of growing
   memory.
3. **Pipeline shape.** `appsrc` (`video/mpegts`, `systemstream=true`) feeds
   `tsdemux`. Dynamic pads are linked by caps:

   ```text
   SRT (frame-transport) -> bounded channel -> appsrc -> tsdemux
     video/x-h264 -> queue (bounded) -> h264parse -> decoder -> videoconvert -> video sink
     audio/mpeg (AAC) -> queue (bounded) -> aacparse -> decoder -> audioconvert -> audioresample -> audio sink
     other pads, or audio when audio.enabled=false -> fakesink drain
   ```

   Video decoder candidates are `avdec_h264`, `vtdec`, then `openh264dec`;
   audio candidates are `avdec_aac` then `faad`. Each branch queue is bounded
   at 64 buffers, 2,000,000 bytes, and 1 s. Required elements are checked before
   the pipeline is built, with typed `MediaError::MissingElement` on failure.
4. **Outputs.** `ReceiverOutput::DisplayAndAudio` uses `autovideosink` and
   `autoaudiosink`. `ReceiverOutput::Null` uses `fakesink` for headless runs and
   automated tests. `frame-runtime --receive` chooses `Null` when the runtime is
   headless and `DisplayAndAudio` otherwise. On macOS the raw CLI pipeline with
   `autovideosink` selects `glimagesink`, which emits a warning that
   `NSApplication` should run on the main thread for correct behavior; the GL
   sink still initialized and consumed frames. `osxvideosink` was tried as a
   fallback, but a bare pipeline without `prepare-xwindow-id` handling stalled,
   so it is not used. Proper window and event-loop ownership belongs to the
   desktop shell (M9) and platform validation (M10).
5. **Monitoring.** `ReceiverStats` is a serializable snapshot with decoded video
   frame count, audio buffer count, decoded width/height, sample rate and
   channels, a `TransportStats` snapshot, EOS flag, and first error string.
   Pad probes on decoder source pads count buffers and read negotiated caps.
   The pipeline bus is drained for errors, EOS, and warnings. `frame-runtime
   --receive` prints a status line each second.
6. **Lifecycle and shutdown.** `ReceiverPipeline::new` validates transport
   settings and elements; `start` sets the pipeline to `Playing` and launches
   the feeder and transport threads; `stats` drains the bus and returns a
   snapshot; `stop` signals a watch channel, waits up to 800 ms for worker
   threads, drains EOS up to 800 ms, sets the pipeline to `Null`, and joins
   threads; `Drop` stops a running pipeline. `MediaError` covers initialization,
   missing elements, pipeline, state, transport, already running, not running,
   and thread failures. A listener stays active after a caller ends and waits
   for the next caller; a caller uses `connect_with_reconnect` and reconnects
   after a drop. The transport error is recorded and stops the runtime loop.
7. **Runtime CLI.** Add `--receive` to `frame-runtime`. It rejects configured
   `runtime.mode = "sender"` (even when `--headless` is set), accepts receiver,
   combined, and headless roles, and stops gracefully on Ctrl+C. `--check` and
   the default no-media run are unchanged. `probe_capabilities` checks
   GStreamer initialization and required receiver elements for the selected
   output mode and binds an ephemeral SRT listener on `127.0.0.1:0`; the runtime
   reports `media_engine` and `srt_transport` as `available` only when those
   probes succeed. The static `CapabilityReport::current()` remains
   conservative.
8. **Tests.** `receiver_2s.ts` is a 2-second, 85,728-byte synthetic MPEG-TS
   fixture (H.264 320x180 30 fps plus 48 kHz mono AAC) generated with FFmpeg.
   Integration tests use real loopback SRT connections to verify decoding via a
   receiver listener and via a retrying receiver caller, assert video frames,
   audio buffers, dimensions, sample rate, channels, transport bytes, and no
   error, and cover IPv6 rejection, capability probing, and invalid lifecycle
   transitions. Tests use `ReceiverOutput::Null` so CI needs no display or audio
   device. Locally, FFmpeg/libsrt sent live synthetic streams to
   `frame-runtime --receive` for both null and display/audio output; the real
   sinks received media and Ctrl+C stopped cleanly, but the display and sound
   are not objectively verified by automated tests.
9. **Build and CI.** GStreamer development and runtime packages plus base,
   good, bad, and libav plugins are installed on CI: Ubuntu via apt
   (`libgstreamer1.0-dev`, `libgstreamer-plugins-base1.0-dev`,
   `gstreamer1.0-plugins-{base,good,bad}`, `gstreamer1.0-libav`), macOS via
   `brew install gstreamer`, and Windows via the official GStreamer 1.26.11
   MSVC x86_64 runtime and development MSIs with `pkg-config.exe` and
   `GSTREAMER_1_0_ROOT_MSVC_X86_64` set. Local verification used the official
   1.26.11 runtime/devel packages extracted under gitignored `.toolchains` with
   a locally built `pkgconf`; no host OS packages were installed.

## Limitations

- Only H.264 video and AAC audio in MPEG-TS are handled. Other streams are
  drained; audio is decoded only when `audio.enabled` is true.
- SRT remains IPv4-only, unencrypted, and without stream ID or access control.
- The listener waits for the next caller without resetting the pipeline or
  display session after a caller ends; the caller reconnects on its own.
- No recording, forwarding, sender, hardware acceleration, runtime IPC, or GUI
  exists yet. Software decoders are used unless `vtdec` is present and chosen;
  no hardware acceleration is claimed.
- Automated tests use null sinks. Real display/audio output was exercised only
  on the macOS development host; the macOS CLI GL sink warns about
  `NSApplication` on the main thread, and human visual/audible confirmation is
  pending. Cross-platform real output validation is M10.
- Malformed input, long-duration stability, fuzzing, and resource exhaustion
  are not tested yet; hostile-stream hardening is planned for M11.

## Consequences

- The workspace now requires GStreamer development files and plugins to build
  and test; CI adds one install step per OS. The pure-Rust SRT transport and
  core crates remain GStreamer-free.
- The receiver shares one runtime and one media engine with future sender,
  combined, and headless modes; M5 reuses the same crates and conventions.
- Bounded queues, typed errors, capability probing, and graceful shutdown are
  in place for later pipeline supervision and IPC commands.
