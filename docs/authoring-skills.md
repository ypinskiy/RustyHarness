# Authoring skills & context files

Skills and context files are plain Markdown, discovered at launch
and on every workspace selection (watcher). They are never
executed — only injected into the system prompt.

## Skills

A skill is a `SKILL.md` (any `.md` file) in one of:

- `<global-dir>/skills/` — available in every workspace
- `<workspace>/.rustyharness/skills/` — project-only

Frontmatter (YAML):

```yaml
---
name: rust-tests
description: Write and run tests for Rust code.
activation: always        # or: on-demand (default)
triggers: [test, tdd]
---
# Body

The instructions the model sees when the skill loads.
```

- `activation: always` — the body is injected into every request.
- `activation: on-demand` (default) — only the name + description
  enter the catalog; the agent loads the body with the `load_skill`
  tool when relevant.
- Project skills shadow global skills of the same name (with a
  warning). Extension skills have the lowest precedence.

Toggle a skill from Settings → Skills (global + project + extension
skills for the selected workspace). Disabling persists and takes
effect on the next turn.

## Context files

Hand-authored `.md`/`.txt` files in `<global-dir>/context/` or
`<workspace>/.rustyharness/context/`, injected into the system
prompt in global-then-project order (project replaces global by
filename). Subject to a 16 KiB total budget; overflow is reported,
never silently truncated.
