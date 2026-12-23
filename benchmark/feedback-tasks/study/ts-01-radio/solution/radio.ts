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

function playTime(clip: Clip): number {
  if (clip.kind === "music") {
    const intro = clip.cueIn ?? 0;
    if (intro < 0 || intro > clip.seconds) {
      throw new RangeError(clip.id);
    }
    return cueEnd(clip) - intro;
  }
  if (clip.kind === "news") {
    return Math.min(300, clip.seconds);
  }
  if (clip.seconds !== 15 && clip.seconds !== 30) {
    throw new RangeError(clip.id);
  }
  return clip.seconds;
}

function fadeWindow(clip: Clip, duration: number): number {
  return clip.kind === "music" ? Math.floor(duration / 2) : 0;
}

export function rundown(clips: Clip[], limit: number): Slot[] {
  const slots: Slot[] = [];
  let fadeOut = 0;
  let cursor = 0;
  for (const clip of clips) {
    if (clip.disabled) {
      continue;
    }
    const duration = playTime(clip);
    if (duration <= 0) {
      continue;
    }

    if (clip.startAt !== undefined && clip.startAt < cursor) {
      continue;
    }
    const window = fadeWindow(clip, duration);
    const start = clip.startAt ?? cursor - Math.min(fadeOut, window);
    if (start + duration > limit) {
      continue;
    }
    slots.push(slot(clip.id, start, duration));
    cursor = start + duration;
    fadeOut = Math.min(clip.segue ?? 0, window);
  }
  return slots;
}
