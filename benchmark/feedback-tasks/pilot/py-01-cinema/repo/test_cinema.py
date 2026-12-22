# Purpose: Check cinema rates and booking fees in cents.
# Invariants: Age on the day of the showing determines the rate.
# Verify: python3 -m unittest

import unittest

from cinema import Seat, quote


class BookingTests(unittest.TestCase):
    def test_age_bands_at_both_showings(self):
        for age, evening, matinee in [
            (0, 600, 450),
            (12, 600, 450),
            (13, 1200, 900),
            (64, 1200, 900),
            (65, 750, 550),
        ]:
            with self.subTest(age=age):
                self.assertEqual(quote([Seat(age)]), evening)
                self.assertEqual(quote([Seat(age)], matinee=True), matinee)

    def test_member_prices_with_recliners(self):
        seats = [Seat(age, member=True, recliner=True) for age in (8, 41, 70)]
        self.assertEqual(quote(seats), 900 + 1400 + 950)
        self.assertEqual(quote(seats, matinee=True), 600 + 950 + 600)

    def test_online_fee_stops_at_four_seats(self):
        self.assertEqual(quote([], online=True), 0)
        self.assertEqual(quote([Seat(25)] * 3, online=True), 3600 + 225)
        self.assertEqual(quote([Seat(25)] * 5, online=True), 6000 + 300)

    def test_invalid_age_voids_the_booking(self):
        with self.assertRaises(ValueError):
            quote([Seat(25), Seat(-1)])
