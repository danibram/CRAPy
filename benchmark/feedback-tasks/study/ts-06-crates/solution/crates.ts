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

const steps = new Map<string, Point>([
  ["L", { x: -1, y: 0 }],
  ["R", { x: 1, y: 0 }],
  ["U", { x: 0, y: -1 }],
  ["D", { x: 0, y: 1 }],
]);

function move(board: Board, position: Position, step: Point): Position | null {
  const { worker, crates, pushes } = position;
  const next = advance(worker, step.x, step.y);
  if (!open(board.walls, next)) {
    return null;
  }
  const index = crateAt(crates, next);
  if (index < 0) {
    return { worker: next, crates, pushes };
  }
  const target = advance(next, step.x, step.y);
  if (board.pushLimit !== undefined && pushes >= board.pushLimit) {
    return null;
  }
  if (board.walls[target.y]?.[target.x] !== "." || crateAt(crates, target) >= 0) {
    return null;
  }
  const moved = [...crates];
  moved[index] = target;
  return { worker: next, crates: moved, pushes: pushes + 1 };
}

export function replay(board: Board, commands: string): Position {
  let current = { worker: board.worker, crates: [...board.crates], pushes: 0 };
  const history: Position[] = [];
  for (const command of commands) {
    if (command === "Z") {
      current = history.pop() ?? current;
      continue;
    }
    const step = steps.get(command);
    if (!step) {
      continue;
    }
    const next = move(board, current, step);
    if (next) {
      history.push(current);
      current = next;
    }
  }
  return current;
}
