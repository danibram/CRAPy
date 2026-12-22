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

type Series = { bib: string; marks: number[] };

function distances(jumper: Jumper): number[] {
  const marks: number[] = [];
  for (const mark of jumper.attempts.slice(0, roundLimit(jumper))) {
    if (typeof mark === "number") {
      if (!Number.isInteger(mark) || mark <= 0) {
        throw new RangeError(jumper.bib);
      }
      marks.push(mark);
    }
  }
  return marks.sort(descending);
}

function countback(a: Series, b: Series): number {
  for (const [index, mark] of a.marks.entries()) {
    const difference = descending(mark, b.marks[index] ?? 0);
    if (difference !== 0) {
      return difference;
    }
  }
  return b.marks.length - a.marks.length;
}

export function standings(field: Jumper[]): Result[] {
  const ranked: Series[] = [];
  for (const jumper of field) {
    if (jumper.disqualified) {
      continue;
    }
    const marks = distances(jumper);
    if (marks.length > 0) {
      ranked.push({ bib: jumper.bib, marks });
    }
  }

  ranked.sort(countback);
  let place = 0;
  return ranked.map(function assignPlace(entry, index) {
    if (index === 0 || countback(entry, ranked[index - 1]) !== 0) {
      place = index + 1;
    }
    return { bib: entry.bib, best: entry.marks[0], place };
  });
}
