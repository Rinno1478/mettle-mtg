#!/usr/bin/env python3
"""Record the experiment results of the current build as a baseline.

Usage:
    python -I tools/baseline/capture.py --kiln target/release/kiln --out data/baseline [--threads N] [--only STEM]

Runs every spec in tools/baseline/specs/ with `kiln sim run <spec> --dir <out>/<stem>`, then writes
<out>/build.json ({commit, dirty, kiln}). Refuses (exit 2, nothing run) when the working tree has
uncommitted changes, unless --allow-dirty: the baseline must come from a committed build.
Exit codes: 0 done, 1 a run failed, 2 usage error or dirty tree. Standard library only.
"""

import argparse
import json
import shutil
import subprocess
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
SPECS = HERE / "specs"


def git(repo, *args):
    return subprocess.run(["git", "-C", str(repo), *args], capture_output=True, text=True, check=True).stdout


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("--kiln", required=True, help="the kiln binary")
    ap.add_argument("--out", required=True, help="output directory")
    ap.add_argument("--threads", type=int, default=None)
    ap.add_argument("--only", help="run only this spec stem (e.g. pod-greedy)")
    ap.add_argument("--allow-dirty", action="store_true", help="capture from a tree with uncommitted changes")
    ap.add_argument("--repo", default=str(HERE.parent.parent), help="the repository to check (default: this one)")
    args = ap.parse_args(argv)

    specs = sorted(SPECS.glob("*.yaml"))
    if args.only:
        specs = [s for s in specs if s.stem == args.only]
        if not specs:
            print(f"no spec named {args.only!r} in {SPECS}", file=sys.stderr)
            return 2

    commit = git(args.repo, "rev-parse", "HEAD").strip()
    dirty = bool(git(args.repo, "status", "--porcelain").strip())
    if dirty and not args.allow_dirty:
        print(
            "refusing: the working tree has uncommitted changes, so the results could not be "
            "attributed to the commit. Commit them, or pass --allow-dirty.",
            file=sys.stderr,
        )
        return 2

    kiln = shutil.which(args.kiln)  # finds target/release/kiln.exe on Windows too
    if kiln is None:
        print(f"cannot find the kiln binary {args.kiln!r}", file=sys.stderr)
        return 2
    version = subprocess.run([kiln, "--version"], capture_output=True, text=True, check=True).stdout.strip()
    out = Path(args.out)
    out.mkdir(parents=True, exist_ok=True)
    for spec in specs:
        cmd = [kiln, "sim", "run", str(spec), "--dir", str(out / spec.stem)]
        if args.threads:
            cmd += ["--threads", str(args.threads)]
        print("+", " ".join(cmd), flush=True)
        code = subprocess.run(cmd).returncode
        if code != 0:
            print(f"{spec.stem} failed (exit {code})", file=sys.stderr)
            return 1
    (out / "build.json").write_text(
        json.dumps({"commit": commit, "dirty": dirty, "kiln": version}, indent=2) + "\n", encoding="utf-8"
    )
    print(f"baseline written to {out} (commit {commit[:7]}, dirty={dirty})")
    return 0


if __name__ == "__main__":
    sys.exit(main())
