// Purpose: Test refund permissions for a paid order.
// Invariants: Cancellation blocks everyone. Reviewers need an open dispute.
// Verify: node --test

import assert from "node:assert/strict";
import test from "node:test";
import { canRefund, type Order } from "./refunds.ts";

const sale: Order = {
  paid: true, cancelled: false, owner: "Jo", reviewers: ["Bo", "Al"], disputeOpen: false,
};

test("only the owner can refund an undisputed order", () => {
  assert.equal(canRefund(sale, "Jo"), true);
  assert.equal(canRefund(sale, "Al"), false);
});

test("disputes extend access to assigned reviewers", () => {
  const dispute = { ...sale, disputeOpen: true };
  assert.equal(canRefund(dispute, "Al"), true);
  assert.equal(canRefund(dispute, "Kim"), false);
  assert.equal(canRefund(dispute, "Jo"), true);
});

test("both roles require a paid, live order", () => {
  for (const user of ["Jo", "Bo"]) {
    assert.equal(canRefund({ ...sale, disputeOpen: true, paid: false }, user), false);
    assert.equal(canRefund({ ...sale, disputeOpen: true, cancelled: true }, user), false);
  }
});
