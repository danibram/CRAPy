// Purpose: Search published exhibits in the museum catalogue.
// Invariants: Scores add across fields. Catalogue order breaks ties.
// Verify: node --test

export type Exhibit = {
  accession: string;
  title: string;
  artist: string;
  tags: string[];
  published: boolean;
};

type Hit = { accession: string; score: number };

function terms(query: string): string[] {
  return query.toLowerCase().trim().split(/\s+/).filter(Boolean);
}

function byScore(a: Hit, b: Hit): number {
  return b.score - a.score;
}

function wordScore(exhibit: Exhibit, word: string): number {
  const title = exhibit.title.toLowerCase();
  let points = 0;
  if (title.includes(word)) {
    points = title === word ? 10 : 5;
  }
  const artist = exhibit.artist.toLowerCase();
  if (artist === word) {
    points += 6;
  } else if (artist.includes(word)) {
    points += 3;
  }
  if (exhibit.tags.some(function matchesTag(tag) {
    return tag.toLowerCase() === word;
  })) {
    points += 2;
  }
  return points;
}

function matchScore(exhibit: Exhibit, words: string[]): number | null {
  let score = 0;
  for (const word of words) {
    if (word.startsWith("-") && word.length > 1) {
      if (wordScore(exhibit, word.slice(1)) > 0) {
        return null;
      }
      continue;
    }
    const points = wordScore(exhibit, word);
    if (points === 0) {
      return null;
    }
    score += points;
  }
  return score;
}

export function searchGallery(exhibits: Exhibit[], query: string): Hit[] {
  const words = terms(query);
  if (!words.length) {
    return [];
  }
  const hits: Hit[] = [];
  for (const exhibit of exhibits) {
    if (exhibit.published) {
      const score = matchScore(exhibit, words);
      if (score !== null) {
        hits.push({ accession: exhibit.accession, score });
      }
    }
  }
  return hits.sort(byScore);
}
