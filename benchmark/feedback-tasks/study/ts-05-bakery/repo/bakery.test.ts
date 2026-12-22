// Purpose: Check ingredient purchases for the bakery.
// Invariants: Recipes give whole grams per batch. The bakery buys whole packs.
// Verify: node --test

import assert from "node:assert/strict";
import test from "node:test";
import { shoppingList, type Bake, type Ingredient } from "./bakery.ts";

const flour: Ingredient = { name: "flour", grams: 120, packGrams: 500, use: "dough" };
const bake: Bake = { batches: 1, ingredients: [flour] };

test("a machine leaves 50 grams of filling and hand work loses ten percent", function allowFillingWaste() {
  const jam: Ingredient = { ...flour, name: "jam", grams: 210, use: "filling" };
  const tarts = { ...bake, ingredients: [jam], batches: 2 };
  assert.deepEqual(shoppingList([tarts]), [{ name: "jam", packGrams: 500, packs: 1 }]);
  const small = { ...bake, ingredients: [{ ...jam, grams: 451 }] };
  assert.equal(shoppingList([small])[0].packs, 2);
  assert.equal(shoppingList([{ ...small, handFilled: true }])[0].packs, 1);
});

test("dusting adds 25 grams for up to three batches and 100 thereafter", function allowDusting() {
  const sugar: Ingredient = { ...flour, name: "sugar", grams: 110, use: "dusting", packGrams: 10 };
  const order = { ...bake, ingredients: [sugar] };
  assert.equal(shoppingList([{ ...order, batches: 3 }])[0].packs, 36);
  assert.equal(shoppingList([{ ...order, batches: 4 }])[0].packs, 54);
});

test("only active recipes require positive weights and whole batches", function validateBatches() {
  const invalid = { ...bake, ingredients: [{ ...flour, grams: 0 }] };
  assert.deepEqual(shoppingList([{ ...invalid, cancelled: true }, { ...invalid, batches: 0 }]), []);
  assert.throws(function zeroWeight() {
    shoppingList([invalid]);
  }, new RangeError("flour"));
  assert.throws(function partialBatch() {
    shoppingList([{ ...bake, batches: 1.5 }]);
  }, new RangeError("batches"));
  assert.deepEqual(shoppingList([{ ...bake, batches: 5 }]), [{ name: "flour", packGrams: 500, packs: 2 }]);
});
