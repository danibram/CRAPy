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

function gramsNeeded(bake: Bake, item: Ingredient): number {
  const grams = item.grams * bake.batches;
  if (item.use === "filling") {
    const waste = bake.handFilled ? Math.ceil(grams / 10) : 50;
    return grams + waste;
  }
  if (item.use === "dusting") {
    return grams + (bake.batches > 3 ? 100 : 25);
  }
  return grams;
}

type Total = { name: string; packGrams: number; grams: number };

function addWeight(totals: Total[], item: Ingredient, grams: number): void {
  const { name, packGrams } = item;
  const total = totals.find(function samePack(line) {
    return line.name === name && line.packGrams === packGrams;
  });
  if (total) {
    total.grams += grams;
  } else {
    totals.push({ name, packGrams, grams });
  }
}

export function shoppingList(bakes: Bake[]): Purchase[] {
  const totals: Total[] = [];
  for (const bake of bakes) {
    if (bake.cancelled || bake.batches === 0) {
      continue;
    }
    if (!Number.isInteger(bake.batches) || bake.batches < 0) {
      throw new RangeError("batches");
    }
    for (const item of bake.ingredients) {
      checkWeight(item);
      addWeight(totals, item, gramsNeeded(bake, item));
    }
  }
  return totals.map(function purchase({ name, packGrams, grams }) {
    return { name, packGrams, packs: packsFor(grams, packGrams) };
  });
}
