# Purpose: Check how registrar entries affect credit totals.
# Invariants: Only local letter grades contribute to graded credits.
# Verify: python3 -m unittest

import unittest

from transcript import Attempt, Record, summarize


class TranscriptTests(unittest.TestCase):
    def test_letter_weights_and_honors(self):
        for grade, weight in zip("ABCDF", [4, 3, 2, 1, 0]):
            with self.subTest(grade=grade):
                earned = 2 if weight else 0
                regular = Attempt("art", 2, grade)
                self.assertEqual(summarize([regular]), Record(earned, 2, 2 * weight))
                self.assertEqual(
                    summarize([Attempt("art", 2, grade, honors=True)]),
                    Record(earned, 2, 2 * weight + (2 if weight >= 3 else 0)),
                )

    def test_transfer_credit_starts_at_c(self):
        entries = [Attempt(g, 3, g, transfer=True) for g in ("A", "B", "C", "D", "F", "P", "NP")]
        self.assertEqual(summarize(entries), Record(12, 0, 0))

    def test_passes_audits_and_pending_grades(self):
        entries = [Attempt(g, 2, g) for g in ("P", "NP", "W", "I")]
        entries.append(Attempt("lab", 0, "AU", audit=True))
        self.assertEqual(summarize(entries), Record(2, 0, 0))
        self.assertEqual(summarize([]), Record(0, 0, 0))

    def test_invalid_grade_or_credit(self):
        for entry in [Attempt("lab", 1, "X"), Attempt("lab", 0, "W")]:
            with self.assertRaises(ValueError):
                summarize([entry])
