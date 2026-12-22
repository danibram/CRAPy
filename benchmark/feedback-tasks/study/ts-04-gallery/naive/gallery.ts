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

export function searchGallery(exhibits: Exhibit[], query: string): Hit[] {
  const words = terms(query);
  if (!words.length) {
    return [];
  }
  const hits: Hit[] = [];
  for (const exhibit of exhibits) {
    if (!exhibit.published) {
      continue;
    }
    const title = exhibit.title.toLowerCase();
    const artist = exhibit.artist.toLowerCase();
    const tags = exhibit.tags.map(function normalizeTag(tag) {
      return tag.toLowerCase();
    });
    let matched = true;
    let score = 0;
    for (const word of words) {
      if (word.startsWith("-") && word.length > 1) {
        const excluded = word.slice(1);
        if (title.includes(excluded) || artist.includes(excluded) || tags.includes(excluded)) {
          matched = false;
          break;
        }
        continue;
      }
      let points = 0;
      if (title === word) {
        points = 10;
      } else if (title.includes(word)) {
        points = 5;
      }
      if (artist === word) {
        points += 6;
      } else if (artist.includes(word)) {
        points += 3;
      }
      if (tags.includes(word)) {
        points += 2;
      }
      if (points === 0) {
        matched = false;
        break;
      }
      score += points;
    }
    if (matched) {
      hits.push({ accession: exhibit.accession, score });
    }
  }
  return hits.sort(byScore);
}
