# Purpose: Check which gaps a sensor log can tolerate during one excursion.
# Invariants: Missing readings contribute neither a temperature nor a threshold sample.
# Verify: python3 -m unittest

import unittest

from coldchain import Alert, alerts


class GapTests(unittest.TestCase):
    def test_cold_pair_spans_one_gap(self):
        self.assertEqual(alerts([None, 1, None, -4, None]), [Alert("cold", 1, 3, -4)])

    def test_repeated_gaps_keep_the_peak_and_original_indices(self):
        self.assertEqual(
            alerts([8, 9, None, 12, None, 10, None, 1, None, 0]),
            [Alert("hot", 1, 5, 12), Alert("cold", 7, 9, 0)],
        )

    def test_a_gap_does_not_count_as_the_third_hot_reading(self):
        self.assertEqual(alerts([9, None, 11]), [])

    def test_join_two_runs_that_already_qualify(self):
        self.assertEqual(
            alerts([0, -6, None, 1, -2, None, None, -3, 1]),
            [Alert("cold", 0, 4, -6), Alert("cold", 7, 8, -3)],
        )

    def test_long_gaps_safe_readings_and_side_changes_break_the_run(self):
        for barrier in [[None, None], [None, None, None], [None, 2], [8, None], [9]]:
            with self.subTest(barrier=barrier):
                self.assertEqual(alerts([1, *barrier, 0]), [])
