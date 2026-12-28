# Dev setup

Verified on this host (Windows 11, 2026-12-28). No API keys are
committed anywhere in this repo.

## Toolchains

| Tool | Version (verified) | Install |
|---|---|---|
| git | 2.47.1.windows.2 | preinstalled; repo-local `core.autocrlf=input`, hooks in `.githooks/` (`git config core.hooksPath .githooks`, already set) |
| Rust (stable, MSVC) | rustc/cargo 1.101.0, rustup 1.29.4 | `curl -sSfL -o $TEMP/rustup-init.exe https://static.rust-lang.org/rustup/dist/x86_64-pc-windows-msvc/rustup-init.exe` then `rustup-init.exe -y --default-toolchain stable --profile default`; `~/.cargo/bin` added to the user PATH |
| Node | v26.14.0, npm 11.21.3 | pinned in `frontend/.nvmrc` (26.14.0) and `frontend/package.json` `engines` |
| MSVC BuildTools 2022 | installed | required for Tauri / vendored libgit2 (`cl.exe`). In git-bash, run Cargo through `spikes\run.cmd` (loads `vcvars64.bat`) until Phase 1 adds a root `.cargo/config.toml` story |
| Python 3.10 | present | only for Phase 0 capture scripts (`spikes/streaming/capture.py`) |

Check: `rustc --version && cargo --version && node --version && npm --version && git --version`.

## Local dev providers (manual QA)

### Ollama — verified working

```powershell
winget install --id Ollama.Ollama -e
ollama serve            # the tray app auto-starts this; port 11434
ollama pull qwen2.5:0.5b      # plain + tool-calling (397 MB)
ollama pull deepseek-r1:1.5b  # reasoning model (1.1 GB)
```

OpenAI-compatible endpoint: `http://localhost:11434/v1`
(models: `qwen2.5:0.5b`, `deepseek-r1:1.5b`). No API key.
Phase 0 SSE fixtures in `crates/provider/tests/fixtures/`
were captured from exactly this setup.

### LM Studio — not available on this host

Only the `lms` CLI stub is installed (`~/.lmstudio/bin/lms.exe`);
the LM Studio app itself is not, so `lms server start` fails
with "no valid installation could be found". Install the app
from lmstudio.ai, then use `http://localhost:1234/v1`. Do not
use LM Studio fixtures until captured live — see ADR 0002
(UNVERIFIED rows).

### Cloud endpoint

None configured for Phase 0. Add one in Settings (Phase 9)
with a key stored via the OS keyring (ADR 0004) — never in
`config.toml` or in this repo.

## Running the app (Phase 1)

```bat
cd src-tauri && cargo tauri dev   :: Vite on http://localhost:5173 + app window
```

`cargo tauri dev` runs `beforeDevCommand` from the workspace root,
so `src-tauri/tauri.conf.json` uses `cd frontend && npm run dev`
(not `../frontend`). In git-bash, invoke Cargo through
`spikes\run.cmd` (loads `vcvars64.bat`) so `cl.exe` is on PATH;
on Windows CI runners the MSVC toolset is already on PATH.
Checks: `cargo fmt --all -- --check`, `cargo clippy --all-targets
-- -D warnings`, `cargo test --workspace`; frontend:
`cd frontend && npm ci && npm run lint && npm run test && npm run build`.

## Global directory

Resolved with the `directories` crate as
`ProjectDirs::from("", "", "RustyHarness").data_dir()` —
`%APPDATA%\RustyHarness\data\` on Windows (ADR 0013).
