// Purpose: Check daily irrigation runs for independent valves.
// Invariants: All times are whole minutes since midnight. Runs end by minute 1440.
// Verify: node --test

import assert from "node:assert/strict";
import test from "node:test";
import { watering, type Zone } from "./irrigation.ts";

const bed: Zone = { valve: "east", start: 60, minutes: 25, method: "drip", soil: "loam" };

test("drip time rounds up and stops at midnight", function adjustDrip() {
  assert.deepEqual(watering([
    { ...bed, soil: "sand" },
    { ...bed, soil: "clay" },
    { ...bed, start: 1430 },
    { ...bed, start: 1440 },
  ], true), [
    { valve: "east", start: 60, end: 92 },
    { valve: "east", start: 60, end: 73 },
    { valve: "east", start: 1430, end: 1440 },
  ]);
});

test("wind stops spray and mist even on short cycles", function checkWind() {
  const spray: Zone = { ...bed, method: "spray" };
  const mist: Zone = { ...bed, method: "mist" };
  const zones: Zone[] = [spray, { ...spray, soil: "clay" }, mist, { ...mist, soil: "clay" }];
  const ends = watering(zones, false).map(function endTime(run) {
    return run.end;
  });
  assert.deepEqual(ends, [80, 70, 65, 63]);
  assert.deepEqual(watering(zones, true), []);
});

test("disabled valves skip validation", function validateZones() {
  assert.deepEqual(watering([{ ...bed, minutes: 0, disabled: true }], false), []);
  assert.throws(function zeroMinutes() {
    watering([{ ...bed, minutes: 0 }], false);
  }, new RangeError("east"));
  assert.throws(function negativeStart() {
    watering([{ ...bed, start: -1 }], false);
  }, new RangeError("east"));
});
