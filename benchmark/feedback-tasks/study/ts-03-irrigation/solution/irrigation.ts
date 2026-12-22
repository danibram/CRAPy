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

function byStart(a: Interval, b: Interval): number {
  return a.start - b.start;
}

function checkMinutes(zone: Zone): void {
  if (zone.minutes < 1 || zone.start < 0) {
    throw new RangeError(zone.valve);
  }
}

function dayEnd(start: number, minutes: number): number {
  return Math.min(1440, start + minutes);
}

function wateringMinutes(zone: Zone): number {
  if (zone.method === "mist") {
    return Math.min(zone.soil === "clay" ? 3 : 5, zone.minutes);
  }
  if (zone.method === "spray") {
    return Math.min(zone.soil === "clay" ? 10 : 20, zone.minutes);
  }
  if (zone.soil === "sand") {
    return zone.minutes + Math.ceil(zone.minutes / 4);
  }
  if (zone.soil === "clay") {
    return Math.ceil(zone.minutes / 2);
  }
  return zone.minutes;
}

function openIntervals(zone: Zone): Run[] {
  const { valve, blackout = [] } = zone;
  const end = dayEnd(zone.start, wateringMinutes(zone));
  const runs: Run[] = [];
  let start = zone.start;
  for (const block of [...blackout].sort(byStart)) {
    if (block.start >= end) {
      break;
    }
    if (block.end <= start || block.end <= block.start) {
      continue;
    }
    if (start < block.start) {
      runs.push({ valve, start, end: block.start });
    }
    start = block.end;
  }
  if (start < end) {
    runs.push({ valve, start, end });
  }
  return runs;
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
    runs.push(...openIntervals(zone));
  }
  return runs;
}
