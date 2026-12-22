// Purpose: Check published exhibits in the museum catalogue.
// Invariants: Scores add across fields. Catalogue order breaks ties.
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

test("every word must match but different fields can supply them", function matchAllTerms() {
  assert.deepEqual(searchGallery([print, sketch], "  blue\tBAY "), [
    { accession: "S4", score: 13 },
    { accession: "P7", score: 12 },
  ]);
  assert.deepEqual(searchGallery([print, sketch], "blue pencil"), [{ accession: "S4", score: 5 }]);
  assert.deepEqual(searchGallery([print, sketch], "bay sky"), []);
});

test("tags require full matches and contribute once per word", function matchWholeTags() {
  assert.deepEqual(searchGallery([print], "wood"), []);
  assert.deepEqual(searchGallery([{ ...print, tags: ["blue", "blue"] }], "Blue"), [
    { accession: "P7", score: 7 },
  ]);
});

test("blank queries and unpublished entries yield no hits", function excludeDrafts() {
  assert.deepEqual(searchGallery([print], " \n "), []);
  assert.deepEqual(searchGallery([{ ...print, published: false }], "Bay"), []);
});

test("an exact artist match scores twice as much as a partial one", function scoreArtist() {
  const solo = { ...print, artist: "Rosa", accession: "R3" };
  assert.deepEqual(searchGallery([print, solo], "rosa"), [
    { accession: "R3", score: 6 },
    { accession: "P7", score: 3 },
  ]);
});
