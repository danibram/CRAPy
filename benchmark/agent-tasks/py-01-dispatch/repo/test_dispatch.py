# Purpose: Test the first available dispatch date.
# Invariants: Priority orders can ship today before cutoff. Friday pickup closes at noon at the latest.
# Verify: python3 -m unittest

import unittest

from datetime import date
from dispatch import dispatch_date


class DispatchTests(unittest.TestCase):
    def test_priority_cutoff_is_exclusive(self):
        monday = date(2026, 6, 1)
        tuesday = date(2026, 6, 2)
        self.assertEqual(dispatch_date(monday, 13, 14, set(), True), monday)
        self.assertEqual(dispatch_date(monday, 14, 14, set(), True), tuesday)
        self.assertEqual(dispatch_date(monday, 15, 14, set(), True), tuesday)
        self.assertEqual(dispatch_date(monday, 9, 14, set(), False), tuesday)

    def test_closed_days_never_ship(self):
        friday = date(2026, 6, 5)
        saturday = date(2026, 6, 6)
        monday = date(2026, 6, 8)
        tuesday = date(2026, 6, 9)
        self.assertEqual(dispatch_date(saturday, 9, 12, set(), True), monday)
        self.assertEqual(dispatch_date(monday, 9, 12, {monday}, True), tuesday)
        self.assertEqual(dispatch_date(friday, 15, 12, {monday}, True), tuesday)

    def test_friday_uses_the_earlier_cutoff(self):
        friday = date(2026, 6, 5)
        monday = date(2026, 6, 8)
        self.assertEqual(dispatch_date(friday, 11, 14, set(), True), friday)
        self.assertEqual(dispatch_date(friday, 12, 14, set(), True), monday)
        self.assertEqual(dispatch_date(friday, 9, 10, set(), True), friday)
        self.assertEqual(dispatch_date(friday, 10, 10, set(), True), monday)
