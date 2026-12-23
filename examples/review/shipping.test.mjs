import assert from "node:assert/strict";
import test from "node:test";
import { shippingCost } from "./shipping.ts";

test("pickup is free even for small orders", () => {
  assert.equal(shippingCost(25, false, true), 0);
});

test("only standard delivery has a free shipping threshold", () => {
  assert.equal(shippingCost(99, false), 5);
  assert.equal(shippingCost(100, false), 0);
  assert.equal(shippingCost(100, true), 10);
});
