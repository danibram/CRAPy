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

function formatSlot(talk: Seminar): string {
  const { title, room, day, start, end, stream } = talk;
  const slot = `${day} ${start}-${end} | ${title} | ${room}`;
  const link = stream?.trim();
  return link ? slot + " | Online: " + link : slot;
}

export function programme(talks: Seminar[]): string[] {
  return talks.map(formatSlot);
}
