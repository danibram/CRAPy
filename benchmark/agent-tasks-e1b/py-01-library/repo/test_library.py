# Purpose: Test loan deadlines and renewal exceptions.
# Invariants: Staff may renew overdue items. Reservations stop all renewals.
# Verify: python3 -m unittest

import unittest

from dataclasses import replace
from datetime import date

from library import Loan, can_renew, loan_period, renew


DUE = date(2026, 12, 30)
BOOK = Loan(DUE, renewals=1)


class Renewals(unittest.TestCase):
    def test_deadline_and_limit(self):
        self.assertTrue(can_renew(BOOK, DUE))
        self.assertFalse(can_renew(replace(BOOK, renewals=2), DUE))
        self.assertIsNone(renew(BOOK, "book", date(2027, 1, 1)))

    def test_staff_exception_only_covers_lateness(self):
        late = date(2027, 1, 2)
        staff = Loan(DUE, staff=True)
        self.assertEqual(renew(staff, "film", late), date(2027, 1, 9))
        self.assertIsNone(renew(replace(staff, reserved=True), "film", late))
        self.assertIsNone(renew(replace(staff, blocked=True), "film", late))
        self.assertIsNone(renew(replace(staff, renewals=2), "film", late))

    def test_period_starts_at_existing_due_date_for_early_requests(self):
        early = date(2026, 12, 12)
        self.assertEqual(renew(BOOK, "book", early), date(2027, 1, 20))
        self.assertEqual(renew(BOOK, "magazine", early), date(2027, 1, 6))
        self.assertIsNone(renew(BOOK, "reference", early))
        self.assertEqual(loan_period("archive"), 21)
