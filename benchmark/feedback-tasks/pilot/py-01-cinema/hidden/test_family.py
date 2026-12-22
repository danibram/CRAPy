# Purpose: Check family discounts against the full booking price.
# Invariants: Only non-members qualify. Free seats still count toward the online fee.
# Verify: python3 -m unittest

import unittest

from cinema import Seat, quote


class FamilyTests(unittest.TestCase):
    def test_age_limits_and_online_fee(self):
        seats = [Seat(13), Seat(12), Seat(64)]
        self.assertEqual(quote(seats, online=True), 2400 + 225)
        self.assertEqual(quote([Seat(13), Seat(12), Seat(65)]), 1200 + 600 + 750)

    def test_cheapest_first_even_when_the_children_book_first(self):
        seats = [Seat(7, recliner=True), Seat(8), Seat(34), Seat(36), Seat(38)]
        self.assertEqual(quote(seats), 3600 + 950)
        self.assertEqual(quote(seats[::-1], matinee=True), 2700 + 650)

    def test_each_pair_can_cover_one_child_including_the_recliner(self):
        adults = [Seat(28)] * 4
        children = [Seat(10), Seat(9, recliner=True), Seat(8, recliner=True)]
        self.assertEqual(quote(adults + children), 4800 + 950)
        self.assertEqual(quote(adults + children[1:], matinee=True), 3600)
        self.assertEqual(quote(adults + children[:1]), 4800)

    def test_members_neither_earn_nor_receive_free_tickets(self):
        child = Seat(11, member=True)
        self.assertEqual(quote([Seat(31), Seat(31, member=True), Seat(9)]), 2850)
        self.assertEqual(quote([Seat(31), Seat(31), child]), 2950)
        self.assertEqual(quote([Seat(31), Seat(31), child, Seat(7)]), 2950)
