# Purpose: Check merchandise return eligibility.
# Invariants: Defects override final sale and seal requirements. All returns need a receipt.
# Verify: python3 -m unittest

from dataclasses import dataclass


@dataclass(frozen=True)
class Return:
    delivered_days_ago: int
    sealed: bool
    defective: bool
    final_sale: bool
    receipt: bool


def accepts(item: Return) -> bool:
    if not item.receipt:
        return False
    if item.defective:
        return item.delivered_days_ago <= 90
    return item.sealed and not item.final_sale and item.delivered_days_ago <= 30
