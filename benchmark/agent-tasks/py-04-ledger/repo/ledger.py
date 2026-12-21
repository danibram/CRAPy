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
        if entry.posted:
            if not entry.account:
                raise ValueError("missing account")
            if entry.account in totals:
                if entry.reversal:
                    totals[entry.account] -= entry.cents
                else:
                    totals[entry.account] += entry.cents
            else:
                if entry.reversal:
                    totals[entry.account] = -entry.cents
                else:
                    totals[entry.account] = entry.cents
    return totals
