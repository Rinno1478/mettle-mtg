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


def write_run(root, name, games, manifest=None):
    d = Path(root) / name
    d.mkdir()
    if manifest is not None:
        (d / "run.json").write_text(json.dumps(manifest), encoding="utf-8")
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
        code, out = run_compare(a, b)
        self.assertEqual(code, 0)
        self.assertIn("not compared, present in only one run: own_turns (only in new)", out)

    def test_value_that_becomes_absent_is_counted(self):
        no_winner = game(1)
        del no_winner["winner"]  # records omit a None winner
        a = write_run(self.tmp, "a", [game(0), game(1)])
        b = write_run(self.tmp, "b", [game(0), no_winner])
        code, out = run_compare(a, b)
        self.assertEqual(code, 1)
        self.assertIn("winner: 1 games differ", out)
        self.assertNotIn("not compared", out)

    def test_differing_card_db_or_spec_hash_warns(self):
        m = {"card_db": "db1", "spec_hash": "h1"}
        a = write_run(self.tmp, "a", [game(0)], m)
        b = write_run(self.tmp, "b", [game(0)], {"card_db": "db2", "spec_hash": "h2"})
        code, out = run_compare(a, b)
        self.assertEqual(code, 0)
        self.assertIn("warning: card_db differs", out)
        self.assertIn("warning: spec_hash differs", out)
        c = write_run(self.tmp, "c", [game(0)], m)
        self.assertNotIn("warning", run_compare(a, c)[1])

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
                code = capture.main(["--mettle", "does-not-exist", "--out", str(out), "--repo", str(repo)])
            self.assertEqual(code, 2)
            self.assertIn("uncommitted", err.getvalue())
            self.assertFalse(out.exists())

    def _setup(self, tmp):
        """A clean repo, a fake mettle that records the runs it is asked for, and an output dir."""
        tmp = Path(tmp)
        repo = tmp / "repo"
        repo.mkdir()
        for cmd in (["init", "-q"], ["-c", "user.name=t", "-c", "user.email=t@t", "commit", "-q", "--allow-empty", "-m", "x"]):
            subprocess.run(["git", "-C", str(repo), *cmd], check=True)
        fake = tmp / "fake_mettle.py"
        fake.write_text(
            "import sys\n"
            "from pathlib import Path\n"
            "if sys.argv[1] == '--version':\n    print('mettle 9.9'); sys.exit(0)\n"
            "d = Path(sys.argv[sys.argv.index('--dir') + 1]); d.mkdir(parents=True, exist_ok=True)\n"
            "(d / 'played').write_text('new')\n",
            encoding="utf-8",
        )
        if sys.platform == "win32":
            wrapper = tmp / "mettle.cmd"
            wrapper.write_text(f'@"{sys.executable}" "{fake}" %*\r\n')
        else:
            wrapper = tmp / "mettle"
            wrapper.write_text(f'#!/bin/sh\nexec "{sys.executable}" "{fake}" "$@"\n')
            wrapper.chmod(0o755)
        return repo, str(wrapper), tmp / "out"

    def _capture(self, repo, mettle, out, *extra):
        err = io.StringIO()
        with contextlib.redirect_stderr(err), contextlib.redirect_stdout(io.StringIO()):
            code = capture.main(["--mettle", mettle, "--out", str(out), "--repo", str(repo), "--only", "pod-greedy", *extra])
        return code, err.getvalue()

    def test_existing_run_is_refused_without_fresh(self):
        with tempfile.TemporaryDirectory() as tmp:
            repo, mettle, out = self._setup(tmp)
            (out / "pod-greedy").mkdir(parents=True)
            (out / "pod-greedy" / "played").write_text("old")
            code, err = self._capture(repo, mettle, out)
            self.assertEqual(code, 2)
            self.assertIn("already exist", err)
            self.assertEqual((out / "pod-greedy" / "played").read_text(), "old")
            self.assertFalse((out / "build.json").exists())

    def test_fresh_replaces_an_existing_run(self):
        with tempfile.TemporaryDirectory() as tmp:
            repo, mettle, out = self._setup(tmp)
            (out / "pod-greedy").mkdir(parents=True)
            (out / "pod-greedy" / "played").write_text("old")
            (out / "pod-greedy" / "stale").write_text("x")
            code, err = self._capture(repo, mettle, out, "--fresh")
            self.assertEqual(code, 0, err)
            self.assertEqual((out / "pod-greedy" / "played").read_text(), "new")
            self.assertFalse((out / "pod-greedy" / "stale").exists())
            self.assertIn("mettle 9.9", (out / "build.json").read_text())

    def test_new_out_captures(self):
        with tempfile.TemporaryDirectory() as tmp:
            repo, mettle, out = self._setup(tmp)
            code, err = self._capture(repo, mettle, out)
            self.assertEqual(code, 0, err)
            self.assertTrue((out / "build.json").exists())

    def test_failing_version_exits_2(self):
        with tempfile.TemporaryDirectory() as tmp:
            repo, _, out = self._setup(tmp)
            broken = Path(tmp) / ("broken.cmd" if sys.platform == "win32" else "broken")
            broken.write_text("@exit /b 3\r\n" if sys.platform == "win32" else "#!/bin/sh\nexit 3\n")
            broken.chmod(0o755)
            code, err = self._capture(repo, str(broken), out)
            self.assertEqual(code, 2)
            self.assertIn("--version", err)
            self.assertFalse(out.exists())


if __name__ == "__main__":
    unittest.main()
