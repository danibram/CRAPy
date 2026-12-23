# Purpose: Check isolation of crackle glaze during firing.
# Invariants: The firing schedule preserves the order of dry pieces.
# Verify: python3 -m unittest

import unittest

from kiln import Piece, firings


class CrackleTests(unittest.TestCase):
    def test_consecutive_pieces_and_full_capacity_afterward(self):
        glazes = ["ash", "crackle", "crackle", "ash", "ash"]
        pieces = [Piece(label, "stoneware", 1, True, glaze) for label, glaze in zip("ABCDE", glazes)]
        self.assertEqual(firings(pieces, 6), [["A"], ["B"], ["C"], ["D", "E"]])

    def test_first_and_last(self):
        edge = Piece("rim", "porcelain", 1, True, "crackle")
        cup = Piece("cup", "porcelain", 1, True)
        self.assertEqual(firings([edge, cup, edge], 12), [["rim"], ["cup"], ["rim"]])
        self.assertEqual(firings([edge], 3), [["rim"]])

    def test_only_the_exact_applied_glaze_counts(self):
        pieces = [
            Piece("a", "earthenware", 1, False, "crackle"),
            Piece("b", "earthenware", 1),
            Piece("c", "earthenware", 1, True, "Crackle"),
            Piece("d", "earthenware", 30, True, "crackle", dry=False),
            Piece("e", "earthenware", 1, True, "crackle "),
        ]
        self.assertEqual(firings(pieces, 9), [["a", "b"], ["c", "e"]])

    def test_dry_crackle_still_needs_valid_clay_and_space(self):
        for clay, area in [("mud", 1), ("stoneware", 0), ("earthenware", 4)]:
            with self.assertRaises(ValueError):
                firings([Piece("tile", clay, area, True, "crackle")], 5)
