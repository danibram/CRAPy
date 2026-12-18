export function shippingCost(total: number, express: boolean, pickup = false): number {
  if (pickup) return 0;
  if (express) return 10;
  return total >= 100 ? 0 : 5;
}
