// Purpose: Choose a lot for a single-bin pickup.
// Invariants: The first open site with enough stock in one matching bin wins.
// Verify: node --test

export type Warehouse = {
  open: boolean;
  bins: { sku: string; lot: string; available: number }[];
};

export function pickLot(sites: Warehouse[], sku: string, units: number): string | null {
  for (const site of sites) {
    if (site.open) {
      for (const bin of site.bins) {
        if (bin.sku === sku) {
          if (bin.available >= units) {
            return bin.lot;
          }
        }
      }
    }
  }
  return null;
}
