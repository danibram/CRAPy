// Purpose: Score six-arrow ends on a 40 cm target.
// Invariants: An arrow on a ring boundary gets the higher score. Each end scores at least zero.
// Verify: node --test archery.test.ts

export type End = {
  arrows: [number, number, number, number, number, number];
  penalty: number;
};

export function points(mm: number): number {
  for (let ring = 1; ring <= 10; ring++) {
    if (mm <= ring * 20) return 11 - ring;
  }
  return 0;
}

function subtotal(arrows: End["arrows"]): number {
  let sum = 0;
  for (const distance of arrows) sum += points(distance);
  return sum;
}

export function score(round: End[]): number {
  let total = 0;
  for (const end of round) {
    total += Math.max(0, subtotal(end.arrows) - end.penalty);
  }
  return total;
}
