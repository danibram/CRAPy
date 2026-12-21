// Purpose: Test street suffix formatting for mailing labels.
// Invariants: Only the last word can change case. Unknown suffixes keep their spelling.
// Verify: node --test

import assert from "node:assert/strict";
import test from "node:test";
import { abbreviateStreet } from "./address.ts";

test("abbreviate the postal suffix regardless of case", () => {
  const cases = [
    ["Street", "St"], ["ROAD", "Rd"], ["Avenue", "Ave"], ["Lane", "Ln"],
    ["drive", "Dr"], ["Court", "Ct"], ["Boulevard", "Blvd"], ["Square", "Sq"],
    ["Terrace", "Ter"], ["Highway", "Hwy"],
  ];
  for (const [word, short] of cases) {
    assert.equal(abbreviateStreet("  5   Church " + word + " "), "5 Church " + short);
  }
});

test("leave internal street words and unfamiliar suffixes intact", () => {
  assert.equal(abbreviateStreet("Street View Parade"), "Street View Parade");
  assert.equal(abbreviateStreet("10 High Road East"), "10 High Road East");
  assert.equal(abbreviateStreet("  North\tHill  constructor "), "North Hill constructor");
  assert.equal(abbreviateStreet("LANE"), "Ln");
  assert.equal(abbreviateStreet("   "), "");
});
