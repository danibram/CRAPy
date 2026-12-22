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


def firings(pieces: list[Piece], capacity: int) -> list[list[str]]:
    if capacity <= 0:
        raise ValueError("Invalid shelf area")
    batches = []
    current = []
    used = 0
    temperature = None
    for piece in pieces:
        if not piece.dry:
            continue
        area = _footprint(piece)
        if area > capacity:
            raise ValueError(piece.label)

        if piece.clay == "stoneware":
            if piece.glazed:
                target = 1240
            else:
                target = 980
        elif piece.clay == "porcelain":
            if piece.glazed:
                target = 1280
            else:
                target = 980
        elif piece.clay == "earthenware":
            target = 1060 if piece.glazed else 1000
        else:
            raise ValueError(piece.clay)

        if piece.glazed and piece.glaze == "crackle":
            if current:
                batches.append(current)
                current = []
                used = 0
            batches.append([piece.label])
            continue

        if current:
            if temperature != target or used + area > capacity:
                batches.append(current)
                current = []
                used = 0
        current.append(piece.label)
        temperature = target
        used += area

    if current:
        batches.append(current)
    return batches
