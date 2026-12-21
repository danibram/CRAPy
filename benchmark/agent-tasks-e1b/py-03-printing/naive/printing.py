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


def _ink_cost(width, height, copies, paper, duplex, bleed):
    width += 2 * bleed
    height += 2 * bleed
    blocks = (width * height + 9999) // 10000
    rate = 3 if paper == "gloss" else 2
    sides = 2 if duplex else 1
    return blocks * rate * sides * copies


def quote(job: Print) -> int:
    return _ink_cost(job.width_mm, job.height_mm, job.copies, job.paper, job.duplex, job.bleed_mm)
