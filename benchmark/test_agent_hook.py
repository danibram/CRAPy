# Purpose: Proof of the E1 hook mode: compact agent output with the evidence line and a fix hint, and a
#   Claude Code PostToolUse hook that feeds it back after Edit and Write without ever failing the tool.
# Invariants: Uses only the standard library and the CRAPy binary from $CRAPY or target/debug/crapy. Every
#   case runs in a fresh temporary Git repository.
# Verify: python3 -I benchmark/test_agent_hook.py -v
"""Exercise benchmark/agent-output.py and benchmark/agent-hook.sh through their real entry points."""

import importlib.util
import json
import os
import subprocess
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
OUTPUT = ROOT / "benchmark" / "agent-output.py"
HOOK = ROOT / "benchmark" / "agent-hook.sh"
CRAPY = os.environ.get("CRAPY") or str(ROOT / "target" / "debug" / "crapy")
RULES = ["code_lines", "cognitive", "cyclomatic", "identical_branches", "max_boolean_operators", "nesting", "parameters"]
CLEAN = "export function cost(a: number, b: boolean): number {\n  return b ? a + 1 : a;\n}\n"
TWIN = "export function cost(a: number, b: boolean): number {\n  if (b) {\n    return a + 1;\n  } else {\n    return a + 1;\n  }\n}\n"


def repo(text=CLEAN):
    tmp = Path(tempfile.mkdtemp(prefix="e1-hook-"))
    (tmp / "src").mkdir()
    (tmp / "src" / "cost.ts").write_text(text)
    (tmp / "README.md").write_text("demo\n")
    for args in (["init", "-q", "-b", "main"], ["add", "."], ["commit", "-qm", "base"]):
        subprocess.run(["git", "-c", "user.name=e1", "-c", "user.email=e1@example.com", "-c", "commit.gpgsign=false", *args],
                       cwd=tmp, check=True, capture_output=True)
    return tmp


def comparison(path):
    command = [CRAPY, "--config", ROOT / "examples/strict.toml", ".", "--diff=HEAD", "--ratchet", "--json"]
    run = subprocess.run(command, cwd=path, capture_output=True, text=True)
    return run.stdout


def output(stdin):
    return subprocess.run(["python3", "-I", str(OUTPUT)], input=stdin, capture_output=True, text=True)


def hook(path, file, tool="Edit", crapy=CRAPY):
    event = {"hook_event_name": "PostToolUse", "tool_name": tool, "tool_input": {"file_path": str(file)}, "cwd": str(path)}
    env = dict(os.environ, CRAPY=crapy)
    return subprocess.run(["bash", str(HOOK)], input=json.dumps(event), cwd=path, env=env, capture_output=True, text=True)


def change(path, function, metric, before, after, limit, line):
    return {"path": path, "evidence_line": line, "function": function, "metric": metric, "before": before, "after": after,
            "limit": limit, "worsened": True}


class Output(unittest.TestCase):
    def test_a_worsened_limit_shows_the_evidence_line_and_a_hint(self):
        path = repo()
        (path / "src" / "cost.ts").write_text(TWIN)
        run = output(comparison(path))
        self.assertEqual(run.returncode, 0, run.stderr)
        first = run.stdout.splitlines()[0]
        self.assertTrue(first.startswith("src/cost.ts:2 cost identical_branches 0 -> 1 (limit 0)"), run.stdout)
        self.assertIn("Hint:", run.stdout)

    def test_a_clean_edit_prints_nothing(self):
        path = repo()
        (path / "src" / "cost.ts").write_text(CLEAN.replace("a + 1", "a + 2"))
        run = output(comparison(path))
        self.assertEqual((run.returncode, run.stdout), (0, ""), run.stderr)

    def test_unverified_evidence_is_reported_not_hidden(self):
        report = json.dumps({"errors": ["Git exited with exit status: 128"], "mode": "diff", "verdict": "unverified"})
        run = output(report)
        self.assertEqual(run.returncode, 0, run.stderr)
        self.assertTrue(run.stdout.startswith("CRAPy could not verify"), run.stdout)
        self.assertIn("Git exited with exit status: 128", run.stdout)

    def test_at_most_three_findings_then_a_count(self):
        changes = [change("src/a.ts", f"f{i}", "cyclomatic", 1, 11 + i, 10, i + 1) for i in range(5)]
        report = {"comparison": {"verdict": "review", "changes": changes, "errors": []}}
        run = output(json.dumps(report))
        lines = run.stdout.strip().splitlines()
        self.assertEqual(sum(line.startswith("src/a.ts:") for line in lines), 3, run.stdout)
        self.assertIn("2 more", lines[-1])

    def test_every_rule_has_its_own_hint(self):
        spec = importlib.util.spec_from_file_location("agent_output", OUTPUT)
        module = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(module)
        hints = [module.HINTS[rule] for rule in RULES]
        self.assertTrue(all(len(h) >= 20 for h in hints), hints)
        self.assertEqual(len(set(hints)), len(RULES), "each rule has a distinct hint")
        self.assertIn("branch", module.HINTS["identical_branches"].lower())


