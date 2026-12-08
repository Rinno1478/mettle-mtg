#!/usr/bin/env python3
"""Compare two runs game by game.

Usage:
    python -I tools/baseline/compare.py <old_run_dir> <new_run_dir> [--ignore FIELD,...]

Reads games.jsonl from each run directory and pairs games by (config, index). A field is compared when
some record of each run has it; then every paired game is compared, a missing value counting as None
(the records omit winner, win_type and capped when None, so a value turning absent is a difference).
Fields only one run has are listed as not compared. Eliminations compare only the keys present in both
of each element. Prints a warning when the runs' run.json differ in card_db or spec_hash.
Per field it prints how many games differ and the first 10 keys. Differing games whose old record
has a ChooseName decision are marked "name choice" (explains design 5.8 item 1).
Exit codes: 0 identical, 1 different, 2 usage error. Standard library only.
"""

import argparse
import json
import sys
from pathlib import Path

FIELDS = [
    "seed", "seats", "outcome", "winner", "win_type", "turns", "eliminations",
    "mulligans", "decisions", "capped", "cards", "draw", "own_turns",
]


def load(run_dir):
    path = Path(run_dir) / "games.jsonl"
    games = {}
    with open(path, encoding="utf-8") as f:
        for line in f:
            if line.strip():
                rec = json.loads(line)
                games[(rec["config"], rec["index"])] = rec
    return games


def read_manifest(run_dir):
    try:
        with open(Path(run_dir) / "run.json", encoding="utf-8") as f:
            return json.load(f)
    except (OSError, ValueError):
        return None


def differs(field, a, b):
    if field == "eliminations" and isinstance(a, list) and isinstance(b, list):
        if len(a) != len(b):
            return True
        for x, y in zip(a, b):
            if not (isinstance(x, dict) and isinstance(y, dict)):
                if x != y:
                    return True
                continue
            if any(x[k] != y[k] for k in x.keys() & y.keys()):
                return True
        return False
    return a != b


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("old")
    ap.add_argument("new")
    ap.add_argument("--ignore", default="", help="comma-separated fields to skip")
    try:
        args = ap.parse_args(argv)
    except SystemExit as e:
        return 2 if e.code else 0
    ignore = {f for f in args.ignore.split(",") if f}
    unknown = ignore - set(FIELDS)
    if unknown:
        print(f"unknown field(s) in --ignore: {', '.join(sorted(unknown))}", file=sys.stderr)
        return 2
    try:
        old, new = load(args.old), load(args.new)
    except (OSError, ValueError, KeyError) as e:
        print(f"cannot read runs: {e}", file=sys.stderr)
        return 2

    old_fields = {f for rec in old.values() for f in rec}
    new_fields = {f for rec in new.values() for f in rec}
    candidates = [f for f in FIELDS if f not in ignore]
    one_sided = [f for f in candidates if (f in old_fields) != (f in new_fields)]
    diffs = {f: [] for f in candidates if f in old_fields and f in new_fields}
    differing = set()
    for key in sorted(old.keys() & new.keys()):
        a, b = old[key], new[key]
        for f in diffs:
            if differs(f, a.get(f), b.get(f)):
                diffs[f].append(key)
                differing.add(key)
    only_old = sorted(old.keys() - new.keys())
    only_new = sorted(new.keys() - old.keys())

    manifests = (read_manifest(args.old), read_manifest(args.new))
    for label, m in zip(("old", "new"), manifests):
        if m is None:
            print(f"warning: no readable run.json in the {label} run (card_db and spec_hash not checked)")
    if all(manifests):
        for key in ("card_db", "spec_hash"):
            if manifests[0].get(key) != manifests[1].get(key):
                print(f"warning: {key} differs: old {manifests[0].get(key)!r}, new {manifests[1].get(key)!r}")
    if one_sided:
        which = ", ".join(f"{f} (only in {'old' if f in old_fields else 'new'})" for f in one_sided)
        print(f"not compared, present in only one run: {which}")
    print(f"games: old {len(old)}, new {len(new)}, compared {len(old.keys() & new.keys())}")
    for f, keys in diffs.items():
        if keys:
            shown = ", ".join(f"{c}/{i}" for c, i in keys[:10])
            print(f"{f}: {len(keys)} games differ (first {min(10, len(keys))}: {shown})")
    if differing:
        named = [k for k in sorted(differing) if "ChooseName" in (old[k].get("decision_kinds") or {})]
        print(f"differing games with a name choice in the old record: {len(named)} of {len(differing)}")
        for c, i in named[:10]:
            print(f"  {c}/{i} (name choice)")
    if only_old:
        print(f"games only in old: {len(only_old)} (first 10: {', '.join(f'{c}/{i}' for c, i in only_old[:10])})")
    if only_new:
        print(f"games only in new: {len(only_new)} (first 10: {', '.join(f'{c}/{i}' for c, i in only_new[:10])})")
    if not differing and not only_old and not only_new:
        print("no differences")
        return 0
    return 1


if __name__ == "__main__":
    sys.exit(main())
