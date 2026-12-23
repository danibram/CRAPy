# Purpose: Replay the GitHub Action on the six published demos, a fork, reruns and a folder without Git.
# Invariants: Runs the real Action scripts and the built binary against a fake gh; never uses the network.
#   The demo sources are the ones in the published demo branches, before and after each change.
# Verify: cargo build --locked && python3 -I tests/acceptance/cr052.py -v
"""Check that a pull request gets the same verdict, annotations and comments the guides describe."""

import json
import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
SCRIPTS = ROOT / ".github/scripts"
BINARY = Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target")) / "debug/crapy"
BASE, HEAD = "a" * 40, "b" * 40
FAKE_GH = """#!%s -I
import json, os, sys
from pathlib import Path
store = Path(os.environ["FAKE_GH_STORE"])
state = json.loads(store.read_text())
endpoint, options = sys.argv[2], sys.argv[3:]
state["calls"] += 1
if "--method" in options:
    body = json.loads(sys.stdin.read())["body"]
    if options[options.index("--method") + 1] == "PATCH":
        state["comments"][int(endpoint.rsplit("/", 1)[1]) - 1] = body
    else:
        state["comments"].append(body)
elif "/pulls/" in endpoint:
    print(state["head"])
else:
    for number, body in enumerate(state["comments"], 1):
        print(json.dumps([number, body]))
store.write_text(json.dumps(state))
"""
# The files each demo scans: all of them before the change, then the ones the change edits.
DEMOS = {'typescript': [{'examples/review/shipping.ts': 'export function shippingCost(total: number, express: boolean, pickup = false): number {\n'
                                                '  if (express) {\n'
                                                '    return 10;\n'
                                                '  }\n'
                                                '  if (pickup) {\n'
                                                '    return total >= 100 ? 0 : 5;\n'
                                                '  } else {\n'
                                                '    return total >= 100 ? 0 : 5;\n'
                                                '  }\n'
                                                '}\n'},
                {'examples/review/shipping.ts': 'export function shippingCost(total: number, express: boolean, pickup = false): number {\n'
                                                '  if (pickup) return 0;\n'
                                                '  if (express) return 10;\n'
                                                '  return total >= 100 ? 0 : 5;\n'
                                                '}\n'}],
 'javascript': [{'examples/pull-requests/discount.js': 'export function discount(total, member) {\n'
                                                       '  if (total >= 100) return 20;\n'
                                                       '  if (member) return 10;\n'
                                                       '  return 0;\n'
                                                       '}\n',
                 'examples/pull-requests/discount.info': 'SF:discount.js\nDA:2,0\nDA:3,0\nDA:4,0\nend_of_record\n',
                 'examples/pull-requests/risk.toml': 'max_crap = 10\n'},
                {'examples/pull-requests/discount.info': 'TN:\n'
                                                         'SF:discount.js\n'
                                                         'FN:1,discount\n'
                                                         'FNDA:3,discount\n'
                                                         'FNF:1\n'
                                                         'FNH:1\n'
                                                         'BRDA:1,0,0,1\n'
                                                         'BRDA:1,1,0,3\n'
                                                         'BRDA:2,2,0,1\n'
                                                         'BRDA:2,3,0,2\n'
                                                         'BRDA:3,4,0,1\n'
                                                         'BRF:5\n'
                                                         'BRH:5\n'
                                                         'DA:1,1\n'
                                                         'DA:2,3\n'
                                                         'DA:3,3\n'
                                                         'DA:4,1\n'
                                                         'DA:5,3\n'
                                                         'LH:5\n'
                                                         'LF:5\n'
                                                         'end_of_record\n'}],
 'go': [{'examples/pull-requests/shipping.go': 'package shipping\n'
                                               '\n'
                                               'func Cost(total int, express bool) int {\n'
                                               '\tif express {\n'
                                               '\t\treturn 10\n'
                                               '\t}\n'
                                               '\tif total >= 100 {\n'
                                               '\t\treturn 0\n'
                                               '\t}\n'
                                               '\treturn 5\n'
                                               '}\n',
         'examples/advisory.toml': '[warn]\ncyclomatic = 2\n'},
        {'examples/pull-requests/shipping.go': 'package shipping\n'
                                               '\n'
                                               'func Cost(total int, express bool) int {\n'
                                               '\tif express {\n'
                                               '\t\treturn 10\n'
                                               '\t}\n'
                                               '\treturn standardCost(total)\n'
                                               '}\n'
                                               '\n'
                                               'func standardCost(total int) int {\n'
                                               '\tif total >= 100 {\n'
                                               '\t\treturn 0\n'
                                               '\t}\n'
                                               '\treturn 5\n'
                                               '}\n'}],
 'python': [{'examples/pull-requests/invoice.py': 'def invoice(customer, amount, currency, street, city, postcode):\n'
                                                  '    return {\n'
                                                  '        "customer": customer,\n'
                                                  '        "payment": (amount, currency),\n'
                                                  '        "address": (street, city, postcode),\n'
                                                  '    }\n'},
            {'examples/pull-requests/invoice.py': 'from typing import NamedTuple\n'
                                                  '\n'
                                                  '\n'
                                                  'class Address(NamedTuple):\n'
                                                  '    street: str\n'
                                                  '    city: str\n'
                                                  '    postcode: str\n'
                                                  '\n'
                                                  '\n'
                                                  'def invoice(customer, amount, currency, address: Address):\n'
                                                  '    return {\n'
                                                  '        "customer": customer,\n'
                                                  '        "payment": (amount, currency),\n'
                                                  '        "address": address,\n'
                                                  '    }\n'}],
 'rust': [{'examples/pull-requests/stock.rs': 'pub fn available(in_stock: u32, reserved: u32) -> u32 {\n'
                                              '    in_stock.saturating_sub(reserved)\n'
                                              '}\n'
                                              '\n'
                                              'pub fn can_ship(in_stock: u32, reserved: u32, requested: u32) -> bool {\n'
                                              '    requested <= available(in_stock, reserved)\n'
                                              '}\n',
           'examples/pull-requests/stock.info': 'SF:stock.rs\nDA:2,3\nend_of_record\n',
           'examples/pull-requests/risk.toml': 'max_crap = 10\n'},
          {'examples/pull-requests/stock.info': 'SF:stock.rs\nDA:1,3\nDA:2,3\nDA:3,3\nDA:5,3\nDA:6,3\nDA:7,3\nend_of_record\n'}],
 'cycle': [{'examples/pull-requests/modules/tax.ts': 'import { TAX_RATE } from "./total";\n'
                                                     '\n'
                                                     'export function tax(cents: number): number {\n'
                                                     '  return Math.round(cents * TAX_RATE);\n'
                                                     '}\n',
            'examples/pull-requests/modules/total.ts': 'import { tax } from "./tax";\n'
                                                       '\n'
                                                       'export const TAX_RATE = 0.2;\n'
                                                       '\n'
                                                       'export function total(cents: number): number {\n'
                                                       '  return cents + tax(cents);\n'
                                                       '}\n'},
           {'examples/pull-requests/modules/rates.ts': 'export const TAX_RATE = 0.2;\n',
            'examples/pull-requests/modules/tax.ts': 'import { TAX_RATE } from "./rates";\n'
                                                     '\n'
                                                     'export function tax(cents: number): number {\n'
                                                     '  return Math.round(cents * TAX_RATE);\n'
                                                     '}\n',
            'examples/pull-requests/modules/total.ts': 'import { tax } from "./tax";\n'
                                                       '\n'
                                                       'export { TAX_RATE } from "./rates";\n'
                                                       '\n'
                                                       'export function total(cents: number): number {\n'
                                                       '  return cents + tax(cents);\n'
                                                       '}\n'}]}
