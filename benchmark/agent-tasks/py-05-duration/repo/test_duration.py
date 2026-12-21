# Purpose: Test reminder lead time in minutes.
# Invariants: Units ignore case and outer spaces. Negative amounts and unknown units raise distinct errors.
# Verify: python3 -m unittest

import unittest

from duration import duration_minutes


class DurationTests(unittest.TestCase):
    def test_unit_aliases_and_normalization(self):
        for unit in ["m", " MIN ", "minutes"]:
            self.assertEqual(duration_minutes(2, unit), 2)
        for unit in ["H", "hr", "Hours"]:
            self.assertEqual(duration_minutes(3, unit), 180)
        for unit in ["d", "days"]:
            self.assertEqual(duration_minutes(2, unit), 2880)
        self.assertEqual(duration_minutes(2, "weeks"), 20160)
        self.assertEqual(duration_minutes(0, "min"), 0)

    def test_validate_amount_before_unit(self):
        with self.assertRaisesRegex(ValueError, "negative duration"):
            duration_minutes(-1, "h")
        with self.assertRaisesRegex(ValueError, "negative duration"):
            duration_minutes(-1, "s")
        for amount, unit in [(0, "s"), (1, ""), (2, "month")]:
            with self.assertRaisesRegex(ValueError, "unknown unit"):
                duration_minutes(amount, unit)
