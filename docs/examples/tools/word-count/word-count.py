#!/usr/bin/env python3
"""Sample custom tool: word_count.

Reads {"path": "..."} as JSON on stdin and prints
{"content": "...", "is_error": false} JSON on stdout.
Confined to the workspace (RUSTYHARNESS_WORKSPACE): absolute
paths and `..` traversal are rejected. Requires a `python`
executable on PATH (the harness runs .py tools via `python`).
"""

import json
import os
import sys


def main() -> int:
    try:
        args = json.load(sys.stdin)
    except json.JSONDecodeError as exc:
        print(json.dumps({"content": f"invalid JSON arguments: {exc}", "is_error": True}))
        return 0

    path = args.get("path")
    if not isinstance(path, str) or not path:
        print(json.dumps({"content": "word_count requires a string `path` argument", "is_error": True}))
        return 0
    if os.path.isabs(path) or ".." in path.split(os.sep):
        print(json.dumps({"content": f"path escapes workspace: {path}", "is_error": True}))
        return 0

    workspace = os.environ.get("RUSTYHARNESS_WORKSPACE") or os.getcwd()
    full = os.path.normpath(os.path.join(workspace, path))
    if os.path.commonpath([workspace, full]) != workspace:
        print(json.dumps({"content": f"path escapes workspace: {path}", "is_error": True}))
        return 0
    try:
        with open(full, "r", encoding="utf-8") as handle:
            text = handle.read()
    except OSError as exc:
        print(json.dumps({"content": f"cannot read {path}: {exc}", "is_error": True}))
        return 0

    lines = text.count("\n") + (1 if text and not text.endswith("\n") else 0)
    print(
        json.dumps(
            {
                "content": f"{path}: {lines} lines, {len(text.split())} words, {len(text.encode('utf-8'))} bytes",
                "is_error": False,
            }
        )
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
