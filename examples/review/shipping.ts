export function shippingCost(total: number, express: boolean, pickup = false): number {
  if (express) {
    return 10;
  }
  if (pickup) {
    return total >= 100 ? 0 : 5;
  } else {
    return total >= 100 ? 0 : 5;
  }
}
