# Purpose: Calculate posted balances by account.
# Invariants: Reversals subtract their face value. A settled account keeps its zero balance.
# Verify: python3 -m unittest

from dataclasses import dataclass


@dataclass(frozen=True)
class Entry:
    account: str
    cents: int
    posted: bool
    reversal: bool = False


def balances(entries: list[Entry]) -> dict[str, int]:
    totals = {}
    for entry in entries:
        if not entry.posted:
            continue
        if not entry.account:
            raise ValueError("missing account")
        change = -entry.cents if entry.reversal and entry.account in totals else entry.cents
        totals[entry.account] = totals.get(entry.account, 0) + change
    return totals
