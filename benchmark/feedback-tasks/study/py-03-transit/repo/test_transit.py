# Purpose: Check bus fares, train peaks and daily caps.
# Invariants: The card records one charge per boarding.
# Verify: python3 -m unittest

import unittest

from transit import Ride, charges


class FareTests(unittest.TestCase):
    def test_bus_and_express_fares(self):
        rides = [Ride(0, "bus", "J"), Ride(10, "bus", "K", True), Ride(20, "rail", "L", True)]
        self.assertEqual(charges(rides), [200, 325, 375])
        self.assertEqual(charges(rides, reduced=True), [125, 250, 187])

    def test_peak_boundaries(self):
        boundaries = [
            (419, 275), (420, 400), (539, 400), (540, 275),
            (959, 275), (960, 375), (1139, 375), (1140, 275),
        ]
        for minute, fare in boundaries:
            with self.subTest(minute=minute):
                self.assertEqual(charges([Ride(minute, "rail", "M")]), [fare])

    def test_daily_cap(self):
        rides = [Ride(600, "bus", "10")] * 7
        self.assertEqual(charges(rides), [200] * 6 + [0])
        self.assertEqual(charges(rides, reduced=True), [125] * 5 + [25, 0])
        self.assertEqual(charges([]), [])

    def test_invalid_day_order_or_mode(self):
        first = Ride(2, "rail", "L")
        for bad in [Ride(1, "rail", "L"), Ride(1440, "bus", "B"), Ride(3, "tram", "T")]:
            with self.assertRaises(ValueError):
                charges([first, bad])
