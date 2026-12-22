# Purpose: Check part substitutions and stock after each repair.
# Invariants: Every filled line draws all its units from one code.
# Verify: python3 -m unittest

import unittest

from workshop import Job, Part, Reservation, reserve


class SubstitutionTests(unittest.TestCase):
    def test_primary_then_first_sufficient_alternative(self):
        part = Part("A", 2, "chain", alternatives=("X", "B", "B", "C"))
        stock = {"A": 2, "B": 3, "C": 5}
        jobs = [Job(1, (part, part)), Job(2, (part,)), Job(3, (Part("B", 1, "chain"),))]
        self.assertEqual(
            reserve(jobs, stock),
            [Reservation(1, ("A", "B")), Reservation(2, ("C",)), Reservation(3, ("B",))],
        )
        self.assertEqual(stock, {"A": 2, "B": 3, "C": 5})

    def test_buffers_apply_to_alternatives_and_emergencies_can_use_them(self):
        part = Part("A", 2, "brake", alternatives=("B", "C"))
        jobs = [Job(1, (part,)), Job(2, (part,), emergency=True)]
        self.assertEqual(
            reserve(jobs, {"A": 1, "B": 3, "C": 4}),
            [Reservation(1, ("C",)), Reservation(2, ("B",))],
        )

    def test_optional_lines_and_partial_stock(self):
        fitting = Part("A", 2, "cable", True, ("B",))
        jobs = [Job(1, (fitting, fitting)), Job(2, (Part("A", 2, "cable", alternatives=("B",)),))]
        self.assertEqual(reserve(jobs, {"A": 1, "B": 3}), [Reservation(1, ("B",))])

    def test_no_backtracking_and_full_rollback(self):
        first = Part("A", 1, "tire", alternatives=("B", "C"))
        second = Part("B", 1, "tire")
        jobs = [Job(1, (first, second)), Job(2, (first,)), Job(3, (first,))]
        self.assertEqual(
            reserve(jobs, {"B": 2, "C": 2}),
            [Reservation(2, ("B",)), Reservation(3, ("C",))],
        )
