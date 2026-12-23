# Purpose: Select grape plots for harvest.
# Invariants: Harvest needs ripe fruit, dry vines and either a crew or a machine.
# Verify: python3 -m unittest

from dataclasses import dataclass


@dataclass(frozen=True)
class Plot:
    brix: float
    dry_hours: int
    crew_ready: bool
    machine_ready: bool
    quarantine: bool = False


def harvestable(plot: Plot) -> bool:
    if plot.quarantine:
        return False
    return (
        plot.brix >= 22
        and plot.dry_hours >= 12
        and (plot.crew_ready or plot.machine_ready)
    )
