# Purpose: Quote ink costs in cents for a print job.
# Invariants: Charge each printed side per started 10,000 square millimetres.
# Verify: python3 -m unittest

from dataclasses import dataclass


@dataclass(frozen=True)
class Print:
    width_mm: int
    height_mm: int
    copies: int
    paper: str
    duplex: bool = False
    bleed_mm: int = 0


def quote(job: Print) -> int:
    width = job.width_mm + 2 * job.bleed_mm
    height = job.height_mm + 2 * job.bleed_mm
    blocks = (width * height + 9999) // 10000
    rate = 3 if job.paper == "gloss" else 2
    sides = 2 if job.duplex else 1
    return blocks * rate * sides * job.copies
