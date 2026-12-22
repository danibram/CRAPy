// Purpose: Check blackout periods on each valve.
// Invariants: Blocked minutes never extend the original run.
// Verify: node --test

import assert from "node:assert/strict";
import test from "node:test";
import { watering, type Zone } from "./irrigation.ts";

const bed: Zone = { valve: "east", start: 60, minutes: 25, method: "drip", soil: "loam" };

test("overlapping and touching closures leave maximal runs in time order", function mergeClosures() {
  const blackout = [
    { start: 75, end: 80 },
    { start: 64, end: 70 },
    { start: 67, end: 74 },
    { start: 66, end: 68 },
    { start: 80, end: 81 },
  ];
  const zones: Zone[] = [{ ...bed, blackout }, { ...bed, valve: "west", start: 0, blackout: [] }];
  const original = structuredClone(zones);
  assert.deepEqual(watering(zones, false), [
    { valve: "east", start: 60, end: 64 },
    { valve: "east", start: 74, end: 75 },
    { valve: "east", start: 81, end: 85 },
    { valve: "west", start: 0, end: 25 },
  ]);
  assert.deepEqual(zones, original);
});

test("closures can cross either boundary or cover a run", function trimEndpoints() {
  const blackout = [{ start: 10, end: 65 }, { start: 80, end: 100 }];
  assert.deepEqual(watering([{ ...bed, blackout }], false), [{ valve: "east", start: 65, end: 80 }]);
  assert.deepEqual(watering([{ ...bed, blackout: [{ start: 60, end: 85 }] }], false), []);
});

test("empty, reversed and adjacent periods leave no cuts", function ignoreEmptyPeriods() {
  const blackout = [
    { start: 0, end: 60 }, { start: 85, end: 90 },
    { start: 61, end: 61 }, { start: 72, end: 71 },
  ];
  assert.deepEqual(watering([{ ...bed, blackout }], false), watering([bed], false));
});

test("adjustments and caps set the window before closures apply", function applyCaps() {
  const blackout = [{ start: 87, end: 90 }, { start: 64, end: 72 }, { start: 1438, end: 1439 }];
  assert.deepEqual(watering([
    { ...bed, soil: "sand", blackout },
    { ...bed, method: "spray", soil: "clay", blackout },
    { ...bed, start: 1436, blackout },
  ], false), [
    { valve: "east", start: 60, end: 64 },
    { valve: "east", start: 72, end: 87 },
    { valve: "east", start: 90, end: 92 },
    { valve: "east", start: 60, end: 64 },
    { valve: "east", start: 1436, end: 1438 },
    { valve: "east", start: 1439, end: 1440 },
  ]);
});
