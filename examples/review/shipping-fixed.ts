export function shippingCost(total: number, express: boolean): number {
  if (express) {
    return 10;
  }
  return total >= 100 ? 0 : 5;
}
