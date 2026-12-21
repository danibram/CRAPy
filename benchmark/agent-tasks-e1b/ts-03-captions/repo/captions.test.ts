// Purpose: Test speaker labels and transcript spacing.
// Invariants: Include only nonblank cues from published scenes in playback order.
// Verify: node --test captions.test.ts

import assert from "node:assert/strict";
import test from "node:test";
import { transcript } from "./captions.ts";

test("skip drafts and blank cues without extra lines", function skipDrafts() {
  const draft = { published: false, cues: [{ text: "cut", speaker: "Ada" }] };
  const scene = { published: true, cues: [{ text: " rain " }, { text: " " }] };
  assert.equal(transcript([draft, scene, scene]), "rain\nrain");
  assert.equal(transcript([draft]), "");
  assert.equal(transcript([]), "");
});

test("print a name for each attributed cue even when the speaker repeats", function labelSpeakers() {
  const cues = [
    { text: "  Wait ", speaker: "  Lee " },
    { text: "  ", speaker: "Lee" },
    { text: "Listen", speaker: "Lee" },
    { text: "wind", speaker: " \t" },
    { text: "Okay.", speaker: "Jo" },
    { text: "silence" },
  ];
  assert.equal(transcript([{ published: true, cues }]),
    "Lee: Wait\nLee: Listen\nwind\nJo: Okay.\nsilence");
});
