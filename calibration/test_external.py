import json
import unittest
from unittest.mock import Mock, patch

import numpy as np
from corpus import BASE, MANIFEST, sha
from external import (
    RESULT,
    adjust_for_lines,
    correlations,
    js_study,
    measure,
    python_study,
)
from external_data import (
    LOCK,
    javascript,
    js_digest,
    match_version,
    python_votes,
    rust_questions,
)
from language_profiles import PROFILE
from scales_v3 import OUTPUT as V3
from scales_v3 import V2
from scipy.stats import spearmanr


class ExternalValidationTests(unittest.TestCase):
    def test_exactly_one_presented_variant(self):
        versions = {"typed": b"const i:number = 1", "untyped": b"const i = 1"}
        self.assertEqual(match_version(versions["untyped"], versions), "untyped")
        for code in (b"const i = 1\n", b""):
            with self.assertRaises(ValueError):
                match_version(code, versions)
        with self.assertRaises(ValueError):
            match_version(b"a", {"typed": b"a", "untyped": b"a"})

    def test_js_pin_checks_source_and_results(self):
        code = '<pre class="language-js"><code><span>x</span> &amp;&amp; y</code></pre>'
        source = '<h2 id="if">' + (f"<p>Left</p>{code}<p>Right</p>{code}") * 6
        table = '<h3 id="if"><table><tr><th>Metric</th><th>A</th><th>B</th><th>P</th></tr><tr><td>Time taken</td><td>2</td><td>3</td><td>0.01</td></tr></table>'
        values = javascript(source, table)
        self.assertEqual(values["if"]["pairs"][0][0], "x && y")
        self.assertEqual(values["if"]["outcomes"]["time"], [2, 3])
        self.assertNotEqual(
            js_digest(values),
            js_digest(javascript(source, table.replace(">2<", ">4<"))),
        )
        self.assertNotEqual(
            js_digest(values),
            js_digest(javascript(source.replace(">x<", ">z<"), table)),
        )

    def test_incomplete_pairs_do_not_contribute_to_either_side(self):
        scan = Mock(
            side_effect=[
                {"v2": 1, "v3": 2, "v3_language": 4},
                {"v2": 3, "v3": 4, "v3_language": 5},
                {"v2": 100, "v3": 100},
                {"excluded": "no_functions"},
            ]
        )
        group = {
            "labels": ["a", "b"],
            "pairs": [["a", "b"], ["c", "d"]],
            "outcomes": {"time": [1, 2]},
        }
        row = js_study(scan, {"control": group})["control"]
        self.assertEqual(row["complete_pairs"], 1)
        self.assertEqual(
            row["mean_loss"], {"v2": [1, 3], "v3": [2, 4], "v3_language": [4, 5]}
        )
        self.assertEqual(row["published"], group["outcomes"])

    def test_human_votes_only(self):
        row = {
            "metadata": {
                "language": "python",
                "human_annotated": True,
                "repository_name": "A/B",
            },
            "submission": "source",
            "quality_scores": {"readability": 5},
            "human_scores": [
                {"annotator_id": i, "scores": {"readability": i}} for i in [1, 2, 3]
            ],
        }
        self.assertEqual(python_votes(row), ("a/b", "source", 2))
        row["human_scores"][1]["annotator_id"] = 1
        with self.assertRaises(ValueError):
            python_votes(row)
        row["metadata"]["human_annotated"] = False
        with self.assertRaises(ValueError):
            python_votes(row)

    def test_exclude_training_and_duplicate_bodies(self):
        engine = Mock()
        seen = {"python": {"train"}}

        def result(body):
            return {
                "language": "python",
                "rows": [[1, 2, body, 1, 1, 1, 1, 1, 1, 1, {}]],
            }

        engine.scan.return_value = result("train")
        self.assertEqual(
            measure(engine, "probe.py", "source", seen, [])["excluded"],
            "training_overlap",
        )
        engine.scan.side_effect = [result(name) for name in ("train", "x", "x", "y")]
        with (
            patch(
                "external.compare_models",
                return_value={
                    "body_lines": [1, 2],
                    "v2": [1, 2],
                    "v3": [1, 2],
                    "v3_language": [1, 2],
                },
            ),
            patch("external.python_stats", return_value={}) as stats,
        ):
            report = python_study(
                engine, [("repo", "source", i) for i in [1, 2, 4, 5]], seen, []
            )
            self.assertEqual(
                report["excluded"], {"duplicate_body": 1, "training_overlap": 1}
            )
            np.testing.assert_array_equal(stats.call_args.args[1], [3, 0])

    def test_tied_ranks_and_line_control(self):
        y = np.array([1, 1, 3, 4, 5])
        x = np.column_stack(([1, 2, 2, 3, 5], y, -y))
        np.testing.assert_allclose(
            correlations(y, x), [spearmanr(y, x[:, 0]).statistic, 1, -1]
        )
        np.testing.assert_allclose(adjust_for_lines(y, x), [1, -1])

    def test_rust_tracing_matches_ids_and_rejects_bad_aggregates(self):
        item = {
            "type": "Tracing",
            "id": "a",
            "prompt": {"program": "fn main() {}"},
            "answer": {"doesCompile": False},
        }
        table = {
            "id": {"1": "b", "0": "a"},
            "acc": {"0": 0.75, "1": 1.0},
            "N": {"0": 4, "1": 3},
        }
        self.assertEqual(
            rust_questions([item], table), [("a", "fn main() {}", False, 4, 0.75)]
        )
        with self.assertRaises(ValueError):
            rust_questions([item, item], table)
        with self.assertRaises(ValueError):
            rust_questions([{**item, "id": "missing"}], table)
        table["acc"]["0"] = 0.7
        with self.assertRaises(ValueError):
            rust_questions([item], table)

    def test_locked_cohorts(self):
        report = json.loads(RESULT.read_text())
        self.assertEqual(
            report["inputs"],
            {
                p.name: sha(p)
                for p in (LOCK, MANIFEST, V2, V3, PROFILE, BASE / "Cargo.lock")
            },
        )
        go = report["go"]
        self.assertEqual(
            (go["respondents"], go["retained"], go["responses"]), (79, 6, 474)
        )
        self.assertEqual(go["tasks"]["9.go"], {"excluded": "fragment"})
        alternate = go["training_csv_sensitivity"]
        self.assertEqual(alternate["responses"], 486)
        self.assertEqual(alternate["spearman"], go["spearman"])
        rust = report["rust"]
        self.assertEqual(rust["all"]["received"], 64)
        self.assertEqual(rust["all"]["excluded"], {"training_overlap": 4})
        for key in ("received", "retained", "responses"):
            self.assertEqual(
                rust["all"][key], rust["compiles"][key] + rust["does_not_compile"][key]
            )
        ts = report["typescript"]
        self.assertEqual(len(ts["tasks"]), 4)
        grades = [v for variants in ts["tasks"].values() for v in variants.values()]
        self.assertEqual(sum(v["answers"] for v in grades), 88)
        self.assertEqual(sum(v["correct"] for v in grades), 56)
        self.assertEqual(len(ts["complete_pairs"]), 3)
        py = report["python"]
        self.assertEqual(py["retained"] + sum(py["excluded"].values()), 240)
        js = report["javascript"]
        self.assertEqual(len(js), 6)
        self.assertEqual(
            sum(d["complete_pairs"] + len(d["excluded_pairs"]) for d in js.values()), 36
        )
