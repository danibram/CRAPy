"""Purpose: Check the frozen fragmentation candidate and the recorded decision.
Invariants: The candidate was fixed before the triples existed; a failed gate is recorded, not repaired.
Verify: python3 -m unittest discover -s benchmark -p test_fragmentation_score.py
"""

import json
import unittest
from pathlib import Path

import fragmentation_score as study
from fragmentation import TRIPLES

ROOT = Path(__file__).resolve().parents[1]


def cost(functions, entry):
    helpers = [f for name, f in functions.items() if name != entry]
    return round(sum(f["cognitive"] ** 2 / 20 for f in functions.values()) + sum(1 + max(0, f["parameters"] - 2) for f in helpers), 6)


class Score(unittest.TestCase):
    def test_the_candidate_is_the_frozen_formula(self):
        rows = {"main": {"cognitive": 10, "parameters": 6}, "a": {"cognitive": 4, "parameters": 1}, "b": {"cognitive": 0, "parameters": 5}}
        self.assertEqual(study.cost(rows, "main"), 10.8)
        self.assertEqual(study.cost(rows, "main"), cost(rows, "main"))

    def test_the_record_replays_and_the_gate_follows(self):
        record = json.loads((ROOT / "research/fragmentation.json").read_text())
        self.assertEqual(record, study.record())
        self.assertEqual([r["name"] for r in record["triples"]], [t.name for t in TRIPLES])
        for row in record["triples"]:
            for variant in ("base", "trivial", "genuine"):
                got = row[variant]
                self.assertEqual(got["candidate"], cost(got["functions"], got["entry"]))
        names = ("candidate", "v2_task_loss", "v2_worst_health")
        better = {"candidate": lambda a, b: a < b, "v2_task_loss": lambda a, b: a < b, "v2_worst_health": lambda a, b: a > b}
        for name in names:
            worse, gains, wrong = 0, 0, 0
            for row in record["triples"]:
                base, trivial, genuine = (row[v][name] for v in ("base", "trivial", "genuine"))
                worse += better[name](base, trivial)
                gains += better[name](genuine, base)
                wrong += better[name](base, genuine)
            expected = {"trivial_penalized": worse, "genuine_improved": gains, "genuine_penalized": wrong,
                        "passes": worse >= 8 and gains >= 8 and wrong <= 1}
            self.assertEqual(record["results"][name], expected, name)

    def test_the_note_states_the_outcome(self):
        note = (ROOT / "research/fragmentation.md").read_text()
        passes = json.loads((ROOT / "research/fragmentation.json").read_text())["results"]["candidate"]["passes"]
        self.assertIn("**passed**" if passes else "**failed**", note)
        self.assertIn("fragmentation.md", (ROOT / "research/README.md").read_text())
        self.assertIn("fragmentation.md", (ROOT / "docs/plans/validation.md").read_text())


if __name__ == "__main__":
    unittest.main()
