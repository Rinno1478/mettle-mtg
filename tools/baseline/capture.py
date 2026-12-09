#!/usr/bin/env python3
"""Record the experiment results of the current build as a baseline.

Usage:
    python -I tools/baseline/capture.py --mettle target/release/mettle --out data/baseline [--threads N] [--only STEM] [--fresh]

Runs every spec in tools/baseline/specs/ with `mettle sim run <spec> --dir <out>/<stem>`, then writes
<out>/build.json ({commit, dirty, mettle}), only when every run succeeded. Refuses (exit 2, nothing run)
when the working tree has uncommitted changes, unless --allow-dirty: the baseline must come from a
committed build. Also refuses when <out>/<stem> already exists: `mettle sim run` would resume that run and
play nothing, so the new build.json would vouch for old results. --fresh deletes those directories first.
Exit codes: 0 done, 1 a run failed, 2 usage error, dirty tree or existing run. Standard library only.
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
    ap.add_argument("--mettle", required=True, help="the mettle binary")
    ap.add_argument("--out", required=True, help="output directory")
    ap.add_argument("--threads", type=int, default=None)
    ap.add_argument("--only", help="run only this spec stem (e.g. pod-greedy)")
    ap.add_argument("--fresh", action="store_true", help="delete existing <out>/<stem> run directories first")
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

    mettle = shutil.which(args.mettle)  # finds target/release/mettle.exe on Windows too
    if mettle is None:
        print(f"cannot find the mettle binary {args.mettle!r}", file=sys.stderr)
        return 2
    try:
        version = subprocess.run([mettle, "--version"], capture_output=True, text=True, check=True).stdout.strip()
    except (OSError, subprocess.CalledProcessError) as e:
        print(f"cannot run {mettle} --version: {e}", file=sys.stderr)
        return 2
    out = Path(args.out)
    existing = [out / s.stem for s in specs if (out / s.stem).exists()]
    if existing and not args.fresh:
        print(
            "refusing: " + ", ".join(str(d) for d in existing) + " already exist(s). `mettle sim run` would "
            "resume them and play nothing, so the baseline would silently be the old results. "
            "Pass --fresh to delete them first, or choose another --out.",
            file=sys.stderr,
        )
        return 2
    out.mkdir(parents=True, exist_ok=True)
    (out / "build.json").unlink(missing_ok=True)  # a partial capture must not look complete
    for d in existing:
        shutil.rmtree(d)
    for spec in specs:
        cmd = [mettle, "sim", "run", str(spec), "--dir", str(out / spec.stem)]
        if args.threads:
            cmd += ["--threads", str(args.threads)]
        print("+", " ".join(cmd), flush=True)
        code = subprocess.run(cmd).returncode
        if code != 0:
            print(f"{spec.stem} failed (exit {code})", file=sys.stderr)
            return 1
    (out / "build.json").write_text(
        json.dumps({"commit": commit, "dirty": dirty, "mettle": version}, indent=2) + "\n", encoding="utf-8"
    )
    print(f"baseline written to {out} (commit {commit[:7]}, dirty={dirty})")
    return 0


if __name__ == "__main__":
    sys.exit(main())
