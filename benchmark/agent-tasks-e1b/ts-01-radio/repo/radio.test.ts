// Purpose: Test track eligibility and queue order.
// Invariants: Keep the first playable copy of each track in album order.
// Verify: node --test radio.test.ts

import assert from "node:assert/strict";
import test from "node:test";
import { playable, buildQueue, type Track } from "./radio.ts";

const song: Track = {
  id: "x", released: true, explicit: false, blocked: false, regions: ["GB", "IE"],
};
const remix = { ...song, explicit: true, id: "alt" };

test("region, release and blocking apply to every listener", function checkPlayback() {
  assert.equal(playable(song, "US", false), false);
  assert.equal(playable({ ...song, blocked: true }, "GB", false), false);
  assert.equal(playable({ ...song, released: false }, "IE", false), false);
  assert.equal(playable(song, "IE", true), true);
  assert.equal(playable(remix, "GB", false), true);
  assert.equal(playable(remix, "GB", true), false);
});

test("a skipped copy does not claim a place", function skipUnavailable() {
  const edit = { ...remix, explicit: false };
  const albums = [[], [remix, song], [edit, song]];
  assert.deepEqual(buildQueue(albums, "IE", true), ["x", "alt"]);
  assert.deepEqual(buildQueue(albums, "IE", false), ["alt", "x"]);
  assert.deepEqual(buildQueue(albums, "US", false), []);
});

test("stop after five distinct eligible tracks across albums", function limitQueue() {
  const rest = ["b", "c", "a", "d", "e"].map(function track(id) { return { ...song, id }; });
  assert.deepEqual(buildQueue([[song, song], rest], "GB", true), ["x", "b", "c", "a", "d"]);
  assert.deepEqual(buildQueue([], "GB", true), []);
});
