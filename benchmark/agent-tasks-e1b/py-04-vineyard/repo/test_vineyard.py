# Purpose: Test harvest readiness and quarantine.
# Invariants: Harvest needs ripe fruit, dry vines and either a crew or a machine.
# Verify: python3 -m unittest

import unittest

from vineyard import Plot, harvestable


class Harvest(unittest.TestCase):
    def test_either_resource_is_enough_at_both_thresholds(self):
        self.assertTrue(harvestable(Plot(22, 12, True, False)))
        self.assertTrue(harvestable(Plot(22, 12, False, True)))
        self.assertFalse(harvestable(Plot(22, 12, False, False)))
        self.assertFalse(harvestable(Plot(21.9, 12, True, True)))
        self.assertFalse(harvestable(Plot(23, 11, True, True)))

    def test_quarantine_vetoes_each_harvest_method(self):
        for crew, machine in [(True, True), (False, True), (True, False)]:
            with self.subTest(crew=crew, machine=machine):
                self.assertFalse(harvestable(Plot(24, 48, crew, machine, quarantine=True)))
