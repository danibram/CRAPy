# Purpose: Test posted balances by account.
# Invariants: Reversals subtract their face value. A settled account keeps its zero balance.
# Verify: python3 -m unittest

import unittest

from ledger import Entry, balances


class LedgerTests(unittest.TestCase):
    def test_pending_entries_neither_open_nor_change_accounts(self):
        self.assertEqual(balances([]), {})
        entries = [
            Entry("shop", 800, True),
            Entry("shop", 100, False, True),
            Entry("cafe", 200, False),
        ]
        self.assertEqual(balances(entries), {"shop": 800})

    def test_reversals_can_arrive_first_and_balances_can_reach_zero(self):
        entries = [
            Entry("shop", 500, True),
            Entry("cafe", 300, True, True),
            Entry("shop", 200, True),
            Entry("shop", 700, True, True),
            Entry("cafe", 120, True),
        ]
        self.assertEqual(balances(entries), {"shop": 0, "cafe": -180})

    def test_only_posted_entries_require_an_account(self):
        self.assertEqual(balances([Entry("", 50, False)]), {})
        with self.assertRaisesRegex(ValueError, "missing account"):
            balances([Entry("", 50, True)])