# Verdict, blocking findings, warnings and import cycles before and after each change.
EXPECTED = {
    "typescript": (("review", ["identical_branches"], [], 0), ("continue", [], [], 0)),
    "javascript": (("review", ["crap"], [], 0), ("continue", [], [], 0)),
    "go": (("continue", [], ["cyclomatic"], 0), ("continue", [], [], 0)),
    # CRAPy 0.2.1 blocked the sixth parameter. The 1.0 limits only warn about it.
    "python": (("continue", [], ["parameters"], 0), ("continue", [], [], 0)),
    "rust": (("unverified", [], [], 0), ("continue", [], [], 0)),
    "cycle": (("continue", [], [], 1), ("continue", [], [], 0)),
}
NESTED = """def pick(a, b, c):
    for x in a:
        if x:
            for y in b:
                if y:
                    for z in c:
                        if z:
                            return z
    return None
"""
FLAT = "def pick(a, b, c):\n    return next((z for z in c if z), None)\n"


class Runner:
    """One pull request on one machine."""

    def __init__(self, folder):
        self.folder = Path(folder)
        self.work = self.folder / "work"
        self.work.mkdir()
        self.tools = self.folder / "tools"
        self.tools.mkdir()
        gh = self.tools / "gh"
        gh.write_text(FAKE_GH % sys.executable)
        gh.chmod(0o755)
        self.store = self.folder / "gh.json"
        self.store.write_text(json.dumps({"head": "", "comments": [], "calls": 0}))
        self.runs = 0

    def write(self, files):
        for name, text in files.items():
            path = self.work / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(text)

    @property
    def github(self):
        return json.loads(self.store.read_text())

    def action(self, sha=HEAD, fork=False, comment="false", path=".", config="", coverage="", context="false", advisory=False):
        """Follow action.yml: check the source, then comment when its condition holds."""
        self.runs += 1
        binaries = self.folder / f"run-{self.runs}"
        binaries.mkdir()
        (binaries / "crapy").symlink_to(BINARY)
        out, summary, event = (binaries / name for name in ("output", "summary", "event.json"))
        event.write_text(json.dumps({"pull_request": {"number": 7, "head": {"sha": sha}}}))
        env = {
            "PATH": f"{self.tools}:/usr/bin:/bin", "FAKE_GH_STORE": str(self.store), "CRAPY_BIN_DIR": str(binaries),
            "GITHUB_OUTPUT": str(out), "GITHUB_STEP_SUMMARY": str(summary), "GITHUB_EVENT_PATH": str(event),
            "GITHUB_REPOSITORY": "org/repo", "GITHUB_SERVER_URL": "https://github.com", "GITHUB_RUN_ID": "1",
            "INPUT_PATH": path, "INPUT_CONFIG": config, "INPUT_COVERAGE": coverage, "INPUT_CONTEXT": context,
            "INPUT_COMMENT": comment, "INPUT_FAIL_ON_REVIEW": str(not advisory).lower(),
        }
        state = self.github
        self.store.write_text(json.dumps({**state, "head": sha}))
        check = subprocess.run([sys.executable, "-I", SCRIPTS / "check.py"], cwd=self.work, env=env, capture_output=True, text=True)
        assert out.exists(), check.stderr
        outputs = dict(line.split("=", 1) for line in out.read_text().splitlines())
        if comment != "false" and not fork:
            env["REPORT"] = outputs["report"]
            subprocess.run([sys.executable, "-I", SCRIPTS / "comment.py"], cwd=self.work, env=env, check=True, capture_output=True, text=True)
        report = json.loads(Path(outputs["report"]).read_text())
        return check, outputs["verdict"], report, summary.read_text()


