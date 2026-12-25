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

- Current state: **M0 complete; foundational M1 complete.** Do not start M2 or
  later work until the user authorizes it.
- Runtime language: Rust 1.98.1 (`rust-toolchain.toml`); `unsafe` is forbidden
  in the current crates.
- Keep the runtime independent of Tauri, Go, and C++ at this stage.
- Before finishing a change, run:

  ```bash
  cargo fmt --all -- --check
  cargo clippy --workspace --all-targets -- -D warnings
  cargo test --workspace
  cargo build --workspace
  ```

  If `cargo` is not on `PATH`, prepend `$HOME/.cargo/bin`.
- Never report a feature as complete only because it compiles.
- See `docs/ROADMAP.md`, `docs/ARCHITECTURE.md`, and `docs/LANGUAGES.md`.
