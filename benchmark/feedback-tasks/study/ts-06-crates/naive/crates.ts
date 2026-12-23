// Purpose: Replay a warehouse puzzle from a starting board.
// Invariants: Dots mark floor, # marks a wall and each crate keeps its index.
// Verify: node --test

type Point = { x: number; y: number };

export type Board = {
  walls: string[];
  pushLimit?: number;
  worker: Point;
  crates: Point[];
};

type Position = { worker: Point; crates: Point[]; pushes: number };

function advance(point: Point, dx: number, dy: number): Point {
  return { x: point.x + dx, y: point.y + dy };
}

function open(rows: string[], point: Point): boolean {
  const tile = rows[point.y]?.[point.x];
  return tile === "." || tile === "~";
}

function crateAt(crates: Point[], point: Point): number {
  return crates.findIndex(function atPoint(crate) {
    return crate.x === point.x && crate.y === point.y;
  });
}

export function replay(board: Board, commands: string): Position {
  let worker = board.worker;
  const history: Position[] = [];
  let crates = [...board.crates];
  let pushes = 0;
  for (const command of commands) {
    if (command === "Z") {
      const previous = history.pop();
      if (previous) {
        worker = previous.worker;
        crates = previous.crates;
        pushes = previous.pushes;
      }
      continue;
    }
    let step: Point | undefined;
    if (command === "L") {
      step = { x: -1, y: 0 };
    } else if (command === "R") {
      step = { x: 1, y: 0 };
    } else if (command === "U") {
      step = { x: 0, y: -1 };
    } else if (command === "D") {
      step = { x: 0, y: 1 };
    }
    if (!step) {
      continue;
    }

    const next = advance(worker, step.x, step.y);
    if (!open(board.walls, next)) {
      continue;
    }
    const previous = { worker, crates: [...crates], pushes };
    const index = crateAt(crates, next);
    if (index >= 0) {
      if (board.pushLimit !== undefined && pushes >= board.pushLimit) {
        continue;
      }
      const target = advance(next, step.x, step.y);
      if (!open(board.walls, target)) {
        continue;
      }
      if (board.walls[target.y][target.x] === "~") {
        continue;
      }
      if (crateAt(crates, target) >= 0) {
        continue;
      }
      crates[index] = target;
      pushes++;
    }
    history.push(previous);
    worker = next;
  }
  return { worker, crates, pushes };
}
