import { tax } from "./tax";

export const TAX_RATE = 0.2;

export function total(cents: number): number {
  return cents + tax(cents);
}
