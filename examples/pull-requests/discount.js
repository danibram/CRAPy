export function discount(total, member) {
  if (total >= 100) return 20;
  if (member) return 10;
  return 0;
}
