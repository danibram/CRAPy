# Purpose: Check backup expiration dates for each schedule and status.
# Invariants: Age equals the evaluation day minus the snapshot day.
# Verify: python3 -m unittest

import unittest

from backups import Snapshot, expired


class ExpirationTests(unittest.TestCase):
    def test_schedule_boundaries(self):
        for schedule, days in [("daily", 7), ("weekly", 35), ("monthly", 365), ("manual", 30)]:
            entries = [Snapshot("recent", 1, schedule), Snapshot("old", 0, schedule)]
            self.assertEqual(expired(entries, days), ["old"])

    def test_offsite_copies(self):
        for schedule, days in [("daily", 14), ("weekly", 70), ("monthly", 365)]:
            copy = Snapshot("copy", 0, schedule, offsite=True)
            self.assertEqual(expired([copy], days - 1), [])
            self.assertEqual(expired([copy], days), ["copy"])

    def test_manual_retention_has_a_minimum(self):
        manual = Snapshot("copy", 10, "manual", retention=0)
        self.assertEqual(expired([manual], 10), [])
        self.assertEqual(expired([manual], 11), ["copy"])

    def test_failed_running_pinned_and_future(self):
        entries = [
            Snapshot("failed", 8, "monthly", status="failed"),
            Snapshot("busy", 0, status="running"),
            Snapshot("recent", 9, status="failed"),
            Snapshot("saved", 0, pinned=True),
            Snapshot("future", 11),
            Snapshot("daily", 0),
        ]
        self.assertEqual(expired(entries, 10), ["failed", "daily"])

    def test_duplicate_names(self):
        with self.assertRaises(ValueError):
            expired([Snapshot("same", 1), Snapshot("same", 2)], 3)
