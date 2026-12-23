# Purpose: Check stock buffers and reservations for bicycle repairs.
# Invariants: Only emergency jobs can use the last brake and tire spares.
# Verify: python3 -m unittest

import unittest

from workshop import Job, Part, Reservation, reserve


class WorkshopTests(unittest.TestCase):
    def test_buffers_by_part_kind(self):
        for kind, buffer in [("brake", 2), ("tire", 1), ("chain", 0)]:
            part = Part("p", 2, kind)
            jobs = [Job(1, (part,)), Job(2, (part,), emergency=True)]
            self.assertEqual(reserve(jobs, {"p": 2 + buffer})[0], Reservation(1, ("p",)))
            expected = [Reservation(2, ("p",))] if buffer else []
            self.assertEqual(reserve(jobs, {"p": 1 + buffer}), expected)

    def test_failed_or_cancelled_job_leaves_parts_available(self):
        cable = Part("C", 1, "cable")
        lock = Part("L", 1, "lock")
        jobs = [
            Job(1, (cable,), cancelled=True),
            Job(2, (cable, lock)),
            Job(3, (Part("L", 1, "lock", optional=True), cable)),
            Job(4, (cable,)),
        ]
        stock = {"C": 1}
        self.assertEqual(reserve(jobs, stock), [Reservation(3, ("C",))])
        self.assertEqual(stock, {"C": 1})

    def test_invalid_quantities(self):
        with self.assertRaises(ValueError):
            reserve([], {"X": -1})
        with self.assertRaises(ValueError):
            reserve([Job(4, (Part("X", 0, "chain"),))], {})
