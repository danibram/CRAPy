// Purpose: Check music segues in the show schedule.
// Invariants: Only adjacent scheduled songs can overlap.
// Verify: node --test

import assert from "node:assert/strict";
import test from "node:test";
import { rundown, type Clip } from "./radio.ts";

const track: Clip = { id: "song", kind: "music", seconds: 40 };
const news: Clip = { id: "headlines", kind: "news", seconds: 360 };
const ad: Clip = { id: "spot", kind: "ad", seconds: 15 };

const lead = { ...track, id: "lead", segue: 7 };

test("the outgoing segue can make the next song fit exactly", function fitAtLimit() {
  assert.deepEqual(rundown([lead, track, track], 113), [
    { id: "lead", start: 0, end: 40 },
    { id: "song", start: 33, end: 73 },
    { id: "song", start: 73, end: 113 },
  ]);
  assert.deepEqual(rundown([lead, track], 72), [{ id: "lead", start: 0, end: 40 }]);
});

test("both cue windows cap successive overlaps at whole seconds", function capOverlap() {
  const short = { ...track, cueIn: 3, cueOut: 14, segue: 20 };
  assert.deepEqual(rundown([lead, short, track], 100), [
    { id: "lead", start: 0, end: 40 },
    { id: "song", start: 35, end: 46 },
    { id: "song", start: 41, end: 81 },
  ]);
});

test("fixed starts never borrow time but can offer it", function respectFixedStarts() {
  assert.deepEqual(rundown([lead, { ...track, startAt: 35 }, { ...lead, startAt: 42 }, track], 120), [
    { id: "lead", start: 0, end: 40 },
    { id: "lead", start: 42, end: 82 },
    { id: "song", start: 75, end: 115 },
  ]);
});

test("skips preserve a segue and scheduled speech or ads cancel it", function skipWithoutInterruption() {
  const skipped = [
    { ...ad, disabled: true },
    { ...track, startAt: 39 },
    news,
    { ...track, cueOut: 0 },
  ];
  assert.deepEqual(rundown([lead, ...skipped, track], 80).at(-1), { id: "song", start: 33, end: 73 });
  for (const clip of [ad, { ...news, seconds: 15 }]) {
    assert.deepEqual(rundown([lead, { ...clip, segue: 8 }, track], 100), [
      { id: "lead", start: 0, end: 40 },
      { id: clip.id, start: 40, end: 55 },
      { id: "song", start: 55, end: 95 },
    ]);
  }
});
