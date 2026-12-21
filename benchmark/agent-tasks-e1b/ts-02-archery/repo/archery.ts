// Purpose: Score six-arrow ends on a 40 cm target.
// Invariants: An arrow on a ring boundary gets the higher score. Each end scores at least zero.
// Verify: node --test archery.test.ts

export type End = {
  arrows: [number, number, number, number, number, number];
  penalty: number;
};

export function points(mm: number): number {
  if (mm <= 20) return 10;
  if (mm <= 40) return 9;
  if (mm <= 60) return 8;
  if (mm <= 80) return 7;
  if (mm <= 100) return 6;
  if (mm <= 120) return 5;
  if (mm <= 140) return 4;
  if (mm <= 160) return 3;
  if (mm <= 180) return 2;
  if (mm <= 200) return 1;
  return 0;
}

function subtotal(a: number, b: number, c: number, d: number, e: number, f: number): number {
  return points(a) + points(b) + points(c) + points(d) + points(e) + points(f);
}

export function score(round: End[]): number {
  let total = 0;
  for (const end of round) {
    total += Math.max(0, subtotal(...end.arrows) - end.penalty);
  }
  return total;
}
