# ADR 0013 — Global directory: `directories` crate, `data_dir()` as root

- Status: Accepted (Phase 0)
- Date: 2026-12-28
- Supersedes: none

## Context

PLAN §5.1 resolves the global directory with the `directories`
crate and sketches it as `%APPDATA%\RustyHarness\` on Windows.
Phase 0 confirms the resolution strategy empirically.

## Spike evidence

`spikes/directories/` — `directories` 6.0.0 on this Windows
host:

```
ProjectDirs::from("", "", "RustyHarness")
  config_dir      = C:\Users\gene\AppData\Roaming\RustyHarness\config
  data_dir        = C:\Users\gene\AppData\Roaming\RustyHarness\data
  cache_dir       = C:\Users\gene\AppData\Local\RustyHarness\cache
ProjectDirs::from("", "RustyHarness", "RustyHarness")
  config_dir      = ...\RustyHarness\RustyHarness\config   (doubled — avoid)
```

`directories` 6 dropped the v5 `UserDataDirs` type; only
`ProjectDirs` and `UserDirs` exist.

## Decision

The single global root is
`ProjectDirs::from("", "", "RustyHarness").data_dir()`:

- Windows: `%APPDATA%\RustyHarness\data\`
- macOS: `~/Library/Application Support/RustyHarness/`
  (data and config dirs coincide there)
- Linux: `~/.local/share/RustyHarness/`

All PLAN §5.1 subpaths (`config.toml`, `skills/`, `context/`,
`extensions/`, `tools/`, `sessions/`, `checkpoints/`, `logs/`)
live under that root. This **deviates from the literal
`%APPDATA%\RustyHarness\` sketch** in PLAN §5.1 — `data_dir()`
inserts a `data` segment on Windows — because using
`config_dir()` instead would split `config.toml` from the rest
and the doubled-name variant is worse. PLAN §5.1 should be
read as "the directories-crate data dir", not as a literal
path. Phase 1 path helpers resolve this once, create
directories lazily, and surface resolution failure as a clear
error.

## Consequences

- Phase 1 tests assert the resolved root on the host OS and
  that subpaths are derived, never hard-coded.
- Dev-setup docs and Settings → Tools "Open tools folder"
  must use the resolved path, not a guessed `%APPDATA%` path.
