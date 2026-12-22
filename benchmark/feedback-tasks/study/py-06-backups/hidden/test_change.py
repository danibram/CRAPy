# Purpose: Check which backup dependencies survive pruning.
# Invariants: Protection follows parent links toward older copies.
# Verify: python3 -m unittest

import unittest

from backups import Snapshot, expired


class DependencyTests(unittest.TestCase):
    def test_shared_chain_in_arbitrary_order(self):
        entries = [
            Snapshot("z", 2),
            Snapshot("mid", 1, parent="root"),
            Snapshot("tip", 49, parent="mid"),
            Snapshot("a", 0),
            Snapshot("root", 0),
            Snapshot("other", 47, parent="root"),
            Snapshot("unused", 3, parent="mid"),
        ]
        self.assertEqual(expired(entries, 50), ["z", "a", "unused"])

    def test_offsite_weekly_protects_its_parent_until_expiry(self):
        entries = [
            Snapshot("base", 0),
            Snapshot("delta", 1, "weekly", offsite=True, parent="base"),
        ]
        self.assertEqual(expired(entries, 70), [])
        self.assertEqual(expired(entries, 71), ["base", "delta"])

    def test_pinned_and_future_roots(self):
        entries = [
            Snapshot("one", 0),
            Snapshot("two", 0),
            Snapshot("archive", 1, pinned=True, parent="one"),
            Snapshot("later", 51, parent="two"),
        ]
        self.assertEqual(expired(entries, 50), [])

    def test_failed_or_running_snapshots_do_not_protect_or_pass_on_links(self):
        entries = [
            Snapshot("old", 0),
            Snapshot("bad", 10, status="failed", parent="old"),
            Snapshot("fresh", 49, parent="bad"),
            Snapshot("busy", 20, status="running", parent="old"),
            Snapshot("saved", 30, status="failed", pinned=True, parent="old"),
        ]
        self.assertEqual(expired(entries, 50), ["old", "bad"])

    def test_missing_and_case_sensitive_names(self):
        entries = [
            Snapshot("base", 0),
            Snapshot("mid", 2, parent="Base"),
            Snapshot("leaf", 49, parent="mid"),
        ]
        self.assertEqual(expired(entries, 50), ["base"])

    def test_only_reachable_cycles_survive(self):
        entries = [
            Snapshot("a", 0, parent="b"),
            Snapshot("b", 0, parent="a"),
            Snapshot("c", 1, parent="d"),
            Snapshot("d", 1, parent="c"),
            Snapshot("self", 2, parent="self"),
            Snapshot("new", 49, parent="c"),
        ]
        self.assertEqual(expired(entries, 50), ["a", "b", "self"])

    def test_duplicate_parent_names_still_raise(self):
        with self.assertRaises(ValueError):
            expired([Snapshot("a", 0), Snapshot("a", 1), Snapshot("b", 49, parent="a")], 50)
