# Purpose: Check replacement of local letter grades.
# Invariants: Each course has its own sequence of attempts.
# Verify: python3 -m unittest

import unittest

from transcript import Attempt, Record, summarize


class RepeatTests(unittest.TestCase):
    def test_last_attempt_can_lower_the_grade_and_change_credits(self):
        attempts = [
            Attempt("LAW", 4, "A", honors=True),
            Attempt("law", 2, "B"),
            Attempt("LAW", 3, "C"),
            Attempt("lab", 1, "F"),
            Attempt("LAW", 2, "D", honors=True),
            Attempt("lab", 4, "B", honors=True),
        ]
        self.assertEqual(summarize(attempts), Record(8, 8, 6 + 2 + 16))

    def test_failure_replaces_a_pass(self):
        entries = [Attempt("art", 4, "A"), Attempt("art", 1, "F", honors=True)]
        self.assertEqual(summarize(entries), Record(0, 1, 0))

    def test_other_records_coexist_with_latest_grade(self):
        entries = [
            Attempt("art", 3, "P"),
            Attempt("art", 1, "D"),
            Attempt("art", 2, "C", transfer=True),
            Attempt("art", 4, "A"),
            Attempt("art", 3, "B", audit=True),
            Attempt("art", 1, "C", transfer=True),
        ]
        entries.extend(Attempt("art", 1, g) for g in ("W", "I", "NP", "P"))
        self.assertEqual(summarize(entries), Record(11, 4, 16))

    def test_replaced_entry_still_reports_the_first_error(self):
        entries = [Attempt("art", 0, "B"), Attempt("lab", 1, "X"), Attempt("art", 2, "C")]
        with self.assertRaisesRegex(ValueError, "^art$"):
            summarize(entries)
