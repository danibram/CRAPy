import json
import unittest
from unittest.mock import patch

import numpy as np
from advisories import OUTPUT, PROJECTS, TRIALS, compare
from ai_review import original_key
from corpus import METRICS
from language_profiles import LANGUAGES
from review import OBSERVATIONS, rules


class AdvisoryTests(unittest.TestCase):
    def test_only_new_warnings_on_passing_functions(self):
        policy = json.loads(OBSERVATIONS.read_text())["header"]["policy"]
        limits = rules(policy)[0]
        counts = np.array([[TRIALS.get(m, 0) for m in METRICS]] * 4)
        counts[1:, METRICS.index("code_lines")] += 1
        counts[2, METRICS.index("cyclomatic")] = policy["cyclomatic"] + 1
        data = compare(counts, limits, np.array([True, True, True, False]))
        self.assertEqual(data["default_reviews"], 1)
        self.assertEqual(
            data["code_lines"], {"warnings": 2, "requested": 1, "accepted": 1}
        )
        self.assertEqual(data["cyclomatic"]["warnings"], 0)
        self.assertEqual(data["parameters"]["warnings"], 0)

    def test_two_projects_per_language_and_strict_ai_only(self):
        data = json.loads(OUTPUT.read_text())
        self.assertEqual(set(data["projects"]), PROJECTS)
        self.assertEqual(set(data["strict_ai_consensus"]), set(LANGUAGES))
        for lang in LANGUAGES:
            self.assertEqual(
                sum(p["language"] == lang for p in data["projects"].values()), 2
            )
            result = data["strict_ai_consensus"][lang]
            for metric in TRIALS:
                trial = result[metric]
                self.assertEqual(
                    trial["requested"] + trial["accepted"], trial["warnings"]
                )
                self.assertLessEqual(
                    trial["warnings"], result["functions"] - result["default_reviews"]
                )

    def test_missing_human_kit_reconstructs_and_verifies_exclusions(self):
        with (
            patch("ai_review.KIT") as kit,
            patch("ai_review.draw", return_value=[]),
            patch("ai_review.save") as verify,
        ):
            (kit / "key.json").exists.return_value = False
            key = original_key()
            self.assertEqual(key["cases"], {})
            verify.assert_called_once()
            self.assertIs(verify.call_args.args[-1], True)
