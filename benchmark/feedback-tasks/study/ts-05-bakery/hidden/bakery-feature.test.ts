// Purpose: Check purchases pooled by ingredient and pack size.
// Invariants: The bakery rounds weights to packs after adding waste for each use.
// Verify: node --test

import assert from "node:assert/strict";
import test from "node:test";
import { shoppingList, type Bake, type Ingredient } from "./bakery.ts";

const flour: Ingredient = { name: "flour", grams: 120, packGrams: 500, use: "dough" };
const bake: Bake = { batches: 1, ingredients: [flour] };

test("combine repeated ingredients before buying whole packs", function combineWeights() {
  const double = { ...bake, ingredients: [flour, flour] };
  assert.deepEqual(shoppingList([double, { ...bake, batches: 2 }]), [
    { name: "flour", packGrams: 500, packs: 1 },
  ]);
  assert.deepEqual(shoppingList([double, { ...bake, batches: 3 }]), [
    { name: "flour", packGrams: 500, packs: 2 },
  ]);
});

test("each use contributes its own allowance even at a pack boundary", function includeWaste() {
  const dust: Ingredient = { ...flour, use: "dusting", grams: 45 };
  const fill: Ingredient = { ...flour, use: "filling", grams: 260 };
  const tray = { ...bake, ingredients: [flour, dust, fill] };
  assert.equal(shoppingList([tray])[0].packs, 1);
  assert.equal(shoppingList([{ ...tray, ingredients: [flour, dust, { ...fill, grams: 261 }] }])[0].packs, 2);
});

test("hand filling rounds waste up to grams on each entry", function roundPerEntry() {
  const jam: Ingredient = { name: "jam", use: "filling", grams: 11, packGrams: 25 };
  assert.deepEqual(shoppingList([{ ...bake, handFilled: true, ingredients: [jam, jam] }]), [
    { name: "jam", packGrams: 25, packs: 2 },
  ]);
});

test("the first active use orders each distinct name and size pair", function preserveOrder() {
  const small = { ...flour, packGrams: 200 };
  const other = { ...flour, name: "Flour" };
  const skipped = { ...bake, ingredients: [small, other] };
  assert.deepEqual(shoppingList([
    { ...skipped, cancelled: true },
    { ...skipped, batches: 0 },
    { ...bake, ingredients: [flour, other, small, flour, small] },
  ]), [
    { name: "flour", packGrams: 500, packs: 1 },
    { name: "Flour", packGrams: 500, packs: 1 },
    { name: "flour", packGrams: 200, packs: 2 },
  ]);
});

test("a previous purchase cannot hide invalid weights", function validateDuplicates() {
  const bad = { ...bake, ingredients: [{ ...flour, grams: -2 }] };
  assert.throws(function badRepeat() {
    shoppingList([bake, bad]);
  }, new RangeError("flour"));
});

test("machine waste applies to each bake before pooling", function chargePerBake() {
  const cream: Ingredient = { ...flour, name: "cream", grams: 210, use: "filling" };
  const tray = { ...bake, ingredients: [cream] };
  assert.deepEqual(shoppingList([tray, tray]), [{ name: "cream", packGrams: 500, packs: 2 }]);
});
