# Purpose: Plan kiln loads in queue order.
# Invariants: A firing uses one temperature and at most one shelf of usable area.
# Verify: python3 -m unittest

from dataclasses import dataclass


@dataclass(frozen=True)
class Piece:
    label: str
    clay: str
    area: int
    glazed: bool = False
    glaze: str = ""
    dry: bool = True


def _clearance(piece: Piece) -> int:
    return 2 if piece.glazed else 0


def _footprint(piece: Piece) -> int:
    if piece.area <= 0:
        raise ValueError(piece.label)
    return piece.area + _clearance(piece)


def _temperature(piece: Piece) -> int:
    if piece.clay == "stoneware":
        return 1240 if piece.glazed else 980
    if piece.clay == "porcelain":
        return 1280 if piece.glazed else 980
    if piece.clay == "earthenware":
        return 1060 if piece.glazed else 1000
    raise ValueError(piece.clay)


def firings(pieces: list[Piece], capacity: int) -> list[list[str]]:
    if capacity <= 0:
        raise ValueError("Invalid shelf area")
    batches = []
    remaining = 0
    temperature = None
    for piece in pieces:
        if not piece.dry:
            continue
        area = _footprint(piece)
        if area > capacity:
            raise ValueError(piece.label)
        target = _temperature(piece)
        if piece.glazed and piece.glaze == "crackle":
            batches.append([piece.label])
            remaining = 0
            continue
        if temperature != target or area > remaining:
            batches.append([])
            temperature = target
            remaining = capacity
        batches[-1].append(piece.label)
        remaining -= area
    return batches
