import json
import unittest

import numpy as np
from candidates import MAX, RESULT, SUM, aggregate, compare, nested_selection
from corpus import BASE, Engine, sha, study_lock
from human import LOCK


class CandidateTests(unittest.TestCase):
    def test_file_aggregation_preserves_missing_paths(self):
        with Engine(experimental=True) as engine:
            rows = engine.scan(
                "Demo.java",
                """class Demo {
            int a(int x){ return x+1; }
            int b(int y){ try {return a(y);} catch(Exception e){return 0;} }
            }""",
            )["rows"]
        self.assertEqual(len(rows), 2)
        raw, extra = aggregate(rows)
        self.assertEqual(raw[2], 2)
        self.assertIsNone(extra["npath"])
        self.assertEqual(extra["simple_statements"], 3)
        self.assertEqual(extra["max_expression_operators"], 1)
        self.assertEqual(extra["tracked_variables"], 2)

    def test_pairwise_comparison_drops_missing_from_both_sides(self):
        x = np.zeros((4, 1))
        y = np.array([0, 1, 1, 1], dtype=float)
        groups = np.array(["a", "a", "b", "b"])
        data = compare(x, y, groups, np.array([0, np.nan, 0, 0]))
        self.assertEqual(data["observations"], 3)
        self.assertEqual(data["baseline_mae"], 1)
        self.assertEqual(data["delta_mae"], 0)

    def test_outer_labels_and_missingness_cannot_choose_the_metric(self):
        x = np.zeros((8, 1))
        y = np.tile([0.0, 1.0], 4)
        groups = np.repeat(["a", "b", "c", "d"], 2)
        extra = y.copy()
        result = nested_selection(x, y, groups, {"signal": extra, "useless": x[:, 0]})
        selected = result["held_out"]["a"]["selected"]
        self.assertEqual(selected, "signal")
        extra[0] = np.nan
        y[:2] = [1, 0]
        changed = nested_selection(x, y, groups, {"signal": extra, "useless": x[:, 0]})
        fold = changed["held_out"]["a"]
        self.assertEqual(fold["selected"], selected)
        self.assertEqual(fold["fallback"], 1)
        self.assertEqual(changed["held_out"]["b"]["selected"], "baseline")

    def test_report_and_label_cohorts(self):
        report = json.loads(RESULT.read_text())
        self.assertEqual(report["lock_sha256"], sha(LOCK))
        self.assertEqual(report["cargo_lock_sha256"], sha(study_lock()))
        with Engine(experimental=True) as engine:
            self.assertEqual(report["header"], engine.header)
        studies = json.loads((BASE / "research/human-results.json").read_text())[
            "experiments"
        ]
        for target, info in report["outcomes"].items():
            reference = next(s for s in studies.values() if target in s["outcomes"])
            self.assertEqual(reference["observations"], info["observations"])
            self.assertEqual(info["projects"], len(info["nested"]["held_out"]))
            self.assertEqual(set(info["candidates"]), set(SUM + MAX))
            self.assertAlmostEqual(
                info["nested"]["baseline_mae"],
                reference["outcomes"][target]["macro_mae"]["raw_totals"],
                places=5,
            )
