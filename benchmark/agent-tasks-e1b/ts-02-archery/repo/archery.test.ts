// Purpose: Test ring boundaries and penalties.
// Invariants: An arrow on a ring boundary gets the higher score. Each end scores at least zero.
// Verify: node --test archery.test.ts

import assert from "node:assert/strict";
import test from "node:test";
import { points, score, type End } from "./archery.ts";

test("measure from the centre in millimetres", function checkRings() {
  assert.equal(points(0), 10);
  assert.equal(points(20.1), 9);
  assert.equal(points(201), 0);
  for (const [i, edge] of [20, 40, 60, 80, 100, 120, 140, 160, 180, 200].entries()) {
    assert.equal(points(edge), 10 - i);
    assert.equal(points(edge + 1), 9 - i);
  }
});

test("count all six arrows and deduct penalties within each end", function applyPenalties() {
  const first: End = { arrows: [0, 40, 60, 100, 199, 205], penalty: 3 };
  const second: End = { arrows: [220, 210, 204, 201, 202, 19], penalty: 15 };
  assert.equal(score([first]), 31);
  assert.equal(score([first, second]), 31);
  assert.equal(score([{ ...second, penalty: 2 }]), 8);
  assert.equal(score([]), 0);
});
