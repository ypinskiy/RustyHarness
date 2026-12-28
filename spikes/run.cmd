@echo off
REM Run a command with the VS 2022 BuildTools x64 environment (cl.exe, link.exe)
REM so MSVC-target crates (git2 vendored, Tauri) can build from git-bash.
REM Usage: spikes\run.cmd cargo test --manifest-path spikes\keyring\Cargo.toml
call "C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat" >nul 2>&1
if errorlevel 1 (
  echo run.cmd: vcvars64.bat failed ^(VS 2022 BuildTools not found?^) 1>&2
  exit /b 1
)
%*
