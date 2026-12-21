# Purpose: Test ink charges with and without bleed.
# Invariants: Charge each printed side per started 10,000 square millimetres.
# Verify: python3 -m unittest

import unittest

from printing import Print, quote


class InkCosts(unittest.TestCase):
    def test_rates_and_rounding_without_bleed(self):
        self.assertEqual(quote(Print(100, 100, 1, "plain")), 2)
        self.assertEqual(quote(Print(101, 100, 3, "gloss", True)), 36)
        self.assertEqual(quote(Print(10, 10, 4, "plain")), 8)

    def test_bleed_on_both_axes_can_cross_a_block_boundary(self):
        self.assertEqual(quote(Print(96, 96, 3, "gloss", True, 2)), 18)
        self.assertEqual(quote(Print(97, 96, 3, "gloss", True, 2)), 36)
        self.assertEqual(quote(Print(46, 197, 1, "plain", bleed_mm=2)), 4)

    def test_round_each_copy_after_adding_the_requested_margin(self):
        self.assertEqual(quote(Print(97, 96, 3, "plain", bleed_mm=1)), 6)
        self.assertEqual(quote(Print(194, 94, 2, "gloss", bleed_mm=3)), 12)
        self.assertEqual(quote(Print(194, 94, 2, "gloss", bleed_mm=4)), 18)
