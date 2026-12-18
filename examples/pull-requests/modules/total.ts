import { tax } from "./tax";

export function total(cents: number): number {
  return cents + tax(cents);
}
