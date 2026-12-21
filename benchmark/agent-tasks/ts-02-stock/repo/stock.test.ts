// Purpose: Test single-bin stock allocation.
// Invariants: The first open site with enough stock in one matching bin wins.
// Verify: node --test

import assert from "node:assert/strict";
import test from "node:test";
import { pickLot } from "./stock.ts";

const bin = { sku: "B5", lot: "east", available: 6 };
const west = { open: true, bins: [{ ...bin, lot: "west", available: 20 }] };

test("skip closed sites, wrong products and short bins in order", () => {
  const east = {
    open: true,
    bins: [
      { ...bin, sku: "B4", lot: "other" },
      { ...bin, available: 5, lot: "short" },
      bin,
    ],
  };
  const sites = [{ ...west, open: false }, east, west];
  assert.equal(pickLot(sites, "B5", 6), "east");
  assert.equal(pickLot(sites, "B5", 7), "west");
});

test("a pickup cannot combine bins", () => {
  assert.equal(pickLot([{ open: true, bins: [bin, bin] }], "B5", 9), null);
  assert.equal(pickLot([west], "B4", 1), null);
  assert.equal(pickLot([], "B5", 1), null);
});

test("the first eligible bin wins even when a later bin has more stock", () => {
  const site = { open: true, bins: [bin, ...west.bins] };
  assert.equal(pickLot([site], "B5", 4), "east");
});
