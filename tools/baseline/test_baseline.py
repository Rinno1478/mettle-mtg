"""Tests for capture.py and compare.py. Run: python -I tools/baseline/test_baseline.py"""

import contextlib
import io
import json
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import capture  # noqa: E402
import compare  # noqa: E402


def game(index, **over):
    rec = {
        "config": "base", "index": index, "seed": 100 + index, "seats": ["a", "b"],
        "outcome": "win", "winner": 0, "win_type": "combat", "turns": 7,
        "eliminations": [{"seat": 1, "turn": 7, "cause": "damage"}],
        "mulligans": [0, 1], "decisions": 50, "capped": None,
    }
    rec = {k: v for k, v in rec.items() if v is not None}
    rec.update(over)
    return rec


def write_run(root, name, games):
    d = Path(root) / name
    d.mkdir()
    (d / "games.jsonl").write_text("".join(json.dumps(g) + "\n" for g in games), encoding="utf-8")
    return str(d)


def run_compare(*args):
    out = io.StringIO()
    with contextlib.redirect_stdout(out):
        code = compare.main(list(args))
    return code, out.getvalue()


class CompareTests(unittest.TestCase):
    def setUp(self):
        self._tmp = tempfile.TemporaryDirectory()
        self.tmp = self._tmp.name
        self.addCleanup(self._tmp.cleanup)

    def test_identical_runs_exit_0(self):
        a = write_run(self.tmp, "a", [game(0), game(1)])
        b = write_run(self.tmp, "b", [game(0), game(1)])
        code, out = run_compare(a, b)
        self.assertEqual(code, 0)
        self.assertIn("no differences", out)

    def test_different_winner_is_counted(self):
        a = write_run(self.tmp, "a", [game(0), game(1)])
        b = write_run(self.tmp, "b", [game(0), game(1, winner=1)])
        code, out = run_compare(a, b)
        self.assertEqual(code, 1)
        self.assertIn("winner: 1 games differ", out)
        self.assertNotIn("turns:", out)

    def test_game_on_one_side_only_is_reported(self):
        a = write_run(self.tmp, "a", [game(0), game(1), game(2)])
        b = write_run(self.tmp, "b", [game(0)])
        code, out = run_compare(a, b)
        self.assertEqual(code, 1)
        self.assertIn("games only in old: 2", out)

    def test_field_only_in_new_records_is_skipped(self):
        a = write_run(self.tmp, "a", [game(0)])
        b = write_run(self.tmp, "b", [game(0, own_turns=[3, 4])])
        code, _ = run_compare(a, b)
        self.assertEqual(code, 0)

    def test_ignore_skips_a_field(self):
        a = write_run(self.tmp, "a", [game(0)])
        b = write_run(self.tmp, "b", [game(0, win_type="combo")])
        self.assertEqual(run_compare(a, b)[0], 1)
        self.assertEqual(run_compare(a, b, "--ignore", "win_type")[0], 0)

    def test_elimination_keys_only_in_one_side_are_skipped(self):
        a = write_run(self.tmp, "a", [game(0)])
        b = write_run(self.tmp, "b", [game(0, eliminations=[{"seat": 1, "turn": 7, "cause": "damage", "by": 0}])])
        self.assertEqual(run_compare(a, b)[0], 0)

    def test_name_choice_is_marked(self):
        a = write_run(self.tmp, "a", [game(0, decision_kinds={"ChooseName": 1}), game(1)])
        b = write_run(self.tmp, "b", [game(0, turns=8), game(1, turns=8)])
        code, out = run_compare(a, b)
        self.assertEqual(code, 1)
        self.assertIn("name choice in the old record: 1 of 2", out)


class CaptureTests(unittest.TestCase):
    def test_dirty_tree_is_refused(self):
        with tempfile.TemporaryDirectory() as tmp:
            repo = Path(tmp) / "repo"
            repo.mkdir()
            for cmd in (
                ["init", "-q"],
                ["-c", "user.name=t", "-c", "user.email=t@t", "commit", "-q", "--allow-empty", "-m", "x"],
            ):
                subprocess.run(["git", "-C", str(repo), *cmd], check=True)
            (repo / "new.txt").write_text("uncommitted")
            out = Path(tmp) / "out"
            err = io.StringIO()
            with contextlib.redirect_stderr(err):
                code = capture.main(["--kiln", "does-not-exist", "--out", str(out), "--repo", str(repo)])
            self.assertEqual(code, 2)
            self.assertIn("uncommitted", err.getvalue())
            self.assertFalse(out.exists())


if __name__ == "__main__":
    unittest.main()
