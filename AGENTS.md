# AGENTS.md — FRAME

FRAME is one cross-platform application for sending and receiving media over a
network. Read this file before changing the repository. The master engineering
specification is the source of truth for scope, milestones, and constraints.

## Mandatory rules

1. FRAME is one application.
2. Never create separate Sender and Receiver products.
3. All application modes share the same runtime and media engine.
4. Rust owns the primary runtime.
5. GStreamer owns media processing.
6. C++ is used for justified native integrations.
7. Go is optional and must have a defined service responsibility.
8. TypeScript owns the desktop interface.
9. Python is primarily a development and testing tool.
10. Do not duplicate functionality across languages.
11. Do not add dependencies without justification.
12. Do not install operating-system packages without user approval.
13. Do not modify system configuration without user approval.
14. Do not delete existing user work.
15. Do not overwrite unrelated files.
16. Inspect the repository before modifying it.
17. Read AGENTS.md before beginning work.
18. Preserve existing working functionality.
19. Test all meaningful changes.
20. Inspect the final diff.
21. Never invent test results.
22. Never claim a benchmark succeeded without running it.
23. Never silently fall back from hardware acceleration.
24. Keep media queues bounded.
25. Keep the GUI outside the real-time media path.
26. Protect network credentials.
27. Use safe Rust by default.
28. Justify every unsafe block.
29. Document cross-language interfaces.
30. Do not prematurely implement future roadmap milestones.

## Working in this repository

- Current state: **M0, foundational M1, M2, M3, and the M4 receiver MVP are
  implemented.** M4 display/audio output ran with real sinks on macOS, but a
  human visual and audible check is still pending. Do not start M5 or later
  work until the user authorizes it.
- Runtime language: Rust 1.98.1 (`rust-toolchain.toml`).
- Unsafe policy: pure-Rust crates forbid `unsafe` with
  `#![forbid(unsafe_code)]`, including `crates/frame-media` (M4), which uses the
  safe `gstreamer` bindings. `frame-native` is the only crate allowed to contain
  unsafe FFI code. Every unsafe block must have a `// SAFETY:` comment;
  Clippy enforces this with `undocumented_unsafe_blocks = "deny"`.
- Language boundaries: C++ lives in `native/cpp` behind the versioned C ABI in
  `frame_native.h`; Go is an optional helper in `services/go/netprobe` reached
  only through `frame-ipc`; the TypeScript contract is
  `apps/desktop/src/contract.ts`. The Rust runtime must keep working without the
  Go component. The Tauri UI does not exist until M9. `crates/frame-transport`
  is a pure-Rust crate with a transport-neutral API and a pure-Rust SRT backend
  (`rsrt`); it contains no unsafe code. M4 wires it into the GStreamer receiver
  pipeline in `crates/frame-media`, which owns pipeline construction,
  decoding, output, and monitoring; `runtime/rust` exposes the M4 receiver with
  `frame-runtime --receive`.
- Build tools: GStreamer 1.14+ development files plus `pkg-config`/`pkgconf`
  are required to build the workspace, and GStreamer plugins from base, good,
  bad, and libav are required to run the receiver tests and
  `frame-runtime --receive`. CI installs GStreamer on the ephemeral Linux,
  macOS, and Windows runners. On this machine, the project-local GStreamer
  1.26.11 and `pkgconf` live in the gitignored `.toolchains` directory; run
  `source .toolchains/gst-env.sh` before Cargo/GStreamer commands. The script
  uses `DYLD_FALLBACK_LIBRARY_PATH` (not `DYLD_LIBRARY_PATH`), which keeps
  system and MacPorts tools such as `git` working; keep it that way. Do not
  install operating-system packages on the host without user approval.
- Optional tools: Go 1.27+ is needed only for the optional Go helper and its
  Rust/Go communication test. Node.js 24+ is needed only for the TypeScript
  contract test. FFmpeg with libsrt is optional and used by ignored
  interoperability tests in `frame-transport` and by manual receiver tests.
- Before finishing a change, run:

  ```bash
  cargo fmt --all -- --check
  cargo clippy --workspace --all-targets -- -D warnings
  cargo test --workspace
  cargo build --workspace --all-targets
  ```

  Also run, when the tools are available:

  ```bash
  (cd services/go/netprobe && go test ./...)
  node --test apps/desktop/test/contract.test.ts
  ```

  If `cargo` is not on `PATH`, prepend `$HOME/.cargo/bin`. For this machine's
  project-local toolchains, `source .toolchains/gst-env.sh` adds Cargo, Go,
  GStreamer, and `pkgconf` to `PATH` and sets the GStreamer environment.
- M4 display/audio verification: automated tests use `ReceiverOutput::Null`.
  The real output path was exercised on macOS with `autovideosink` (selected
  `glimagesink`) and `autoaudiosink` (selected `osxaudiosink`), but do not claim
  pixel or sound verification without human confirmation. The macOS CLI GL
  sink warns about `NSApplication` on the main thread until the desktop shell
  (M9) owns the event loop.
- Never report a feature as complete only because it compiles.
- See `docs/ROADMAP.md`, `docs/ARCHITECTURE.md`, `docs/LANGUAGES.md`, and
  `docs/PROTOCOL.md`.
