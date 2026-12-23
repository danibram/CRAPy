// Purpose: Calculate the amount due after account credit.
// Invariants: Trial invoices are free. Excess credit never makes a bill negative.
// Verify: node --test

export function invoiceDue(
  netCents: number,
  creditCents: number,
  plan: "legacy" | "standard" | "trial",
): number {
  if (plan === "trial") {
    return 0;
  }
  if (plan === "legacy") {
    return Math.max(0, netCents - creditCents);
  } else {
    return Math.max(0, netCents - creditCents);
  }
}
