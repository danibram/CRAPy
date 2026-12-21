// Purpose: Calculate postage in cents for a consignment.
// Invariants: Each parcel rounds weight and insurance up separately.
// Verify: node --test

export type Parcel = {
  grams: number;
  zone: "local" | "national";
  express: boolean;
  insuredCents: number;
  signature: boolean;
  bulky: boolean;
};

function parcelFee(
  grams: number, zone: Parcel["zone"], express: boolean,
  insuredCents: number, signature: boolean, bulky: boolean,
): number {
  const weight = Math.ceil(grams / 500) * (zone === "local" ? 75 : 125);
  const insurance = Math.ceil(insuredCents / 10000) * 50;
  return weight + insurance + (express ? 600 : 0) + (signature ? 150 : 0) + (bulky ? 900 : 0);
}

export function postage(parcels: Parcel[]): number {
  let total = 0;
  for (const p of parcels) {
    total += parcelFee(p.grams, p.zone, p.express, p.insuredCents, p.signature, p.bulky);
  }
  return total;
}
