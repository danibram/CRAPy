// Purpose: Calculate ingredient purchases for the bakery.
// Invariants: Recipes give whole grams per batch. The bakery buys whole packs.
// Verify: node --test

export type Ingredient = {
  name: string;
  grams: number;
  packGrams: number;
  use: "dough" | "filling" | "dusting";
};

export type Bake = {
  batches: number;
  ingredients: Ingredient[];
  cancelled?: boolean;
  handFilled?: boolean;
};

type Purchase = { name: string; packGrams: number; packs: number };

function checkWeight(item: Ingredient): void {
  if (item.grams <= 0 || item.packGrams <= 0) {
    throw new RangeError(item.name);
  }
}

function packsFor(grams: number, packGrams: number): number {
  return Math.ceil(grams / packGrams);
}

export function shoppingList(bakes: Bake[]): Purchase[] {
  const purchases: Purchase[] = [];
  const totals: number[] = [];
  for (const bake of bakes) {
    if (bake.cancelled || bake.batches === 0) {
      continue;
    }
    if (!Number.isInteger(bake.batches) || bake.batches < 0) {
      throw new RangeError("batches");
    }
    for (const item of bake.ingredients) {
      checkWeight(item);
      let grams = item.grams * bake.batches;
      if (item.use === "filling") {
        if (bake.handFilled) {
          grams += Math.ceil(grams / 10);
        } else {
          grams += 50;
        }
      } else if (item.use === "dusting") {
        if (bake.batches > 3) {
          grams += 100;
        } else {
          grams += 25;
        }
      }
      let index = 0;
      for (const purchase of purchases) {
        if (purchase.name === item.name && purchase.packGrams === item.packGrams) {
          break;
        }
        index++;
      }
      if (index === purchases.length) {
        purchases.push({ name: item.name, packGrams: item.packGrams, packs: 0 });
        totals.push(0);
      }
      totals[index] += grams;
      purchases[index].packs = packsFor(totals[index], item.packGrams);
    }
  }
  return purchases;
}
