# Purpose: Check kiln temperatures and usable shelf area.
# Invariants: Glazed pieces need two extra units of clearance each.
# Verify: python3 -m unittest

import unittest

from kiln import Piece, firings


class LoadTests(unittest.TestCase):
    def test_bisque_compatibility(self):
        pieces = [
            Piece("pot", "stoneware", 3),
            Piece("cup", "porcelain", 2),
            Piece("tile", "earthenware", 1),
            Piece("jug", "stoneware", 2),
        ]
        self.assertEqual(firings(pieces, 8), [["pot", "cup"], ["tile"], ["jug"]])

    def test_glaze_firings_differ_by_clay(self):
        pieces = [Piece(clay, clay, 1, True) for clay in ("porcelain", "stoneware", "earthenware")]
        pieces.append(Piece("raw", "earthenware", 1))
        self.assertEqual(firings(pieces, 20), [[p.label] for p in pieces])

    def test_full_shelf_and_wet_work(self):
        pieces = [Piece(label, "stoneware", 2, True) for label in "ABC"]
        pieces.insert(1, Piece("wet", "porcelain", 20, dry=False))
        self.assertEqual(firings(pieces, 8), [["A", "B"], ["C"]])
        self.assertEqual(firings([], 8), [])

    def test_reject_invalid_loads(self):
        invalid = [
            Piece("A", "mud", 2),
            Piece("B", "stoneware", 0),
            Piece("C", "porcelain", 4, True),
        ]
        for piece in invalid:
            with self.assertRaises(ValueError):
                firings([piece], 5)
        with self.assertRaises(ValueError):
            firings([], 0)
