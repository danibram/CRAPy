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
    return item.receipt and (
        (item.defective and item.delivered_days_ago <= 90)
        or (item.sealed and not item.final_sale and item.delivered_days_ago <= 30)
    )
