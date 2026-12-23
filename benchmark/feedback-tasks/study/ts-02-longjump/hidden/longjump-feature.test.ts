// Purpose: Check countback for tied jumpers.
// Invariants: Only legal marks within the round limit affect places.
// Verify: node --test

import assert from "node:assert/strict";
import test from "node:test";
import { standings, type Jumper } from "./longjump.ts";

function jumper(bib: string, ...attempts: Jumper["attempts"]): Jumper {
  return { bib, attempts, finalist: false, disqualified: false };
}

test("second best beats a longer series with a better third jump", function compareSecondMarks() {
  assert.deepEqual(standings([jumper("A", 580, 600, 580), jumper("B", 600, 590)]), [
    { bib: "B", best: 600, place: 1 },
    { bib: "A", best: 600, place: 2 },
  ]);
});

test("repeat marks matter and only counted distances can break a tie", function countRepeats() {
  assert.deepEqual(standings([
    jumper("Z", "pass", 500, 550, 540),
    jumper("A", 550, "foul", 500),
    jumper("B", 550, 500, 500),
    jumper("C", 550, 550, "pass"),
    jumper("D", 550),
  ]), [
    { bib: "C", best: 550, place: 1 },
    { bib: "B", best: 550, place: 2 },
    { bib: "Z", best: 550, place: 3 },
    { bib: "A", best: 550, place: 3 },
    { bib: "D", best: 550, place: 5 },
  ]);
});

test("the sixth legal mark can decide a final", function compareFinalRound() {
  const a = { ...jumper("A", 610, 600, 580, 570, 560, 550, 609), finalist: true };
  const b = { ...jumper("B", 570, 580, 551, 560, 610, 600), finalist: true };
  assert.deepEqual(standings([a, b]), [
    { bib: "B", best: 610, place: 1 },
    { bib: "A", best: 610, place: 2 },
  ]);
});

test("the best jump still outweighs every later comparison", function keepBestFirst() {
  assert.deepEqual(standings([jumper("A", 600, 600, 600), jumper("B", 601)]), [
    { bib: "B", best: 601, place: 1 },
    { bib: "A", best: 600, place: 2 },
  ]);
});
