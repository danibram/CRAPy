# Purpose: Check single-use bus transfers.
# Invariants: Only a regular bus boarding can change the transfer window.
# Verify: python3 -m unittest

import unittest

from transit import Ride, charges


class TransferTests(unittest.TestCase):
    def test_simultaneous_and_last_minute_transfers(self):
        rides = [
            Ride(0, "bus", "A"),
            Ride(0, "bus", "a"),
            Ride(1, "bus", "B"),
            Ride(61, "bus", "A"),
        ]
        self.assertEqual(charges(rides), [200, 0, 200, 0])
        self.assertEqual(charges(rides, reduced=True), [125, 0, 125, 0])

    def test_same_route_renews_and_expired_window_gets_replaced(self):
        taps = [(0, "A"), (44, "A"), (99, "B"), (100, "C"), (161, "D"), (162, "C")]
        rides = [Ride(minute, "bus", route) for minute, route in taps]
        self.assertEqual(charges(rides), [200, 200, 0, 200, 200, 0])

    def test_other_services_leave_original_window_intact(self):
        rides = [
            Ride(420, "bus", "1"),
            Ride(430, "bus", "2", True),
            Ride(445, "rail", "3"),
            Ride(480, "bus", "2"),
            Ride(490, "rail", "4", True),
        ]
        self.assertEqual(charges(rides), [200, 325, 400, 0, 275])
        self.assertEqual(charges(rides, reduced=True), [125, 250, 200, 0, 75])

    def test_express_and_rail_never_start_or_extend_a_window(self):
        for mode, express, fare in [("bus", True, 325), ("rail", False, 275)]:
            other = Ride(90, mode, "X", express)
            bus = Ride(100, "bus", "Y")
            self.assertEqual(charges([other, bus]), [fare, 200])
            self.assertEqual(charges([Ride(30, "bus", "Z"), other, bus]), [200, fare, 200])
