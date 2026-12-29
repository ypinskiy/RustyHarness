# Authoring extensions

Extensions are **global and declarative only** (PLAN §3.4,
ADR 0005): they contribute skills, context files, and tool
*definitions*. They never execute code — executable tools live in
the `tools/` folder.

## Layout

```
<global-dir>/extensions/my-extension/
  extension.json
  skills/          # SKILL.md files, merged into discovery
  context/         # .md/.txt files, merged into the prompt
```

## Manifest: `extension.json`

```json
{
  "id": "my-extension",
  "name": "My Extension",
  "version": "1.0.0",
  "description": "What it contributes.",
  "enabled": true,
  "contributes": {
    "skills": ["skills"],
    "context": ["context"],
    "tools": [
      {
        "name": "declared_tool",
        "description": "A definition only — never executed.",
        "version": "1.0.0",
        "side_effects": "read-only"
      }
    ]
  }
}
```

`id`, `name`, and `version` are required; invalid manifests are
skipped with a warning in Settings → Extensions. `contributes`
defaults to `skills/` + `context/` when omitted.

## Precedence

Extension skills/context have the **lowest** precedence: global
and project files of the same name shadow them, with a warning.
Enable/disable persists in `<global-dir>/extensions.json` (and
wins over the manifest's `enabled`), applies to new turns
immediately, and survives restart.
