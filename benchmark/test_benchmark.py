import json
import unittest
from dataclasses import replace
from unittest.mock import patch

import run
from fixtures import CASES, combined, wrapped


class RefactoringTests(unittest.TestCase):
    def test_examples(self):
        names = {case.name for case in CASES}
        self.assertEqual(len(names), len(CASES))
        for case in CASES:
            with self.subTest(case=case.name):
                self.assertIn(case.direction, {"improve", "worsen", "tie"})
                run.verify(case)

    def test_mutant_fails_before_scoring(self):
        case = next(case for case in CASES if case.name == "guard_clauses")
        mutant = replace(case, after=lambda active, verified, seats: "book")
        with (
            patch.object(run, "CASES", (case, mutant)),
            patch.object(run, "scan") as scan,
        ):
            with self.assertRaisesRegex(ValueError, "guard_clauses failed"):
                run.benchmark()
            scan.assert_not_called()

    def test_empty_domain_cannot_pass(self):
        with self.assertRaisesRegex(ValueError, "no examples"):
            run.verify(replace(CASES[0], inputs=()))

    def test_includes_transitive_helpers(self):
        self.assertEqual(
            set(run.task(combined)), {"combined", "bulk_charge", "route_for"}
        )
        self.assertEqual(set(run.task(wrapped)), {"wrapped", "relay", "half"})

    def test_worst_health_can_hide_added_work(self):
        def stats(*scores):
            return {"v2": run.aggregate([{"structural_health": h} for h in scores])}

        self.assertEqual(
            run.compare(stats(80), stats(90, 90, 90), "v2"),
            {"worst": "improve", "task": "worsen"},
        )
        self.assertEqual(
            run.compare(stats(80), stats(80), "v2"), {"worst": "tie", "task": "tie"}
        )

    def test_missing_metric_is_not_zero(self):
        rows = [
            {"experimental": {"nesting_area": 0, "max_expression_operators": 3}},
            {
                "experimental": {
                    "nesting_area": 1,
                    "max_expression_operators": 2,
                    "local_duplicate_statements": 1,
                }
            },
        ]
        values = run.experimental(rows)
        self.assertEqual(values["nesting_area"], 1)
        self.assertEqual(values["max_expression_operators"], 3)
        self.assertIsNone(values["local_duplicate_statements"])

    def test_report_and_controls(self):
        results = json.loads((run.HERE / "results.json").read_text())
        self.assertEqual(run.markdown(results), (run.HERE / "results.md").read_text())
        self.assertEqual([x["name"] for x in results["cases"]], [c.name for c in CASES])
        for pair in results["cases"]:
            if pair["name"] == "relocate":
                self.assertEqual(pair["before"], pair["after"])
            if pair["name"] in ("rename", "comment", "relocate"):
                for observed in pair["observed"].values():
                    self.assertEqual(observed, {"worst": "tie", "task": "tie"})
            self.assertEqual(set(pair["observed"]), set(run.MODELS))
            if pair["name"] in ("wrap_expression", "pack_statements"):
                for model in ("v3", "v3-language"):
                    self.assertEqual(
                        pair["observed"][model], {"worst": "tie", "task": "tie"}
                    )
