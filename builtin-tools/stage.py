#!/usr/bin/env python
"""Stage built-in tool folders for bundling / seeding.

Builds nothing itself: run `cargo build -p builtin-tools --release`
first, then stage the resulting binaries next to their manifests
into `builtin-tools/dist/<tool>/`. The `executable` field in each
staged `tool.json` is rewritten to the platform binary name
(`<tool>.exe` on Windows, `<tool>` elsewhere).

Usage:
    cargo build -p builtin-tools --release
    python builtin-tools/stage.py [--release]
"""
import json
import os
import shutil
import sys

ROOT = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.dirname(ROOT)
TOOLS = ["read", "list_dir", "grep", "glob", "write", "edit", "shell"]


def main() -> int:
    profile = "release" if "--release" in sys.argv else "debug"
    src_dir = os.path.join(REPO, "target", profile)
    dist = os.path.join(ROOT, "dist")
    if os.path.isdir(dist):
        shutil.rmtree(dist)
    suffix = ".exe" if os.name == "nt" else ""
    for tool in TOOLS:
        binary = os.path.join(src_dir, tool + suffix)
        if not os.path.isfile(binary):
            print(f"error: {binary} not found — build first: cargo build -p builtin-tools --{profile}", file=sys.stderr)
            return 1
        dest = os.path.join(dist, tool)
        os.makedirs(dest)
        shutil.copy2(binary, os.path.join(dest, tool + suffix))
        with open(os.path.join(ROOT, "manifests", tool, "tool.json")) as f:
            manifest = json.load(f)
        manifest["executable"] = f"./{tool}{suffix}"
        with open(os.path.join(dest, "tool.json"), "w") as f:
            json.dump(manifest, f, indent=2)
            f.write("\n")
        print(f"staged {tool} -> {dest}")
    print(f"staged {len(TOOLS)} tools into {dist}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
