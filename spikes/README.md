# Phase 0 spikes

Throwaway, standalone crates proving dependency choices before Phase 1.
They are **not** workspace members and have no dependency on the app.
Build/run them through `run.cmd` (loads VS 2022 BuildTools `vcvars64.bat`
so `cl.exe` is on PATH for the MSVC target):

```bat
spikes\run.cmd cargo run --manifest-path spikes\directories\Cargo.toml
spikes\run.cmd cargo run --manifest-path spikes\keyring\Cargo.toml -- set
spikes\run.cmd cargo run --manifest-path spikes\keyring\Cargo.toml -- get
spikes\run.cmd cargo run --manifest-path spikes\git2\Cargo.toml
```

Evidence from these runs is recorded in `docs/adr/`.
