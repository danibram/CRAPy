import { tax } from "./tax";

export { TAX_RATE } from "./rates";

export function total(cents: number): number {
  return cents + tax(cents);
}
