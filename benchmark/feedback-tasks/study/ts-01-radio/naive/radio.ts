// Purpose: Schedule clips for a radio show.
// Invariants: Times use whole seconds. A fixed start cannot interrupt a scheduled clip.
// Verify: node --test

export type Clip = {
  id: string;
  kind: "music" | "news" | "ad";
  seconds: number;
  disabled?: boolean;
  startAt?: number;
  cueIn?: number;
  cueOut?: number;
  segue?: number;
};

type Slot = { id: string; start: number; end: number };

function cueEnd(clip: Clip): number {
  return Math.min(clip.seconds, clip.cueOut ?? clip.seconds);
}

function slot(id: string, start: number, duration: number): Slot {
  return { id, start, end: start + duration };
}

export function rundown(clips: Clip[], limit: number): Slot[] {
  const slots: Slot[] = [];
  let overlap = 0;
  let cursor = 0;
  for (const clip of clips) {
    if (clip.disabled) {
      continue;
    }
    let duration = clip.seconds;
    if (clip.kind === "music") {
      const intro = clip.cueIn ?? 0;
      if (intro < 0 || intro > clip.seconds) {
        throw new RangeError(clip.id);
      }
      duration = cueEnd(clip) - intro;
    } else if (clip.kind === "news") {
      if (duration > 300) {
        duration = 300;
      }
    } else if (duration !== 15 && duration !== 30) {
      throw new RangeError(clip.id);
    }
    if (duration <= 0) {
      continue;
    }

    let start = cursor;
    if (clip.startAt !== undefined) {
      if (clip.startAt < cursor) {
        continue;
      }
      start = clip.startAt;
    }
    if (clip.kind === "music" && clip.startAt === undefined) {
      start -= Math.min(overlap, Math.floor(duration / 2));
    }
    if (start + duration > limit) {
      continue;
    }
    slots.push(slot(clip.id, start, duration));
    cursor = start + duration;
    if (clip.kind === "music") {
      overlap = Math.min(clip.segue ?? 0, Math.floor(duration / 2));
    } else {
      overlap = 0;
    }
  }
  return slots;
}
