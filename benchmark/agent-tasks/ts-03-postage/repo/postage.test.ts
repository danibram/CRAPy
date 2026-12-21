// Purpose: Test postage in cents for a consignment.
// Invariants: Each parcel rounds weight and insurance up separately.
// Verify: node --test

import assert from "node:assert/strict";
import test from "node:test";
import { postage, type Parcel } from "./postage.ts";

const box: Parcel = {
  grams: 500, zone: "local", express: false, insuredCents: 0, signature: false, bulky: false,
};

test("each started half kilo counts at the destination rate", () => {
  assert.equal(postage([]), 0);
  assert.equal(postage([box]), 75);
  assert.equal(postage([{ ...box, grams: 501, zone: "national" }]), 250);
  assert.equal(postage([{ ...box, grams: 1 }, { ...box, grams: 2 }]), 150);
});

test("services add to each parcel independently", () => {
  assert.equal(postage([{ ...box, express: true }]), 675);
  assert.equal(postage([{ ...box, signature: true }]), 225);
  assert.equal(postage([{ ...box, bulky: true }]), 975);
  assert.equal(postage([{ ...box, insuredCents: 10000 }]), 125);
  const insured = { ...box, insuredCents: 1 };
  assert.equal(postage([insured, insured]), 250);
  const heavy = { ...box, express: true, bulky: true, insuredCents: 10001 };
  assert.equal(postage([box, heavy]), 1750);
});
