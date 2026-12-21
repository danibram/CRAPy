# Purpose: Proof of the E1b hook option: with E1_HOOK_REMAINING=1 the hook also reports the findings that
#   remain in the code files the agent changed, so an agent asked to clear debt hears what is left.
# Invariants: Without the variable the hook behaves as in E1. It never fails the tool.
# Verify: python3 -I -m unittest benchmark/test_agent_hook_e1b.py -v
"""Check the remaining-findings option of the PostToolUse hook."""

import json
import os
import subprocess
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
HOOK = ROOT / "benchmark" / "agent-hook.sh"
CRAPY = os.environ.get("CRAPY") or str(ROOT / "target" / "debug" / "crapy")
CLEAN = "export function cost(a: number, b: boolean): number {\n  return b ? a + 1 : a;\n}\n"
TWIN = "export function cost(a: number, b: boolean): number {\n  if (b) {\n    return a + 1;\n  } else {\n    return a + 1;\n  }\n}\n"
OTHER = "export function other(a: number): number {\n  return a;\n}\n"


def repo(cost=TWIN):
    tmp = Path(tempfile.mkdtemp(prefix="e1b-hook-"))
    (tmp / "src").mkdir()
    (tmp / "src" / "cost.ts").write_text(cost)
    (tmp / "src" / "other.ts").write_text(OTHER)
    for args in (["init", "-q", "-b", "main"], ["add", "."], ["commit", "-qm", "base"]):
        subprocess.run(["git", "-c", "user.name=e1", "-c", "user.email=e1@example.com", "-c", "commit.gpgsign=false", *args],
                       cwd=tmp, check=True, capture_output=True)
    return tmp


def edit(path, file, text, remaining=True, tool="Edit"):
    (path / file).write_text(text)
    event = {"hook_event_name": "PostToolUse", "tool_name": tool, "cwd": str(path),
             "tool_input": {"file_path": str(path / file)} if tool != "Bash" else {"command": "python3 edit.py"}}
    env = dict(os.environ, CRAPY=CRAPY)
    if remaining:
        env["E1_HOOK_REMAINING"] = "1"
    run = subprocess.run(["bash", str(HOOK)], input=json.dumps(event), cwd=path, env=env, capture_output=True, text=True)
    assert run.returncode == 0, run.stderr
    return json.loads(run.stdout)["hookSpecificOutput"]["additionalContext"] if run.stdout.strip() else ""


class Remaining(unittest.TestCase):
    def test_a_finding_left_in_the_edited_file_is_reported(self):
        path = repo()
        context = edit(path, "src/cost.ts", "// Price.\n" + TWIN)
        self.assertIn("src/cost.ts", context)
        self.assertIn("cost", context)
        self.assertIn("identical_branches", context)
        self.assertIn("Hint:", context)

    def test_the_same_after_a_bash_edit(self):
        path = repo()
        self.assertIn("identical_branches", edit(path, "src/cost.ts", "// Price.\n" + TWIN, tool="Bash"))

    def test_without_the_option_the_hook_stays_as_in_e1(self):
        path = repo()
        self.assertEqual(edit(path, "src/cost.ts", "// Price.\n" + TWIN, remaining=False), "")

    def test_a_clean_file_is_silent(self):
        path = repo(CLEAN)
        self.assertEqual(edit(path, "src/cost.ts", "// Price.\n" + CLEAN), "")

    def test_debt_in_a_file_the_agent_did_not_change_is_not_reported(self):
        path = repo()
        self.assertEqual(edit(path, "src/other.ts", "// Same.\n" + OTHER), "")

    def test_a_worsened_limit_comes_before_what_remains(self):
        path = repo()
        (path / "src" / "other.ts").write_text(TWIN.replace("cost", "other"))
        context = edit(path, "src/cost.ts", "// Price.\n" + TWIN, tool="Bash")
        self.assertIn("src/other.ts", context)
        self.assertIn("src/cost.ts", context)
        self.assertLess(context.index("src/other.ts"), context.index("src/cost.ts"), "what got worse comes first")

    def test_the_fixed_file_goes_silent(self):
        path = repo()
        self.assertEqual(edit(path, "src/cost.ts", CLEAN), "")


if __name__ == "__main__":
    unittest.main()
