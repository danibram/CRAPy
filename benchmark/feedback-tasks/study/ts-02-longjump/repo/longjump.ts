// Purpose: Rank long jump competitors by distance.
// Invariants: Bib numbers are unique. Officials record distances in whole centimeters.
// Verify: node --test

export type Jumper = {
  bib: string;
  finalist: boolean;
  disqualified: boolean;
  attempts: (number | "foul" | "pass")[];
};

type Result = { bib: string; best: number; place: number };

function roundLimit(jumper: Jumper): number {
  return jumper.finalist ? 6 : 3;
}

function descending(a: number, b: number): number {
  return b - a;
}

export function standings(field: Jumper[]): Result[] {
  const results: Result[] = [];
  for (const jumper of field) {
    if (jumper.disqualified) {
      continue;
    }
    let best = 0;
    for (const mark of jumper.attempts.slice(0, roundLimit(jumper))) {
      if (mark === "pass" || mark === "foul") {
        continue;
      }
      if (!Number.isInteger(mark) || mark <= 0) {
        throw new RangeError(jumper.bib);
      }
      if (mark > best) {
        best = mark;
      }
    }
    if (best > 0) {
      results.push({ bib: jumper.bib, best, place: 0 });
    }
  }

  results.sort(function byDistance(a, b) {
    return descending(a.best, b.best);
  });
  let place = 0;
  for (const [index, result] of results.entries()) {
    if (index === 0 || result.best !== results[index - 1].best) {
      place = index + 1;
    }
    result.place = place;
  }
  return results;
}
