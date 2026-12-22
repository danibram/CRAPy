// Purpose: Choose a build runner for a queued job.
// Invariants: Each job takes one slot. Equal scores retain fleet order.
// Verify: node --test

export type Job = {
  project: string;
  platform: string;
  labels: string[];
  trusted: boolean;
};

export type Runner = {
  id: string;
  platform: string;
  labels: string[];
  slots: number;
  busy: number;
  online: boolean;
  isolated: boolean;
  cachedProjects: string[];
};

function freeSlots(runner: Runner): number {
  return runner.slots - runner.busy;
}

function hasCache(runner: Runner, job: Job): boolean {
  return runner.cachedProjects.includes(job.project);
}

function allowsProject(runner: Runner, project: string): boolean {
  const prefix = "reserved:";
  const reserved = runner.labels.some(function isReservation(label) {
    return label.startsWith(prefix);
  });
  return !reserved || (project !== "" && runner.labels.includes(prefix + project));
}

function eligible(runner: Runner, job: Job): boolean {
  if (!runner.online || freeSlots(runner) <= 0 || runner.platform !== job.platform) {
    return false;
  }
  if (!job.trusted && !runner.isolated) {
    return false;
  }
  if (!allowsProject(runner, job.project)) {
    return false;
  }
  return job.labels.every(function hasLabel(label) {
    return runner.labels.includes(label);
  });
}

function scoreRunner(runner: Runner, job: Job): number {
  let score = freeSlots(runner);
  if (hasCache(runner, job)) {
    score += job.trusted ? 5 : 2;
  }
  if (job.trusted && !runner.isolated) {
    score += 1;
  }
  return score;
}

export function selectRunner(job: Job, fleet: Runner[]): string | null {
  let best: string | null = null;
  let bestScore = -1;
  for (const runner of fleet) {
    if (!eligible(runner, job)) {
      continue;
    }
    const score = scoreRunner(runner, job);
    if (score > bestScore) {
      best = runner.id;
      bestScore = score;
    }
  }
  return best;
}
