# Purpose: Test festival pass routing.
# Invariants: Ignore surrounding whitespace and case. Unknown passes go to general check-in.
# Verify: python3 -m unittest

import unittest

from festival import check_in_desk


class FestivalDesks(unittest.TestCase):
    def test_existing_passes(self):
        self.assertEqual(check_in_desk("Artist"), "stage")
        self.assertEqual(check_in_desk("crew "), "production")
        self.assertEqual(check_in_desk("PRESS"), "media")
        self.assertEqual(check_in_desk("vendor"), "market")
        self.assertEqual(check_in_desk("volunteer"), "welcome")
        self.assertEqual(check_in_desk("camper"), "camp")
        self.assertEqual(check_in_desk("medic"), "clinic")
        self.assertEqual(check_in_desk("vip"), "lounge")
        self.assertEqual(check_in_desk("security"), "control")

    def test_interpreter_passes(self):
        self.assertEqual(check_in_desk("interpreter"), "access")
        self.assertEqual(check_in_desk("  InterPreter\t"), "access")

    def test_only_exact_pass_names_get_special_desks(self):
        self.assertEqual(check_in_desk("interpreter guest"), "general")
        self.assertEqual(check_in_desk(""), "general")
        self.assertEqual(check_in_desk("day"), "general")
