# ADR 0002: Cross-Language Integration Foundations

- Status: Accepted
- Date: 2026-12-24
- Amends: the unsafe-code policy and dependency notes in ADR 0001

## Context

M2 must establish verified integration boundaries between Rust and C++, Rust
and Go, and Rust and TypeScript before any media features are built. The
specification requires a minimal C ABI with ownership rules, a versioned IPC
schema with a small optional Go utility, and a frontend command/event contract
with defined serialization and error conventions. It also forbids unnecessary
processes and abstractions.

The M1 host has no Go toolchain, and GStreamer is not needed until later
milestones. The optional Go part must still be buildable and testable.

## Decision

1. **Rust/C++ boundary:** add a minimal C++ component in `native/cpp` behind C
   ABI v1 in `frame_native.h`. It exposes the ABI version, a static backend
   name, and an opaque `FrameNativeContext` handle with create, read, and
   destroy functions. Ownership rules are written in the header: the name is a
   borrowed static string; the handle is owned by the caller and destroyed once;
   no Rust pointers go to C++; no exceptions cross the boundary.
2. **Safe Rust wrapper:** add `crates/frame-native`, which compiles the C++
   file with `cc` (C++17) in a build script and is the only crate allowed to
   contain unsafe code. Pure-Rust crates keep `#![forbid(unsafe_code)]`. The
   workspace denies `unsafe_op_in_unsafe_fn` and
   `clippy::undocumented_unsafe_blocks`; every unsafe block has a `// SAFETY:`
   comment. The wrapper checks the ABI version, maps null handles to
   `NativeError`, and destroys the handle in `Drop`. `frame-runtime` probes the
   native component at startup.
3. **IPC schema:** define protocol version 1 in `crates/frame-ipc` as UTF-8
   JSON Lines with snake_case fields: command and response envelopes with
   `protocol_version`, `id`, and typed results or structured errors, plus an
   event envelope. Error codes are stable snake_case identifiers; messages carry
   no secrets.
4. **Optional Go helper:** add `services/go/netprobe`, a standard-library-only
   Go 1.22+ command that implements v1 over stdin/stdout with
   `netprobe.ping` and `netprobe.tcp_check`. `frame-ipc::GoNetprobe` supervises
   the process and validates responses. The helper is optional: `frame-runtime`
   does not depend on Go or `frame-ipc`, and the Rust/Go integration test skips
   with a message when Go is not installed. Go is never placed in the
   real-time media path.
5. **TypeScript contract:** add type-only contract definitions in
   `apps/desktop/src/contract.ts` with a test that runs on the Node.js 24
   built-in test runner and type stripping. No Tauri UI or npm dependency is
   added before M9. Field names, response shapes, error codes, and proposed
   command/event names match `docs/PROTOCOL.md`.
6. **Dependencies:** add only the `cc` build-dependency (compiles the C++ file
   with the platform compiler). `frame-ipc` and `frame-native` use crates
   already in the workspace (`serde`, `serde_json`, `thiserror`). The Go helper
   uses only the standard library; the TypeScript test uses only Node.js
   built-ins. No async runtime or networking library is added.

## Consequences

- Real native code is compiled, linked, and called from Rust on Linux, macOS,
  and Windows in CI, with a clear extension point for future capture and
  hardware-acceleration modules.
- The unsafe surface is small, localized, and documented. Future FFI crates
  must follow the same rules or add a superseding ADR.
- One wire schema and one error convention are shared by Rust, Go, and the
  future Tauri frontend, which avoids redefining message formats per language.
- Building the Rust workspace now requires a C++17 compiler. Go and Node.js
  remain optional developer tools for their respective tests.
- Runtime IPC transport, authentication, and permissions remain future work
  (M8); this ADR defines only the schema and the optional helper transport.
