// Purpose: Build a five-track radio queue.
// Invariants: Keep the first playable copy of each track in album order.
// Verify: node --test radio.test.ts

export type Track = {
  id: string;
  released: boolean;
  explicit: boolean;
  blocked: boolean;
  regions: string[];
};

export function playable(track: Track, region: string, family: boolean): boolean {
  if (!track.released || track.blocked || !track.regions.includes(region)) return false;
  return !family || !track.explicit;
}

export function buildQueue(albums: Track[][], region: string, family: boolean): string[] {
  const queue = new Set<string>();
  for (const album of albums) {
    for (const track of album) {
      if (!playable(track, region, family)) continue;
      queue.add(track.id);
      if (queue.size === 5) return [...queue];
    }
  }
  return [...queue];
}
