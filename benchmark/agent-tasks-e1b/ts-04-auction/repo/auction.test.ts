// Purpose: Test bid eligibility and price limits.
// Invariants: Only verified buyers can bid before closing. Prices use whole cents.
// Verify: node --test auction.test.ts

import assert from "node:assert/strict";
import test from "node:test";
import { acceptsBid, type Lot, type Bid } from "./auction.ts";

const lot: Lot = { closesAt: 100, highest: 500, increment: 25, seller: "ana" };
const bid: Bid = { time: 99, amount: 525, verified: true, bidder: "pat" };

test("the first bid can meet the minimum exactly", function openBidding() {
  assert.equal(acceptsBid(lot, bid), true);
  assert.equal(acceptsBid(lot, { ...bid, time: 100 }), false);
  assert.equal(acceptsBid(lot, { ...bid, amount: 524 }), false);
  assert.equal(acceptsBid(lot, { ...bid, verified: false }), false);
  assert.equal(acceptsBid(lot, { ...bid, bidder: "ana" }), false);
});

test("only the current leader is barred among eligible buyers", function preventSelfBids() {
  const live = { ...lot, leader: "pat" };
  assert.equal(acceptsBid(live, bid), false);
  assert.equal(acceptsBid(live, { ...bid, amount: 2000 }), false);
  assert.equal(acceptsBid(live, { ...bid, bidder: "sam" }), true);
  assert.equal(acceptsBid({ ...live, leader: "sam" }, bid), true);
});
