# Purpose: Check that the ticket index gives a closed route to 1.0.
# Invariants: Uses only the standard library and docs/plans; it checks order and scope, not progress.
# Verify: python3 -I tests/acceptance/plan_v1.py -v
"""Check the 1.0 route in docs/plans/tickets.md."""

import re
import unittest
from pathlib import Path

PLANS = Path(__file__).resolve().parents[2] / "docs/plans"
DEFERRED = {f"CR-{n:03d}" for n in range(36, 51)}
ROW = re.compile(r"^\| (CR-\d{3}) · ([^|]+) \| ([^|]+) \| ([^|]+) \| ([^|]+) \|$")


def tickets():
    """id to (section, requirements, acceptance), in file order."""
    found, section = {}, ""
    for line in (PLANS / "tickets.md").read_text().splitlines():
        if line.startswith("## "):
            section = line[3:]
        row = ROW.match(line)
        if row:
            name, _, after, acceptance, _ = row.groups()
            if name in found:
                raise ValueError(f"{name} appears twice")
            found[name] = section, set(re.findall(r"CR-\d{3}", after)), acceptance
    return found


def needs(name, found):
    seen, pending = set(), [name]
    while pending:
        for other in found[pending.pop()][1]:
            if other not in seen:
                seen.add(other)
                pending.append(other)
    return seen


class Route(unittest.TestCase):
    def setUp(self):
        self.found = tickets()

    def test_every_ticket_is_there_once_and_every_requirement_exists(self):
        self.assertEqual(sorted(self.found), [f"CR-{n:03d}" for n in range(1, 68)])
        for name, (_, after, _) in self.found.items():
            self.assertLessEqual(after, set(self.found), name)
            self.assertNotIn(name, needs(name, self.found), f"{name} needs itself")

    def test_the_mutation_and_scoring_tickets_wait_until_after_the_release(self):
        after = {name for name, (section, _, _) in self.found.items() if section.startswith("After 1.0")}
        self.assertEqual(after, DEFERRED)
        self.assertFalse(needs("CR-055", self.found) & DEFERRED)
        self.assertFalse(needs("CR-060", self.found) & DEFERRED)

    def test_the_release_needs_signal_feedback_and_evidence(self):
        needed = needs("CR-055", self.found)
        for name in ("CR-064", "CR-065", "CR-066", "CR-027", "CR-028", "CR-034", "CR-053", "CR-062"):
            self.assertIn(name, needed)
        self.assertIn("CR-067", needed)
        self.assertLessEqual({"CR-064"}, self.found["CR-065"][1])
        self.assertLessEqual({"CR-065", "CR-028"}, self.found["CR-066"][1])

    def test_the_new_tickets_can_fail(self):
        self.assertIn("without CRAPy", self.found["CR-066"][2])
        self.assertIn("blind", self.found["CR-066"][2])
        self.assertIn("no model", self.found["CR-065"][2])

    def test_the_milestones_follow_the_index(self):
        text = (PLANS / "v0.4-v1.0.md").read_text()
        self.assertLess(text.index("## v1.0"), text.index("## After 1.0"))
        self.assertIn("maintainability", text)


if __name__ == "__main__":
    unittest.main()
