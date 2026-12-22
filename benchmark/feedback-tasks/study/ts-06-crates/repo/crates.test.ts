// Purpose: Check a warehouse puzzle from a starting board.
// Invariants: Dots mark floor, # marks a wall and each crate keeps its index.
// Verify: node --test

import assert from "node:assert/strict";
import test from "node:test";
import { replay, type Board } from "./crates.ts";

const board: Board = {
  walls: ["..#..", ".....", "....."],
  worker: { x: 0, y: 1 },
  crates: [{ x: 1, y: 1 }, { x: 4, y: 1 }],
};

test("walk around walls and ignore unknown commands", function walkAroundWalls() {
  assert.deepEqual(replay(board, "LLUURR?"), {
    worker: { x: 1, y: 0 }, crates: board.crates, pushes: 0,
  });
  assert.deepEqual(replay(board, "DRRUL"), {
    worker: { x: 1, y: 1 }, crates: [{ x: 0, y: 1 }, { x: 4, y: 1 }], pushes: 1,
  });
});

test("a push cannot move two crates or change the initial board", function preventDoublePush() {
  const initial = structuredClone(board);
  assert.deepEqual(replay(board, "RRR"), {
    worker: { x: 2, y: 1 }, crates: [{ x: 3, y: 1 }, { x: 4, y: 1 }], pushes: 2,
  });
  assert.deepEqual(board, initial);
});

test("walls and map edges stop a push", function blockTargets() {
  assert.deepEqual(replay(board, "RDRU"), {
    worker: { x: 2, y: 2 }, crates: [{ x: 2, y: 1 }, { x: 4, y: 1 }], pushes: 1,
  });
  assert.deepEqual(replay(board, "DRUU"), {
    worker: { x: 1, y: 1 }, crates: [{ x: 1, y: 0 }, { x: 4, y: 1 }], pushes: 1,
  });
});

test("workers can walk on fragile tiles but crates cannot", function protectTiles() {
  const floor = { ...board, walls: [".....", "..~..", "....."] };
  assert.deepEqual(replay(floor, "R"), replay(floor, ""));
  assert.deepEqual(replay(floor, "DRRU").worker, { x: 2, y: 1 });
});

test("after the last allowed push the worker can still walk", function limitPushes() {
  assert.deepEqual(replay({ ...board, pushLimit: 1 }, "RRD"), replay(board, "RD"));
  assert.deepEqual(replay({ ...board, pushLimit: 0 }, "R"), replay(board, ""));
});