class Hook(unittest.TestCase):
    def test_an_edit_that_worsens_a_limit_feeds_back_additional_context(self):
        path = repo()
        (path / "src" / "cost.ts").write_text(TWIN)
        run = hook(path, path / "src" / "cost.ts")
        self.assertEqual(run.returncode, 0, run.stderr)
        payload = json.loads(run.stdout)
        self.assertEqual(payload["hookSpecificOutput"]["hookEventName"], "PostToolUse")
        context = payload["hookSpecificOutput"]["additionalContext"]
        self.assertIn("src/cost.ts:2 cost identical_branches 0 -> 1 (limit 0)", context)
        self.assertIn("Hint:", context)

    def test_write_is_handled_like_edit(self):
        path = repo()
        (path / "src" / "cost.ts").write_text(TWIN)
        run = hook(path, path / "src" / "cost.ts", tool="Write")
        self.assertIn("identical_branches", json.loads(run.stdout)["hookSpecificOutput"]["additionalContext"])

    def test_a_clean_edit_is_silent(self):
        path = repo()
        (path / "src" / "cost.ts").write_text(CLEAN.replace("a + 1", "a + 2"))
        run = hook(path, path / "src" / "cost.ts")
        self.assertEqual((run.returncode, run.stdout.strip()), (0, ""), run.stderr)

    def test_a_non_code_file_is_silent_even_with_debt_elsewhere(self):
        path = repo()
        (path / "src" / "cost.ts").write_text(TWIN)
        (path / "README.md").write_text("changed\n")
        run = hook(path, path / "README.md")
        self.assertEqual((run.returncode, run.stdout.strip()), (0, ""), run.stderr)

    def test_a_bash_command_that_worsens_code_is_checked_too(self):
        path = repo()
        (path / "src" / "cost.ts").write_text(TWIN)
        event = {"hook_event_name": "PostToolUse", "tool_name": "Bash", "tool_input": {"command": "python3 edit.py"}, "cwd": str(path)}
        run = subprocess.run(["bash", str(HOOK)], input=json.dumps(event), cwd=path, env=dict(os.environ, CRAPY=CRAPY),
                             capture_output=True, text=True)
        self.assertEqual(run.returncode, 0, run.stderr)
        self.assertIn("identical_branches", json.loads(run.stdout)["hookSpecificOutput"]["additionalContext"])

    def test_a_bash_command_without_code_changes_is_silent(self):
        path = repo()
        event = {"hook_event_name": "PostToolUse", "tool_name": "Bash", "tool_input": {"command": "ls"}, "cwd": str(path)}
        run = subprocess.run(["bash", str(HOOK)], input=json.dumps(event), cwd=path, env=dict(os.environ, CRAPY=CRAPY),
                             capture_output=True, text=True)
        self.assertEqual((run.returncode, run.stdout.strip()), (0, ""), run.stderr)

    def test_a_missing_crapy_never_fails_the_tool(self):
        path = repo()
        (path / "src" / "cost.ts").write_text(TWIN)
        run = hook(path, path / "src" / "cost.ts", crapy=str(path / "no-crapy"))
        self.assertEqual(run.returncode, 0, run.stderr)
        if run.stdout.strip():
            self.assertIn("CRAPy could not", json.loads(run.stdout)["hookSpecificOutput"]["additionalContext"])


if __name__ == "__main__":
    unittest.main()