def demo_inputs(case):
    run = subprocess.run([sys.executable, "-I", SCRIPTS / "demo.py", case, "--inputs"], check=True, capture_output=True, text=True)
    return dict(line.split("=", 1) for line in run.stdout.splitlines())


class Action(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.runner = Runner(folder.name)

    def test_the_six_demos_keep_their_outcomes(self):
        for case, versions in DEMOS.items():
            with self.subTest(case), tempfile.TemporaryDirectory() as folder:
                runner, inputs = Runner(folder), demo_inputs(case)
                for sha, files, expected in zip((BASE, HEAD), versions, EXPECTED[case], strict=True):
                    runner.write(files)
                    check, verdict, report, summary = runner.action(sha, comment="per-commit", **inputs)
                    metrics = [sorted(item["metric"] for item in report.get(key, [])) for key in ("findings", "warnings")]
                    cycles = len(report.get("modules", {}).get("cycles", []))
                    self.assertEqual((verdict, *metrics, cycles), expected)
                    self.assertEqual(check.returncode, {"continue": 0, "review": 1, "unverified": 2}[verdict])
                    self.assertIn(verdict, summary)
                before, after = runner.github["comments"]
                self.assertNotIn("Changes since", before)
                self.assertIn("Passed", after)
                self.assertIn(f"Changes since [{BASE[:7]}]", after)

    def test_a_fork_gets_checks_and_no_comment(self):
        self.runner.write({"a.py": NESTED})
        condition = (ROOT / "action.yml").read_text().split("Post the CRAPy report", 1)[1]
        self.assertIn("github.event.pull_request.head.repo.full_name == github.repository", condition)
        check, verdict, _, summary = self.runner.action(fork=True, comment="true")
        self.assertEqual((verdict, check.returncode), ("review", 1))
        self.assertIn("::error file=a.py,line=1::pick violates", check.stdout)
        self.assertIn("1 functions", summary)
        self.assertEqual(self.runner.github["calls"], 0)

    def test_a_rerun_updates_its_comment_and_keeps_the_comparison(self):
        for mode in ("true", "per-commit"):
            with self.subTest(mode), tempfile.TemporaryDirectory() as folder:
                runner = Runner(folder)
                runner.write({"a.py": NESTED})
                runner.action(BASE, comment=mode)
                runner.write({"a.py": FLAT})
                runner.action(HEAD, comment=mode)
                first = runner.github["comments"]
                self.assertEqual(len(first), 1 if mode == "true" else 2)
                runner.action(HEAD, comment=mode)
                self.assertEqual(runner.github["comments"], first)

    def test_a_lost_comment_never_changes_the_verdict(self):
        self.runner.write({"a.py": NESTED})
        verdicts = [self.runner.action(BASE, comment="true")[1]]
        for damaged in (["text"], ["<!-- crapy-metrics-v1 broken -->"], []):
            self.runner.store.write_text(json.dumps({"head": HEAD, "comments": damaged, "calls": 0}))
            verdicts.append(self.runner.action(HEAD, comment="true")[1])
        self.assertEqual(verdicts, ["review"] * 4)

    def test_the_comment_shows_the_metrics_that_decide(self):
        self.runner.write({"a.py": NESTED})
        _, _, report, _ = self.runner.action(BASE, comment="per-commit")
        function = report["files"][0]["functions"][0]
        self.assertGreater(function["cognitive"], 20)
        self.assertGreater(function["nesting"], 4)
        self.runner.write({"a.py": FLAT})
        _, _, report, _ = self.runner.action(HEAD, comment="per-commit")
        flat = report["files"][0]["functions"][0]
        before, after = self.runner.github["comments"]
        header = next(line for line in before.splitlines() if line.startswith("| Function"))
        self.assertIn("| Cognitive |", header)
        row = next(line for line in before.splitlines() if line.startswith("| `pick`"))
        self.assertEqual(len(row.split("|")), len(header.split("|")))
        self.assertIn(f"| {function['cognitive']} |", row)
        self.assertIn(f"Cognitive complexity **{function['cognitive']} → {flat['cognitive']}**", after)
        self.assertIn(f"Nesting **{function['nesting']} → {flat['nesting']}**", after)
        self.assertIn(f"Code lines **{function['code_lines']} → {flat['code_lines']}**", after)

    def test_a_comment_from_the_previous_action_starts_a_new_baseline(self):
        self.runner.write({"a.py": NESTED})
        self.runner.action(BASE, comment="true")
        body = self.runner.github["comments"][0]
        head, _, state = body.rpartition("<!-- crapy-metrics-v1 ")
        if head:
            pair = json.loads(state[:-4])
            pair[0]["functions"] = {key: values[:5] for key, values in pair[0]["functions"].items()}
            body = f"{head}<!-- crapy-metrics-v1 {json.dumps(pair)} -->"
        self.runner.store.write_text(json.dumps({"head": HEAD, "comments": [body], "calls": 0}))
        self.runner.write({"a.py": FLAT})
        self.runner.action(HEAD, comment="true")
        (after,) = self.runner.github["comments"]
        self.assertIn("Passed", after)
        self.assertNotIn("Changes since", after)

    def test_without_git_the_scan_works_and_a_comparison_is_unverified(self):
        self.runner.write({"a.py": FLAT})
        self.assertEqual(self.runner.action()[1], "continue")
        run = subprocess.run([BINARY, ".", "--diff=HEAD", "--ratchet", "--json"], cwd=self.runner.work, capture_output=True, text=True)
        self.assertEqual(run.returncode, 2, run.stderr)
        self.assertEqual(json.loads(run.stdout)["verdict"], "unverified")

    def test_the_documented_change_check_gives_one_answer_everywhere(self):
        git = ["git", "-c", "user.name=t", "-c", "user.email=t@example.com", "-c", "commit.gpgsign=false"]
        source = self.runner.work
        subprocess.run([*git, "init", "-q", "-b", "main"], cwd=source, check=True)
        for text in (FLAT, NESTED):
            self.runner.write({"a.py": text})
            subprocess.run([*git, "add", "."], cwd=source, check=True)
            subprocess.run([*git, "commit", "-qm", "step"], cwd=source, check=True)
        clone = self.runner.folder / "clone"
        subprocess.run([*git, "clone", "-q", source, clone], check=True)
        subprocess.run([*git, "checkout", "-q", "--detach"], cwd=clone, check=True)
        answers = []
        for place in (source, clone):
            base = subprocess.run([*git, "rev-parse", "HEAD^"], cwd=place, check=True, capture_output=True, text=True).stdout.strip()
            run = subprocess.run([BINARY, ".", f"--diff={base}", "--ratchet", "--json"], cwd=place, capture_output=True, text=True)
            report = json.loads(run.stdout)
            answers.append((run.returncode, report["verdict"], report["comparison"]["changes"]))
        self.assertEqual(answers[0], answers[1])
        self.assertEqual(answers[0][:2], (1, "review"))


if __name__ == "__main__":
    unittest.main()
