import json
import unittest

import numpy as np
from corpus import BASE, METRICS, Engine, sha
from human import LOCK, difficulty, files, match
from weights import OUTPUT, evaluate, features, model


class HumanTests(unittest.TestCase):
    def test_inverted_question_and_expected_rating(self):
        self.assertEqual(difficulty("{1,0,0,0}"), 0)
        self.assertEqual(difficulty("{1,0,0,0}", reverse=True), 1)
        self.assertAlmostEqual(difficulty("{0.25,0,0,0.75}"), 0.75)
        with self.assertRaises(ValueError):
            difficulty("{0,0,0,0}")

    def test_must_match_one_exact_range(self):
        row = [2, 10, "a"]
        self.assertEqual(match([row], 2, 10), row)
        self.assertIsNone(match([row, row], 2, 10))
        self.assertIsNone(match([row], 3, 10))

    def test_one_label_per_file_preserves_size_below_limits(self):
        data = [
            (
                "A",
                [[1, 4, "a", 1, 0, 0, 2, 0, 0, 0], [5, 7, "b", 1, 0, 0, 3, 0, 0, 0]],
                {},
            )
        ]
        x = features(data, dict.fromkeys(METRICS, 10))
        self.assertEqual(x["reweighted"].shape, (1, 7))
        self.assertEqual(x["v1"][0, 0], 0)
        np.testing.assert_allclose(x["size_and_count"], np.log1p([[5, 2]]))
        self.assertAlmostEqual(x["body_lines"][0, 0], np.log1p(5))

    def test_nonnegative_fit_and_constant_columns(self):
        x = np.array([[0, 1], [1, 1], [2, 1]], dtype=float)
        offset, slopes = model(x, np.array([1.0, 0.5, 0.0]))
        self.assertAlmostEqual(offset, 0.5)
        np.testing.assert_allclose(slopes, [0, 0])

    def test_leave_one_project_out_excludes_labels(self):
        x = np.tile(np.arange(6)[:, None], (1, len(METRICS)))
        groups = np.array(["A", "A", "B", "B", "B", "B"])
        design = {
            "training_mean": np.zeros((6, 1)),
            "body_lines": x[:, [0]],
            "raw_totals": x,
            "reweighted": x,
        }
        first = evaluate(design, np.array([1, 1, 0, 0, 0, 1]), groups, True)
        second = evaluate(design, np.array([0, 1, 0, 0, 0, 1]), groups, True)
        self.assertEqual(
            first["weights_by_held_out_project"]["A"],
            second["weights_by_held_out_project"]["A"],
        )
        self.assertAlmostEqual(first["held_out"]["A"]["mae"]["training_mean"], 0.75)
        self.assertNotIn("average_precision", first["held_out"]["A"])
        self.assertIn("average_precision", first["held_out"]["B"])

    def test_report_and_sources(self):
        report = json.loads(OUTPUT.read_text())
        self.assertEqual(report["lock_sha256"], sha(LOCK))
        self.assertEqual(report["cargo_lock_sha256"], sha(BASE / "Cargo.lock"))
        self.assertFalse(report["runtime_weights_changed"])
        with Engine() as engine:
            self.assertEqual(report["header"], engine.header)
        methods = [row["signature"] for row in files() if row["signature"]]
        self.assertEqual(len(set(methods)), len(methods))
        studies = report["experiments"]
        self.assertEqual(len(methods), studies["comprehension"]["observations"])
        for exp in studies.values():
            for out in exp["outcomes"].values():
                self.assertEqual(len(out["held_out"]), exp["projects"])
                self.assertEqual(
                    sum(f["observations"] for f in out["held_out"].values()),
                    exp["observations"],
                )
                for key in ["refit_all", "raw_totals_refit"]:
                    self.assertTrue(all(v >= 0 for v in out[key]["slopes"].values()))
                    shares = out[key]["shares"]
                    if shares:
                        self.assertAlmostEqual(sum(shares.values()), 1, places=5)
        priority = studies["priority"]
        counts = priority["selection"]
        excluded = sum(
            counts[k]
            for k in [
                "duplicate_methods",
                "different_revision",
                "range_mismatch",
                "unmeasured_methods",
            ]
        )
        self.assertEqual(
            priority["observations"] + excluded, counts["labelled_methods"]
        )
