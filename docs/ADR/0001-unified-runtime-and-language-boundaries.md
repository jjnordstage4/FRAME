# ADR 0001: One Runtime, One Application, Defined Language Boundaries

- Status: Accepted
- Date: 2026-12-24

## Context

FRAME must capture, transmit, receive, decode, display, record, and forward
media over a network on Linux, Windows, and macOS. It must run on powerful
computers and resource-constrained hardware. Sender and Receiver are modes of
the same product, and a headless mode must use the same runtime and media
engine. The specification lists multiple languages and a long-term directory
layout.

## Decision

1. FRAME is a single application. All modes share one Rust runtime and one
   GStreamer media engine.
2. Rust owns the runtime: lifecycle, configuration, state, IPC, logging, errors,
   and orchestration. Safe Rust is the default; current crates forbid unsafe.
3. GStreamer owns media processing. No codec is implemented from scratch.
4. C++ is used only for justified native integrations behind a stable C ABI. Go
   is optional and stays outside the critical media path. TypeScript owns the
   Tauri interface and never touches real-time media processing.
5. SRT is the first transport behind a transport abstraction.
6. The workspace starts with the smallest useful code: `frame-core` (runtime
   library) and `frame-runtime` (GUI-independent binary). Empty crates and
   directories from the long-term layout are not created in advance.
7. M1 adds only these dependencies: `serde`, `toml`, `thiserror`, `tracing`,
   `tracing-subscriber`, `clap`, and `serde_json` for tests. Async runtimes are
   not added until a milestone needs them.

## Consequences

- One runtime can serve the desktop interface, headless control, and future IPC
  without duplicating behavior.
- Language boundaries are explicit, so integration code is added only when a
  real component needs it.
- The directory layout grows by milestone rather than matching the full diagram
  at once.
- Rust and GStreamer requirements stay separated: M0/M1 builds need only a Rust
  toolchain, so the foundation can be verified on machines without GStreamer
  installed.
- Deferred work (C++, Go, Tauri, SRT, GStreamer) is visible in the roadmap and
  is not implied complete by this foundation.
