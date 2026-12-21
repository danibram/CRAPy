// Purpose: Test in-person and hybrid listings.
// Invariants: Each talk keeps its room and its position in the programme.
// Verify: node --test seminars.test.ts

import assert from "node:assert/strict";
import test from "node:test";
import { programme } from "./seminars.ts";

const talk = { title: "Optics", room: "A", day: "Mon", start: "09:00", end: "10:15" };

test("in-person talks retain the original listing", function localTalks() {
  assert.deepEqual(programme([]), []);
  assert.deepEqual(programme([talk, { ...talk, stream: " \t " }]), [
    "Mon 09:00-10:15 | Optics | A",
    "Mon 09:00-10:15 | Optics | A",
  ]);
});

test("each hybrid talk lists its own stream after the room", function hybridTalks() {
  const stream = "  https://meet.example/a?lang=en  ";
  const second = { ...talk, title: "Waves", room: "Hall", day: "Tue", stream: "https://meet.example/b" };
  assert.deepEqual(programme([{ ...talk, stream }, talk, second]), [
    "Mon 09:00-10:15 | Optics | A | Online: https://meet.example/a?lang=en",
    "Mon 09:00-10:15 | Optics | A",
    "Tue 09:00-10:15 | Waves | Hall | Online: https://meet.example/b",
  ]);
});
