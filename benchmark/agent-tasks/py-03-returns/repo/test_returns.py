# Purpose: Test merchandise return eligibility.
# Invariants: Defects override final sale and seal requirements. All returns need a receipt.
# Verify: python3 -m unittest

import unittest

from returns import Return, accepts


class ReturnTests(unittest.TestCase):
    def test_standard_window_requires_a_sealed_regular_item(self):
        self.assertTrue(accepts(Return(30, True, False, False, True)))
        self.assertFalse(accepts(Return(31, True, False, False, True)))
        self.assertFalse(accepts(Return(1, False, False, False, True)))
        self.assertFalse(accepts(Return(1, True, False, True, True)))

    def test_defects_have_a_longer_window_even_on_final_sale(self):
        self.assertTrue(accepts(Return(90, False, True, True, True)))
        self.assertTrue(accepts(Return(40, True, True, False, True)))
        self.assertFalse(accepts(Return(91, False, True, True, True)))

    def test_missing_receipt_blocks_both_routes(self):
        self.assertFalse(accepts(Return(1, True, False, False, False)))
        self.assertFalse(accepts(Return(1, False, True, True, False)))
