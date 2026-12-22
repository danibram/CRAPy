// Purpose: Check clips for a radio show.
// Invariants: Times use whole seconds. A fixed start cannot interrupt a scheduled clip.
// Verify: node --test

import assert from "node:assert/strict";
import test from "node:test";
import { rundown, type Clip } from "./radio.ts";

const track: Clip = { id: "song", kind: "music", seconds: 40 };
const news: Clip = { id: "headlines", kind: "news", seconds: 360 };
const ad: Clip = { id: "spot", kind: "ad", seconds: 15 };

test("cue trims apply to music and news stops after five minutes", function checkDurations() {
  assert.deepEqual(rundown([
    { ...track, cueIn: 4, cueOut: 45 },
    { ...track, cueIn: 14, cueOut: 12 },
    { ...news, cueOut: 5 },
    ad,
  ], 351), [
    { id: "song", start: 0, end: 36 },
    { id: "headlines", start: 36, end: 336 },
    { id: "spot", start: 336, end: 351 },
  ]);
});

test("late and oversized clips leave the cursor alone", function skipMissedSlots() {
  assert.deepEqual(rundown([
    { ...ad, startAt: 10 },
    { ...track, startAt: 24 },
    news,
    { ...track, startAt: 25 },
  ], 65), [
    { id: "spot", start: 10, end: 25 },
    { id: "song", start: 25, end: 65 },
  ]);
});

test("only enabled clips need valid ad lengths and cue points", function validateClips() {
  assert.throws(function badAd() {
    rundown([{ ...ad, seconds: 20 }], 60);
  }, new RangeError("spot"));
  for (const cueIn of [-1, 41]) {
    assert.throws(function badCue() {
      rundown([{ ...track, cueIn }], 60);
    }, new RangeError("song"));
  }
  assert.deepEqual(rundown([{ ...ad, seconds: 20, disabled: true }], 60), []);
});
