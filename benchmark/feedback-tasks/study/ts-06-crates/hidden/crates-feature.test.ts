// Purpose: Check undo during warehouse puzzle replays.
// Invariants: Only successful moves enter the undo history.
// Verify: node --test

import assert from "node:assert/strict";
import test from "node:test";
import { replay, type Board } from "./crates.ts";

const board: Board = {
  walls: ["..#..", ".....", "....."],
  worker: { x: 0, y: 1 },
  crates: [{ x: 1, y: 1 }, { x: 4, y: 1 }],
};

test("one undo restores an entire push and leaves earlier pushes intact", function undoOnePush() {
  const initial = structuredClone(board);
  assert.deepEqual(replay(board, "RRZ"), {
    worker: { x: 1, y: 1 }, crates: [{ x: 2, y: 1 }, { x: 4, y: 1 }], pushes: 1,
  });
  assert.deepEqual(board, initial);
});

test("blocked pushes, walls and unknown input consume no undo steps", function ignoreFailedMoves() {
  assert.deepEqual(replay(board, "RRRU?zZ"), replay(board, "R"));
  assert.deepEqual(replay(board, "ULLZ"), replay(board, ""));
  assert.deepEqual(replay(board, "Rz"), replay(board, "R"));
});

test("a walk after a push has its own undo step", function undoWalk() {
  assert.deepEqual(replay(board, "RDZ"), replay(board, "R"));
  assert.deepEqual(replay(board, "ZZRDZZZZ"), {
    worker: board.worker, crates: board.crates, pushes: 0,
  });
});

test("new moves use restored positions and never revive abandoned moves", function resumePlay() {
  assert.deepEqual(replay(board, "RRZDRZ"), replay(board, "RD"));
  assert.deepEqual(replay(board, "RRZDRZZZ"), replay(board, ""));
  assert.deepEqual(replay(board, "RZR"), replay(board, "R"));
});

test("undoing a push of the second crate preserves crate order", function restoreCrateOrder() {
  const room = { ...board, walls: ["......", "......", "......"] };
  assert.deepEqual(replay(room, "DRRRURZ"), {
    worker: { x: 3, y: 1 }, crates: room.crates, pushes: 0,
  });
});

test("undo restores the push budget", function restoreBudget() {
  const limited = { ...board, pushLimit: 1 };
  assert.deepEqual(replay(limited, "RRZDRU"), replay(board, "DRU"));
});
