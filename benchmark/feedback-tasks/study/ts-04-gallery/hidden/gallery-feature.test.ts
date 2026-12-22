// Purpose: Check catalogue exclusions.
// Invariants: Exclusions can reject an exhibit but cannot raise its score.
// Verify: node --test

import assert from "node:assert/strict";
import test from "node:test";
import { searchGallery, type Exhibit } from "./gallery.ts";

const print: Exhibit = {
  accession: "P7",
  title: "Blue Bay",
  artist: "Rosa Bell",
  tags: ["Blue", "Woodcut"],
  published: true,
};

const sketch: Exhibit = {
  accession: "S4",
  title: "Bay",
  artist: "Jay Blue",
  tags: ["Pencil"],
  published: true,
};

test("any excluded title or artist fragment rules out a hit", function rejectFragments() {
  assert.deepEqual(searchGallery([print, sketch], "-ROs bay"), [{ accession: "S4", score: 10 }]);
  assert.deepEqual(searchGallery([print, sketch], "bay -jay -LUE"), []);
  assert.deepEqual(searchGallery([print, sketch], "bay -lue"), []);
  assert.deepEqual(searchGallery([print, sketch], "bay -oil -ros"), [{ accession: "S4", score: 10 }]);
  assert.deepEqual(searchGallery([print, sketch], "bay -Bay"), []);
  assert.deepEqual(searchGallery([print], "bay sky -jay"), []);
});

test("whole tags veto matches without contributing points", function rejectWholeTags() {
  assert.deepEqual(searchGallery([print, sketch], "Blue -WoodCUT"), [{ accession: "S4", score: 3 }]);
  assert.deepEqual(searchGallery([print, sketch], "blue -wood bay"), [
    { accession: "S4", score: 13 },
    { accession: "P7", score: 12 },
  ]);
});

test("exclusion alone returns published survivors at zero in catalogue order", function filterWithoutScores() {
  const draft = { ...print, accession: "D1", published: false };
  assert.deepEqual(searchGallery([sketch, draft, print], " -oil\t-ink "), [
    { accession: "S4", score: 0 },
    { accession: "P7", score: 0 },
  ]);
  assert.deepEqual(searchGallery([sketch, print], "-pencil"), [{ accession: "P7", score: 0 }]);
  assert.deepEqual(searchGallery([print], "   "), []);
});

test("one hyphen is literal and a second hyphen belongs to the excluded text", function parseHyphens() {
  const work = { ...sketch, title: "North-Bay" };
  assert.deepEqual(searchGallery([print, work], "-"), [{ accession: "S4", score: 5 }]);
  assert.deepEqual(searchGallery([print, work], "--bay"), [{ accession: "P7", score: 0 }]);
  assert.deepEqual(searchGallery([print, work], "north-bay"), [{ accession: "S4", score: 10 }]);
});
