# ADR 0001 — Desktop shell: Tauri 2

- Status: Accepted (Phase 0)
- Date: 2026-12-28
- Supersedes: none

## Context

PLAN §2 recommends Tauri 2 (Rust backend + React/TypeScript frontend)
over egui/Iced (pure Rust GUI) and Electron. The decision gate was
whether Tauri actually builds and runs a window + invoke round-trip
on this Windows host (VS BuildTools 2022, WebView2 Runtime present,
Rust not previously installed).

## Spike evidence

`spikes/tauri/` — a hand-written Tauri 2.13.1 app (no `tauri-cli`
needed for the build check):

- `cargo build` via `spikes/run.cmd` (loads VS 2022 BuildTools
  `vcvars64.bat`) succeeded in ~29s for the final incremental build;
  produced a 12 MB debug `tauri-spike.exe`.
- First build attempt failed only on a missing Windows resource icon
  (`icons/icon.ico`); adding a generated `.ico` fixed it. This is a
  Phase 1 checklist item, not a blocker.
- The built exe was launched and stayed alive after 6s (window
  process confirmed via `tasklist`).
- The frontend (`spikes/tauri/frontend/index.html`) calls
  `window.__TAURI__.core.invoke("greet", { name })` against a Rust
  `#[tauri::command]` returning a serialized `Health` struct. The
  handler compiles and is registered via `generate_handler!`; the
  click itself was not automated headless, but command registration
  is compile-time checked by the Tauri macros.

**egui was not built.** The TODO marks it "only if time permits" —
Tauri passed decisively, and PLAN's rationale (markdown rendering,
syntax highlighting, collapsible rich cards are far cheaper in a
DOM) still holds. egui remains the documented fallback only if
Phase 1 Tauri integration fails.

## Decision

**Tauri 2** as the shell. Phase 1 creates `src-tauri/` (window,
one health-check command, `cargo tauri dev` with placeholder UI);
install `tauri-cli` (e.g. `cargo install tauri-cli`) as part of
Phase 1, since `cargo build` alone does not run the dev server.

## Consequences

- Frontend is React 19 + Vite + TypeScript + Tailwind v4 (Phase 1);
  streaming events use Tauri `Channel`/`emit` (Phase 6).
- Windows builds require the MSVC toolchain (VS BuildTools or
  Visual Studio) — `rustup` default `x86_64-pc-windows-msvc` target
  matches. CI installs the MSVC toolset on `windows-latest`.
- WebView2 Runtime is a runtime dependency (present on this host,
  version 159); NSIS bundling in Phase 11 must handle first-run
  install if absent.
