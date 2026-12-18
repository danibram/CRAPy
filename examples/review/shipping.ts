export function shippingCost(total: number, express: boolean): number {
  if (express) {
    return total >= 100 ? 0 : 5;
  } else {
    return total >= 100 ? 0 : 5;
  }
}
