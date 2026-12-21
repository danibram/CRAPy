# Purpose: Test badge counts and schedule order.
# Invariants: Print one badge per confirmed visit with guests, in schedule order.
# Verify: python3 -m unittest

import unittest

from dataclasses import replace

from tours import Visit, badges


ART = Visit("East", "Art club", 930, 1100, 2, 10)


class BadgeDesk(unittest.TestCase):
    def test_schedule_order_includes_repeat_visits(self):
        later = Visit("East", "Year 5", 1430, 1545, 1, 21)
        days = [[ART, later], [], [ART]]
        self.assertEqual(badges(days, "East"), [
            "East | 0930-1100 | Art club (12)",
            "East | 1430-1545 | Year 5 (22)",
            "East | 0930-1100 | Art club (12)",
        ])

    def test_skip_cancelled_other_rooms_and_staff_only_visits(self):
        day = [
            replace(ART, cancelled=True),
            replace(ART, room="West"),
            replace(ART, guests=0),
            replace(ART, guides=0),
        ]
        self.assertEqual(badges([day], "East"), ["East | 0930-1100 | Art club (10)"])
        self.assertEqual(badges([], "East"), [])
