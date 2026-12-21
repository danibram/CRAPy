// Purpose: Test the amount due after account credit.
// Invariants: Trial invoices are free. Excess credit never makes a bill negative.
// Verify: node --test

import assert from "node:assert/strict";
import test from "node:test";
import { invoiceDue } from "./invoice.ts";

test("trial customers owe nothing even without credit", () => {
  assert.equal(invoiceDue(1500, 0, "trial"), 0);
  assert.equal(invoiceDue(1500, 500, "trial"), 0);
});

test("both paid plans cap the applied credit at the invoice total", () => {
  for (const plan of ["legacy", "standard"] as const) {
    assert.equal(invoiceDue(1500, 0, plan), 1500);
    assert.equal(invoiceDue(1500, 250, plan), 1250);
    assert.equal(invoiceDue(1500, 1500, plan), 0);
    assert.equal(invoiceDue(1500, 1501, plan), 0);
    assert.equal(invoiceDue(875, 100, plan), 775);
    assert.equal(invoiceDue(0, 100, plan), 0);
  }
});
