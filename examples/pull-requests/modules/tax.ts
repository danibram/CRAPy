import { TAX_RATE } from "./rates";

export function tax(cents: number): number {
  return Math.round(cents * TAX_RATE);
}
