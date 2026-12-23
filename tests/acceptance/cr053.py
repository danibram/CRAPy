# Purpose: Replay the CR-053 confirmation of the release candidate from its recorded functions and blind votes.
# Invariants: Standard library only; never scans or asks a model. Uses the counting rules of CR-064.
#   No majority counts as not actionable. A missing record raises MissingStudy, never a negative decision.
# Verify: python3 -I tests/acceptance/cr053.py -v
"""Recompute whether the release candidate passed its launch gate."""

import copy
import hashlib
import importlib.util
import json
import re
import unittest
from collections import Counter
from pathlib import Path

HERE = Path(__file__).resolve().parent
SPEC = importlib.util.spec_from_file_location("cr064", HERE / "cr064.py")
cr064 = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(cr064)
RECORD = "research/release-confirmation.json"
NOTE = "research/release-confirmation.md"


def replay(record):
    projects = {p["project"]: p for p in record["projects"]}
    for p in projects.values():
        cr064.check(p["eligible"] == p["parsed"] + len(p["rejected"]), f"{p['project']}: a lost file")
        cr064.check(re.fullmatch("[0-9a-f]{40}", p["revision"]) and re.fullmatch("[0-9a-f]{64}", p["archive_sha256"]), "bad pin")
    functions = []
    for number, row in enumerate(record["functions"], 1):
        item = dict(zip(cr064.ROW, row, strict=True))
        item["measures"] = dict(zip(cr064.METRICS, item["measures"], strict=True))
        cr064.check(cr064.flags(item["measures"], cr064.FINAL), f"{number}: the default limits do not flag it")
        functions.append({"id": f"R5-{number:03d}", "language": projects[item["project"]]["language"], **item})
    cr064.check(len({(f["language"], f["body"]) for f in functions}) == len(functions) == 100, "one hundred different functions")
    for part in ("projects", "functions"):
        cr064.check(record[part + "_sha256"] == cr064.digest(record[part]), f"the {part} changed")
    votes = cr064.replay_votes(record, functions)
    parsed = {language: [0, 0] for language in cr064.LANGUAGES}
    for p in projects.values():
        parsed[p["language"]][0] += p["parsed"]
        parsed[p["language"]][1] += p["eligible"]
    return functions, votes, cr064.gate(cr064.count(functions, votes), parsed)


class Confirmation(unittest.TestCase):
    def setUp(self):
        self.record = cr064.read(RECORD)

    def test_the_candidate_passes(self):
        _, _, result = replay(self.record)
        self.assertEqual(result, {
            "flagged": 100, "actionable": 73, "noise": 27, "other": 0, "actionable_without_tiebreak": 58,
            "coverage": {"go": [1261, 1273], "javascript": [25, 25], "python": [3980, 3980], "rust": [1722, 1728], "typescript": [10223, 10224]},
            "passes": True,
        })

    def test_the_projects_were_never_used_before(self):
        names, _ = cr064.known()
        names |= {p["project"].casefold() for p in cr064.read(cr064.PROJECTS)["projects"]}
        text = json.dumps(cr064.read("research/rules.json")["fresh_projects"]).casefold()
        mine = [p["project"].casefold() for p in self.record["projects"]]
        self.assertEqual(Counter(p["language"] for p in self.record["projects"]), dict.fromkeys(cr064.LANGUAGES, 2))
        self.assertFalse(set(mine) & names)
        self.assertFalse([name for name in mine if name in text])

    def test_the_judges_read_the_same_instructions_as_before(self):
        self.assertEqual(self.record["prompt"], cr064.read(cr064.votes_file("confirm-2"))["prompt"])

    def test_each_reason_alone_and_together(self):
        functions, votes, _ = replay(self.record)
        cells = {}
        for f in functions:
            m = f["measures"]
            reasons = [name for name in ("cognitive", "nesting") if m[name] > cr064.FINAL[name]]
            reasons += ["code_lines"] if m["code_lines"] > 80 and m["cognitive"] > 5 else []
            cell = cells.setdefault(reasons[0] if len(reasons) == 1 else "several", [0, 0])
            cell[0] += cr064.settle(votes[f["id"]]) == "actionable"
            cell[1] += 1
        self.assertEqual(cells, {"cognitive": [27, 44], "code_lines": [4, 13], "several": [42, 43]})
        note = (cr064.BASE / NOTE).read_text()
        for words in ("73", "58", "27 of 44", "4 of 13", "42 of 43", "ce29636", "kue"):
            self.assertIn(words, note)

    def test_a_changed_vote_or_a_worse_result_is_caught(self):
        record = copy.deepcopy(self.record)
        name = next(n for n, v in record["votes"].items() if v["opus"][0] == v["astra"][0] == "actionable")
        record["votes"][name]["opus"][0] = "noise"
        with self.assertRaises(ValueError):
            replay(record)
        counts = {"actionable": 69, "noise": 31}
        self.assertFalse(cr064.gate(counts, {"go": [100, 100]})["passes"])
        self.assertFalse(cr064.gate({"actionable": 73, "noise": 27}, {"go": [98, 100]})["passes"])

    def test_the_record_is_the_one_the_designer_froze(self):
        digest = hashlib.sha256((cr064.BASE / RECORD).read_bytes()).hexdigest()
        self.assertEqual(digest, "4530051870dfb6c6ed30ab3f22767815762ae104da5b079dcb4d248a28abc843")


if __name__ == "__main__":
    unittest.main()
