import { TAX_RATE } from "./total";

export function tax(cents: number): number {
  return Math.round(cents * TAX_RATE);
}
