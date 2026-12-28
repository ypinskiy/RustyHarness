# ADR 0004 — API key storage: OS keyring (with config-file fallback)

- Status: Accepted (Phase 0)
- Date: 2026-12-28
- Supersedes: none

## Context

PLAN §3.11 / §5: provider API keys must not live in plaintext in
`config.toml` and must never be shown again after entry. Question:
does the `keyring` crate work reliably against Windows Credential
Manager on this host?

## Spike evidence

`spikes/keyring/` — `keyring 3.6.3`, add/read/delete run as
**separate process invocations** against Windows Credential
Manager:

- First attempt with default features: `set()` reported success
  but a separate `get()` returned "No matching entry found".
  Root cause: **keyring 3.x has no default backend feature** —
  with none enabled, `Entry` silently uses a non-persistent mock
  store. This is a footgun the Phase 1 `store` crate must avoid.
- With `features = ["windows-native"]` (adds `windows-sys` +
  `byteorder`): `set` → separate-process `get` returned the exact
  value → `delete` removed it → subsequent `get` failed as
  expected. **Persistence across restarts verified.**

## Decision

- Store API keys with the `keyring` crate, service name
  `RustyHarness`, username = provider id. Enable the backend
  per target: `windows-native` (Windows), `apple-native` (macOS),
  `sync-secret-service` (Linux).
- `config.toml` stores provider metadata only (name, base URL,
  headers, default model) — never a key.
- Fallback: if `keyring` returns an error at runtime (no secret
  service, locked store), store the key in `config.toml` under a
  clearly-marked field, set the file to owner-only permissions
  (`0o600` on Unix; on Windows rely on the user-profile ACL of
  `%APPDATA%` and surface a warning in Settings that the key is
  stored in a file). Keyring failure never blocks adding a
  provider or starting the app; the fallback is transparent and
  retried (migrated back to the keyring) on next successful save.
- Keys are masked in the UI after entry and never logged.

## Consequences

- Phase 1 `store` crate must wire `keyring` with target-specific
  features and unit-test the "keyring unavailable → fallback"
  path with a mockable keyring trait.
- Keys are tied to the OS user account (Credential Manager /
  Keychain / Secret Service) — moving a `config.toml` to another
  machine does not carry keys, which is the intended behavior.
