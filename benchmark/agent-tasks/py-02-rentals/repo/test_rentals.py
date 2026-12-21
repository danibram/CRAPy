# Purpose: Test the total charge for a group of bookings.
# Invariants: Discounts apply only to lodging. Each guest pays city tax per night.
# Verify: python3 -m unittest

import unittest

from rentals import Stay, booking_total


class RentalTests(unittest.TestCase):
    def test_city_tax_counts_guest_nights_and_cleaning_is_flat(self):
        stay = Stay(3, 9000, 2, 3000, 125, 0)
        self.assertEqual(booking_total([stay]), 30750)

    def test_unused_discount_cannot_pay_fees_or_other_stays(self):
        free = Stay(1, 5000, 1, 800, 100, 7000)
        paid = Stay(2, 7000, 1, 0, 0, 1000)
        self.assertEqual(booking_total([free]), 900)
        self.assertEqual(booking_total([free, paid]), 13900)
        self.assertEqual(booking_total([]), 0)
