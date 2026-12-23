// Purpose: Plan daily irrigation runs for independent valves.
// Invariants: All times are whole minutes since midnight. Runs end by minute 1440.
// Verify: node --test

type Interval = { start: number; end: number };

export type Zone = {
  valve: string;
  start: number;
  minutes: number;
  method: "drip" | "spray" | "mist";
  soil: "sand" | "clay" | "loam";
  disabled?: boolean;
  blackout?: Interval[];
};

type Run = Interval & { valve: string };

function checkMinutes(zone: Zone): void {
  if (zone.minutes < 1 || zone.start < 0) {
    throw new RangeError(zone.valve);
  }
}

function dayEnd(start: number, minutes: number): number {
  return Math.min(1440, start + minutes);
}

export function watering(zones: Zone[], windy: boolean): Run[] {
  const runs: Run[] = [];
  for (const zone of zones) {
    if (zone.disabled) {
      continue;
    }
    checkMinutes(zone);
    if (windy && zone.method !== "drip") {
      continue;
    }
    let minutes = zone.minutes;
    if (zone.method === "drip") {
      if (zone.soil === "sand") {
        minutes += Math.ceil(minutes / 4);
      } else if (zone.soil === "clay") {
        minutes = Math.ceil(minutes / 2);
      }
    } else if (zone.method === "spray") {
      if (zone.soil === "clay") {
        minutes = Math.min(10, minutes);
      } else {
        minutes = Math.min(20, minutes);
      }
    } else {
      minutes = Math.min(zone.soil === "clay" ? 3 : 5, minutes);
    }
    const end = dayEnd(zone.start, minutes);
    let start = zone.start;
    const blocks = [...(zone.blackout ?? [])].sort(function byStart(a, b) {
      return a.start - b.start;
    });
    for (const block of blocks) {
      if (block.end <= block.start || block.end <= start || block.start >= end) {
        continue;
      }
      if (block.start > start) {
        runs.push({ valve: zone.valve, start, end: block.start });
      }
      start = block.end;
    }
    if (start < end) {
      runs.push({ valve: zone.valve, start, end });
    }
  }
  return runs;
}
