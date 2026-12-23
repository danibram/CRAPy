# Purpose: Check the published CI recipes, the pull request comment and the Homebrew formula check.
# Invariants: Standard library, Git, a POSIX shell and the built CLI only. No network.
# Verify: cargo build --locked --bins && python3 -I tests/acceptance/cr074_ci.py -v
"""Run the documented commands and simulate two overlapping comment jobs."""

import importlib.util
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

sys.dont_write_bytecode = True
ROOT = Path(__file__).resolve().parents[2]
CRAPY = Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target")).resolve() / "debug/crapy"
ENV = {"GITHUB_REPOSITORY": "org/repo", "GITHUB_SERVER_URL": "https://github.com", "GITHUB_RUN_ID": "1"}
PUBLISHED = ROOT / "research/homebrew-0.2.1.rb"


def load(path):
    spec = importlib.util.spec_from_file_location(path.stem, path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


class Recipes(unittest.TestCase):
    def test_the_recipe_reports_a_missing_base(self):
        guide = (ROOT / "docs/migration.md").read_text()
        recipe = next(block for block in re.findall(r"```sh\n(.*?)```", guide, re.S) if "git merge-base" in block)
        with tempfile.TemporaryDirectory() as folder:
            git = ["git", "-c", "user.name=t", "-c", "user.email=t@example.invalid", "-c", "core.hooksPath=/dev/null"]
            (Path(folder) / "src").mkdir()
            (Path(folder) / "src/f.js").write_text("function f() { return 1; }\n")
            for args in (["init", "-q"], ["add", "."], ["commit", "-qm", "base"]):
                subprocess.run([*git, *args], cwd=folder, check=True)
            env = os.environ | {"PATH": f"{CRAPY.parent}{os.pathsep}{os.environ['PATH']}"}
            for ready, code, verdict in ((False, 2, "unverified"), (True, 0, "continue")):
                if ready:
                    subprocess.run(["git", "update-ref", "refs/remotes/origin/main", "HEAD"], cwd=folder, check=True)
                run = subprocess.run(["sh", "-ec", recipe], cwd=folder, env=env, capture_output=True)
                report = json.loads((Path(folder) / "crapy-change.json").read_text())
                self.assertEqual((run.returncode, report["verdict"]), (code, verdict))

    def test_every_pull_request_example_checks_out_the_commit_it_links(self):
        for name in ("README.md", "docs/es.md", "docs/action.md", "docs/migration.md"):
            for block in re.findall(r"```yaml\n(.*?)```", (ROOT / name).read_text(), re.S):
                if "actions/checkout" in block and "comment:" in block:
                    self.assertIn("ref: ${{ github.event.pull_request.head.sha }}", block, name)

    def test_the_formula_check_accepts_the_next_release_and_rejects_a_mixed_one(self):
        formula = PUBLISHED.read_text()
        homebrew = load(ROOT / "tests/acceptance/homebrew.py")
        homebrew.verify_formula(formula)
        upcoming = homebrew.next_formula(formula)
        homebrew.verify_formula(upcoming)
        with self.assertRaises(ValueError):
            homebrew.verify_formula(upcoming.replace("99.0.0", "100.0.0", 1))
        digest = re.search(r'sha256 "(\w+)"', formula)[1]
        with self.assertRaises(ValueError):
            homebrew.verify_formula(formula.replace(digest, digest[:-1]))

    def test_the_recorded_trial_survives_the_next_formula(self):
        with tempfile.TemporaryDirectory() as folder:
            base = Path(folder)
            shutil.copytree(ROOT / "research", base / "research", ignore=shutil.ignore_patterns("studies"))
            (base / "packaging/homebrew").mkdir(parents=True)
            homebrew = load(ROOT / "tests/acceptance/homebrew.py")
            (base / "packaging/homebrew/crapy.rb").write_text(homebrew.next_formula(PUBLISHED.read_text()))
            trial = load(ROOT / "tests/acceptance/cr019.py")
            self.assertEqual(trial.replay(base), trial.replay())


@patch.dict(os.environ, ENV)
class Comments(unittest.TestCase):
    def run_job(self, heads, mode="true"):
        """Return the commits written by a job for commit a, given what GitHub says the head is."""
        comment = load(ROOT / ".github/scripts/comment.py")
        written, heads = [], iter(heads)

        def api(endpoint, *options, body=None):
            if "/pulls/" in endpoint:
                return next(heads) + "\n"
            if body:
                written.append(comment.read_state(body)[0]["sha"])
            return ""

        comment.api = api
        pr = {"number": 7, "head": {"sha": "aaaaaaa"}}
        comment.publish(pr, Path("src"), {"verdict": "continue", "files": []}, mode)
        return written

    def test_a_job_stops_when_a_newer_commit_arrives_before_it_writes(self):
        self.assertEqual(self.run_job(["aaaaaaa", "bbbbbbb"]), [])

    def test_a_job_for_the_current_commit_writes_once(self):
        self.assertEqual(self.run_job(["aaaaaaa"] * 5), ["aaaaaaa"])
        self.assertEqual(self.run_job([], mode="per-commit"), ["aaaaaaa"])


if __name__ == "__main__":
    unittest.main()
