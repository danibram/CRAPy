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
  const results: (Result & { marks: number[] })[] = [];
  for (const jumper of field) {
    if (jumper.disqualified) {
      continue;
    }
    const marks: number[] = [];
    let best = 0;
    for (const mark of jumper.attempts.slice(0, roundLimit(jumper))) {
      if (mark === "pass" || mark === "foul") {
        continue;
      }
      if (!Number.isInteger(mark) || mark <= 0) {
        throw new RangeError(jumper.bib);
      }
      marks.push(mark);
      if (mark > best) {
        best = mark;
      }
    }
    if (best > 0) {
      results.push({ bib: jumper.bib, best, place: 0, marks: marks.sort(descending) });
    }
  }

  results.sort(function byDistance(a, b) {
    const left = a.marks;
    const right = b.marks;
    for (let i = 0; i < Math.min(left.length, right.length); i++) {
      if (left[i] !== right[i]) {
        return descending(left[i], right[i]);
      }
    }
    return right.length - left.length;
  });
  let place = 0;
  for (const [index, result] of results.entries()) {
    let tied = false;
    if (index > 0) {
      const current = result.marks;
      const previous = results[index - 1].marks;
      tied = current.length === previous.length;
      for (let i = 0; i < current.length; i++) {
        if (current[i] !== previous[i]) {
          tied = false;
          break;
        }
      }
    }
    if (!tied) {
      place = index + 1;
    }
    result.place = place;
  }
  return results.map(function resultFields({ bib, best, place }) {
    return { bib, best, place };
  });
}
