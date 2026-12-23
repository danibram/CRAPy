import assert from "node:assert/strict";
import test from "node:test";
import { discount } from "./discount.js";

test("the order discount takes precedence over membership", () => {
  assert.equal(discount(100, true), 20);
  assert.equal(discount(99, true), 10);
  assert.equal(discount(99, false), 0);
});
