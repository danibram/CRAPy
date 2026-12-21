// Purpose: Publish a seminar programme.
// Invariants: Each talk keeps its room and its position in the programme.
// Verify: node --test seminars.test.ts

export type Seminar = {
  title: string;
  room: string;
  day: string;
  start: string;
  end: string;
  stream?: string;
};

function formatSlot(title: string, room: string, day: string, start: string, end: string): string {
  return `${day} ${start}-${end} | ${title} | ${room}`;
}

export function programme(talks: Seminar[]): string[] {
  const slots: string[] = [];
  for (const t of talks) {
    slots.push(formatSlot(t.title, t.room, t.day, t.start, t.end));
  }
  return slots;
}
