# Purpose: Check alert thresholds, peak temperatures and original sample indices.
# Invariants: Temperatures from 2 through 8 degrees are safe.
# Verify: python3 -m unittest

import unittest

from coldchain import Alert, alerts


class AlertTests(unittest.TestCase):
    def test_short_excursions_and_empty_logs(self):
        self.assertEqual(alerts([]), [])
        self.assertEqual(alerts([None, 1, 2, 9, 10, 8, 9, 9]), [])

    def test_adjacent_excursions_change_side_without_a_safe_reading(self):
        self.assertEqual(
            alerts([2, 1, -3, 10, 14, 11, 0, 1]),
            [Alert("cold", 1, 2, -3), Alert("hot", 3, 5, 14), Alert("cold", 6, 7, 0)],
        )

    def test_safe_boundaries_end_runs(self):
        self.assertEqual(
            alerts([1, 1, 2, 0, 0, 8, 10, 10, 10, 9, 8]),
            [Alert("cold", 0, 1, 1), Alert("cold", 3, 4, 0), Alert("hot", 6, 9, 10)],
        )

    def test_missing_samples_before_and_after_a_run(self):
        self.assertEqual(alerts([None, -5, -2, None]), [Alert("cold", 1, 2, -5)])
