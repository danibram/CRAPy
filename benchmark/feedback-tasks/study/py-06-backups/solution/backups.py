# Purpose: List backup snapshots eligible for deletion on a given day.
# Invariants: Snapshot names are unique. All dates use the same integer day count.
# Verify: python3 -m unittest

from dataclasses import dataclass


@dataclass(frozen=True)
class Snapshot:
    name: str
    day: int
    schedule: str = "daily"
    status: str = "complete"
    pinned: bool = False
    parent: str | None = None
    retention: int = 30
    offsite: bool = False


def _check_names(snapshots: list[Snapshot]) -> None:
    if len({s.name for s in snapshots}) != len(snapshots):
        raise ValueError("Duplicate snapshot name")


def _manual_lifetime(snapshot: Snapshot) -> int:
    return max(1, snapshot.retention)


def _lifetime(snapshot: Snapshot) -> int | None:
    if snapshot.status == "failed":
        return 2
    if snapshot.status != "complete":
        return None
    if snapshot.schedule == "daily":
        return 14 if snapshot.offsite else 7
    if snapshot.schedule == "weekly":
        return 70 if snapshot.offsite else 35
    if snapshot.schedule == "monthly":
        return 365
    return _manual_lifetime(snapshot)


def _protected(snapshots: list[Snapshot], candidates: set[str]) -> set[str]:
    complete = {s.name: s for s in snapshots if s.status == "complete"}
    pending = list(complete.keys() - candidates)
    protected = set()
    while pending:
        name = pending.pop()
        if name in protected:
            continue
        protected.add(name)
        parent = complete[name].parent
        if parent is not None and parent in complete:
            pending.append(parent)
    return protected


def expired(snapshots: list[Snapshot], day: int) -> list[str]:
    _check_names(snapshots)
    candidates = set()
    for snapshot in snapshots:
        if snapshot.pinned or snapshot.day > day:
            continue
        lifetime = _lifetime(snapshot)
        if lifetime is not None and day - snapshot.day >= lifetime:
            candidates.add(snapshot.name)

    removable = candidates - _protected(snapshots, candidates)
    return [s.name for s in snapshots if s.name in removable]
