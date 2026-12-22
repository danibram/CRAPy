// Purpose: Check long jump competitors by distance.
// Invariants: Bib numbers are unique. Officials record distances in whole centimeters.
// Verify: node --test

import assert from "node:assert/strict";
import test from "node:test";
import { standings, type Jumper } from "./longjump.ts";

function jumper(bib: string, ...attempts: Jumper["attempts"]): Jumper {
  return { bib, attempts, finalist: false, disqualified: false };
}

test("only finalists get three extra rounds", function limitRounds() {
  const a = jumper("A", 511, "foul", 500, 600);
  const b = { ...jumper("B", 400, "pass", 450, 480, 520, 530, 700), finalist: true };
  assert.deepEqual(standings([a, b]), [
    { bib: "B", best: 530, place: 1 },
    { bib: "A", best: 511, place: 2 },
  ]);
});

test("disqualified jumpers and those without marks have no place", function skipUnranked() {
  const banned = { ...jumper("X", -1), disqualified: true };
  assert.deepEqual(standings([banned, jumper("A", "foul", "pass"), jumper("B")]), []);
});

test("a tie occupies two places in field order", function sharePlaces() {
  assert.deepEqual(standings([jumper("Z", 510), jumper("A", 510), jumper("C", 500)]), [
    { bib: "Z", best: 510, place: 1 },
    { bib: "A", best: 510, place: 1 },
    { bib: "C", best: 500, place: 3 },
  ]);
});

test("invalid counted marks identify the jumper", function rejectInvalidMarks() {
  for (const mark of [0, -4, 420.5]) {
    assert.throws(function badMark() {
      standings([jumper("J", 550, mark)]);
    }, new RangeError("J"));
  }
});
