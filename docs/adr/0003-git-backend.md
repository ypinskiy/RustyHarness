# ADR 0003 — Git backend: `git2` (vendored libgit2)

- Status: Accepted (Phase 0)
- Date: 2026-12-28
- Supersedes: none

## Context

PLAN §2 / §4 (git crate) recommends `git2`, with shelling out to
the `git` CLI as fallback if vendored libgit2 fails or is painful
on Windows. Phase 0 was to try building a `git2` crate on this
host.

## Spike evidence

`spikes/git2/` — `git2 = { version = "0.20", features =
["vendored-libgit2", "https"] }`, built via `spikes/run.cmd`
(VS 2022 BuildTools `vcvars64.bat` so `cl.exe` is on PATH):

- Compiled cleanly in ~20s (git2 0.20.4, vendored libgit2 built
  from source by `cc` — no system libgit2, no CMake needed).
- Runtime check passed: `Repository::init` → write file → stage →
  commit → `statuses` empty → HEAD matches commit oid.

## Decision

**Use `git2` with `vendored-libgit2` as the sole git backend** for
status, diff, branch/ahead-behind, and checkpoint patch capture.
The `git` crate still exposes a trait (PLAN Phase 8) so a CLI
backend remains possible, but no CLI fallback is built in v1 —
the spike removed the reason for one. End users do not need
`git` installed for RustyHarness git features.

## Consequences

- Windows builds need an MSVC toolchain (already required by
  Tauri); CI must install it before `cargo test`.
- `https` feature is enabled for future fetch support; it adds
  OpenSSL-linked code but vendored builds avoid a system OpenSSL.
  Re-evaluate if build time becomes a problem in Phase 8.
- Ahead/behind is computed from local refs only (no network fetch
  in v1, PLAN §3.10 is read-only).
- If a future libgit2 capability gap appears (e.g. a diff feature
  git2 lacks), add a narrow CLI fallback behind the trait rather
  than switching backends wholesale.
